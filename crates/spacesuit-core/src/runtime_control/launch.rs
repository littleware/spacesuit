//! Runtime-owned launch admission. Only the Controller owner mutates this state;
//! provider effects and their checkpoints are separate from public requests.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id},
    workspace::WorkspaceRef,
};

use super::{
    AppliedDefinitionOwner, RuntimeController, RuntimeControllerQuota,
    contract::normalize_ed25519_public_key, publication::retain_publication_in_state,
    store::DurableControllerState,
};

const VERSION: &str = "5.0.0";
const MAX_QUEUE: usize = 16;
const OPERATION_TIMEOUT_MS: u64 = 30 * 60 * 1_000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CreateRuntimeOperation {
    #[serde(rename = "create-runtime-environment")]
    Create,
}

/// Public creation can select only a registered project and typed workspace ref.
/// Native launch without Radio will use private owner admission, not a fake key.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateRuntimeRequest {
    pub contract_version: String,
    pub operation: CreateRuntimeOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub definition_revision: u64,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<WorkspaceRef>,
    pub session_public_key: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeLaunchOperation {
    CreateRuntimeEnvironment,
    ObserveOperation,
    RetryRuntimeEnvironment,
    CancelRuntimeEnvironment,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RuntimeLaunchStage {
    Admitted,
    InputsReady,
    ResourcesReady,
    ServicesReady,
    Completed,
    FailedNoEffect,
    FailedRetained,
    Uncertain,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeLaunchDisposition {
    Reserved,
    Retained,
    Absent,
    Uncertain,
}

/// Safe public reasons; no provider text, source paths or credential bytes.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeLaunchReason {
    DefinitionConflict,
    ProjectUnregistered,
    InputUnavailable,
    CredentialUnavailable,
    AuthenticationRequired,
    ImageUnavailable,
    HostDependent,
    QuotaExceeded,
    OperationConflict,
    OwnershipMismatch,
    MigrationRequired,
    UnsupportedVersion,
    RuntimeUnavailable,
    FailedRetained,
    Uncertain,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RuntimeSessionKind {
    #[serde(rename = "docker-private-session")]
    DockerPrivateSession,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSessionEndpoint {
    pub kind: RuntimeSessionKind,
    pub container_id: Id,
    pub network_id: Id,
    pub port: u16,
    pub host_public_key: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLaunchReceipt {
    pub contract_version: String,
    pub operation: RuntimeLaunchOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub idempotency_key: Id,
    pub operation_id: Id,
    pub environment_id: Id,
    pub definition_revision: u64,
    pub stage: RuntimeLaunchStage,
    pub attempt: u8,
    pub cancellation_requested: bool,
    pub disposition: RuntimeLaunchDisposition,
    pub retryable: bool,
    #[serde(deserialize_with = "required_reason")]
    pub reason: Option<RuntimeLaunchReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_endpoint: Option<RuntimeSessionEndpoint>,
}

fn required_reason<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<RuntimeLaunchReason>, D::Error> {
    Option::deserialize(deserializer)
}

impl CreateRuntimeRequest {
    pub fn validate(&self) -> Result<(), RuntimeLaunchReason> {
        if self.contract_version != VERSION {
            return Err(RuntimeLaunchReason::UnsupportedVersion);
        }
        for id in [&self.runtime_id, &self.project_id, &self.idempotency_key] {
            Id::new(id.as_str()).map_err(|_| RuntimeLaunchReason::OperationConflict)?;
        }
        if !(1..=9_007_199_254_740_991).contains(&self.definition_revision)
            || !valid_key(&self.session_public_key)
            || self
                .source_ref
                .as_ref()
                .is_some_and(|source| source.validate().is_err())
            || serde_json::to_vec(self).map_or(true, |bytes| bytes.len() > 16 * 1024)
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        Ok(())
    }

    fn digest(&self) -> Result<Digest, RuntimeLaunchReason> {
        Digest::of_json(
            &serde_json::to_value(self).map_err(|_| RuntimeLaunchReason::OperationConflict)?,
        )
        .map_err(|_| RuntimeLaunchReason::OperationConflict)
    }
}

fn valid_key(key: &str) -> bool {
    (40..=256).contains(&key.len())
        && normalize_ed25519_public_key(key.as_bytes()).as_deref() == Some(key)
}

/// One accepted creation, kept in the existing protected Controller state.
/// The publication reference, request and allocation are saved atomically.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RuntimeLaunchRecord {
    pub request: CreateRuntimeRequest,
    pub request_digest: Digest,
    pub publication_id: Id,
    pub environment_instance_id: EnvironmentInstanceId,
    pub admitted_at_ms: u64,
    pub deadline_ms: u64,
    pub receipt: RuntimeLaunchReceipt,
}

impl RuntimeController {
    /// Select immutable execution input authority without reading payload files.
    /// The durable launch reservation retains this exact publication while the
    /// executor is active; this handle cannot mutate Controller state.
    pub fn runtime_launch_input_reader(
        &self,
        operation: &Id,
    ) -> Result<super::PreparedProjectInputReader, RuntimeLaunchReason> {
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.reserves())
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
        self.committed_input_reader(
            &record.request.runtime_id,
            &record.request.project_id,
            &record.publication_id,
        )
        .map_err(|_| RuntimeLaunchReason::InputUnavailable)
    }

    /// Reserve before any engine work. This does not assert image/input/session
    /// readiness; the executor must prove those against the selected publication.
    pub fn admit_runtime_launch(
        &mut self,
        request: CreateRuntimeRequest,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        request.validate()?;
        if request.runtime_id != self.state.runtime_id {
            return Err(OwnershipMismatch);
        }
        let digest = request.digest()?;
        if let Some(record) = self
            .state
            .runtime_launches
            .values()
            .find(|record| record.request.idempotency_key == request.idempotency_key)
        {
            return if record.request_digest == digest {
                Ok(record.receipt.clone())
            } else {
                Err(OperationConflict)
            };
        }
        if self
            .state
            .runtime_launches
            .values()
            .any(|record| record.request.session_public_key == request.session_public_key)
            || self.state.receipts.contains_key(&request.idempotency_key)
            || super::publication::publication_key_used(&self.state, &request.idempotency_key)
            || self
                .state
                .fresh_receipts
                .contains_key(&request.idempotency_key)
            || self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.request.idempotency_key == request.idempotency_key)
        {
            return Err(OperationConflict);
        }
        if !self
            .state
            .has_capacity_for_receipt(&request.idempotency_key)
            || self
                .state
                .runtime_launches
                .values()
                .filter(|record| record.reserves())
                .count()
                >= MAX_QUEUE
        {
            return Err(QuotaExceeded);
        }
        let selected = self
            .state
            .projects
            .get(&request.project_id)
            .ok_or(ProjectUnregistered)?;
        if selected.revision != request.definition_revision {
            return Err(DefinitionConflict);
        }
        let publication_id = selected.publication_id.clone();
        let definition = self
            .load_launch_definition(&request.runtime_id, &request.project_id, &publication_id)
            .map_err(|_| InputUnavailable)?;
        let configuration = definition
            .configuration
            .into_document()
            .map_err(|_| InputUnavailable)?;
        if configuration.network_control_enabled()
            || configuration.private_engine_access() != "deny"
            || definition
                .live_bindings
                .iter()
                .any(|binding| !binding.source().starts_with('/'))
        {
            return Err(HostDependent);
        }
        if request.source_ref.is_some() && !configuration.workspace_is_remote() {
            return Err(OperationConflict);
        }
        check_admission_quota(&self.state, &request.project_id, definition.project_quota)?;
        let deadline_ms = now_ms
            .checked_add(OPERATION_TIMEOUT_MS)
            .ok_or(OperationConflict)?;
        let operation_id =
            super::controller::operation_id(&digest).map_err(|_| OperationConflict)?;
        let instance = EnvironmentInstanceId::new(format!("runtime-{}", &digest.as_str()[7..39]))
            .map_err(|_| OperationConflict)?;
        let environment_id = Id::new(
            derive_environment_id(request.project_id.as_str(), &instance)
                .map_err(|_| OperationConflict)?,
        )
        .map_err(|_| OperationConflict)?;
        if self.state.environments.contains_key(&environment_id)
            || self.state.runtime_launches.contains_key(&operation_id)
        {
            return Err(OwnershipMismatch);
        }
        let receipt = RuntimeLaunchReceipt {
            contract_version: VERSION.into(),
            operation: RuntimeLaunchOperation::CreateRuntimeEnvironment,
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            idempotency_key: request.idempotency_key.clone(),
            operation_id: operation_id.clone(),
            environment_id,
            definition_revision: request.definition_revision,
            stage: RuntimeLaunchStage::Admitted,
            attempt: 1,
            cancellation_requested: false,
            disposition: RuntimeLaunchDisposition::Reserved,
            retryable: false,
            reason: None,
            session_endpoint: None,
        };
        let mut next = self.state.clone();
        retain_publication_in_state(
            &mut next,
            &request.runtime_id,
            &request.project_id,
            &publication_id,
            AppliedDefinitionOwner::Operation(operation_id.clone()),
        )
        .map_err(|_| InputUnavailable)?;
        next.runtime_launches.insert(
            operation_id,
            RuntimeLaunchRecord {
                request,
                request_digest: digest,
                publication_id,
                environment_instance_id: instance,
                admitted_at_ms: now_ms,
                deadline_ms,
                receipt: receipt.clone(),
            },
        );
        // A failed replacement can have committed. The existing store prevents
        // further stale-memory writes until reopening resolves that uncertainty.
        self.store.save(&next).map_err(|_| RuntimeUnavailable)?;
        self.state = next;
        Ok(receipt)
    }

    /// Metadata-only observation does not load input objects or retain a receipt.
    pub fn runtime_launch_status(
        &self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        request_key: Id,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        for id in [runtime, project, operation, &request_key] {
            Id::new(id.as_str()).map_err(|_| RuntimeLaunchReason::OperationConflict)?;
        }
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| {
                &record.request.runtime_id == runtime && &record.request.project_id == project
            })
            .ok_or(RuntimeLaunchReason::OwnershipMismatch)?;
        let mut receipt = record.receipt.clone();
        receipt.operation = RuntimeLaunchOperation::ObserveOperation;
        receipt.idempotency_key = request_key;
        Ok(receipt)
    }
}

