use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use spacesuit_core::configuration::Digest;
use zeroize::Zeroize;

use crate::{
    ActionSource, BoundedText, MAX_AGGREGATE_ATTACHMENT_BYTES, MAX_ATTACHMENT_BYTES,
    MAX_ATTACHMENTS, MediaClass, OpaqueRef, ProviderConversation, RadioError, RadioErrorCode,
    RadioId, RadioTimestamp, RemotePrincipal,
};

const INTENT_VERSION: &str = "spacesuit.radio-attachment-intent/v2";
const PENDING_VERSION: &str = "spacesuit.radio-pending-attachment/v2";
const OWNED_REF_PREFIX: &str = "radio-attachment-v1.";
const RANDOM_COMPONENT_BYTES: usize = 16;
const MAX_PROVIDER_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

fn attachment_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::ProviderAttachment, false, message)
}

fn storage_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderAttachmentMetadata {
    pub attachment_id: RadioId,
    pub declared_byte_length: u64,
    pub display_label: String,
}

impl ProviderAttachmentMetadata {
    pub fn new(
        attachment_id: RadioId,
        declared_byte_length: u64,
        display_label: impl Into<String>,
    ) -> Result<Self, RadioError> {
        let value = Self {
            attachment_id,
            declared_byte_length,
            display_label: display_label.into(),
        };
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.declared_byte_length > MAX_ATTACHMENT_BYTES {
            return Err(attachment_error(
                "provider attachment exceeds the per-file byte bound",
            ));
        }
        if !(1..=255).contains(&self.display_label.chars().count()) {
            return Err(attachment_error(
                "provider attachment display label is outside its bound",
            ));
        }
        Ok(())
    }
}

/// Authenticated attachment intent persisted before the provider is
/// acknowledged. Provider-private download references remain only in the
/// encrypted `provider_payload`; this type intentionally has no `Debug`.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderAttachmentIntent {
    version: String,
    pub job_id: RadioId,
    pub delivery_id: RadioId,
    pub message_id: RadioId,
    pub correlation_id: RadioId,
    pub received_at: RadioTimestamp,
    pub provider_timestamp: RadioTimestamp,
    pub principal: RemotePrincipal,
    pub conversation: ProviderConversation,
    pub action_source: ActionSource,
    pub text: Option<BoundedText>,
    pub attachments: Vec<ProviderAttachmentMetadata>,
    pub content_digest: Digest,
    provider_payload: Vec<u8>,
}

impl ProviderAttachmentIntent {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job_id: RadioId,
        delivery_id: RadioId,
        message_id: RadioId,
        correlation_id: RadioId,
        received_at: RadioTimestamp,
        provider_timestamp: RadioTimestamp,
        principal: RemotePrincipal,
        conversation: ProviderConversation,
        action_source: ActionSource,
        text: Option<BoundedText>,
        attachments: Vec<ProviderAttachmentMetadata>,
        content_digest: Digest,
        provider_payload: Vec<u8>,
    ) -> Result<Self, RadioError> {
        let value = Self {
            version: INTENT_VERSION.to_owned(),
            job_id,
            delivery_id,
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            principal,
            conversation,
            action_source,
            text,
            attachments,
            content_digest,
            provider_payload,
        };
        value.validate()?;
        Ok(value)
    }

    pub(crate) fn provider_payload(&self) -> &[u8] {
        &self.provider_payload
    }

    pub(crate) fn same_logical_intent(&self, other: &Self) -> bool {
        self.job_id == other.job_id
            && self.message_id == other.message_id
            && self.correlation_id == other.correlation_id
            && self.provider_timestamp == other.provider_timestamp
            && self.principal == other.principal
            && self.conversation == other.conversation
            && self.action_source == other.action_source
            && self.text == other.text
            && self.attachments == other.attachments
            && self.content_digest == other.content_digest
            && self.provider_payload == other.provider_payload
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.version != INTENT_VERSION
            || self.action_source != ActionSource::OrdinaryMessage
            || self.conversation.is_external_shared()
            || self.principal.provider != self.conversation.provider
            || self.attachments.is_empty()
            || self.attachments.len() > MAX_ATTACHMENTS
            || self.provider_payload.is_empty()
            || self.provider_payload.len() > MAX_PROVIDER_PAYLOAD_BYTES
        {
            return Err(attachment_error(
                "attachment intent is outside its closed contract",
            ));
        }
        let mut aggregate = 0_u64;
        let mut ids = std::collections::BTreeSet::new();
        for attachment in &self.attachments {
            attachment.validate()?;
            if !ids.insert(&attachment.attachment_id) {
                return Err(attachment_error(
                    "attachment intent repeats a provider file identity",
                ));
            }
            aggregate = aggregate
                .checked_add(attachment.declared_byte_length)
                .ok_or_else(|| attachment_error("attachment byte total overflowed"))?;
        }
        if aggregate > MAX_AGGREGATE_ATTACHMENT_BYTES {
            return Err(attachment_error(
                "provider attachments exceed the aggregate byte bound",
            ));
        }
        Ok(())
    }
}

