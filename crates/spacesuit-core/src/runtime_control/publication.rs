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
    configuration::{Digest, ResolvedPlan},
    host_control::{HostControlError, Id},
    projections::SecretBytes,
};

use super::{
    PreparedProjectDefinition, PreparedProjectInputs, PreparedRuntimeOutput, RuntimeController,
    store::{DurableControllerState, ensure_directory, is_link_or_reparse, sync_directory},
};

/// Immutable authority to read one retained publication on the executor thread.
/// It carries no Controller store or write handle. Its owner must retain the
/// applied reference until execution ends; every object is rechecked when read.
pub struct PreparedProjectInputReader {
    root: PathBuf,
    publication_id: Id,
    definition_id: Id,
    publication: BeginPublicationRequest,
}

/// Exact copied-input cleanup selected from an already durable terminal intent.
/// The executor can remove these files, but cannot commit Controller state.
#[derive(Clone)]
pub struct PreparedProjectInputCleanup {
    root: PathBuf,
    publication_id: Id,
    publication: BeginPublicationRequest,
    terminal: UploadState,
}

impl std::fmt::Debug for PreparedProjectInputCleanup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreparedProjectInputCleanup([PRIVATE])")
    }
}

impl PreparedProjectInputCleanup {
    pub fn execute(&self) -> Result<(), HostControlError> {
        if let Some(directory) = publication_directory(&self.root, &self.publication_id, false)? {
            for object in &self.publication.objects {
                let (partial, complete) = object_paths(&directory, &object.object_id);
                remove_object(&partial)?;
                remove_object(&complete)?;
            }
            // No recursion: an unexpected file prevents claiming success.
            // An explicit administrative cleanup may have completed this same
            // immutable intent while the worker was running.
            match fs::remove_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(io("publication cleanup", &error)),
            }
        }
        // Also sync when a previous removal lost its acknowledgement or its
        // directory sync failed: absence alone does not prove durable removal.
        let parent = self.root.join("publication-inputs");
        match fs::symlink_metadata(&parent) {
            Ok(metadata) if metadata.is_dir() && !is_link_or_reparse(&metadata) => {
                sync_directory(&parent)
            }
            Ok(_) => Err(invalid("publication parent is not a regular directory")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                sync_directory(&self.root)
            }
            Err(error) => Err(io("publication cleanup parent", &error)),
        }
    }
}

impl std::fmt::Debug for PreparedProjectInputReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreparedProjectInputReader([PRIVATE])")
    }
}

impl PreparedProjectInputReader {
    pub fn load_definition(&self) -> Result<PreparedProjectDefinition, HostControlError> {
        let publication = &self.publication;
        let id = &self.publication_id;
        let definition_id = &self.definition_id;
        let directory = publication_directory(&self.root, id, false)?
            .ok_or_else(|| invalid("prepared publication objects are unavailable"))?;
        let mut definition = None;
        for object in &publication.objects {
            let mut file = completed_object(&directory, object)?;
            verify_object(&mut file, object)?;
            if &object.object_id == definition_id {
                if object.kind != PublicationObjectKind::Definition
                    || object.consumer.as_str() != "controller"
                {
                    return Err(invalid("prepared definition object scope differs"));
                }
                file.rewind()
                    .map_err(|error| io("definition seek", &error))?;
                let mut bytes = Zeroizing::new(vec![0; object.byte_length as usize]);
                file.read_exact(&mut bytes)
                    .map_err(|error| io("definition read", &error))?;
                definition = Some(
                    serde_json::from_slice::<PreparedProjectDefinition>(&bytes)
                        .map_err(|_| invalid("prepared definition is invalid"))?,
                );
            }
            // Re-establish durability if the uploader lost an acknowledgement.
            file.sync_all()
                .map_err(|error| io("prepared object sync", &error))?;
        }
        sync_directory(&directory)?;
        let definition =
            definition.ok_or_else(|| invalid("prepared definition object is missing"))?;
        definition.validate(
            &publication.runtime_id,
            &publication.project_id,
            &publication.objects,
        )?;
        for output in definition
            .projections
            .iter()
            .flat_map(|projection| &projection.outputs)
        {
            let PreparedRuntimeOutput::Environment { reference, .. } = output else {
                continue;
            };
            if definition
                .empty_inputs
                .iter()
                .any(|empty| empty.object_id == reference.object_id)
            {
                continue;
            }
            let object = publication
                .objects
                .iter()
                .find(|object| object.object_id == reference.object_id)
                .expect("validated complete input closure");
            let mut file = completed_object(&directory, object)?;
            // Definition validation already applied the existing 1 MiB limit.
            let mut bytes = Zeroizing::new(vec![0; object.byte_length as usize]);
            file.read_exact(&mut bytes)
                .map_err(|error| io("environment input read", &error))?;
            if bytes.contains(&0) || std::str::from_utf8(&bytes).is_err() {
                return Err(invalid("prepared environment input is not valid text"));
            }
        }
        Ok(definition)
    }

    pub fn load_inputs(
        &self,
        plan: &ResolvedPlan,
    ) -> Result<PreparedProjectInputs, HostControlError> {
        let definition = self.load_definition()?;
        let publication = &self.publication;
        let publication_id = &self.publication_id;
        let directory = publication_directory(&self.root, publication_id, false)?
            .ok_or_else(|| invalid("prepared publication objects are unavailable"))?;
        definition.restore_inputs(plan, |id| {
            if definition
                .empty_inputs
                .iter()
                .any(|empty| &empty.object_id == id)
            {
                return Ok(SecretBytes::from_zeroizing(Zeroizing::new(Vec::new())));
            }
            let object = publication
                .objects
                .iter()
                .find(|object| {
                    &object.object_id == id && object.kind != PublicationObjectKind::Definition
                })
                .ok_or_else(|| invalid("prepared input is not in this publication"))?;
            let mut file = completed_object(&directory, object)?;
            // Exact file identity, size and content are rechecked at consumption.
            verify_object(&mut file, object)?;
            file.rewind()
                .map_err(|error| io("prepared input seek", &error))?;
            let mut bytes = Zeroizing::new(vec![0; object.byte_length as usize]);
            file.read_exact(&mut bytes)
                .map_err(|error| io("prepared input read", &error))?;
            if object
                .digest
                .as_ref()
                .is_some_and(|digest| digest != &Digest::of_bytes(&bytes))
            {
                return Err(invalid("prepared input integrity changed"));
            }
            Ok(SecretBytes::from_zeroizing(bytes))
        })
    }
}