impl RuntimeLaunchRecord {
    pub(super) fn reserves(&self) -> bool {
        self.receipt.disposition != RuntimeLaunchDisposition::Absent
    }
}

fn check_admission_quota(
    state: &DurableControllerState,
    project: &Id,
    quota: RuntimeControllerQuota,
) -> Result<(), RuntimeLaunchReason> {
    let mut total = state.environments.len();
    let mut running = state
        .environments
        .values()
        .filter(|env| env.running)
        .count();
    let mut project_total = state
        .environments
        .values()
        .filter(|env| &env.project_id == project)
        .count();
    let mut project_running = state
        .environments
        .values()
        .filter(|env| &env.project_id == project && env.running)
        .count();
    let pending_projects = state
        .runtime_launches
        .values()
        .filter(|record| record.reserves())
        .filter(|record| {
            !state
                .environments
                .contains_key(&record.receipt.environment_id)
        })
        .map(|record| &record.request.project_id)
        .chain(
            state
                .fresh_pending
                .as_ref()
                .and_then(|key| state.fresh_creations.get(key))
                .map(|creation| &creation.claim.project_id),
        );
    for pending in pending_projects {
        total += 1;
        running += 1;
        if pending == project {
            project_total += 1;
            project_running += 1;
        }
    }
    if total >= state.installation_quota.max_environments as usize
        || running >= state.installation_quota.max_running_environments as usize
        || project_total >= quota.max_environments as usize
        || project_running >= quota.max_running_environments as usize
    {
        Err(RuntimeLaunchReason::QuotaExceeded)
    } else {
        Ok(())
    }
}

