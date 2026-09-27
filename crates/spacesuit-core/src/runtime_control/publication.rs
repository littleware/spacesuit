//! Private project input publication (IFC-HOST-CONTROL-RUNTIME-002).
//! These messages are deliberately absent from the Hub request union.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id},
    projections::SecretBytes,
};

use super::{
    RuntimeController,
    store::{DurableControllerState, ensure_directory, is_link_or_reparse, sync_directory},
};

const PUBLICATION_VERSION: &str = "5.0.0";
const MAX_METADATA_BYTES: usize = 1024 * 1024;
const MAX_OBJECTS: usize = 4097;
const MAX_PUBLICATION_BYTES: u64 = 256 * 1024 * 1024;
const MAX_INPUT_STORAGE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_CREDENTIAL_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CHUNK_BYTES: usize = 64 * 1024;
const MAX_REVISION: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationObjectKind {
    Definition,
    Input,
    Credential,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationObject {
    pub object_id: Id,
    pub kind: PublicationObjectKind,
    pub byte_length: u64,
    pub consumer: Id,
    #[serde(
        default,
        deserialize_with = "present_digest",
        skip_serializing_if = "Option::is_none"
    )]
    pub digest: Option<Digest>,
}

fn present_digest<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Digest>, D::Error> {
    Digest::deserialize(deserializer).map(Some)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum BeginPublicationOperation {
    #[serde(rename = "begin-project-publication")]
    Begin,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BeginPublicationRequest {
    pub contract_version: String,
    pub operation: BeginPublicationOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
    // Missing is not the same as an explicitly supplied null revision.
    #[serde(deserialize_with = "required_revision")]
    pub expected_revision: Option<u64>,
    pub objects: Vec<PublicationObject>,
    pub declared_bytes: u64,
}

fn required_revision<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<u64>, D::Error> {
    Option::<u64>::deserialize(deserializer)
}

impl BeginPublicationRequest {
    pub fn validate(&self) -> Result<(), HostControlError> {
        validate_scope(&self.contract_version, &self.runtime_id, &self.project_id)?;
        validate_id(&self.idempotency_key)?;
        if self.objects.is_empty()
            || self.objects.len() > MAX_OBJECTS
            || !(1..=MAX_PUBLICATION_BYTES).contains(&self.declared_bytes)
            || self
                .expected_revision
                .is_some_and(|revision| !(1..=MAX_REVISION).contains(&revision))
        {
            return Err(invalid("publication manifest exceeds its bounds"));
        }
        let mut ids = BTreeSet::new();
        let mut definitions = 0;
        let mut bytes = 0_u64;
        for object in &self.objects {
            validate_id(&object.object_id)?;
            validate_id(&object.consumer)?;
            let maximum = match object.kind {
                PublicationObjectKind::Definition => {
                    definitions += 1;
                    MAX_METADATA_BYTES as u64
                }
                PublicationObjectKind::Input => MAX_PUBLICATION_BYTES,
                PublicationObjectKind::Credential => MAX_CREDENTIAL_BYTES,
            };
            if !ids.insert(&object.object_id)
                || !(1..=maximum).contains(&object.byte_length)
                || (object.kind == PublicationObjectKind::Credential) == object.digest.is_some()
            {
                return Err(invalid(
                    "publication object identity, size or digest is invalid",
                ));
            }
            bytes = bytes
                .checked_add(object.byte_length)
                .ok_or_else(|| invalid("publication byte count overflow"))?;
        }
        if definitions != 1 || bytes != self.declared_bytes {
            return Err(invalid(
                "publication manifest is incomplete or its byte count differs",
            ));
        }
        let metadata = serde_json::to_vec(self)
            .map_err(|_| invalid("publication metadata cannot serialize"))?;
        if metadata.len() > MAX_METADATA_BYTES {
            return Err(invalid("publication metadata exceeds its byte bound"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum WritePublicationOperation {
    #[serde(rename = "write-project-publication")]
    Write,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationChunk {
    pub contract_version: String,
    pub operation: WritePublicationOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub publication_id: Id,
    pub object_id: Id,
    pub offset: u64,
    #[serde(with = "chunk_bytes")]
    pub bytes: SecretBytes,
}

mod chunk_bytes {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    pub fn serialize<S: serde::Serializer>(
        bytes: &SecretBytes,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if bytes.is_empty() || bytes.len() > MAX_CHUNK_BYTES {
            return Err(serde::ser::Error::custom(
                "publication chunk exceeds its byte bound",
            ));
        }
        let encoded = Zeroizing::new(bytes.expose(|bytes| STANDARD.encode(bytes)));
        serializer.serialize_str(&encoded)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<SecretBytes, D::Error> {
        let encoded = Zeroizing::new(String::deserialize(deserializer)?);
        if encoded.len() < 4 || encoded.len() > 87_384 {
            return Err(serde::de::Error::custom(
                "publication chunk exceeds its encoded bound",
            ));
        }
        let mut decoded = Zeroizing::new(vec![0; MAX_CHUNK_BYTES + 3]);
        let length = STANDARD
            .decode_slice(encoded.as_bytes(), &mut decoded)
            .map_err(|_| serde::de::Error::custom("publication chunk encoding is invalid"))?;
        if length == 0 || length > MAX_CHUNK_BYTES {
            return Err(serde::de::Error::custom(
                "publication chunk exceeds its decoded bound",
            ));
        }
        decoded.truncate(length);
        SecretBytes::new_zeroizing(decoded)
            .map_err(|_| serde::de::Error::custom("publication chunk is invalid"))
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum AbortPublicationOperation {
    #[serde(rename = "abort-project-publication")]
    Abort,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AbortPublicationRequest {
    pub contract_version: String,
    pub operation: AbortPublicationOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub publication_id: Id,
    pub idempotency_key: Id,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationOutcome {
    Staged,
    Written,
    Aborted,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PublicationReceiptKind {
    #[serde(rename = "project-publication")]
    ProjectPublication,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublicationReceipt {
    pub contract_version: String,
    pub kind: PublicationReceiptKind,
    pub runtime_id: Id,
    pub project_id: Id,
    pub publication_id: Id,
    pub idempotency_key: Id,
    pub outcome: PublicationOutcome,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum UploadState {
    Staged,
    Aborting,
    Aborted,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StoredPublication {
    request: BeginPublicationRequest,
    state: UploadState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    abort_key: Option<Id>,
}

pub(super) fn validate_publications(
    state: &DurableControllerState,
) -> Result<(), HostControlError> {
    let mut keys = BTreeSet::new();
    let mut project_bytes = BTreeMap::<&Id, u64>::new();
    let mut bytes = 0_u64;
    for (id, publication) in &state.publications {
        validate_id(id)?;
        publication.request.validate()?;
        if publication.request.runtime_id != state.runtime_id
            || !keys.insert(&publication.request.idempotency_key)
            || (publication.state == UploadState::Staged) == publication.abort_key.is_some()
        {
            return Err(invalid(
                "publication ownership or operation identity differs",
            ));
        }
        if let Some(key) = &publication.abort_key {
            validate_id(key)?;
            if !keys.insert(key) {
                return Err(invalid("publication operation key is reused"));
            }
        }
        if publication.state != UploadState::Aborted {
            let reserved = project_bytes
                .entry(&publication.request.project_id)
                .or_default();
            *reserved = reserved
                .checked_add(publication.request.declared_bytes)
                .ok_or_else(|| invalid("project publication quota overflow"))?;
            if *reserved > MAX_PUBLICATION_BYTES {
                return Err(invalid("project prepared-input quota exceeded"));
            }
            bytes = bytes
                .checked_add(publication.request.declared_bytes)
                .ok_or_else(|| invalid("publication quota overflow"))?;
        }
    }
    if keys.iter().any(|key| {
        state.receipts.contains_key(*key)
            || state.fresh_receipts.contains_key(*key)
            || state
                .pending
                .as_ref()
                .is_some_and(|pending| &pending.request.idempotency_key == *key)
            || state.fresh_creations.contains_key(*key)
    }) || project_bytes.len() > 64
        || bytes > MAX_INPUT_STORAGE_BYTES
    {
        return Err(invalid("publication quota or operation key conflicts"));
    }
    Ok(())
}

impl RuntimeController {
    /// Called only by the authenticated private administration transport.
    /// Admission reserves declared storage before accepting any object bytes.
    pub fn begin_project_publication(
        &mut self,
        mut request: BeginPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        request.validate()?;
        if request.runtime_id != self.state.runtime_id {
            return Err(invalid("publication runtime differs"));
        }
        request
            .objects
            .sort_by(|left, right| left.object_id.cmp(&right.object_id));
        for (id, publication) in &self.state.publications {
            if publication.request.idempotency_key == request.idempotency_key {
                if publication.request != request || publication.state != UploadState::Staged {
                    return Err(invalid(
                        "publication key conflicts with its retained operation",
                    ));
                }
                if let Some(error) = self.publication_recovery_failures.get(id) {
                    return Err(error.clone());
                }
                return Ok(publication.receipt(
                    id.clone(),
                    PublicationOutcome::Staged,
                    request.idempotency_key,
                ));
            }
        }
        let mut random = [0_u8; 32];
        getrandom::getrandom(&mut random)
            .map_err(|_| invalid("publication identity unavailable"))?;
        let id = Id::new(format!(
            "publication-{}",
            &Digest::of_bytes(&random).as_str()[7..]
        ))?;
        if self.state.publications.contains_key(&id) {
            return Err(invalid("publication identity collision"));
        }
        let publication = StoredPublication {
            request,
            state: UploadState::Staged,
            abort_key: None,
        };
        let receipt = publication.receipt(
            id.clone(),
            PublicationOutcome::Staged,
            publication.request.idempotency_key.clone(),
        );
        let mut next = self.state.clone();
        next.publications.insert(id, publication);
        self.store.save(&next)?;
        self.state = next;
        Ok(receipt)
    }

    pub fn write_project_publication(
        &mut self,
        chunk: &PublicationChunk,
    ) -> Result<PublicationReceipt, HostControlError> {
        validate_scope(
            &chunk.contract_version,
            &chunk.runtime_id,
            &chunk.project_id,
        )?;
        validate_id(&chunk.publication_id)?;
        validate_id(&chunk.object_id)?;
        if chunk.bytes.is_empty() || chunk.bytes.len() > MAX_CHUNK_BYTES {
            return Err(invalid("publication chunk exceeds its byte bound"));
        }
        let publication =
            self.publication(&chunk.runtime_id, &chunk.project_id, &chunk.publication_id)?;
        if let Some(error) = self
            .publication_recovery_failures
            .get(&chunk.publication_id)
        {
            return Err(error.clone());
        }
        if publication.state != UploadState::Staged {
            return Err(invalid("publication is not writable"));
        }
        let object = publication
            .request
            .objects
            .iter()
            .find(|object| object.object_id == chunk.object_id)
            .ok_or_else(|| invalid("publication object is not declared"))?;
        let end = chunk
            .offset
            .checked_add(chunk.bytes.len() as u64)
            .filter(|end| *end <= object.byte_length)
            .ok_or_else(|| invalid("publication chunk exceeds declared object length"))?;
        if chunk.offset != 0
            && publication_directory(self.store.root(), &chunk.publication_id, false)?.is_none()
        {
            return Err(invalid("publication chunk leaves a gap"));
        }
        let directory = publication_directory(self.store.root(), &chunk.publication_id, true)?
            .ok_or_else(|| invalid("publication directory unavailable"))?;
        let (partial, complete) = object_paths(&directory, &object.object_id);
        let completed = file_length(&complete)?.is_some();
        let path = if completed { &complete } else { &partial };
        let length = file_length(path)?.unwrap_or(0);
        if length > object.byte_length
            || chunk.offset > length
            || (completed && length != object.byte_length)
        {
            return Err(invalid(
                "publication chunk leaves a gap or object length differs",
            ));
        }
        let mut file = open_object(path)?;
        file.seek(SeekFrom::Start(chunk.offset))
            .map_err(|error| io("object seek", &error))?;
        let repeated = (length.min(end) - chunk.offset) as usize;
        let mut prior = Zeroizing::new(vec![0_u8; repeated]);
        file.read_exact(&mut prior)
            .map_err(|error| io("object comparison", &error))?;
        if !chunk
            .bytes
            .expose(|bytes| prior.as_slice() == &bytes[..repeated])
        {
            return Err(invalid("publication chunk conflicts with stored bytes"));
        }
        if !completed {
            chunk
                .bytes
                .expose(|bytes| file.write_all(&bytes[repeated..]))
                .and_then(|()| file.sync_all())
                .map_err(|error| io("object staging", &error))?;
            if length.max(end) == object.byte_length {
                verify_object(&mut file, object)?;
                drop(file);
                fs::rename(&partial, &complete).map_err(|error| io("object completion", &error))?;
                sync_directory(&directory)?;
            }
        } else {
            // A prior completion may have renamed the file before losing its
            // directory-sync acknowledgement. A retry completes that barrier.
            sync_directory(&directory)?;
        }
        Ok(publication.receipt(
            chunk.publication_id.clone(),
            PublicationOutcome::Written,
            publication.request.idempotency_key.clone(),
        ))
    }

    pub fn abort_project_publication(
        &mut self,
        request: &AbortPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        validate_scope(
            &request.contract_version,
            &request.runtime_id,
            &request.project_id,
        )?;
        validate_id(&request.publication_id)?;
        validate_id(&request.idempotency_key)?;
        let publication = self.publication(
            &request.runtime_id,
            &request.project_id,
            &request.publication_id,
        )?;
        if publication
            .abort_key
            .as_ref()
            .is_some_and(|key| key != &request.idempotency_key)
        {
            return Err(invalid("publication abort key conflicts"));
        }
        if publication.state == UploadState::Staged {
            let mut next = self.state.clone();
            let publication = next
                .publications
                .get_mut(&request.publication_id)
                .expect("publication checked");
            publication.state = UploadState::Aborting;
            publication.abort_key = Some(request.idempotency_key.clone());
            self.store.save(&next)?;
            self.state = next;
        }
        self.finish_publication_abort(&request.publication_id)?;
        self.publication_recovery_failures
            .remove(&request.publication_id);
        Ok(self.state.publications[&request.publication_id].receipt(
            request.publication_id.clone(),
            PublicationOutcome::Aborted,
            request.idempotency_key.clone(),
        ))
    }

    fn publication(
        &self,
        runtime: &Id,
        project: &Id,
        id: &Id,
    ) -> Result<&StoredPublication, HostControlError> {
        self.state
            .publications
            .get(id)
            .filter(|publication| {
                &publication.request.runtime_id == runtime
                    && &publication.request.project_id == project
            })
            .ok_or_else(|| invalid("publication is unavailable for this scope"))
    }

    fn finish_publication_abort(&mut self, id: &Id) -> Result<(), HostControlError> {
        let publication = &self.state.publications[id];
        if publication.state == UploadState::Aborted {
            return Ok(());
        }
        if let Some(directory) = publication_directory(self.store.root(), id, false)? {
            for object in &publication.request.objects {
                let (partial, complete) = object_paths(&directory, &object.object_id);
                remove_object(&partial)?;
                remove_object(&complete)?;
            }
            // No recursion: an unexpected file prevents claiming cleanup success.
            fs::remove_dir(&directory).map_err(|error| io("publication cleanup", &error))?;
            sync_directory(directory.parent().expect("publication parent"))?;
        }
        let mut next = self.state.clone();
        next.publications
            .get_mut(id)
            .expect("publication checked")
            .state = UploadState::Aborted;
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    /// Safe per-publication diagnostics. An unsafe or unavailable staging path
    /// retains its reservation and cannot prevent unrelated runtime work.
    pub fn publication_recovery_failures(&self) -> &BTreeMap<Id, HostControlError> {
        &self.publication_recovery_failures
    }

    pub(super) fn recover_publications(&mut self) {
        let ids: Vec<_> = self.state.publications.keys().cloned().collect();
        for id in ids {
            if let Err(error) = self.recover_publication(&id) {
                self.publication_recovery_failures.insert(id, error);
            }
        }
    }

    fn recover_publication(&mut self, id: &Id) -> Result<(), HostControlError> {
        let publication = &self.state.publications[id];
        match publication.state {
            UploadState::Aborted => {}
            UploadState::Aborting => self.finish_publication_abort(id)?,
            UploadState::Staged => {
                if let Some(directory) = publication_directory(self.store.root(), id, false)? {
                    for object in &publication.request.objects {
                        let (partial, _) = object_paths(&directory, &object.object_id);
                        // Completed objects remain reusable. Incomplete bytes are never
                        // inputs; the publisher must resend that object from offset zero.
                        remove_object(&partial)?;
                    }
                    sync_directory(&directory)?;
                }
            }
        }
        Ok(())
    }
}

impl StoredPublication {
    fn receipt(
        &self,
        publication_id: Id,
        outcome: PublicationOutcome,
        idempotency_key: Id,
    ) -> PublicationReceipt {
        PublicationReceipt {
            contract_version: PUBLICATION_VERSION.to_owned(),
            kind: PublicationReceiptKind::ProjectPublication,
            runtime_id: self.request.runtime_id.clone(),
            project_id: self.request.project_id.clone(),
            publication_id,
            idempotency_key,
            outcome,
        }
    }
}

fn validate_id(id: &Id) -> Result<(), HostControlError> {
    Id::new(id.as_str()).map(|_| ())
}

fn validate_scope(version: &str, runtime: &Id, project: &Id) -> Result<(), HostControlError> {
    validate_id(runtime)?;
    validate_id(project)?;
    if version != PUBLICATION_VERSION {
        return Err(invalid("publication contract version is unsupported"));
    }
    Ok(())
}

fn publication_directory(
    root: &Path,
    id: &Id,
    create: bool,
) -> Result<Option<PathBuf>, HostControlError> {
    ensure_directory(root)?;
    let mut directory = root.to_path_buf();
    for name in [
        "publication-inputs",
        &Digest::of_text(id.as_str()).as_str()[7..],
    ] {
        directory.push(name);
        match fs::symlink_metadata(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound && !create => {
                return Ok(None);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                ensure_directory(&directory)?;
                sync_directory(directory.parent().expect("publication parent"))?;
            }
            _ => ensure_directory(&directory)?,
        }
    }
    Ok(Some(directory))
}

fn object_paths(directory: &Path, object: &Id) -> (PathBuf, PathBuf) {
    let digest = Digest::of_text(object.as_str());
    let name = &digest.as_str()[7..];
    (
        directory.join(format!("{name}.part")),
        directory.join(format!("{name}.object")),
    )
}

fn file_length(path: &Path) -> Result<Option<u64>, HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() || is_link_or_reparse(&metadata) => {
            Err(invalid("publication object is not a regular file"))
        }
        Ok(metadata) => Ok(Some(metadata.len())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io("object inspection", &error)),
    }
}

fn open_object(path: &Path) -> Result<File, HostControlError> {
    let exists = file_length(path)?.is_some();
    let mut options = OpenOptions::new();
    options.read(true).write(true).create_new(!exists);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        options.share_mode(0).custom_flags(0x0020_0000);
    }
    let file = options
        .open(path)
        .map_err(|error| io("object open", &error))?;
    let metadata = file
        .metadata()
        .map_err(|error| io("opened object inspection", &error))?;
    if !metadata.is_file() || is_link_or_reparse(&metadata) {
        return Err(invalid("opened publication object is not a regular file"));
    }
    Ok(file)
}

fn verify_object(file: &mut File, object: &PublicationObject) -> Result<(), HostControlError> {
    file.seek(SeekFrom::Start(0))
        .map_err(|error| io("object verification seek", &error))?;
    if let Some(expected) = &object.digest {
        let mut hash = Sha256::new();
        let mut buffer = Zeroizing::new(vec![0_u8; MAX_CHUNK_BYTES]);
        let mut remaining = object.byte_length;
        while remaining != 0 {
            let count = remaining.min(MAX_CHUNK_BYTES as u64) as usize;
            file.read_exact(&mut buffer[..count])
                .map_err(|error| io("object verification read", &error))?;
            hash.update(&buffer[..count]);
            remaining -= count as u64;
        }
        let mut actual = String::from("sha256:");
        for byte in hash.finalize() {
            use std::fmt::Write as _;
            write!(&mut actual, "{byte:02x}").expect("writing to String cannot fail");
        }
        if actual != expected.as_str() {
            return Err(invalid("publication object digest differs"));
        }
    }
    Ok(())
}

fn remove_object(path: &Path) -> Result<(), HostControlError> {
    if file_length(path)?.is_some() {
        fs::remove_file(path).map_err(|error| io("object removal", &error))?;
    }
    Ok(())
}

fn invalid(message: &str) -> HostControlError {
    HostControlError::invalid(message)
}
fn io(operation: &'static str, error: &std::io::Error) -> HostControlError {
    HostControlError::io(operation, error)
}
