use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD},
};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use serde::{Deserialize, Serialize};
use spacesuit_core::configuration::Digest;
use zeroize::Zeroize;

use crate::{RadioError, RadioErrorCode, RadioId, RadioTimestamp};

const RECORD_VERSION: &str = "spacesuit.radio-spool/v1";
const CONTENT_KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 24;
const MAX_RECORD_BYTES: usize = 250 * 1024 * 1024;
const MAX_SPOOL_FILE_BYTES: u64 = 512 * 1024 * 1024;
#[cfg(any(target_os = "windows", target_os = "macos"))]
const CREDENTIAL_SERVICE: &str = "dev.spacesuit.radio-content-key";

fn storage_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn integrity_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

pub trait ContentKeyStore {
    /// Return the exact binary credential, or `None` only when no entry exists.
    fn load(&self) -> Result<Option<Vec<u8>>, RadioError>;
    fn store(&self, key: &[u8]) -> Result<(), RadioError>;
    fn delete(&self) -> Result<(), RadioError>;
}

pub struct OsContentKeyStore {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    entry: keyring_core::Entry,
}

impl OsContentKeyStore {
    pub fn new(controller_store_id: &RadioId) -> Result<Self, RadioError> {
        #[cfg(target_os = "windows")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = windows_native_keyring_store::Store::new()
                .map_err(|_| storage_error("Windows Credential Manager is unavailable"))?;
            let entry = store
                .build(CREDENTIAL_SERVICE, controller_store_id.as_str(), None)
                .map_err(|_| storage_error("Windows credential entry is invalid"))?;
            Ok(Self { entry })
        }
        #[cfg(target_os = "macos")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = apple_native_keyring_store::keychain::Store::new()
                .map_err(|_| storage_error("macOS Keychain is unavailable"))?;
            let entry = store
                .build(CREDENTIAL_SERVICE, controller_store_id.as_str(), None)
                .map_err(|_| storage_error("macOS Keychain entry is invalid"))?;
            Ok(Self { entry })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = controller_store_id;
            Err(RadioError::new(
                RadioErrorCode::Unsupported,
                false,
                "native Radio credential storage is unavailable on this host",
            ))
        }
    }
}