pub(super) fn validate_launches(state: &DurableControllerState) -> Result<(), HostControlError> {
    let invalid = || HostControlError::invalid("runtime launch reservation is inconsistent");
    let mut keys = BTreeSet::new();
    let mut sessions = BTreeSet::new();
    let mut environments = BTreeSet::new();
    for (operation, record) in &state.runtime_launches {
        record.request.validate().map_err(|_| invalid())?;
        let receipt = &record.receipt;
        if record.request.runtime_id != state.runtime_id
            || record.request.digest().map_err(|_| invalid())? != record.request_digest
            || super::controller::operation_id(&record.request_digest)? != *operation
            || receipt.operation_id != *operation
            || receipt.runtime_id != record.request.runtime_id
            || receipt.project_id != record.request.project_id
            || receipt.idempotency_key != record.request.idempotency_key
            || receipt.definition_revision != record.request.definition_revision
            || receipt.contract_version != VERSION
            || record.deadline_ms.checked_sub(record.admitted_at_ms) != Some(OPERATION_TIMEOUT_MS)
            || derive_environment_id(
                record.request.project_id.as_str(),
                &record.environment_instance_id,
            )
            .ok()
            .as_deref()
                != Some(receipt.environment_id.as_str())
            || !keys.insert(&record.request.idempotency_key)
            || !sessions.insert(&record.request.session_public_key)
            || !environments.insert(&receipt.environment_id)
            || state.receipts.contains_key(&record.request.idempotency_key)
            || state
                .fresh_receipts
                .contains_key(&record.request.idempotency_key)
            || state.pending.as_ref().is_some_and(|pending| {
                pending.request.idempotency_key == record.request.idempotency_key
            })
            || receipt.stage != RuntimeLaunchStage::Admitted
            || receipt.operation != RuntimeLaunchOperation::CreateRuntimeEnvironment
            || receipt.attempt != 1
            || receipt.cancellation_requested
            || receipt.retryable
            || receipt.disposition != RuntimeLaunchDisposition::Reserved
            || receipt.reason.is_some()
            || receipt.session_endpoint.is_some()
        {
            return Err(invalid());
        }
        super::publication::validate_launch_publication(
            state,
            &record.request.runtime_id,
            &record.request.project_id,
            &record.publication_id,
            receipt.definition_revision,
            operation,
        )?;
    }
    let reservations = state
        .runtime_launches
        .values()
        .filter(|record| record.reserves())
        .count();
    if reservations > MAX_QUEUE
        || state.environments.len() + reservations + usize::from(state.fresh_pending.is_some())
            > state.installation_quota.max_environments as usize
        || state
            .environments
            .values()
            .filter(|env| env.running)
            .count()
            + reservations
            + usize::from(state.fresh_pending.is_some())
            > state.installation_quota.max_running_environments as usize
    {
        return Err(invalid());
    }
    Ok(())
}