const PUBLICATION_VERSION: &str = "5.0.0";
const MAX_METADATA_BYTES: usize = 1024 * 1024;
const MAX_OBJECTS: usize = 4097;
pub(super) const MAX_PUBLICATION_BYTES: u64 = 256 * 1024 * 1024;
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
pub enum CommitPublicationOperation {
    #[serde(rename = "commit-project-publication")]
    Commit,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationMode {
    PublishLatest,
    LaunchOnly,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommitPublicationRequest {
    pub contract_version: String,
    pub operation: CommitPublicationOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub publication_id: Id,
    pub idempotency_key: Id,
    #[serde(deserialize_with = "required_revision")]
    pub expected_revision: Option<u64>,
    pub mode: PublicationMode,
    pub definition_object_id: Id,
}

impl CommitPublicationRequest {
    pub(super) fn validate(&self) -> Result<(), HostControlError> {
        validate_scope(&self.contract_version, &self.runtime_id, &self.project_id)?;
        for id in [
            &self.publication_id,
            &self.idempotency_key,
            &self.definition_object_id,
        ] {
            validate_id(id)?;
        }
        if self
            .expected_revision
            .is_some_and(|revision| !(1..=MAX_REVISION).contains(&revision))
        {
            return Err(invalid("publication revision is invalid"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PublicationOutcome {
    Staged,
    Written,
    Aborted,
    Committed,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition_revision: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum UnregisterProjectOperation {
    #[serde(rename = "unregister-project")]
    Unregister,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UnregisterProjectRequest {
    pub contract_version: String,
    pub operation: UnregisterProjectOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
}

impl UnregisterProjectRequest {
    fn validate(&self) -> Result<(), HostControlError> {
        validate_scope(&self.contract_version, &self.runtime_id, &self.project_id)?;
        validate_id(&self.idempotency_key)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProjectUnregistrationKind {
    #[serde(rename = "project-unregistered")]
    ProjectUnregistered,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectUnregistrationReceipt {
    pub contract_version: String,
    pub kind: ProjectUnregistrationKind,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProjectStatusOperation {
    #[serde(rename = "project-status")]
    Status,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectStatusRequest {
    pub contract_version: String,
    pub operation: ProjectStatusOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProjectStatusKind {
    #[serde(rename = "project-status")]
    Status,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProjectCapabilityKind {
    #[serde(rename = "project-launch-capability")]
    Capability,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectExecution {
    #[default]
    Runtime,
    NativeStrong,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectUnavailableReason {
    InputUnavailable,
    CredentialUnavailable,
    AuthenticationRequired,
    ImageUnavailable,
    HostDependent,
    QuotaExceeded,
    RuntimeUnavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectLaunchOperation {
    CreateRuntimeEnvironment,
    CreateFreshEnvironment,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectCapability {
    pub kind: ProjectCapabilityKind,
    pub runtime_id: Id,
    pub project_id: Id,
    pub definition_revision: u64,
    pub execution: ProjectExecution,
    pub launchable: bool,
    pub reason: Option<ProjectUnavailableReason>,
    pub operations: Vec<ProjectLaunchOperation>,
}

impl ProjectCapability {
    pub fn validate(&self) -> Result<(), HostControlError> {
        let operation = match self.execution {
            ProjectExecution::Runtime => ProjectLaunchOperation::CreateRuntimeEnvironment,
            ProjectExecution::NativeStrong => ProjectLaunchOperation::CreateFreshEnvironment,
        };
        if !(1..=9_007_199_254_740_991).contains(&self.definition_revision)
            || self.launchable == self.reason.is_some()
            || (self.launchable && self.operations != [operation])
            || (!self.launchable && !self.operations.is_empty())
        {
            return Err(invalid("project capability is inconsistent"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectStatus {
    pub contract_version: String,
    pub kind: ProjectStatusKind,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
    #[serde(deserialize_with = "required_capability")]
    pub capability: Option<ProjectCapability>,
}

fn required_capability<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ProjectCapability>, D::Error> {
    Option::<ProjectCapability>::deserialize(deserializer)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum UploadState {
    Staged,
    Aborting,
    Aborted,
    Committed,
    Collecting,
    Collected,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoredCommit {
    request: CommitPublicationRequest,
    revision: u64,
}

/// Exact lifecycle owners of prepared inputs. These are private state references,
/// not requests accepted on either Controller transport.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(
    tag = "kind",
    content = "id",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum AppliedDefinitionOwner {
    Operation(Id),
    Environment(Id),
}

impl AppliedDefinitionOwner {
    fn id(&self) -> &Id {
        match self {
            Self::Operation(id) | Self::Environment(id) => id,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StoredProjectDefinition {
    pub(super) publication_id: Id,
    pub(super) revision: u64,
    #[serde(default)]
    execution: ProjectExecution,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StoredPublication {
    request: BeginPublicationRequest,
    state: UploadState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    abort_key: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<StoredCommit>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(super) applied: BTreeSet<AppliedDefinitionOwner>,
    // A launch-only commit must survive the gap before lifecycle admission.
    // Once claimed, ordinary exact-owner retention determines its lifetime.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    launch_claimed: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct StoredProjectUnregistration {
    request: UnregisterProjectRequest,
    publications: Vec<Id>,
}

fn project_has_active_work(state: &DurableControllerState, project: &Id) -> bool {
    state
        .environments
        .values()
        .any(|environment| &environment.project_id == project)
        || state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.request.project_id.as_ref() == Some(project))
        || state
            .fresh_pending
            .as_ref()
            .and_then(|key| state.fresh_creations.get(key))
            .is_some_and(|creation| &creation.claim.project_id == project)
        || state.publications.values().any(|publication| {
            &publication.request.project_id == project
                && (!publication.applied.is_empty()
                    || matches!(
                        publication.state,
                        UploadState::Staged | UploadState::Aborting
                    ))
        })
}

fn unregistration_pending(state: &DurableControllerState, project: &Id) -> bool {
    state
        .project_unregistrations
        .values()
        .any(|unregistration| {
            &unregistration.request.project_id == project
                && unregistration.publications.iter().any(|id| {
                    state
                        .publications
                        .get(id)
                        .is_none_or(|publication| publication.state != UploadState::Collected)
                })
        })
}

pub(super) fn validate_publications(
    state: &DurableControllerState,
) -> Result<(), HostControlError> {
    let mut keys = BTreeSet::new();
    let mut project_bytes = BTreeMap::<&Id, u64>::new();
    let mut bytes = 0_u64;
    let mut applied = BTreeSet::new();
    for (id, publication) in &state.publications {
        validate_id(id)?;
        publication.request.validate()?;
        if publication.request.runtime_id != state.runtime_id
            || !keys.insert(&publication.request.idempotency_key)
            || matches!(
                publication.state,
                UploadState::Aborting | UploadState::Aborted
            ) != publication.abort_key.is_some()
            || matches!(
                publication.state,
                UploadState::Committed | UploadState::Collecting | UploadState::Collected
            ) != publication.commit.is_some()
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
        if let Some(commit) = &publication.commit {
            commit.request.validate()?;
            if !keys.insert(&commit.request.idempotency_key)
                || &commit.request.publication_id != id
                || commit.request.runtime_id != state.runtime_id
                || commit.request.project_id != publication.request.project_id
                || commit.request.expected_revision != publication.request.expected_revision
                || !(1..=MAX_REVISION).contains(&commit.revision)
                || !publication.request.objects.iter().any(|object| {
                    object.object_id == commit.request.definition_object_id
                        && object.kind == PublicationObjectKind::Definition
                })
            {
                return Err(invalid("publication commit identity is invalid"));
            }
        }
        if (!publication.applied.is_empty() && publication.state != UploadState::Committed)
            || (publication.launch_claimed && publication.commit.is_none())
        {
            return Err(invalid("applied definition has no committed inputs"));
        }
        for owner in &publication.applied {
            validate_id(owner.id())?;
            if !applied.insert(owner) {
                return Err(invalid(
                    "lifecycle owner has conflicting applied definitions",
                ));
            }
            let project = &publication.request.project_id;
            let crossed = match owner {
                AppliedDefinitionOwner::Environment(id) => state
                    .environments
                    .get(id)
                    .is_some_and(|environment| &environment.project_id != project),
                AppliedDefinitionOwner::Operation(id) => {
                    state.pending.as_ref().is_some_and(|pending| {
                        &pending.operation_id == id
                            && pending.request.project_id.as_ref() != Some(project)
                    }) || state.fresh_creations.values().any(|creation| {
                        &creation.claim.operation_id == id && &creation.claim.project_id != project
                    }) || state
                        .runtime_launches
                        .get(id)
                        .is_some_and(|launch| &launch.request.project_id != project)
                }
            };
            if crossed {
                return Err(invalid("applied definition crosses lifecycle scope"));
            }
        }
        if !matches!(
            publication.state,
            UploadState::Aborted | UploadState::Collected
        ) {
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
    if applied
        .iter()
        .filter(|owner| matches!(owner, AppliedDefinitionOwner::Operation(_)))
        .count()
        > 16
        || applied
            .iter()
            .filter(|owner| matches!(owner, AppliedDefinitionOwner::Environment(_)))
            .count()
            > super::contract::MAX_RUNTIME_CONTROLLER_ENVIRONMENTS
    {
        return Err(invalid(
            "applied definition references exceed lifecycle bounds",
        ));
    }
    if state.projects.len() > 64 {
        return Err(invalid("registered project quota exceeded"));
    }
    for (project, definition) in &state.projects {
        validate_id(project)?;
        let publication = state
            .publications
            .get(&definition.publication_id)
            .ok_or_else(|| invalid("registered definition is missing"))?;
        if publication.state != UploadState::Committed
            || &publication.request.project_id != project
            || publication
                .commit
                .as_ref()
                .is_none_or(|commit| commit.revision != definition.revision)
        {
            return Err(invalid("registered definition scope differs"));
        }
    }
    let mut collected = BTreeSet::new();
    for (key, unregistration) in &state.project_unregistrations {
        unregistration.request.validate()?;
        if key != &unregistration.request.idempotency_key
            || unregistration.request.runtime_id != state.runtime_id
            || !keys.insert(key)
        {
            return Err(invalid("project unregistration identity is inconsistent"));
        }
        let mut pending = false;
        for id in &unregistration.publications {
            let publication = state
                .publications
                .get(id)
                .ok_or_else(|| invalid("project unregistration input is missing"))?;
            if !collected.insert(id)
                || publication.request.project_id != unregistration.request.project_id
                || !matches!(
                    publication.state,
                    UploadState::Collecting | UploadState::Collected
                )
            {
                return Err(invalid("project unregistration crosses its owned inputs"));
            }
            pending |= publication.state == UploadState::Collecting;
        }
        if pending
            && (state
                .projects
                .contains_key(&unregistration.request.project_id)
                || project_has_active_work(state, &unregistration.request.project_id))
        {
            return Err(invalid(
                "project unregistration still has active references",
            ));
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
            || super::launch::key_used(state, key)
    }) || project_bytes.len() > 64
        || bytes > MAX_INPUT_STORAGE_BYTES
    {
        return Err(invalid("publication quota or operation key conflicts"));
    }
    Ok(())
}

impl RuntimeController {
    /// Applied input ownership identifies Controller-created environments.
    pub fn runtime_manages_environment(&self, environment: &Id) -> bool {
        super::controller::runtime_owns_environment(&self.state, environment)
    }

    /// Maintenance selects this environment's applied inputs, independently of
    /// the latest project template and the native client's filesystem.
    pub fn applied_environment_publication(
        &self,
        environment: &Id,
    ) -> Result<(Id, u64), HostControlError> {
        if !self.runtime_manages_environment(environment) {
            return Err(invalid("the environment has no runtime-owned inputs"));
        }
        let owner = AppliedDefinitionOwner::Environment(environment.clone());
        let mut applied = self
            .state
            .publications
            .iter()
            .filter(|(_, stored)| stored.applied.contains(&owner));
        let (id, stored) = applied
            .next()
            .ok_or_else(|| invalid("applied inputs are unavailable"))?;
        if applied.next().is_some() {
            return Err(invalid("the environment has conflicting applied inputs"));
        }
        let revision = stored
            .commit
            .as_ref()
            .ok_or_else(|| invalid("applied inputs are uncommitted"))?
            .revision;
        Ok((id.clone(), revision))
    }

    pub fn applied_environment_definition(
        &self,
        environment: &Id,
    ) -> Result<PreparedProjectDefinition, HostControlError> {
        let (publication, _) = self.applied_environment_publication(environment)?;
        let stored = &self.state.publications[&publication];
        self.load_launch_definition(
            &self.state.runtime_id,
            &stored.request.project_id,
            &publication,
        )
    }

    /// The lifecycle owner persists this reference before effects. During
    /// operation-to-environment handoff, retain the environment first, then
    /// release the operation so interrupted handoff cannot lose inputs.
    pub fn retain_project_publication(
        &mut self,
        runtime: &Id,
        project: &Id,
        publication: &Id,
        owner: AppliedDefinitionOwner,
    ) -> Result<(), HostControlError> {
        validate_id(owner.id())?;
        let stored = self.publication(runtime, project, publication)?;
        if stored.state != UploadState::Committed {
            return Err(invalid("applied definition inputs are no longer available"));
        }
        if stored.applied.contains(&owner) {
            return Ok(());
        }
        let mut next = self.state.clone();
        retain_publication_in_state(&mut next, runtime, project, publication, owner)?;
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    /// Release only the exact publication/owner pair after its lifecycle has
    /// settled. A delayed release cannot remove a newer owner's reference.
    pub fn release_project_publication(
        &mut self,
        runtime: &Id,
        project: &Id,
        publication: &Id,
        owner: &AppliedDefinitionOwner,
    ) -> Result<(), HostControlError> {
        validate_id(owner.id())?;
        let stored = self.publication(runtime, project, publication)?;
        if stored.state == UploadState::Collecting {
            return self.finish_publication_cleanup_recorded(publication);
        }
        if !stored.applied.contains(owner) {
            return Ok(());
        }
        let active = match owner {
            AppliedDefinitionOwner::Environment(id) => self.state.environments.contains_key(id),
            AppliedDefinitionOwner::Operation(id) => {
                self.state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| &pending.operation_id == id)
                    || self
                        .state
                        .fresh_pending
                        .as_ref()
                        .and_then(|key| self.state.fresh_creations.get(key))
                        .is_some_and(|creation| &creation.claim.operation_id == id)
                    || self
                        .state
                        .runtime_launches
                        .get(id)
                        .is_some_and(|launch| launch.reserves())
            }
        };
        if active {
            return Err(invalid(
                "applied definition still has an active lifecycle owner",
            ));
        }
        let mut next = self.state.clone();
        next.publications
            .get_mut(publication)
            .expect("publication checked")
            .applied
            .remove(owner);
        let collecting = mark_superseded_inputs(&mut next, project);
        self.store.save(&next)?;
        self.state = next;
        for id in collecting {
            self.finish_publication_cleanup_recorded(&id)?;
        }
        Ok(())
    }

    /// Private explicit administration. Freeze the exact input set and remove
    /// the project pointer atomically before any deletion. A terminal replay
    /// observes only this intent, never a later registration for the same project.
    pub fn unregister_project(
        &mut self,
        request: &UnregisterProjectRequest,
    ) -> Result<ProjectUnregistrationReceipt, HostControlError> {
        request.validate()?;
        if request.runtime_id != self.state.runtime_id {
            return Err(invalid("project unregistration runtime differs"));
        }
        let publications = if let Some(stored) = self
            .state
            .project_unregistrations
            .get(&request.idempotency_key)
        {
            if stored.request != *request {
                return Err(invalid("project unregistration key conflicts"));
            }
            stored.publications.clone()
        } else {
            if project_has_active_work(&self.state, &request.project_id)
                || unregistration_pending(&self.state, &request.project_id)
            {
                return Err(invalid(
                    "project unregistration requires released operations and environments",
                ));
            }
            let publications: Vec<_> = self
                .state
                .publications
                .iter()
                .filter(|(_, publication)| {
                    publication.request.project_id == request.project_id
                        && matches!(
                            publication.state,
                            UploadState::Committed | UploadState::Collecting
                        )
                })
                .map(|(id, _)| id.clone())
                .collect();
            let mut next = self.state.clone();
            next.projects.remove(&request.project_id);
            for id in &publications {
                next.publications
                    .get_mut(id)
                    .expect("selected publication")
                    .state = UploadState::Collecting;
            }
            next.project_unregistrations.insert(
                request.idempotency_key.clone(),
                StoredProjectUnregistration {
                    request: request.clone(),
                    publications: publications.clone(),
                },
            );
            // Store validation rejects crossed operation keys and exceeded
            // receipt/storage bounds before the first object is removed.
            self.store.save(&next)?;
            self.state = next;
            publications
        };
        for id in publications {
            if let Err(error) = self.finish_publication_cleanup(&id) {
                self.publication_recovery_failures.insert(id, error.clone());
                return Err(error);
            }
            self.publication_recovery_failures.remove(&id);
        }
        Ok(ProjectUnregistrationReceipt {
            contract_version: PUBLICATION_VERSION.to_owned(),
            kind: ProjectUnregistrationKind::ProjectUnregistered,
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
        })
    }

    /// Commit only after every declared object is durable and the typed input
    /// closure is valid. The existing state replacement publishes the pointer
    /// and its idempotent receipt together; no running environment is edited.
    pub fn commit_project_publication(
        &mut self,
        request: &CommitPublicationRequest,
    ) -> Result<PublicationReceipt, HostControlError> {
        request.validate()?;
        let publication = self.publication(
            &request.runtime_id,
            &request.project_id,
            &request.publication_id,
        )?;
        if let Some(commit) = &publication.commit {
            if &commit.request != request {
                return Err(invalid(
                    "publication commit conflicts with its retained operation",
                ));
            }
            return Ok(publication.receipt(
                request.publication_id.clone(),
                PublicationOutcome::Committed,
                request.idempotency_key.clone(),
            ));
        }
        if publication.state != UploadState::Staged
            || request.expected_revision != publication.request.expected_revision
        {
            return Err(invalid(
                "publication commit does not match its staged operation",
            ));
        }
        if let Some(error) = self
            .publication_recovery_failures
            .get(&request.publication_id)
        {
            return Err(error.clone());
        }
        let definition =
            self.read_prepared_definition(&request.publication_id, &request.definition_object_id)?;
        let current = self.state.projects.get(&request.project_id);
        if definition.maintenance.is_some()
            && (request.mode != PublicationMode::LaunchOnly || current.is_none())
        {
            return Err(invalid(
                "maintenance inputs cannot be published as a launch template",
            ));
        }
        let current_revision = current.map(|current| current.revision);
        let identical = if let Some(current) = current {
            let old = &self.state.publications[&current.publication_id];
            let old_commit = old.commit.as_ref().expect("validated committed definition");
            // An unavailable prior input prevents claiming an identical retry,
            // but must not prevent an explicit CAS replacement from repairing
            // the registration with a complete new publication.
            self.read_prepared_definition(
                &current.publication_id,
                &old_commit.request.definition_object_id,
            )
            .and_then(|old_definition| {
                Ok(equivalent_definition(&definition, &old_definition)?
                    && equivalent_objects(
                        self.store.root(),
                        &request.publication_id,
                        publication,
                        &current.publication_id,
                        old,
                    )?)
            })
            .unwrap_or(false)
        } else {
            false
        };
        if !identical && current_revision != request.expected_revision {
            return Err(invalid(
                "project definition conflict: published revision changed",
            ));
        }
        let revision = if identical {
            current_revision.expect("identical published definition")
        } else {
            self.state
                .publications
                .values()
                .filter(|publication| publication.request.project_id == request.project_id)
                .filter_map(|publication| publication.commit.as_ref().map(|commit| commit.revision))
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .filter(|revision| *revision <= MAX_REVISION)
                .ok_or_else(|| invalid("project definition revision exhausted"))?
        };
        let mut next = self.state.clone();
        let committed = next
            .publications
            .get_mut(&request.publication_id)
            .expect("publication checked");
        committed.state = UploadState::Committed;
        committed.commit = Some(StoredCommit {
            request: request.clone(),
            revision,
        });
        let receipt = committed.receipt(
            request.publication_id.clone(),
            PublicationOutcome::Committed,
            request.idempotency_key.clone(),
        );
        if current.is_none() || request.mode == PublicationMode::PublishLatest {
            next.projects.insert(
                request.project_id.clone(),
                StoredProjectDefinition {
                    publication_id: request.publication_id.clone(),
                    revision,
                    execution: if definition
                        .configuration
                        .clone()
                        .into_document()
                        .map_err(|_| invalid("prepared configuration is invalid"))?
                        .network_control_enabled()
                    {
                        ProjectExecution::NativeStrong
                    } else {
                        ProjectExecution::Runtime
                    },
                },
            );
        }
        let collecting = mark_superseded_inputs(&mut next, &request.project_id);
        self.store.save(&next)?;
        self.state = next;
        // Publication has succeeded. Cleanup failure retains its durable intent
        // and diagnostics; it cannot turn the committed receipt into an abort.
        for id in collecting {
            let _ = self.finish_publication_cleanup_recorded(&id);
        }
        Ok(receipt)
    }

    #[must_use]
    pub fn published_project_revision(&self, project: &Id) -> Option<u64> {
        self.state
            .projects
            .get(project)
            .map(|definition| definition.revision)
    }

    pub(super) fn project_capabilities(&self) -> Vec<ProjectCapability> {
        self.state
            .projects
            .iter()
            .map(|(id, project)| {
                let native_available = project.execution == ProjectExecution::NativeStrong
                    && !self.state.fresh_revoked
                    && self.state.fresh_host.as_ref().is_some_and(|host| {
                        self.fresh_wait_matches(&host.host_id, host.host_generation)
                            && host
                                .templates
                                .iter()
                                .any(|template| template.project_id == *id)
                    });
                ProjectCapability {
                    kind: ProjectCapabilityKind::Capability,
                    runtime_id: self.state.runtime_id.clone(),
                    project_id: id.clone(),
                    definition_revision: project.revision,
                    execution: project.execution,
                    launchable: native_available,
                    reason: (!native_available).then_some(
                        if project.execution == ProjectExecution::NativeStrong {
                            ProjectUnavailableReason::HostDependent
                        } else {
                            ProjectUnavailableReason::RuntimeUnavailable
                        },
                    ),
                    operations: if native_available {
                        vec![ProjectLaunchOperation::CreateFreshEnvironment]
                    } else {
                        Vec::new()
                    },
                }
            })
            .collect()
    }

    /// Safe registration metadata. Publication alone never proves execution
    /// readiness; the provider must establish that before advertising launch.
    /// No receipt is retained for this read-only operation.
    pub fn project_status(
        &self,
        request: &ProjectStatusRequest,
    ) -> Result<ProjectStatus, HostControlError> {
        validate_scope(
            &request.contract_version,
            &request.runtime_id,
            &request.project_id,
        )?;
        validate_id(&request.idempotency_key)?;
        if request.runtime_id != self.state.runtime_id {
            return Err(invalid("project status runtime differs"));
        }
        Ok(ProjectStatus {
            contract_version: PUBLICATION_VERSION.to_owned(),
            kind: ProjectStatusKind::Status,
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            capability: self
                .project_capabilities()
                .into_iter()
                .find(|project| project.project_id == request.project_id),
        })
    }

    /// Private owner/backend access, never a public project status payload.
    pub fn load_published_project_definition(
        &self,
        runtime: &Id,
        project: &Id,
    ) -> Result<PreparedProjectDefinition, HostControlError> {
        validate_id(runtime)?;
        validate_id(project)?;
        if runtime != &self.state.runtime_id {
            return Err(invalid("project definition runtime differs"));
        }
        let stored = self
            .state
            .projects
            .get(project)
            .ok_or_else(|| invalid("project is not registered"))?;
        self.load_committed_project_definition(runtime, project, &stored.publication_id)
    }

    /// Admission reads only the bounded definition object. Input payloads can
    /// total 256 MiB and are checked by the executor before their first use,
    /// rather than holding the administration owner while hashing every file.
    pub(super) fn load_launch_definition(
        &self,
        runtime: &Id,
        project: &Id,
        publication_id: &Id,
    ) -> Result<PreparedProjectDefinition, HostControlError> {
        let publication = self.publication(runtime, project, publication_id)?;
        let commit = publication
            .commit
            .as_ref()
            .filter(|_| publication.state == UploadState::Committed)
            .ok_or_else(|| invalid("project publication is not committed"))?;
        let object = publication
            .request
            .objects
            .iter()
            .find(|object| {
                object.object_id == commit.request.definition_object_id
                    && object.kind == PublicationObjectKind::Definition
            })
            .ok_or_else(|| invalid("prepared definition object is missing"))?;
        let directory = publication_directory(self.store.root(), publication_id, false)?
            .ok_or_else(|| invalid("prepared definition is unavailable"))?;
        let mut file = completed_object(&directory, object)?;
        verify_object(&mut file, object)?;
        file.rewind()
            .map_err(|error| io("definition seek", &error))?;
        let mut bytes = Zeroizing::new(vec![0; object.byte_length as usize]);
        file.read_exact(&mut bytes)
            .map_err(|error| io("definition read", &error))?;
        let definition: PreparedProjectDefinition = serde_json::from_slice(&bytes)
            .map_err(|_| invalid("prepared definition is invalid"))?;
        definition.validate(runtime, project, &publication.request.objects)?;
        Ok(definition)
    }

    /// Select retained applied inputs by exact publication, independent of any
    /// later change to the project's latest pointer. Staged uploads are invalid.
    pub fn load_committed_project_definition(
        &self,
        runtime: &Id,
        project: &Id,
        publication_id: &Id,
    ) -> Result<PreparedProjectDefinition, HostControlError> {
        self.committed_input_reader(runtime, project, publication_id)?
            .load_definition()
    }

    pub(super) fn committed_input_reader(
        &self,
        runtime: &Id,
        project: &Id,
        publication_id: &Id,
    ) -> Result<PreparedProjectInputReader, HostControlError> {
        validate_scope(PUBLICATION_VERSION, runtime, project)?;
        validate_id(publication_id)?;
        let publication = self.publication(runtime, project, publication_id)?;
        let commit = publication
            .commit
            .as_ref()
            .filter(|_| publication.state == UploadState::Committed)
            .ok_or_else(|| invalid("project publication is not committed"))?;
        Ok(PreparedProjectInputReader {
            root: self.store.root().to_owned(),
            publication_id: publication_id.clone(),
            definition_id: commit.request.definition_object_id.clone(),
            publication: publication.request.clone(),
        })
    }

    /// Private backend input loading. Paths in the definition are never opened
    /// against Controller home. Runtime execution uses its retained reader.
    pub fn load_prepared_project_inputs(
        &self,
        runtime: &Id,
        project: &Id,
        publication_id: &Id,
        plan: &ResolvedPlan,
    ) -> Result<PreparedProjectInputs, HostControlError> {
        self.committed_input_reader(runtime, project, publication_id)?
            .load_inputs(plan)
    }

    fn read_prepared_definition(
        &self,
        id: &Id,
        definition_id: &Id,
    ) -> Result<PreparedProjectDefinition, HostControlError> {
        PreparedProjectInputReader {
            root: self.store.root().to_owned(),
            publication_id: id.clone(),
            definition_id: definition_id.clone(),
            publication: self.state.publications[id].request.clone(),
        }
        .load_definition()
    }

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
        if unregistration_pending(&self.state, &request.project_id) {
            return Err(invalid("project unregistration cleanup is incomplete"));
        }
        request
            .objects
            .sort_by(|left, right| left.object_id.cmp(&right.object_id));
        for (id, publication) in &self.state.publications {
            if publication.request.idempotency_key == request.idempotency_key {
                if publication.request != request
                    || !matches!(
                        publication.state,
                        UploadState::Staged | UploadState::Committed
                    )
                {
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
            commit: None,
            applied: BTreeSet::new(),
            launch_claimed: false,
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
        self.write_project_publication_with_sync(chunk, File::sync_all, sync_directory)
    }

    fn write_project_publication_with_sync(
        &mut self,
        chunk: &PublicationChunk,
        sync_file: impl FnOnce(&File) -> std::io::Result<()>,
        sync_directory: impl FnOnce(&Path) -> Result<(), HostControlError>,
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
                .and_then(|()| sync_file(&file))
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
        if publication.commit.is_some() {
            return Err(invalid("committed publication cannot be aborted"));
        }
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
        self.finish_publication_cleanup(&request.publication_id)?;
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

    fn finish_publication_cleanup(&mut self, id: &Id) -> Result<(), HostControlError> {
        let Some(cleanup) = self.prepare_publication_cleanup(id)? else {
            return Ok(());
        };
        self.complete_project_input_cleanup(&cleanup, cleanup.execute())
    }

    fn prepare_publication_cleanup(
        &self,
        id: &Id,
    ) -> Result<Option<PreparedProjectInputCleanup>, HostControlError> {
        self.store.ensure_writable()?;
        let publication = self
            .state
            .publications
            .get(id)
            .ok_or_else(|| invalid("publication cleanup is unavailable"))?;
        let terminal = match publication.state {
            UploadState::Aborted | UploadState::Collected => return Ok(None),
            UploadState::Aborting => UploadState::Aborted,
            UploadState::Collecting => UploadState::Collected,
            _ => return Err(invalid("publication cleanup has no durable intent")),
        };
        Ok(Some(PreparedProjectInputCleanup {
            root: self.store.root().to_path_buf(),
            publication_id: id.clone(),
            publication: publication.request.clone(),
            terminal,
        }))
    }

    /// Select bounded immutable work only. Failed cleanup remains diagnosable
    /// and can be retried by explicit administration or on reopen, not a busy loop.
    pub fn next_project_input_cleanup(
        &self,
    ) -> Result<Option<PreparedProjectInputCleanup>, HostControlError> {
        self.store.ensure_writable()?;
        let id = self
            .state
            .publications
            .iter()
            .find_map(|(id, publication)| {
                (matches!(
                    publication.state,
                    UploadState::Aborting | UploadState::Collecting
                ) && !self.publication_recovery_failures.contains_key(id))
                .then_some(id)
            });
        id.map_or(Ok(None), |id| self.prepare_publication_cleanup(id))
    }

    /// Owner-only acknowledgement. Filesystem work has finished on the executor;
    /// this method validates the same intent and saves only its terminal metadata.
    pub fn complete_project_input_cleanup(
        &mut self,
        cleanup: &PreparedProjectInputCleanup,
        result: Result<(), HostControlError>,
    ) -> Result<(), HostControlError> {
        let id = &cleanup.publication_id;
        let current = self
            .state
            .publications
            .get(id)
            .ok_or_else(|| invalid("publication cleanup is unavailable"))?;
        if cleanup.root != self.store.root() || cleanup.publication != current.request {
            return Err(invalid("publication cleanup ownership differs"));
        }
        let result = (|| {
            let Some(selected) = self.prepare_publication_cleanup(id)? else {
                return Ok(());
            };
            if selected.terminal != cleanup.terminal {
                return Err(invalid("publication cleanup intent differs"));
            }
            result?;
            let mut next = self.state.clone();
            next.publications
                .get_mut(id)
                .expect("publication checked")
                .state = cleanup.terminal;
            self.store.save(&next)?;
            self.state = next;
            Ok(())
        })();
        match &result {
            Ok(()) => {
                self.publication_recovery_failures.remove(id);
            }
            Err(error) => {
                self.publication_recovery_failures
                    .insert(id.clone(), error.clone());
            }
        }
        result
    }

    pub(super) fn finish_publication_cleanup_recorded(
        &mut self,
        id: &Id,
    ) -> Result<(), HostControlError> {
        match self.finish_publication_cleanup(id) {
            Ok(()) => {
                self.publication_recovery_failures.remove(id);
                Ok(())
            }
            Err(error) => {
                self.publication_recovery_failures
                    .insert(id.clone(), error.clone());
                Err(error)
            }
        }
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
            UploadState::Aborted | UploadState::Committed | UploadState::Collected => {}
            UploadState::Aborting | UploadState::Collecting => {
                self.finish_publication_cleanup(id)?
            }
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

/// Part of the same state replacement that removes the exact environment.
pub(super) fn release_environment_inputs(
    state: &mut DurableControllerState,
    project: &Id,
    environment: &Id,
) -> Vec<Id> {
    let owner = AppliedDefinitionOwner::Environment(environment.clone());
    let mut released = false;
    for publication in state.publications.values_mut() {
        if &publication.request.project_id == project {
            released |= publication.applied.remove(&owner);
        }
    }
    if released {
        mark_superseded_inputs(state, project)
    } else {
        Vec::new()
    }
}

// The state replacement containing this exact, immutable manifest is the
// cleanup intent. No secondary cleanup journal or directory enumeration.
fn mark_superseded_inputs(state: &mut DurableControllerState, project: &Id) -> Vec<Id> {
    let latest = state
        .projects
        .get(project)
        .map(|definition| &definition.publication_id);
    let mut collecting = Vec::new();
    for (id, publication) in &mut state.publications {
        if &publication.request.project_id == project
            && Some(id) != latest
            && publication.applied.is_empty()
            && publication.state == UploadState::Committed
            && publication.commit.as_ref().is_some_and(|commit| {
                commit.request.mode == PublicationMode::PublishLatest || publication.launch_claimed
            })
        {
            publication.state = UploadState::Collecting;
            collecting.push(id.clone());
        }
    }
    collecting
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
            definition_revision: if outcome == PublicationOutcome::Committed {
                self.commit.as_ref().map(|commit| commit.revision)
            } else {
                None
            },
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
    open_object_with_creation(path, true)
}

fn open_object_with_creation(path: &Path, allow_creation: bool) -> Result<File, HostControlError> {
    let exists = file_length(path)?.is_some();
    let mut options = OpenOptions::new();
    options
        .read(true)
        .write(true)
        .create_new(!exists && allow_creation);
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

fn completed_object(
    directory: &Path,
    object: &PublicationObject,
) -> Result<File, HostControlError> {
    let (_, path) = object_paths(directory, &object.object_id);
    if file_length(&path)? != Some(object.byte_length) {
        return Err(invalid("prepared object is incomplete or unavailable"));
    }
    let file = open_object_with_creation(&path, false)?;
    if file
        .metadata()
        .map_err(|error| io("prepared object length", &error))?
        .len()
        != object.byte_length
    {
        return Err(invalid("prepared object length changed"));
    }
    Ok(file)
}

fn equivalent_definition(
    left: &PreparedProjectDefinition,
    right: &PreparedProjectDefinition,
) -> Result<bool, HostControlError> {
    fn canonical(
        definition: &PreparedProjectDefinition,
    ) -> Result<serde_json::Value, HostControlError> {
        let mut value = serde_json::to_value(definition)
            .map_err(|_| invalid("prepared definition cannot serialize"))?;
        if let Some(projections) = value["projections"].as_array_mut() {
            for projection in projections.iter_mut() {
                if let Some(outputs) = projection["outputs"].as_array_mut() {
                    for output in outputs.iter_mut() {
                        // Capture epochs do not change the selected file bytes.
                        output
                            .as_object_mut()
                            .expect("typed delivery")
                            .remove("sourceVersion");
                    }
                    outputs.sort_by_cached_key(serde_json::Value::to_string);
                }
            }
            projections.sort_by_cached_key(serde_json::Value::to_string);
        }
        for field in ["liveBindings", "emptyInputs"] {
            if let Some(bindings) = value
                .get_mut(field)
                .and_then(serde_json::Value::as_array_mut)
            {
                bindings.sort_by_cached_key(serde_json::Value::to_string);
            }
        }
        Ok(value)
    }
    Ok(canonical(left)? == canonical(right)?)
}

fn equivalent_objects(
    root: &Path,
    left_id: &Id,
    left: &StoredPublication,
    right_id: &Id,
    right: &StoredPublication,
) -> Result<bool, HostControlError> {
    let inputs = |publication: &StoredPublication| {
        publication
            .request
            .objects
            .iter()
            .filter(|object| object.kind != PublicationObjectKind::Definition)
            .cloned()
            .collect::<Vec<_>>()
    };
    let left_inputs = inputs(left);
    if left_inputs != inputs(right) {
        return Ok(false);
    }
    let left_directory = publication_directory(root, left_id, false)?
        .ok_or_else(|| invalid("prepared inputs unavailable"))?;
    let right_directory = publication_directory(root, right_id, false)?
        .ok_or_else(|| invalid("prepared inputs unavailable"))?;
    // No persistent credential digest. Exact private byte comparison prevents
    // changed credentials with identical length/metadata becoming a no-op.
    for object in left_inputs
        .iter()
        .filter(|object| object.kind == PublicationObjectKind::Credential)
    {
        let mut left_file = completed_object(&left_directory, object)?;
        let mut right_file = completed_object(&right_directory, object)?;
        let mut left_bytes = Zeroizing::new(vec![0; MAX_CHUNK_BYTES]);
        let mut right_bytes = Zeroizing::new(vec![0; MAX_CHUNK_BYTES]);
        let mut remaining = object.byte_length;
        while remaining > 0 {
            let count = remaining.min(MAX_CHUNK_BYTES as u64) as usize;
            left_file
                .read_exact(&mut left_bytes[..count])
                .map_err(|error| io("credential comparison", &error))?;
            right_file
                .read_exact(&mut right_bytes[..count])
                .map_err(|error| io("credential comparison", &error))?;
            if left_bytes[..count] != right_bytes[..count] {
                return Ok(false);
            }
            remaining -= count as u64;
        }
    }
    Ok(true)
}

fn remove_object(path: &Path) -> Result<(), HostControlError> {
    if file_length(path)?.is_some() {
        fs::remove_file(path).map_err(|error| io("object removal", &error))?;
    }
    Ok(())
}

/// Shared by owner admission and explicit retention so a reservation and its
/// exact applied inputs can be committed in one state replacement.
pub(super) fn retain_publication_in_state(
    state: &mut DurableControllerState,
    runtime: &Id,
    project: &Id,
    publication: &Id,
    owner: AppliedDefinitionOwner,
) -> Result<(), HostControlError> {
    let stored = state
        .publications
        .get_mut(publication)
        .filter(|stored| {
            &stored.request.runtime_id == runtime
                && &stored.request.project_id == project
                && stored.state == UploadState::Committed
        })
        .ok_or_else(|| invalid("applied definition inputs are unavailable"))?;
    stored.applied.insert(owner);
    stored.launch_claimed = true;
    Ok(())
}

pub(super) fn publication_key_used(state: &DurableControllerState, key: &Id) -> bool {
    state.project_unregistrations.contains_key(key)
        || state.publications.values().any(|stored| {
            &stored.request.idempotency_key == key
                || stored.abort_key.as_ref() == Some(key)
                || stored
                    .commit
                    .as_ref()
                    .is_some_and(|commit| &commit.request.idempotency_key == key)
        })
}

pub(super) fn validate_launch_selection(
    state: &DurableControllerState,
    runtime: &Id,
    project: &Id,
    publication: &Id,
    revision: u64,
) -> Result<(), HostControlError> {
    if state.publications.get(publication).is_some_and(|stored| {
        stored.state == UploadState::Committed
            && &stored.request.runtime_id == runtime
            && &stored.request.project_id == project
            && stored
                .commit
                .as_ref()
                .is_some_and(|commit| commit.revision == revision)
    }) {
        Ok(())
    } else {
        Err(invalid(
            "launch selection does not match a committed publication",
        ))
    }
}

pub(super) fn validate_launch_publication(
    state: &DurableControllerState,
    launch: &super::launch::RuntimeLaunchRecord,
) -> Result<(), HostControlError> {
    let operation = AppliedDefinitionOwner::Operation(launch.receipt.operation_id.clone());
    let completed = launch.receipt.stage == super::RuntimeLaunchStage::Completed;
    let environment_owner =
        AppliedDefinitionOwner::Environment(launch.receipt.environment_id.clone());
    if completed
        && state
            .environments
            .contains_key(&launch.receipt.environment_id)
        && !super::controller::runtime_owns_environment(state, &launch.receipt.environment_id)
    {
        return Err(invalid(
            "retained environment has no applied input ownership",
        ));
    }
    let owner = if completed {
        state
            .publications
            .get(&launch.publication_id)
            .is_some_and(|stored| stored.applied.contains(&environment_owner))
            .then_some(environment_owner)
    } else if launch.reserves() {
        Some(operation.clone())
    } else {
        None
    };
    if state
        .publications
        .get(&launch.publication_id)
        .is_some_and(|stored| {
            (if let Some(owner) = &owner {
                stored.state == UploadState::Committed && stored.applied.contains(owner)
            } else {
                matches!(
                    stored.state,
                    UploadState::Committed | UploadState::Collecting | UploadState::Collected
                )
            }) && (launch.reserves() || !stored.applied.contains(&operation))
                && stored.request.runtime_id == launch.request.runtime_id
                && stored.request.project_id == launch.request.project_id
                && stored
                    .commit
                    .as_ref()
                    .is_some_and(|commit| commit.revision == launch.receipt.definition_revision)
        })
    {
        Ok(())
    } else {
        Err(invalid("runtime launch lost its exact applied definition"))
    }
}

/// Release a finished operation's input reference without changing the retained
/// environment's applied definition. Payload collection follows this durable intent.
pub(super) fn release_launch_operation_publication(
    state: &mut DurableControllerState,
    publication: &Id,
    operation: &Id,
) -> Result<Vec<Id>, HostControlError> {
    let stored = state
        .publications
        .get_mut(publication)
        .ok_or_else(|| invalid("launch publication is unavailable"))?;
    if !stored
        .applied
        .remove(&AppliedDefinitionOwner::Operation(operation.clone()))
    {
        return Err(invalid("launch input ownership is unavailable"));
    }
    let project = stored.request.project_id.clone();
    Ok(mark_superseded_inputs(state, &project))
}

/// Same state replacement as Completed: a retained environment takes over the
/// input reference before the operation releases it. No filesystem cleanup here.
pub(super) fn handoff_launch_publication(
    state: &mut DurableControllerState,
    publication: &Id,
    operation: &Id,
    environment: &Id,
) -> Result<(), HostControlError> {
    let stored = state
        .publications
        .get(publication)
        .ok_or_else(|| invalid("launch publication is unavailable"))?;
    let runtime = stored.request.runtime_id.clone();
    let project = stored.request.project_id.clone();
    retain_publication_in_state(
        state,
        &runtime,
        &project,
        publication,
        AppliedDefinitionOwner::Environment(environment.clone()),
    )?;
    state
        .publications
        .get_mut(publication)
        .expect("publication retained")
        .applied
        .remove(&AppliedDefinitionOwner::Operation(operation.clone()));
    // A reconfiguration replaces the applied input reference only after its
    // new services are committed. Historical receipts retain metadata, not
    // obsolete credential payloads or a second owner of the live environment.
    let owner = AppliedDefinitionOwner::Environment(environment.clone());
    for (id, stored) in &mut state.publications {
        if id != publication {
            stored.applied.remove(&owner);
        }
    }
    let _ = mark_superseded_inputs(state, &project);
    Ok(())
}

fn invalid(message: &str) -> HostControlError {
    HostControlError::invalid(message)
}
fn io(operation: &'static str, error: &std::io::Error) -> HostControlError {
    HostControlError::io(operation, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        configuration::ConfigurationDocument,
        environment::Platform,
        host_control::test_support::TestDirectory,
        projections::{compile_recorded_projection_manifest, prepare_projection_set},
        runtime_control::{PreparedProjectPublication, RuntimeControllerQuota},
    };

    // TC-CON-HOST-CONTROL-003 C05: failed data/directory sync never publishes
    // a mixed definition; reopening and replay use the original upload identity.
    #[test]
    fn c05_upload_sync_failures_preserve_latest_and_recover_exact_staging() {
        for fault in 0..3 {
            let directory = TestDirectory::new();
            let configuration = ConfigurationDocument::from_yaml_bytes(
                br#"
                {"schema_version":"1","project":{"name":"sync-test"},
                 "workspace":{"mode":"local-only"}}
            "#,
            )
            .unwrap();
            let manifest = compile_recorded_projection_manifest(
                &configuration,
                Digest::of_text("test-plan"),
                configuration.configuration_digest(),
            )
            .unwrap();
            let projections = prepare_projection_set(manifest, directory.path()).unwrap();
            let id = |value: &str| Id::new(value).unwrap();
            let quota = RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            };
            let capture = |image| {
                PreparedProjectPublication::capture(
                    id("runtime"),
                    &configuration,
                    Digest::of_text(image),
                    Platform::LinuxAmd64,
                    quota,
                    &projections,
                    None,
                )
                .unwrap()
            };
            let root = directory.path().join("controller");
            let mut controller = RuntimeController::open(&root, id("runtime"), quota).unwrap();
            let original = capture("old-image");
            let first = controller
                .begin_project_publication(original.begin_request(id("old-begin"), None).unwrap())
                .unwrap();
            original
                .write_chunks(&first, |chunk| controller.write_project_publication(&chunk))
                .unwrap();
            let committed = controller
                .commit_project_publication(
                    &original
                        .commit_request(
                            &first,
                            id("old-commit"),
                            None,
                            PublicationMode::PublishLatest,
                        )
                        .unwrap(),
                )
                .unwrap();
            let old_state = controller.state.projects.clone();
            let old_directory = publication_directory(&root, &first.publication_id, false)
                .unwrap()
                .unwrap();
            let old_bytes = fs::read(object_paths(&old_directory, &id("definition")).1).unwrap();

            let replacement = capture("new-image");
            let staged = controller
                .begin_project_publication(
                    replacement
                        .begin_request(id("new-begin"), committed.definition_revision)
                        .unwrap(),
                )
                .unwrap();
            let mut attempted_object = None;
            let failure = replacement.write_chunks(&staged, |chunk| {
                attempted_object = Some(chunk.object_id.clone());
                controller.write_project_publication_with_sync(
                    &chunk,
                    |file| {
                        if fault != 0 {
                            file.sync_all()?;
                        }
                        if fault < 2 {
                            Err(std::io::Error::other("injected file sync failure"))
                        } else {
                            Ok(())
                        }
                    },
                    |path| {
                        if fault == 2 {
                            Err(invalid("injected directory sync failure"))
                        } else {
                            sync_directory(path)
                        }
                    },
                )
            });
            assert!(failure.is_err());
            assert_eq!(controller.state.projects, old_state);
            assert_eq!(
                fs::read(object_paths(&old_directory, &id("definition")).1).unwrap(),
                old_bytes
            );
            let upload_directory = publication_directory(&root, &staged.publication_id, false)
                .unwrap()
                .unwrap();
            let (partial, complete) = object_paths(&upload_directory, &attempted_object.unwrap());
            assert_eq!(partial.exists(), fault < 2);
            assert_eq!(complete.exists(), fault == 2);
            drop(controller);

            let mut controller = RuntimeController::open(&root, id("runtime"), quota).unwrap();
            assert!(controller.publication_recovery_failures().is_empty());
            assert_eq!(controller.state.projects, old_state);
            assert!(!partial.exists());
            assert_eq!(complete.exists(), fault == 2);
            replacement
                .write_chunks(&staged, |chunk| {
                    controller.write_project_publication(&chunk)
                })
                .unwrap();
            let request = replacement
                .commit_request(
                    &staged,
                    id("new-commit"),
                    committed.definition_revision,
                    PublicationMode::PublishLatest,
                )
                .unwrap();
            let receipt = controller.commit_project_publication(&request).unwrap();
            assert_eq!(
                receipt.definition_revision,
                committed.definition_revision.map(|r| r + 1)
            );
            drop(controller);
            let mut controller = RuntimeController::open(&root, id("runtime"), quota).unwrap();
            assert_eq!(
                controller.commit_project_publication(&request).unwrap(),
                receipt
            );
        }
    }
}