impl Drop for ProviderAttachmentIntent {
    fn drop(&mut self) {
        self.provider_payload.zeroize();
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OwnedAttachmentTarget {
    pub attachment_id: RadioId,
    pub owned_ref: OpaqueRef,
}

/// Durable controller-selected storage identities plus the private provider
/// intent. The record is encrypted by the Radio inbox spool.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingAttachmentRecord {
    version: String,
    pub intent: ProviderAttachmentIntent,
    pub targets: Vec<OwnedAttachmentTarget>,
}

impl PendingAttachmentRecord {
    pub fn new(intent: ProviderAttachmentIntent) -> Result<Self, RadioError> {
        let job_component = random_component()?;
        let targets = intent
            .attachments
            .iter()
            .map(|attachment| {
                let file_component = random_component()?;
                Ok(OwnedAttachmentTarget {
                    attachment_id: attachment.attachment_id.clone(),
                    owned_ref: OpaqueRef::new(format!(
                        "{OWNED_REF_PREFIX}{job_component}.{file_component}"
                    ))?,
                })
            })
            .collect::<Result<Vec<_>, RadioError>>()?;
        let value = Self {
            version: PENDING_VERSION.to_owned(),
            intent,
            targets,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, RadioError> {
        let stored = crate::storage_compat::metadata(
            bytes,
            crate::storage_compat::MetadataKind::PendingAttachment,
        )?;
        let value: Self = serde_json::from_value(stored)
            .map_err(|_| attachment_error("pending attachment record is not typed JSON"))?;
        value.validate()?;
        Ok(value)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, RadioError> {
        serde_json::to_vec(self)
            .map_err(|_| storage_error("pending attachment record could not be serialized"))
    }

    fn validate(&self) -> Result<(), RadioError> {
        self.intent.validate()?;
        if self.version != PENDING_VERSION || self.targets.len() != self.intent.attachments.len() {
            return Err(attachment_error(
                "pending attachment targets do not match the provider intent",
            ));
        }
        for (metadata, target) in self.intent.attachments.iter().zip(&self.targets) {
            if metadata.attachment_id != target.attachment_id
                || parse_owned_ref(&target.owned_ref).is_none()
            {
                return Err(attachment_error(
                    "pending attachment target is not controller-owned",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttachmentDestination {
    pub attachment_id: RadioId,
    pub final_path: PathBuf,
    pub partial_path: PathBuf,
    pub maximum_bytes: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AcquiredAttachment {
    pub attachment_id: RadioId,
    pub content_digest: Digest,
    pub byte_length: u64,
    pub media_class: MediaClass,
    pub host_path: PathBuf,
}

pub struct AttachmentAcquisition {
    pub(crate) record: PendingAttachmentRecord,
    pub destinations: Vec<AttachmentDestination>,
}

impl AttachmentAcquisition {
    #[must_use]
    pub fn intent(&self) -> &ProviderAttachmentIntent {
        &self.record.intent
    }
}

pub(crate) struct AttachmentStaging {
    root: PathBuf,
}

impl AttachmentStaging {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(storage_error("attachment staging root must be absolute"));
        }
        ensure_private_directory(&root)?;
        Ok(Self { root })
    }

    pub fn destinations(
        &self,
        record: &PendingAttachmentRecord,
    ) -> Result<Vec<AttachmentDestination>, RadioError> {
        let mut destinations = Vec::with_capacity(record.targets.len());
        for (metadata, target) in record.intent.attachments.iter().zip(&record.targets) {
            let (job_component, file_component) = parse_owned_ref(&target.owned_ref)
                .ok_or_else(|| attachment_error("attachment storage identity is invalid"))?;
            let directory = self.root.join(job_component);
            ensure_private_directory(&directory)?;
            let final_path = directory.join(file_component);
            let partial_path = directory.join(format!("{file_component}.partial"));
            ensure_direct_child(&directory, &final_path)?;
            ensure_direct_child(&directory, &partial_path)?;
            destinations.push(AttachmentDestination {
                attachment_id: metadata.attachment_id.clone(),
                final_path,
                partial_path,
                maximum_bytes: metadata.declared_byte_length.min(MAX_ATTACHMENT_BYTES),
            });
        }
        Ok(destinations)
    }

    pub fn path_for(&self, owned_ref: &OpaqueRef) -> Result<PathBuf, RadioError> {
        let (job_component, file_component) = parse_owned_ref(owned_ref)
            .ok_or_else(|| attachment_error("attachment reference is not controller-owned"))?;
        let path = self.root.join(job_component).join(file_component);
        if !path.starts_with(&self.root) {
            return Err(attachment_error("attachment path escaped its owned root"));
        }
        Ok(path)
    }

    pub fn verify_acquired(
        &self,
        destination: &AttachmentDestination,
        acquired: &AcquiredAttachment,
    ) -> Result<(), RadioError> {
        if acquired.attachment_id != destination.attachment_id
            || acquired.host_path != destination.final_path
            || acquired.byte_length > destination.maximum_bytes
            || !acquired.host_path.starts_with(&self.root)
        {
            return Err(attachment_error(
                "acquired attachment does not match its controller-selected target",
            ));
        }
        let metadata = fs::symlink_metadata(&acquired.host_path)
            .map_err(|_| storage_error("acquired attachment is unavailable"))?;
        if metadata.file_type().is_symlink()
            || !metadata.is_file()
            || metadata.len() != acquired.byte_length
        {
            return Err(attachment_error(
                "acquired attachment is not the expected regular file",
            ));
        }
        let mut file = fs::File::open(&acquired.host_path)
            .map_err(|_| storage_error("acquired attachment could not be opened"))?;
        let mut hasher = Sha256::new();
        let mut total = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = file
                .read(&mut buffer)
                .map_err(|_| storage_error("acquired attachment could not be verified"))?;
            if count == 0 {
                break;
            }
            total = total
                .checked_add(count as u64)
                .ok_or_else(|| attachment_error("acquired attachment byte count overflowed"))?;
            if total > destination.maximum_bytes {
                return Err(attachment_error(
                    "acquired attachment exceeded its controller byte bound",
                ));
            }
            hasher.update(&buffer[..count]);
        }
        let observed = sha256_digest(hasher.finalize().as_slice())?;
        if total != acquired.byte_length || observed != acquired.content_digest {
            return Err(attachment_error(
                "acquired attachment failed its integrity check",
            ));
        }
        Ok(())
    }

    pub fn cleanup_refs<'a>(
        &self,
        references: impl IntoIterator<Item = &'a OpaqueRef>,
    ) -> Result<(), RadioError> {
        let mut directories = std::collections::BTreeSet::new();
        for reference in references {
            let (job_component, file_component) = parse_owned_ref(reference)
                .ok_or_else(|| attachment_error("attachment cleanup reference is invalid"))?;
            let directory = self.root.join(job_component);
            let path = directory.join(file_component);
            remove_owned_file(&directory, &path)?;
            remove_owned_file(
                &directory,
                &directory.join(format!("{file_component}.partial")),
            )?;
            directories.insert(directory);
        }
        for directory in directories {
            match fs::remove_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) if error.kind() == std::io::ErrorKind::DirectoryNotEmpty => {}
                Err(_) => {
                    return Err(storage_error(
                        "attachment staging directory was not removed",
                    ));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn sha256_digest(bytes: &[u8]) -> Result<Digest, RadioError> {
    let mut encoded = String::with_capacity(71);
    encoded.push_str("sha256:");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    Digest::try_from(encoded)
        .map_err(|_| attachment_error("attachment digest could not be represented"))
}

fn random_component() -> Result<String, RadioError> {
    let mut random = [0_u8; RANDOM_COMPONENT_BYTES];
    getrandom::getrandom(&mut random)
        .map_err(|_| storage_error("attachment storage identity could not be generated"))?;
    let mut encoded = String::with_capacity(RANDOM_COMPONENT_BYTES * 2);
    for byte in random {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    Ok(encoded)
}

fn parse_owned_ref(reference: &OpaqueRef) -> Option<(&str, &str)> {
    let value = reference.as_str().strip_prefix(OWNED_REF_PREFIX)?;
    let (job, file) = value.split_once('.')?;
    if safe_component(job) && safe_component(file) {
        Some((job, file))
    } else {
        None
    }
}

fn safe_component(value: &str) -> bool {
    value.len() == RANDOM_COMPONENT_BYTES * 2
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(crate) fn ensure_private_directory(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(attachment_error(
                "attachment staging path is not an owned directory",
            ));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(path)
                .map_err(|_| storage_error("attachment staging directory could not be created"))?;
        }
        Err(_) => return Err(storage_error("attachment staging directory is unavailable")),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|_| {
            storage_error("attachment staging directory permissions could not be set")
        })?;
    }
    Ok(())
}

fn ensure_direct_child(parent: &Path, path: &Path) -> Result<(), RadioError> {
    if path.parent() != Some(parent) {
        return Err(attachment_error(
            "attachment target is not a direct owned child",
        ));
    }
    if let Ok(metadata) = fs::symlink_metadata(path)
        && (metadata.file_type().is_symlink() || !metadata.is_file())
    {
        return Err(attachment_error(
            "attachment target is not a regular owned file",
        ));
    }
    Ok(())
}

pub(crate) fn remove_owned_file(parent: &Path, path: &Path) -> Result<(), RadioError> {
    ensure_direct_child(parent, path)?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(attachment_error(
                    "attachment cleanup target is not a regular file",
                ));
            }
            #[cfg(unix)]
            if metadata.permissions().readonly() {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|_| {
                    storage_error("attachment cleanup permissions could not be changed")
                })?;
            }
            #[cfg(windows)]
            restore_windows_write_permission(path, metadata.permissions())?;
            fs::remove_file(path)
                .map_err(|_| storage_error("attachment staging file could not be removed"))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage_error("attachment staging file is unavailable")),
    }
}

#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn restore_windows_write_permission(
    path: &Path,
    mut permissions: fs::Permissions,
) -> Result<(), RadioError> {
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)
            .map_err(|_| storage_error("attachment cleanup permissions could not be changed"))?;
    }
    Ok(())
}