impl ContentKeyStore for OsContentKeyStore {
    fn load(&self) -> Result<Option<Vec<u8>>, RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            match self.entry.get_secret() {
                Ok(secret) => Ok(Some(secret)),
                Err(keyring_core::Error::NoEntry) => Ok(None),
                Err(_) => Err(storage_error("Radio content key could not be read")),
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(storage_error(
                "native Radio credential storage is unavailable",
            ))
        }
    }

    fn store(&self, key: &[u8]) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.entry
                .set_secret(key)
                .map_err(|_| storage_error("Radio content key could not be stored"))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = key;
            Err(storage_error(
                "native Radio credential storage is unavailable",
            ))
        }
    }

    fn delete(&self) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            match self.entry.delete_credential() {
                Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
                Err(_) => Err(storage_error("Radio content key could not be deleted")),
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(storage_error(
                "native Radio credential storage is unavailable",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpoolScope {
    Ingress,
    Inbox,
    Outbox,
}

impl SpoolScope {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Ingress => "ingress",
            Self::Inbox => "inbox",
            Self::Outbox => "outbox",
        }
    }

    const fn all() -> [Self; 3] {
        [Self::Ingress, Self::Inbox, Self::Outbox]
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpoolRecordIdentity {
    pub installation_id: RadioId,
    pub binding_id: RadioId,
    pub record_id: RadioId,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CiphertextRecord {
    version: String,
    scope: SpoolScope,
    identity: SpoolRecordIdentity,
    expires_at: RadioTimestamp,
    nonce: String,
    ciphertext: String,
}

pub struct EncryptedSpool {
    root: PathBuf,
    key: [u8; CONTENT_KEY_BYTES],
}

impl EncryptedSpool {
    /// Open one owned spool. A missing key is generated only for an empty new
    /// spool when `initialize` is true; retained ciphertext never receives a
    /// replacement key.
    pub fn open(
        root: impl Into<PathBuf>,
        key_store: &impl ContentKeyStore,
        initialize: bool,
    ) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(storage_error("Radio spool root must be absolute"));
        }
        let has_records = spool_has_records(&root)?;
        let mut secret = match key_store.load()? {
            Some(secret) => secret,
            None if has_records => {
                return Err(RadioError::new(
                    RadioErrorCode::KeyMissing,
                    false,
                    "Radio content key is missing for retained ciphertext",
                ));
            }
            None if !initialize => {
                return Err(RadioError::new(
                    RadioErrorCode::KeyMissing,
                    false,
                    "Radio content key has not been initialized",
                ));
            }
            None => {
                let mut generated = vec![0_u8; CONTENT_KEY_BYTES];
                getrandom::getrandom(&mut generated)
                    .map_err(|_| storage_error("Radio content key generation failed"))?;
                key_store.store(&generated)?;
                generated
            }
        };
        if secret.len() != CONTENT_KEY_BYTES {
            secret.zeroize();
            return Err(RadioError::new(
                RadioErrorCode::KeyMissing,
                false,
                "Radio content key has an invalid length",
            ));
        }
        let mut key = [0_u8; CONTENT_KEY_BYTES];
        key.copy_from_slice(&secret);
        secret.zeroize();

        fs::create_dir_all(&root)
            .map_err(|_| storage_error("Radio spool root could not be created"))?;
        for scope in SpoolScope::all() {
            fs::create_dir_all(root.join(scope.as_str()))
                .map_err(|_| storage_error("Radio spool partition could not be created"))?;
        }
        Ok(Self { root, key })
    }

    pub fn put(
        &self,
        scope: SpoolScope,
        identity: &SpoolRecordIdentity,
        expires_at: RadioTimestamp,
        plaintext: &[u8],
    ) -> Result<(), RadioError> {
        if plaintext.len() > MAX_RECORD_BYTES {
            return Err(storage_error("Radio spool record exceeds its fixed bound"));
        }
        let final_path = self.record_path(scope, identity);
        if final_path.exists() {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio spool record identity already exists",
            ));
        }
        let mut nonce = [0_u8; NONCE_BYTES];
        getrandom::getrandom(&mut nonce)
            .map_err(|_| storage_error("Radio spool nonce generation failed"))?;
        let aad = authenticated_identity(scope, identity, &expires_at);
        let cipher = XChaCha20Poly1305::new_from_slice(&self.key)
            .map_err(|_| integrity_error("Radio content key is invalid"))?;
        let ciphertext = cipher
            .encrypt(
                &XNonce::try_from(&nonce[..])
                    .map_err(|_| integrity_error("Radio spool nonce has an invalid length"))?,
                Payload {
                    msg: plaintext,
                    aad: &aad,
                },
            )
            .map_err(|_| integrity_error("Radio spool encryption failed"))?;
        let record = CiphertextRecord {
            version: RECORD_VERSION.to_owned(),
            scope,
            identity: identity.clone(),
            expires_at,
            nonce: STANDARD_NO_PAD.encode(nonce),
            ciphertext: STANDARD_NO_PAD.encode(ciphertext),
        };
        let encoded = serde_json::to_vec(&record)
            .map_err(|_| storage_error("Radio spool record could not be encoded"))?;
        let current_bytes = spool_file_bytes(&self.root)?;
        if current_bytes.saturating_add(encoded.len() as u64) > MAX_SPOOL_FILE_BYTES {
            return Err(RadioError::new(
                RadioErrorCode::QueueFull,
                false,
                "Radio spool reached its fixed byte bound",
            ));
        }
        write_new_atomic(&final_path, &encoded)
    }

    /// Create a provider-safe, unforgeable correlation without exposing the
    /// app-server request reference. The controller keeps the one-use mapping
    /// in durable metadata and never accepts a correlation absent from it.
    pub fn seal_interaction_correlation(
        &self,
        request_ref: &crate::OpaqueRef,
    ) -> Result<crate::OpaqueRef, RadioError> {
        let mut nonce = [0_u8; NONCE_BYTES];
        getrandom::getrandom(&mut nonce)
            .map_err(|_| storage_error("Radio interaction nonce generation failed"))?;
        let ciphertext = XChaCha20Poly1305::new_from_slice(&self.key)
            .map_err(|_| integrity_error("Radio content key is invalid"))?
            .encrypt(
                &XNonce::try_from(&nonce[..])
                    .map_err(|_| integrity_error("Radio interaction nonce is invalid"))?,
                Payload {
                    msg: request_ref.as_str().as_bytes(),
                    aad: b"spacesuit.radio-interaction/v1",
                },
            )
            .map_err(|_| integrity_error("Radio interaction correlation could not be sealed"))?;
        let mut token = nonce.to_vec();
        token.extend_from_slice(&ciphertext);
        crate::OpaqueRef::new(format!(
            "radio-interaction-v1.{}",
            URL_SAFE_NO_PAD.encode(token)
        ))
    }

    pub fn read(
        &self,
        scope: SpoolScope,
        identity: &SpoolRecordIdentity,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<u8>, RadioError> {
        let path = self.record_path(scope, identity);
        let metadata =
            fs::metadata(&path).map_err(|_| storage_error("Radio spool record is unavailable"))?;
        if !metadata.is_file() || metadata.len() > MAX_SPOOL_FILE_BYTES {
            return Err(integrity_error("Radio spool record shape is invalid"));
        }
        let encoded =
            fs::read(path).map_err(|_| storage_error("Radio spool record could not be read"))?;
        let record: CiphertextRecord = serde_json::from_slice(&encoded)
            .map_err(|_| integrity_error("Radio spool record is not canonical"))?;
        if record.version != RECORD_VERSION || record.scope != scope || record.identity != *identity
        {
            return Err(integrity_error(
                "Radio spool identity authentication failed",
            ));
        }
        if observed_at.instant() >= record.expires_at.instant() {
            return Err(RadioError::new(
                RadioErrorCode::Expired,
                false,
                "Radio spool record has expired",
            ));
        }
        let nonce = STANDARD_NO_PAD
            .decode(&record.nonce)
            .map_err(|_| integrity_error("Radio spool nonce is invalid"))?;
        if nonce.len() != NONCE_BYTES {
            return Err(integrity_error("Radio spool nonce has an invalid length"));
        }
        let ciphertext = STANDARD_NO_PAD
            .decode(&record.ciphertext)
            .map_err(|_| integrity_error("Radio spool ciphertext is invalid"))?;
        let aad = authenticated_identity(scope, identity, &record.expires_at);
        XChaCha20Poly1305::new_from_slice(&self.key)
            .map_err(|_| integrity_error("Radio content key is invalid"))?
            .decrypt(
                &XNonce::try_from(&nonce[..])
                    .map_err(|_| integrity_error("Radio spool nonce has an invalid length"))?,
                Payload {
                    msg: &ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| integrity_error("Radio spool authentication failed"))
    }

    pub fn delete(
        &self,
        scope: SpoolScope,
        identity: &SpoolRecordIdentity,
    ) -> Result<(), RadioError> {
        match fs::remove_file(self.record_path(scope, identity)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(storage_error("Radio spool record could not be removed")),
        }
    }

    pub fn identities(&self, scope: SpoolScope) -> Result<Vec<SpoolRecordIdentity>, RadioError> {
        let partition = self.root.join(scope.as_str());
        let mut identities = Vec::new();
        for entry in fs::read_dir(&partition)
            .map_err(|_| storage_error("Radio spool partition could not be inspected"))?
        {
            let entry =
                entry.map_err(|_| storage_error("Radio spool entry could not be inspected"))?;
            let metadata = entry
                .metadata()
                .map_err(|_| storage_error("Radio spool entry metadata is unavailable"))?;
            if !metadata.is_file() || metadata.len() > MAX_SPOOL_FILE_BYTES {
                return Err(integrity_error("Radio spool contains an unexpected entry"));
            }
            let encoded = fs::read(entry.path())
                .map_err(|_| storage_error("Radio spool record could not be read"))?;
            let record: CiphertextRecord = serde_json::from_slice(&encoded)
                .map_err(|_| integrity_error("Radio spool record is not canonical"))?;
            if record.version != RECORD_VERSION
                || record.scope != scope
                || self.record_path(scope, &record.identity) != entry.path()
            {
                return Err(integrity_error(
                    "Radio spool record identity is inconsistent",
                ));
            }
            identities.push(record.identity);
        }
        identities.sort_by(|left, right| {
            (&left.installation_id, &left.binding_id, &left.record_id).cmp(&(
                &right.installation_id,
                &right.binding_id,
                &right.record_id,
            ))
        });
        identities.dedup();
        Ok(identities)
    }

    fn record_path(&self, scope: SpoolScope, identity: &SpoolRecordIdentity) -> PathBuf {
        let digest = Digest::of_bytes(&stable_identity(scope, identity));
        self.root
            .join(scope.as_str())
            .join(format!("{}.json", &digest.as_str()[7..]))
    }
}

impl Drop for EncryptedSpool {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

fn stable_identity(scope: SpoolScope, identity: &SpoolRecordIdentity) -> Vec<u8> {
    format!(
        "{RECORD_VERSION}\0{}\0{}\0{}\0{}",
        scope.as_str(),
        identity.installation_id,
        identity.binding_id,
        identity.record_id
    )
    .into_bytes()
}

fn authenticated_identity(
    scope: SpoolScope,
    identity: &SpoolRecordIdentity,
    expires_at: &RadioTimestamp,
) -> Vec<u8> {
    let mut value = stable_identity(scope, identity);
    value.push(0);
    value.extend_from_slice(expires_at.as_str().as_bytes());
    value
}

fn spool_has_records(root: &Path) -> Result<bool, RadioError> {
    if !root.exists() {
        return Ok(false);
    }
    for scope in SpoolScope::all() {
        let path = root.join(scope.as_str());
        if !path.exists() {
            continue;
        }
        if fs::read_dir(path)
            .map_err(|_| storage_error("Radio spool partition could not be inspected"))?
            .next()
            .is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn spool_file_bytes(root: &Path) -> Result<u64, RadioError> {
    let mut total = 0_u64;
    for scope in SpoolScope::all() {
        let path = root.join(scope.as_str());
        if !path.exists() {
            continue;
        }
        for entry in fs::read_dir(path)
            .map_err(|_| storage_error("Radio spool partition could not be inspected"))?
        {
            let entry =
                entry.map_err(|_| storage_error("Radio spool entry could not be inspected"))?;
            let metadata = entry
                .metadata()
                .map_err(|_| storage_error("Radio spool entry metadata is unavailable"))?;
            if !metadata.is_file() {
                return Err(integrity_error("Radio spool contains an unexpected entry"));
            }
            total = total.saturating_add(metadata.len());
        }
    }
    Ok(total)
}

fn write_new_atomic(path: &Path, bytes: &[u8]) -> Result<(), RadioError> {
    let parent = path
        .parent()
        .ok_or_else(|| storage_error("Radio spool path has no owned partition"))?;
    let mut random = [0_u8; 12];
    getrandom::getrandom(&mut random)
        .map_err(|_| storage_error("Radio spool temporary identity generation failed"))?;
    let temporary = parent.join(format!(".{}.tmp", URL_SAFE_NO_PAD.encode(random)));
    let result = (|| {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)
            .map_err(|_| storage_error("Radio spool temporary record could not be created"))?;
        file.write_all(bytes)
            .map_err(|_| storage_error("Radio spool record could not be written"))?;
        file.sync_all()
            .map_err(|_| storage_error("Radio spool record could not be synchronized"))?;
        drop(file);
        fs::hard_link(&temporary, path).map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                RadioError::new(
                    RadioErrorCode::Conflict,
                    false,
                    "Radio spool record identity already exists",
                )
            } else {
                storage_error("Radio spool record could not be committed")
            }
        })?;
        Ok(())
    })();
    let _ = fs::remove_file(&temporary);
    result
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::Mutex,
    };

    use super::{
        CiphertextRecord, ContentKeyStore, EncryptedSpool, SpoolRecordIdentity, SpoolScope,
    };
    use crate::{RadioError, RadioErrorCode, RadioId, RadioTimestamp};

    #[derive(Default)]
    struct MemoryKeyStore {
        value: Mutex<Option<Vec<u8>>>,
    }

    impl ContentKeyStore for MemoryKeyStore {
        fn load(&self) -> Result<Option<Vec<u8>>, RadioError> {
            Ok(self.value.lock().unwrap().clone())
        }

        fn store(&self, key: &[u8]) -> Result<(), RadioError> {
            *self.value.lock().unwrap() = Some(key.to_vec());
            Ok(())
        }

        fn delete(&self) -> Result<(), RadioError> {
            *self.value.lock().unwrap() = None;
            Ok(())
        }
    }

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-test-{suffix}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            if self.0.starts_with(std::env::temp_dir())
                && self
                    .0
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("spacesuit-radio-test-"))
            {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn identity(record: &str) -> SpoolRecordIdentity {
        SpoolRecordIdentity {
            installation_id: id("installation-1"),
            binding_id: id("binding-1"),
            record_id: id(record),
        }
    }

    fn timestamp(value: &str) -> RadioTimestamp {
        RadioTimestamp::new(value).unwrap()
    }

    // TC-SEC-RADIO-002: real encrypted storage, authenticated identity, nonce
    // uniqueness, expiry and closed missing-key recovery are exercised below.
    #[test]
    fn content_is_independently_encrypted_and_authenticated() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::default();
        let spool = EncryptedSpool::open(root.path(), &keys, true).unwrap();
        let record = identity("record-1");
        spool
            .put(
                SpoolScope::Ingress,
                &record,
                timestamp("2026-08-24T18:00:00Z"),
                b"private provider bytes",
            )
            .unwrap();
        let stored_path = fs::read_dir(root.path().join("ingress"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let stored = fs::read(&stored_path).unwrap();
        assert!(
            !stored
                .windows(b"private provider bytes".len())
                .any(|window| window == b"private provider bytes")
        );
        assert_eq!(
            spool
                .read(
                    SpoolScope::Ingress,
                    &record,
                    &timestamp("2026-08-23T18:00:00Z")
                )
                .unwrap(),
            b"private provider bytes"
        );

        let mut encoded: serde_json::Value = serde_json::from_slice(&stored).unwrap();
        encoded["identity"]["bindingId"] = serde_json::json!("binding-2");
        fs::write(&stored_path, serde_json::to_vec(&encoded).unwrap()).unwrap();
        assert_eq!(
            spool
                .read(
                    SpoolScope::Ingress,
                    &record,
                    &timestamp("2026-08-23T18:00:00Z")
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn nonces_are_fresh_and_expiry_is_enforced() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::default();
        let spool = EncryptedSpool::open(root.path(), &keys, true).unwrap();
        for record in [identity("record-1"), identity("record-2")] {
            spool
                .put(
                    SpoolScope::Inbox,
                    &record,
                    timestamp("2026-08-24T18:00:00Z"),
                    b"same bytes",
                )
                .unwrap();
        }
        let records: Vec<CiphertextRecord> = fs::read_dir(root.path().join("inbox"))
            .unwrap()
            .map(|entry| serde_json::from_slice(&fs::read(entry.unwrap().path()).unwrap()).unwrap())
            .collect();
        assert_eq!(records.len(), 2);
        assert_ne!(records[0].nonce, records[1].nonce);
        assert_eq!(
            spool
                .read(
                    SpoolScope::Inbox,
                    &identity("record-1"),
                    &timestamp("2026-08-25T18:00:00Z")
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Expired
        );
    }

    #[test]
    fn retained_ciphertext_never_receives_a_replacement_key() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::default();
        {
            let spool = EncryptedSpool::open(root.path(), &keys, true).unwrap();
            spool
                .put(
                    SpoolScope::Outbox,
                    &identity("record-1"),
                    timestamp("2026-08-24T18:00:00Z"),
                    b"pending result",
                )
                .unwrap();
        }
        keys.delete().unwrap();
        assert_eq!(
            EncryptedSpool::open(root.path(), &keys, true)
                .err()
                .unwrap()
                .code,
            RadioErrorCode::KeyMissing
        );
        assert!(keys.load().unwrap().is_none());
    }
}
