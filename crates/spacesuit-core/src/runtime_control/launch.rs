//! Runtime-owned launch admission. Only the Controller owner mutates this state;
//! provider effects and their checkpoints are separate from public requests.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id, JournalEvent, JournalRecord, TerminalDisposition},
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
/// Native launch without Radio uses private owner admission, not a fake key.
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

/// Private owner admission and the immutable executor input. Public callers
/// must use CreateRuntimeRequest, which cannot choose a retained publication or
/// omit the Hub key. Both admissions use the same reservation and lifecycle.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLaunchRequest {
    pub contract_version: String,
    pub operation: CreateRuntimeOperation,
    pub runtime_id: Id,
    pub project_id: Id,
    pub definition_revision: u64,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<WorkspaceRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publication_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconfigure: Option<RuntimeReconfiguration>,
}

/// Private launch selection for an existing environment. The Controller freezes
/// its current ownership; the caller cannot supply provider resources.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeReconfiguration {
    pub environment_id: Id,
    pub environment_instance_id: EnvironmentInstanceId,
    pub profile_generation: u64,
    pub environment_generation: u64,
    pub force_recreate: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recreate: Option<Box<crate::operations::DestructivePreview>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintenance: Option<RuntimeMaintenance>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeMaintenance {
    RefreshAuthentication,
    UpdateCodex,
    SyncGenerated,
}

impl RuntimeReconfiguration {
    pub fn maintenance_only(&self) -> bool {
        self.maintenance.is_some()
    }
}

impl From<CreateRuntimeRequest> for RuntimeLaunchRequest {
    fn from(request: CreateRuntimeRequest) -> Self {
        Self {
            contract_version: request.contract_version,
            operation: request.operation,
            runtime_id: request.runtime_id,
            project_id: request.project_id,
            definition_revision: request.definition_revision,
            idempotency_key: request.idempotency_key,
            source_ref: request.source_ref,
            session_public_key: Some(request.session_public_key),
            publication_id: None,
            reconfigure: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeOperationKind {
    ObserveOperation,
    CancelRuntimeEnvironment,
    RetryRuntimeEnvironment,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeOperationRequest {
    pub contract_version: String,
    pub operation: RuntimeOperationKind,
    pub runtime_id: Id,
    pub project_id: Id,
    pub operation_id: Id,
    pub idempotency_key: Id,
}

/// Private retry input selection. It changes neither the original request
/// identity nor the environment selected by that request.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLaunchInputSelection {
    pub publication_id: Id,
    pub definition_revision: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLaunchRetryRequest {
    pub request: RuntimeOperationRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<RuntimeLaunchInputSelection>,
}

impl RuntimeLaunchRetryRequest {
    pub fn validate(&self) -> Result<(), RuntimeLaunchReason> {
        self.request.validate()?;
        if self.request.operation != RuntimeOperationKind::RetryRuntimeEnvironment
            || self.inputs.as_ref().is_some_and(|inputs| {
                Id::new(inputs.publication_id.as_str()).is_err()
                    || !(1..=9_007_199_254_740_991).contains(&inputs.definition_revision)
            })
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        Ok(())
    }
}

impl RuntimeOperationRequest {
    pub fn validate(&self) -> Result<(), RuntimeLaunchReason> {
        if self.contract_version != VERSION {
            return Err(RuntimeLaunchReason::UnsupportedVersion);
        }
        for id in [
            &self.runtime_id,
            &self.project_id,
            &self.operation_id,
            &self.idempotency_key,
        ] {
            Id::new(id.as_str()).map_err(|_| RuntimeLaunchReason::OperationConflict)?;
        }
        Ok(())
    }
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
    UnsupportedVersion,
    RuntimeUnavailable,
    FailedRetained,
    Uncertain,
}

impl From<HostControlError> for RuntimeLaunchReason {
    fn from(error: HostControlError) -> Self {
        use crate::host_control::{ErrorCategory, HostControlErrorCode};
        match error.code {
            HostControlErrorCode::PartialState => Self::Uncertain,
            HostControlErrorCode::ProviderContractMismatch => Self::OwnershipMismatch,
            HostControlErrorCode::BackendFailure
                if error.category == ErrorCategory::Prerequisite =>
            {
                Self::HostDependent
            }
            _ => Self::RuntimeUnavailable,
        }
    }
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
    pub user: String,
    pub environment_generation: u64,
    pub app_server_instance_id: Id,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub codex_release: String,
    pub codex_runtime_digest: Digest,
    pub architecture: crate::operations::TargetArchitecture,
}

impl RuntimeSessionEndpoint {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.port == 0
            || !valid_key(&self.host_public_key)
            || self.user.is_empty()
            || self.user.len() > 64
            || !self
                .user
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || !(1..=9_007_199_254_740_991).contains(&self.environment_generation)
            || !(1..=9_007_199_254_740_991).contains(&self.app_server_process_generation)
            || self.codex_release.is_empty()
            || self.codex_release.len() > 128
            || self.codex_release.chars().any(char::is_control)
        {
            return Err(HostControlError::invalid(
                "runtime session endpoint is invalid",
            ));
        }
        for id in [
            &self.container_id,
            &self.network_id,
            &self.app_server_instance_id,
        ] {
            Id::new(id.as_str())?;
        }
        Ok(())
    }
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
    pub attempt: u32,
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

impl RuntimeLaunchReceipt {
    pub fn validate_for_creation(
        &self,
        request: &RuntimeLaunchRequest,
    ) -> Result<(), HostControlError> {
        let invalid = || HostControlError::invalid("runtime receipt does not match creation");
        request.validate().map_err(|_| invalid())?;
        self.validate_for_session(request.session_public_key.is_some())?;
        // A retry may select fresh inputs after confirmed absence. The original
        // creation key still identifies the same operation and environment.
        let revision_matches =
            self.attempt > 1 || self.definition_revision == request.definition_revision;
        if self.operation != RuntimeLaunchOperation::CreateRuntimeEnvironment
            || self.runtime_id != request.runtime_id
            || self.project_id != request.project_id
            || self.idempotency_key != request.idempotency_key
            || self.operation_id != request.operation_id().map_err(|_| invalid())?
            || !revision_matches
            || request
                .reconfigure
                .as_ref()
                .is_some_and(|target| self.environment_id != target.environment_id)
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn validate_for_operation(
        &self,
        request: &RuntimeOperationRequest,
        has_session: bool,
    ) -> Result<(), HostControlError> {
        let invalid = || HostControlError::invalid("runtime receipt does not match operation");
        request.validate().map_err(|_| invalid())?;
        self.validate_for_session(has_session)?;
        let operation = match request.operation {
            RuntimeOperationKind::ObserveOperation => RuntimeLaunchOperation::ObserveOperation,
            RuntimeOperationKind::CancelRuntimeEnvironment => {
                RuntimeLaunchOperation::CancelRuntimeEnvironment
            }
            RuntimeOperationKind::RetryRuntimeEnvironment => {
                RuntimeLaunchOperation::RetryRuntimeEnvironment
            }
        };
        if self.operation != operation
            || self.runtime_id != request.runtime_id
            || self.project_id != request.project_id
            || self.operation_id != request.operation_id
            || self.idempotency_key != request.idempotency_key
        {
            return Err(invalid());
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        self.validate_for_session(true)
    }

    /// Private clients bind this choice to their admitted request. Public
    /// receipts always require the Hub endpoint through validate().
    pub fn validate_for_session(&self, has_session: bool) -> Result<(), HostControlError> {
        use RuntimeLaunchStage::*;
        let invalid = || HostControlError::invalid("runtime launch receipt is invalid");
        for id in [
            &self.runtime_id,
            &self.project_id,
            &self.idempotency_key,
            &self.operation_id,
            &self.environment_id,
        ] {
            Id::new(id.as_str()).map_err(|_| invalid())?;
        }
        let failed = matches!(self.stage, FailedNoEffect | FailedRetained | Uncertain);
        let disposition = match self.stage {
            Admitted | InputsReady => RuntimeLaunchDisposition::Reserved,
            ResourcesReady | ServicesReady | Completed | FailedRetained => {
                RuntimeLaunchDisposition::Retained
            }
            FailedNoEffect => RuntimeLaunchDisposition::Absent,
            Uncertain => RuntimeLaunchDisposition::Uncertain,
        };
        if self.contract_version != VERSION
            || !(1..=9_007_199_254_740_991).contains(&self.definition_revision)
            || self.attempt == 0
            || self.disposition != disposition
            || self.reason.is_some() != failed
            || (self.retryable && !failed)
            || (has_session
                && matches!(self.stage, ServicesReady | Completed)
                && self.session_endpoint.is_none())
            || (!has_session && self.session_endpoint.is_some())
            || (matches!(
                self.stage,
                Admitted | InputsReady | ResourcesReady | FailedNoEffect
            ) && self.session_endpoint.is_some())
            || self
                .session_endpoint
                .as_ref()
                .is_some_and(|endpoint| endpoint.validate().is_err())
            || serde_json::to_vec(self).map_or(true, |bytes| bytes.len() > 64 * 1024)
        {
            return Err(invalid());
        }
        Ok(())
    }
}

impl CreateRuntimeRequest {
    pub fn validate(&self) -> Result<(), RuntimeLaunchReason> {
        RuntimeLaunchRequest::from(self.clone()).validate()
    }
}

impl RuntimeLaunchRequest {
    pub fn validate(&self) -> Result<(), RuntimeLaunchReason> {
        if self.contract_version != VERSION {
            return Err(RuntimeLaunchReason::UnsupportedVersion);
        }
        for id in [&self.runtime_id, &self.project_id, &self.idempotency_key] {
            Id::new(id.as_str()).map_err(|_| RuntimeLaunchReason::OperationConflict)?;
        }
        if !(1..=9_007_199_254_740_991).contains(&self.definition_revision)
            || self
                .session_public_key
                .as_deref()
                .is_some_and(|key| !valid_key(key))
            || self
                .publication_id
                .as_ref()
                .is_some_and(|id| Id::new(id.as_str()).is_err())
            || self
                .source_ref
                .as_ref()
                .is_some_and(|source| source.validate().is_err())
            || self.reconfigure.as_ref().is_some_and(|target| {
                target.profile_generation == 0
                    || target.environment_generation == 0
                    || self.publication_id.is_none()
                    || self.source_ref.is_some()
                    || (target.maintenance_only() && target.force_recreate)
                    || target.recreate.as_ref().is_some_and(|preview| {
                        target.maintenance_only()
                            || target.force_recreate
                            || preview.operation
                                != crate::operations::DestructiveOperation::Recreate
                            || preview.scope
                                != (crate::operations::OperationScope::Environment {
                                    project_id: self.project_id.clone(),
                                    environment_id: target.environment_id.clone(),
                                })
                    })
                    || derive_environment_id(
                        self.project_id.as_str(),
                        &target.environment_instance_id,
                    )
                    .ok()
                    .as_deref()
                        != Some(target.environment_id.as_str())
            })
            || serde_json::to_vec(self).map_or(true, |bytes| bytes.len() > 16 * 1024)
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        Ok(())
    }

    /// Stable logical identity selected by this launch, shared with native
    /// locators when requesting a later reconfiguration of the same environment.
    pub fn environment_instance_id(&self) -> Result<EnvironmentInstanceId, RuntimeLaunchReason> {
        self.validate()?;
        if let Some(target) = &self.reconfigure {
            return Ok(target.environment_instance_id.clone());
        }
        let digest = self.digest()?;
        EnvironmentInstanceId::new(format!("runtime-{}", &digest.as_str()[7..39]))
            .map_err(|_| RuntimeLaunchReason::OperationConflict)
    }

    pub fn operation_id(&self) -> Result<Id, RuntimeLaunchReason> {
        super::controller::operation_id(&self.digest()?)
            .map_err(|_| RuntimeLaunchReason::OperationConflict)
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

/// Private checkpoint binding to state already committed by the backend owner.
/// Actual provider handles remain in the existing provider store.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeLaunchCheckpoint {
    pub stage: RuntimeLaunchStage,
    pub backend_state_digest: Digest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_endpoint: Option<RuntimeSessionEndpoint>,
}

impl RuntimeLaunchCheckpoint {
    fn validate(&self, has_session: bool) -> Result<(), RuntimeLaunchReason> {
        use RuntimeLaunchStage::*;
        let endpoint_required = has_session && matches!(self.stage, ServicesReady | Completed);
        if !matches!(
            self.stage,
            InputsReady | ResourcesReady | ServicesReady | Completed
        ) || endpoint_required != self.session_endpoint.is_some()
            || self.session_endpoint.as_ref().is_some_and(|endpoint| {
                endpoint.port == 0
                    || !valid_key(&endpoint.host_public_key)
                    || Id::new(endpoint.container_id.as_str()).is_err()
                    || Id::new(endpoint.network_id.as_str()).is_err()
            })
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        Ok(())
    }
}

/// One execution snapshot selected by the state owner. This is not a public
/// request or a store handle. The server dispatches at most one at a time.
#[derive(Debug)]
pub struct RuntimeLaunchExecution {
    pub request: RuntimeLaunchRequest,
    pub receipt: RuntimeLaunchReceipt,
    pub environment_instance_id: EnvironmentInstanceId,
    pub deadline_ms: u64,
    pub checkpoint: Option<RuntimeLaunchCheckpoint>,
    pub effects_started: bool,
    pub removal_requested: bool,
    pub prior_environment: Option<super::RuntimeEnvironmentRecord>,
    pub inputs: super::PreparedProjectInputReader,
    pub journal: Vec<JournalRecord>,
    effect_attempt: u32,
}

/// One accepted creation, kept in the existing protected Controller state.
/// The publication reference, request and allocation are saved atomically.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RuntimeLaunchRecord {
    pub request: RuntimeLaunchRequest,
    pub request_digest: Digest,
    pub publication_id: Id,
    pub environment_instance_id: EnvironmentInstanceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prior_environment: Option<super::RuntimeEnvironmentRecord>,
    pub admitted_at_ms: u64,
    pub deadline_ms: u64,
    pub receipt: RuntimeLaunchReceipt,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<RuntimeLaunchCheckpoint>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub effects_started: bool,
    /// Cancellation keys share the existing bounded receipt budget. Their
    /// runtime/project/creation identity is the immutable parent request.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub cancellation_keys: BTreeSet<Id>,
    /// Whole-environment removal of an unfinished launch uses the same worker
    /// after cancellation has fenced and joined its creation attempt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removal_key: Option<Id>,
    /// Only the owner commits this after the worker has stopped and inspected
    /// possible effects. A request by itself never proves resource absence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancellation_observation: Option<RuntimeLaunchDisposition>,
    /// Retained work keeps its provider identities and completed journal steps
    /// across explicit retries. Only a retry with no effects starts a new set.
    #[serde(default = "first_attempt")]
    pub effect_attempt: u32,
    /// Immutable retry acknowledgements share the existing bounded receipt budget.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub retry_receipts: BTreeMap<Id, RuntimeLaunchRetryReceipt>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct RuntimeLaunchRetryReceipt {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inputs: Option<RuntimeLaunchInputSelection>,
    receipt: RuntimeLaunchReceipt,
}

fn first_attempt() -> u32 {
    1
}

impl RuntimeController {
    /// Owner observation used after a worker joins. Even pre-effect cancellation
    /// may have become terminal while the worker was awaiting acknowledgement.
    pub fn runtime_launch_cancellation_requested(
        &self,
        operation: &Id,
        attempt: u32,
    ) -> Result<bool, RuntimeLaunchReason> {
        self.state
            .runtime_launches
            .get(operation)
            .filter(|record| record.receipt.attempt == attempt)
            .map(|record| record.receipt.cancellation_requested)
            .ok_or(RuntimeLaunchReason::OperationConflict)
    }

    /// Select the oldest unfinished creation. Dispatch remains serialized by
    /// the server; selecting a snapshot neither reads payloads nor starts work.
    pub fn next_runtime_launch_execution(
        &self,
    ) -> Result<Option<RuntimeLaunchExecution>, RuntimeLaunchReason> {
        if self.state.pending.is_some() || self.state.fresh_pending.is_some() {
            return Ok(None);
        }
        self.state
            .runtime_launches
            .values()
            .filter(|record| record.requires_executor())
            .min_by_key(|record| (record.admitted_at_ms, &record.receipt.operation_id))
            .map(|record| self.runtime_launch_execution(&record.receipt.operation_id))
            .transpose()
    }

    pub fn runtime_launch_execution(
        &self,
        operation: &Id,
    ) -> Result<RuntimeLaunchExecution, RuntimeLaunchReason> {
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.requires_executor())
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        let prefix = effect_prefix(operation, record.effect_attempt);
        let mut request = record.request.clone();
        request.definition_revision = record.receipt.definition_revision;
        if request.publication_id.is_some() {
            request.publication_id = Some(record.publication_id.clone());
        }
        Ok(RuntimeLaunchExecution {
            request,
            receipt: record.receipt.clone(),
            environment_instance_id: record.environment_instance_id.clone(),
            deadline_ms: record.deadline_ms,
            checkpoint: record.checkpoint.clone(),
            effects_started: record.effects_started,
            removal_requested: record.removal_key.is_some(),
            prior_environment: record.prior_environment.clone(),
            inputs: self.runtime_launch_input_reader(operation)?,
            journal: self
                .store
                .journal_records()
                .iter()
                .filter(|record| event_operation(&record.event).as_str().starts_with(&prefix))
                .cloned()
                .collect(),
            effect_attempt: record.effect_attempt,
        })
    }

    /// Owner-only acknowledgement of one execution event. Deadlines and cancel
    /// fence new effects; observations of an already admitted effect still save.
    /// The provider never receives a writable Controller store.
    pub fn append_runtime_launch_event(
        &mut self,
        operation: &Id,
        attempt: u32,
        event: JournalEvent,
        now_ms: u64,
    ) -> Result<JournalRecord, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.receipt.attempt == attempt && record.requires_executor())
            .ok_or(OperationConflict)?;
        let effect = event_operation(&event);
        if !effect
            .as_str()
            .starts_with(&effect_prefix(operation, record.effect_attempt))
            || Id::new(effect.as_str()).is_err()
            || matches!(event, JournalEvent::AdmissionNonceConsumed { .. })
        {
            return Err(OwnershipMismatch);
        }
        let prior = self
            .store
            .journal_records()
            .iter()
            .rev()
            .find(|record| event_operation(&record.event) == effect);
        if let JournalEvent::Intent {
            idempotency_key,
            intent_digest,
            ..
        } = &event
        {
            let removal_effect = record.removal_key.is_some()
                && [
                    "remove-incomplete",
                    "remove-incomplete-stop",
                    "remove-incomplete-remove",
                ]
                .iter()
                .any(|step| {
                    effect.as_str()
                        == format!("{}{step}", effect_prefix(operation, record.effect_attempt))
                });
            if record.receipt.cancellation_requested && !removal_effect {
                return Err(OperationConflict);
            }
            if now_ms >= record.deadline_ms {
                return Err(RuntimeUnavailable);
            }
            // The single executor orders effects. Recovery can need an owned
            // stop before settling an earlier uncertain update; an unresolved
            // journal entry must not prohibit recording that recovery action.
            if Id::new(idempotency_key.as_str()).is_err()
                || !idempotency_key.as_str().starts_with(&effect_prefix(operation, record.effect_attempt))
                || self.store.journal_records().iter().any(|record| {
                    matches!(&record.event, JournalEvent::Intent {
                        operation_id, idempotency_key: recorded_key, intent_digest: recorded_digest,
                    } if (operation_id == effect && (recorded_key != idempotency_key || recorded_digest != intent_digest))
                        || (recorded_key == idempotency_key && operation_id != effect))
                })
            {
                return Err(OperationConflict);
            }
        } else {
            let allowed = matches!(
                (&event, prior.map(|record| &record.event)),
                (
                    JournalEvent::ProviderObserved { .. },
                    Some(
                        JournalEvent::Intent { .. }
                            | JournalEvent::ProviderObserved { .. }
                            | JournalEvent::Terminal {
                                disposition: TerminalDisposition::Partial,
                                ..
                            }
                    )
                ) | (
                    JournalEvent::Terminal { .. },
                    Some(
                        JournalEvent::Intent { .. }
                            | JournalEvent::ProviderObserved { .. }
                            | JournalEvent::Terminal {
                                disposition: TerminalDisposition::Partial,
                                ..
                            }
                    ),
                )
            );
            if prior.is_some_and(|record| record.event == event) {
                return Ok(prior.expect("matching prior event").clone());
            }
            if !allowed {
                return Err(OperationConflict);
            }
        }
        if matches!(event, JournalEvent::Intent { .. }) && !record.effects_started {
            let mut next = self.state.clone();
            next.runtime_launches
                .get_mut(operation)
                .expect("launch selected")
                .effects_started = true;
            self.store.save(&next).map_err(|_| RuntimeUnavailable)?;
            self.state = next;
        }
        self.store
            .append_record(event)
            .map_err(|_| RuntimeUnavailable)
    }

    /// The backend owner first persists the exact source/resources/service data
    /// identified by this digest. Advancing this small record is the final step;
    /// a crash between stores reconciles the backend checkpoint on reopening.
    pub fn checkpoint_runtime_launch(
        &mut self,
        operation: &Id,
        attempt: u32,
        checkpoint: RuntimeLaunchCheckpoint,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.validate_runtime_launch_checkpoint(operation, attempt, &checkpoint, now_ms)?;
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .expect("validated launch");
        if record.checkpoint.as_ref() == Some(&checkpoint) {
            return Ok(record.receipt.clone());
        }
        let mut next = self.state.clone();
        let next_record = next
            .runtime_launches
            .get_mut(operation)
            .expect("launch selected");
        next_record.receipt.stage = checkpoint.stage;
        next_record.receipt.disposition = if matches!(
            checkpoint.stage,
            RuntimeLaunchStage::ResourcesReady
                | RuntimeLaunchStage::ServicesReady
                | RuntimeLaunchStage::Completed
        ) {
            RuntimeLaunchDisposition::Retained
        } else {
            RuntimeLaunchDisposition::Reserved
        };
        next_record.receipt.session_endpoint = checkpoint.session_endpoint.clone();
        next_record.checkpoint = Some(checkpoint);
        let receipt = next_record.receipt.clone();
        if receipt.stage == RuntimeLaunchStage::Completed {
            if record
                .request
                .reconfigure
                .as_ref()
                .is_some_and(RuntimeReconfiguration::maintenance_only)
            {
                // Service maintenance consumes its inputs without changing
                // the environment's applied project definition or remote template.
                super::publication::release_launch_operation_publication(
                    &mut next,
                    &record.publication_id,
                    operation,
                )
                .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
            } else {
                super::publication::handoff_launch_publication(
                    &mut next,
                    &record.publication_id,
                    operation,
                    &receipt.environment_id,
                )
                .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
            }
        }
        self.store
            .save(&next)
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.state = next;
        Ok(receipt)
    }

    /// Validate before the backend owner saves its half of a checkpoint. This
    /// performs no provider or payload I/O and cannot advance Controller state.
    pub fn validate_runtime_launch_checkpoint(
        &self,
        operation: &Id,
        attempt: u32,
        checkpoint: &RuntimeLaunchCheckpoint,
        now_ms: u64,
    ) -> Result<(), RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        use RuntimeLaunchStage::*;
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.receipt.attempt == attempt)
            .ok_or(OperationConflict)?;
        checkpoint.validate(record.request.session_public_key.is_some())?;
        if record.checkpoint.as_ref() == Some(checkpoint) {
            return Ok(());
        }
        if record.receipt.cancellation_requested
            || !self.unsettled_launch_effects(operation).is_empty()
            || !matches!(
                (record.receipt.stage, checkpoint.stage),
                (Admitted, InputsReady)
                    | (InputsReady, ResourcesReady)
                    | (ResourcesReady, ResourcesReady)
                    | (ResourcesReady, ServicesReady)
                    | (ServicesReady, Completed)
            )
            // New resources require a recorded provider effect. Retained
            // maintenance can observe an already-owned resource unchanged.
            || (checkpoint.stage != InputsReady
                && !record.effects_started
                && record.prior_environment.is_none())
        {
            return Err(OperationConflict);
        }
        if checkpoint.stage == Completed {
            if now_ms >= record.deadline_ms {
                return Err(RuntimeUnavailable);
            }
            if record.receipt.session_endpoint != checkpoint.session_endpoint
                || self
                    .state
                    .environments
                    .get(&record.receipt.environment_id)
                    .is_none_or(|environment| {
                        environment.project_id != record.request.project_id
                            || !environment.running
                            || environment.ownership.owner_id != record.request.project_id
                            || environment.ownership.creation_nonce
                                != record
                                    .prior_environment
                                    .as_ref()
                                    .map_or(operation, |prior| &prior.ownership.creation_nonce)
                                    .clone()
                            || checkpoint
                                .session_endpoint
                                .as_ref()
                                .is_some_and(|endpoint| {
                                    environment.ownership.resource_id != endpoint.container_id
                                })
                    })
            {
                return Err(OwnershipMismatch);
            }
        }
        Ok(())
    }

    fn unsettled_launch_effects(&self, operation: &Id) -> Vec<&Id> {
        let prefix = effect_prefix(
            operation,
            self.state.runtime_launches[operation].effect_attempt,
        );
        let mut latest = BTreeMap::new();
        for record in self.store.journal_records() {
            let effect = event_operation(&record.event);
            if effect.as_str().starts_with(&prefix) {
                latest.insert(effect, &record.event);
            }
        }
        latest
            .into_iter()
            .filter_map(|(id, event)| {
                (!matches!(event, JournalEvent::Terminal { .. })).then_some(id)
            })
            .collect()
    }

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
        request.validate()?;
        self.admit_native_runtime_launch(request.into(), now_ms)
    }

    /// Private owner entry point, unavailable to the public control transport.
    pub fn admit_native_runtime_launch(
        &mut self,
        request: RuntimeLaunchRequest,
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
        let prior_environment = if let Some(target) = &request.reconfigure {
            let prior = self
                .state
                .environments
                .get(&target.environment_id)
                .filter(|prior| {
                    prior.project_id == request.project_id
                        && prior.runtime_id == request.runtime_id
                        && prior.profile_generation == target.profile_generation
                        && prior.environment_generation == target.environment_generation
                })
                .ok_or(OwnershipMismatch)?;
            if !self.runtime_manages_environment(&target.environment_id)
                || self.state.pending.is_some()
                || self.state.runtime_launches.values().any(|record| {
                    record.receipt.environment_id == target.environment_id && record.reserves()
                })
                || prior.environment_generation.checked_add(1).is_none()
                || prior.profile_generation.checked_add(1).is_none()
            {
                return Err(OperationConflict);
            }
            Some(prior.clone())
        } else {
            None
        };
        if key_used(&self.state, &request.idempotency_key)
            || self.state.runtime_launches.values().any(|record| {
                request.session_public_key.is_some()
                    && record.request.session_public_key == request.session_public_key
                    && prior_environment
                        .as_ref()
                        .is_none_or(|prior| prior.environment_id != record.receipt.environment_id)
            })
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
        let publication_id = if let Some(publication) = &request.publication_id {
            super::publication::validate_launch_selection(
                &self.state,
                &request.runtime_id,
                &request.project_id,
                publication,
                request.definition_revision,
            )
            .map_err(|_| DefinitionConflict)?;
            publication.clone()
        } else {
            let selected = self
                .state
                .projects
                .get(&request.project_id)
                .ok_or(ProjectUnregistered)?;
            if selected.revision != request.definition_revision {
                return Err(DefinitionConflict);
            }
            selected.publication_id.clone()
        };
        let definition = self
            .load_launch_definition(&request.runtime_id, &request.project_id, &publication_id)
            .map_err(|_| InputUnavailable)?;
        if definition.maintenance.is_some()
            && definition.maintenance
                != request
                    .reconfigure
                    .as_ref()
                    .and_then(|target| target.maintenance)
        {
            return Err(OperationConflict);
        }
        let configuration = definition
            .configuration
            .into_document()
            .map_err(|_| InputUnavailable)?;
        if super::runtime_inputs_require_native_owner(&configuration, &definition.live_bindings) {
            return Err(HostDependent);
        }
        if let Some(target) = request
            .reconfigure
            .as_ref()
            .filter(|target| target.recreate.is_some())
        {
            let applied = self
                .applied_environment_definition(&target.environment_id)
                .map_err(|_| InputUnavailable)?
                .configuration
                .into_document()
                .map_err(|_| InputUnavailable)?;
            if configuration.configuration_digest() != applied.configuration_digest() {
                return Err(DefinitionConflict);
            }
        }
        if request.source_ref.is_some() && !configuration.workspace_is_remote() {
            return Err(OperationConflict);
        }
        check_admission_quota(
            &self.state,
            &request.project_id,
            definition.project_quota,
            prior_environment
                .as_ref()
                .map(|prior| &prior.environment_id),
        )?;
        let deadline_ms = now_ms
            .checked_add(OPERATION_TIMEOUT_MS)
            .ok_or(OperationConflict)?;
        let operation_id = request.operation_id()?;
        let instance = request.environment_instance_id()?;
        let environment_id = Id::new(
            derive_environment_id(request.project_id.as_str(), &instance)
                .map_err(|_| OperationConflict)?,
        )
        .map_err(|_| OperationConflict)?;
        if (prior_environment.is_none() && self.state.environments.contains_key(&environment_id))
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
                prior_environment,
                admitted_at_ms: now_ms,
                deadline_ms,
                receipt: receipt.clone(),
                checkpoint: None,
                effects_started: false,
                cancellation_keys: BTreeSet::new(),
                removal_key: None,
                cancellation_observation: None,
                effect_attempt: 1,
                retry_receipts: BTreeMap::new(),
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
        if self
            .state
            .runtime_launches
            .get(operation)
            .is_none_or(|record| record.request.session_public_key.is_none())
        {
            return Err(RuntimeLaunchReason::OwnershipMismatch);
        }
        self.native_runtime_launch_status(runtime, project, operation, request_key)
    }

    pub fn native_runtime_launch_status(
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

    /// Retry is explicit, scoped and metadata-only. It never allocates another
    /// environment or changes the original creation request used for replay.
    pub fn retry_runtime_launch(
        &mut self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        request_key: Id,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.runtime_launch_status(runtime, project, operation, request_key.clone())?;
        self.retry_native_runtime_launch(
            &RuntimeLaunchRetryRequest {
                request: RuntimeOperationRequest {
                    contract_version: VERSION.into(),
                    operation: RuntimeOperationKind::RetryRuntimeEnvironment,
                    runtime_id: runtime.clone(),
                    project_id: project.clone(),
                    operation_id: operation.clone(),
                    idempotency_key: request_key,
                },
                inputs: None,
            },
            now_ms,
        )
    }

    pub fn retry_native_runtime_launch(
        &mut self,
        retry: &RuntimeLaunchRetryRequest,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        retry.validate()?;
        let request = &retry.request;
        let (runtime, project, operation) = (
            &request.runtime_id,
            &request.project_id,
            &request.operation_id,
        );
        let request_key = request.idempotency_key.clone();
        self.native_runtime_launch_status(runtime, project, operation, request_key.clone())?;
        let record = &self.state.runtime_launches[operation];
        if let Some(saved) = record.retry_receipts.get(&request_key) {
            return if saved.inputs == retry.inputs {
                Ok(saved.receipt.clone())
            } else {
                Err(OperationConflict)
            };
        }
        if !record.can_retry() || (record.reserves() && retry.inputs.is_some()) {
            return Err(OperationConflict);
        }
        if now_ms < record.admitted_at_ms {
            return Err(RuntimeUnavailable);
        }
        self.validate_launch_request_key(&request_key)?;

        let mut publication = record.publication_id.clone();
        let mut revision = record.receipt.definition_revision;
        if !record.reserves() {
            // Confirmed absence allows fresh input selection. Until absence is
            // established, retained effects keep their original input authority.
            if let Some(inputs) = &retry.inputs {
                super::publication::validate_launch_selection(
                    &self.state,
                    runtime,
                    project,
                    &inputs.publication_id,
                    inputs.definition_revision,
                )
                .map_err(|_| DefinitionConflict)?;
                publication = inputs.publication_id.clone();
                revision = inputs.definition_revision;
            } else if record.request.publication_id.is_none() {
                let latest = self
                    .state
                    .projects
                    .get(project)
                    .ok_or(ProjectUnregistered)?;
                publication = latest.publication_id.clone();
                revision = latest.revision;
            }
            let definition = self
                .load_launch_definition(runtime, project, &publication)
                .map_err(|_| InputUnavailable)?;
            if definition.maintenance.is_some()
                && definition.maintenance
                    != record
                        .request
                        .reconfigure
                        .as_ref()
                        .and_then(|target| target.maintenance)
            {
                return Err(OperationConflict);
            }
            let configuration = definition
                .configuration
                .into_document()
                .map_err(|_| InputUnavailable)?;
            if super::runtime_inputs_require_native_owner(&configuration, &definition.live_bindings)
            {
                return Err(HostDependent);
            }
            if record.request.source_ref.is_some() && !configuration.workspace_is_remote() {
                return Err(OperationConflict);
            }
            check_admission_quota(
                &self.state,
                project,
                definition.project_quota,
                record
                    .prior_environment
                    .as_ref()
                    .map(|prior| &prior.environment_id),
            )?;
            if self
                .state
                .runtime_launches
                .values()
                .filter(|record| record.reserves())
                .count()
                >= MAX_QUEUE
            {
                return Err(QuotaExceeded);
            }
        }

        let mut next = self.state.clone();
        let retried = next
            .runtime_launches
            .get_mut(operation)
            .expect("selected launch");
        retried.receipt.attempt = retried
            .receipt
            .attempt
            .checked_add(1)
            .ok_or(OperationConflict)?;
        retried.admitted_at_ms = now_ms;
        retried.deadline_ms = now_ms
            .checked_add(OPERATION_TIMEOUT_MS)
            .ok_or(OperationConflict)?;
        if !record.reserves() {
            retried.effect_attempt = retried.receipt.attempt;
            retried.effects_started = false;
            retried.checkpoint = None;
            retried.receipt.session_endpoint = None;
        }
        retried.publication_id = publication.clone();
        retried.receipt.definition_revision = revision;
        retried.receipt.stage = retried
            .checkpoint
            .as_ref()
            .map_or(RuntimeLaunchStage::Admitted, |checkpoint| checkpoint.stage);
        retried.receipt.disposition = if matches!(
            retried.receipt.stage,
            RuntimeLaunchStage::ResourcesReady | RuntimeLaunchStage::ServicesReady
        ) {
            RuntimeLaunchDisposition::Retained
        } else {
            RuntimeLaunchDisposition::Reserved
        };
        retried.receipt.reason = None;
        retried.receipt.retryable = false;
        retried.receipt.cancellation_requested = false;
        retried.cancellation_observation = None;
        let mut receipt = retried.receipt.clone();
        receipt.operation = RuntimeLaunchOperation::RetryRuntimeEnvironment;
        receipt.idempotency_key = request_key.clone();
        retried.retry_receipts.insert(
            request_key,
            RuntimeLaunchRetryReceipt {
                inputs: retry.inputs.clone(),
                receipt: receipt.clone(),
            },
        );
        retain_publication_in_state(
            &mut next,
            runtime,
            project,
            &publication,
            AppliedDefinitionOwner::Operation(operation.clone()),
        )
        .map_err(|_| InputUnavailable)?;
        // Commit the attempt and its deadline together. Replaying this request
        // returns its acknowledgement above without extending execution time.
        self.store.save(&next).map_err(|_| RuntimeUnavailable)?;
        self.state = next;
        Ok(receipt)
    }

    fn validate_launch_request_key(&self, key: &Id) -> Result<(), RuntimeLaunchReason> {
        if key_used(&self.state, key)
            || super::publication::publication_key_used(&self.state, key)
            || self.state.receipts.contains_key(key)
            || self.state.fresh_receipts.contains_key(key)
            || self.state.fresh_creations.contains_key(key)
            || self
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| &pending.request.idempotency_key == key)
        {
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        if !self.state.has_capacity_for_receipt(key) {
            return Err(RuntimeLaunchReason::QuotaExceeded);
        }
        Ok(())
    }

    /// Public cancellation has the same scope as public observation. The
    /// private owner entry point additionally supports creations without Hub.
    pub fn cancel_runtime_launch(
        &mut self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        request_key: Id,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        self.runtime_launch_status(runtime, project, operation, request_key.clone())?;
        self.cancel_native_runtime_launch(runtime, project, operation, request_key)
    }

    /// A durable cancellation fences the next provider intent. Already admitted
    /// effects may still report their observations. The caller must stop/join
    /// that worker before committing the final resource observation below.
    pub fn cancel_native_runtime_launch(
        &mut self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        request_key: Id,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        self.native_runtime_launch_status(runtime, project, operation, request_key.clone())?;
        let record = &self.state.runtime_launches[operation];
        if record.removal_key.as_ref() == Some(&request_key) {
            return Err(OperationConflict);
        }
        if record.cancellation_keys.contains(&request_key) {
            return Ok(record.cancellation_receipt(request_key));
        }
        self.validate_launch_request_key(&request_key)?;
        let mut next = self.state.clone();
        let cancelled = next
            .runtime_launches
            .get_mut(operation)
            .expect("selected launch");
        cancelled.cancellation_keys.insert(request_key.clone());
        // Completed launch cancellation never stops or deletes the environment.
        if cancelled.receipt.stage != RuntimeLaunchStage::Completed {
            cancelled.receipt.cancellation_requested = true;
            cancelled.receipt.retryable = false;
        }
        if cancelled.receipt.cancellation_requested && !cancelled.effects_started {
            let release = cancelled.reserves();
            cancelled.receipt.stage = RuntimeLaunchStage::FailedNoEffect;
            cancelled.receipt.disposition = RuntimeLaunchDisposition::Absent;
            cancelled.receipt.reason = Some(OperationConflict);
            cancelled.cancellation_observation = Some(RuntimeLaunchDisposition::Absent);
            cancelled.receipt.retryable = cancelled.can_retry();
            let publication = cancelled.publication_id.clone();
            if release {
                super::publication::release_launch_operation_publication(
                    &mut next,
                    &publication,
                    operation,
                )
                .map_err(|_| InputUnavailable)?;
            }
        }
        // Input collection is already durable in the publication state. Do not
        // perform payload-directory I/O on the cancellation acknowledgement.
        self.store.save(&next).map_err(|_| RuntimeUnavailable)?;
        self.state = next;
        Ok(self.state.runtime_launches[operation].cancellation_receipt(request_key))
    }

    /// Owner-only settlement after the executor has stopped. Absent means an
    /// authoritative read proved every possible owned resource absent; failed
    /// inspection is Uncertain. Retained requires the exact saved resource set.
    pub fn settle_runtime_launch_cancellation(
        &mut self,
        operation: &Id,
        attempt: u32,
        observed: RuntimeLaunchDisposition,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        use RuntimeLaunchDisposition::*;
        use RuntimeLaunchReason::OperationConflict;
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| {
                record.receipt.attempt == attempt && record.receipt.cancellation_requested
            })
            .ok_or(OperationConflict)?;
        if observed == Reserved {
            return Err(OperationConflict);
        }
        if let Some(prior) = record.cancellation_observation {
            return if prior == observed {
                Ok(record.receipt.clone())
            } else {
                Err(OperationConflict)
            };
        }
        if observed == Retained
            && record.checkpoint.as_ref().is_none_or(|checkpoint| {
                !matches!(
                    checkpoint.stage,
                    RuntimeLaunchStage::ResourcesReady | RuntimeLaunchStage::ServicesReady
                )
            })
        {
            return Err(OperationConflict);
        }
        let mut next = self.state.clone();
        let cancelled = next
            .runtime_launches
            .get_mut(operation)
            .expect("selected launch");
        cancelled.cancellation_observation = Some(observed);
        cancelled.receipt.disposition = observed;
        cancelled.receipt.stage = match observed {
            Absent => RuntimeLaunchStage::FailedNoEffect,
            Retained => RuntimeLaunchStage::FailedRetained,
            Uncertain => RuntimeLaunchStage::Uncertain,
            Reserved => unreachable!(),
        };
        cancelled.receipt.reason = Some(match observed {
            Absent => OperationConflict,
            Retained => RuntimeLaunchReason::FailedRetained,
            _ => RuntimeLaunchReason::Uncertain,
        });
        if observed == Absent {
            cancelled.checkpoint = None;
            cancelled.receipt.session_endpoint = None;
        }
        cancelled.receipt.retryable = cancelled.can_retry();
        let receipt = cancelled.receipt.clone();
        let publication = cancelled.publication_id.clone();
        let removed_environment =
            (observed == Absent && cancelled.removal_key.is_some()).then(|| {
                (
                    cancelled.request.project_id.clone(),
                    cancelled.receipt.environment_id.clone(),
                )
            });
        if observed == Absent {
            super::publication::release_launch_operation_publication(
                &mut next,
                &publication,
                operation,
            )
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        }
        if let Some((project, environment)) = removed_environment {
            if let Some(removed) = next.environments.remove(&environment) {
                next.retired_profile_generation = next
                    .retired_profile_generation
                    .max(removed.profile_generation);
                if !next
                    .environments
                    .values()
                    .any(|other| other.profile_id == removed.profile_id)
                {
                    next.profiles.remove(&removed.profile_id);
                }
            }
            super::publication::release_environment_inputs(&mut next, &project, &environment);
        }
        self.store
            .save(&next)
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.state = next;
        Ok(receipt)
    }

    /// Ordinary full removal also covers a launch that never registered a
    /// ready session. Fence creation first; only its joined worker may clean up.
    pub fn remove_native_runtime_launch(
        &mut self,
        runtime: &Id,
        project: &Id,
        operation: &Id,
        request_key: Id,
        now_ms: u64,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        use RuntimeLaunchReason::*;
        self.native_runtime_launch_status(runtime, project, operation, request_key.clone())?;
        let record = &self.state.runtime_launches[operation];
        if record.receipt.stage == RuntimeLaunchStage::Completed
            || (record.receipt.disposition == RuntimeLaunchDisposition::Absent
                && record.prior_environment.is_some())
            || self.state.pending.as_ref().is_some_and(|pending| {
                pending.request.environment_id == record.receipt.environment_id
            })
        {
            return Err(OperationConflict);
        }
        if let Some(key) = &record.removal_key {
            if key != &request_key {
                return Err(OperationConflict);
            }
            if record.receipt.disposition == RuntimeLaunchDisposition::Absent {
                return self.native_runtime_launch_status(runtime, project, operation, request_key);
            }
            if record.cancellation_observation.is_none() && now_ms < record.deadline_ms {
                return self.native_runtime_launch_status(runtime, project, operation, request_key);
            }
        } else {
            self.validate_launch_request_key(&request_key)?;
        }
        let mut next = self.state.clone();
        let record = next
            .runtime_launches
            .get_mut(operation)
            .expect("selected launch");
        record.removal_key = Some(request_key.clone());
        record.cancellation_keys.insert(request_key.clone());
        record.receipt.cancellation_requested = true;
        record.receipt.retryable = false;
        // Repeating remove resumes the same cleanup and grants it a fresh
        // execution window. It cannot restart or recreate the environment.
        record.admitted_at_ms = now_ms;
        record.deadline_ms = now_ms
            .checked_add(OPERATION_TIMEOUT_MS)
            .ok_or(RuntimeUnavailable)?;
        if record.receipt.disposition != RuntimeLaunchDisposition::Absent {
            record.cancellation_observation = None;
            record.receipt.stage = record
                .checkpoint
                .as_ref()
                .map_or(RuntimeLaunchStage::Admitted, |checkpoint| checkpoint.stage);
            record.receipt.session_endpoint = record
                .checkpoint
                .as_ref()
                .and_then(|checkpoint| checkpoint.session_endpoint.clone());
            record.receipt.reason = None;
            record.receipt.disposition = match record.receipt.stage {
                RuntimeLaunchStage::ResourcesReady | RuntimeLaunchStage::ServicesReady => {
                    RuntimeLaunchDisposition::Retained
                }
                _ => RuntimeLaunchDisposition::Reserved,
            };
        } else {
            record.cancellation_observation = Some(RuntimeLaunchDisposition::Absent);
        }
        self.store.save(&next).map_err(|_| RuntimeUnavailable)?;
        self.state = next;
        self.native_runtime_launch_status(runtime, project, operation, request_key)
    }

    pub fn runtime_recreation_result(
        &self,
        operation: &Id,
    ) -> Result<Option<crate::operations::DestructiveResult>, HostControlError> {
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.receipt.stage == RuntimeLaunchStage::Completed)
            .ok_or_else(HostControlError::partial_state)?;
        let Some(preview) = record
            .request
            .reconfigure
            .as_ref()
            .and_then(|target| target.recreate.as_ref())
        else {
            return Ok(None);
        };
        let effect = format!(
            "{}recreate-cleanup-remove",
            effect_prefix(operation, record.effect_attempt)
        );
        let completed = self.store.journal_records().iter().rev().find(|record| {
            matches!(&record.event, JournalEvent::Terminal { operation_id, disposition }
                if operation_id.as_str() == effect && *disposition == TerminalDisposition::Succeeded)
        });
        crate::operations::DestructiveResult::from_completed_preview(
            preview,
            completed.map(|record| record.timestamp.as_str()),
        )
        .map(Some)
    }

    pub fn runtime_launch_was_removed(&self, environment: &Id, nonce: &Id) -> bool {
        self.state.runtime_launches.values().any(|record| {
            record.removal_key.is_some()
                && record.receipt.disposition == RuntimeLaunchDisposition::Absent
                && &record.receipt.environment_id == environment
                && record
                    .prior_environment
                    .as_ref()
                    .map_or(&record.receipt.operation_id, |prior| {
                        &prior.ownership.creation_nonce
                    })
                    == nonce
        })
    }

    pub fn unfinished_runtime_launch(
        &self,
        runtime: &Id,
        project: &Id,
        environment: &Id,
    ) -> Option<&RuntimeLaunchReceipt> {
        self.state
            .runtime_launches
            .values()
            .filter(|record| {
                &record.request.runtime_id == runtime
                    && &record.request.project_id == project
                    && &record.receipt.environment_id == environment
            })
            .max_by_key(|record| {
                (
                    record.reserves(),
                    record.admitted_at_ms,
                    &record.receipt.operation_id,
                )
            })
            .filter(|record| {
                record.receipt.stage != RuntimeLaunchStage::Completed
                    && !(record.receipt.disposition == RuntimeLaunchDisposition::Absent
                        && record.prior_environment.is_some()
                        && record.removal_key.is_none())
            })
            .map(|record| &record.receipt)
    }

    /// Called only after the selected executor has stopped. A failed response
    /// cannot prove absence once an effect was admitted. Retain exact inputs
    /// and quota for inspection; do not immediately dispatch this job again.
    pub fn fail_runtime_launch(
        &mut self,
        operation: &Id,
        attempt: u32,
        reason: RuntimeLaunchReason,
    ) -> Result<RuntimeLaunchReceipt, RuntimeLaunchReason> {
        let record = self
            .state
            .runtime_launches
            .get(operation)
            .filter(|record| record.receipt.attempt == attempt)
            .ok_or(RuntimeLaunchReason::OperationConflict)?;
        if record.receipt.cancellation_requested && record.cancellation_observation.is_none() {
            // A stopped worker's error is not the resource inspection required
            // to settle cancellation. Preserve the queued inspection instead.
            return Err(RuntimeLaunchReason::OperationConflict);
        }
        if !record.requires_executor() {
            return if record.receipt.reason == Some(reason) {
                Ok(record.receipt.clone())
            } else {
                Err(RuntimeLaunchReason::OperationConflict)
            };
        }
        let no_effect = !record.effects_started;
        let known_resources = record.checkpoint.as_ref().is_some_and(|checkpoint| {
            matches!(
                checkpoint.stage,
                RuntimeLaunchStage::ResourcesReady | RuntimeLaunchStage::ServicesReady
            )
        });
        let (stage, disposition) = if no_effect {
            (
                RuntimeLaunchStage::FailedNoEffect,
                RuntimeLaunchDisposition::Absent,
            )
        } else if known_resources
            && !matches!(
                reason,
                RuntimeLaunchReason::Uncertain | RuntimeLaunchReason::OwnershipMismatch
            )
        {
            (
                RuntimeLaunchStage::FailedRetained,
                RuntimeLaunchDisposition::Retained,
            )
        } else {
            (
                RuntimeLaunchStage::Uncertain,
                RuntimeLaunchDisposition::Uncertain,
            )
        };
        let publication = record.publication_id.clone();
        let mut next = self.state.clone();
        let failed = next
            .runtime_launches
            .get_mut(operation)
            .expect("selected launch");
        failed.receipt.stage = stage;
        failed.receipt.disposition = disposition;
        failed.receipt.reason = Some(reason);
        failed.receipt.retryable = failed.can_retry();
        let receipt = failed.receipt.clone();
        if no_effect {
            super::publication::release_launch_operation_publication(
                &mut next,
                &publication,
                operation,
            )
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
        }
        self.store
            .save(&next)
            .map_err(|_| RuntimeLaunchReason::RuntimeUnavailable)?;
        self.state = next;
        // The lifecycle worker collects the durably released inputs. File I/O
        // must not delay this failure acknowledgement or other client requests.
        Ok(receipt)
    }
}

impl RuntimeLaunchRecord {
    fn can_retry(&self) -> bool {
        self.removal_key.is_none()
            && (!self.receipt.cancellation_requested || self.cancellation_observation.is_some())
            && matches!(
                self.receipt.stage,
                RuntimeLaunchStage::FailedNoEffect
                    | RuntimeLaunchStage::FailedRetained
                    | RuntimeLaunchStage::Uncertain
            )
    }

    fn cancellation_receipt(&self, key: Id) -> RuntimeLaunchReceipt {
        let mut receipt = self.receipt.clone();
        receipt.operation = RuntimeLaunchOperation::CancelRuntimeEnvironment;
        receipt.idempotency_key = key;
        receipt
    }

    pub(super) fn reserves(&self) -> bool {
        self.receipt.disposition != RuntimeLaunchDisposition::Absent
            && self.receipt.stage != RuntimeLaunchStage::Completed
    }

    pub(super) fn requires_executor(&self) -> bool {
        (self.receipt.cancellation_requested && self.cancellation_observation.is_none())
            || matches!(
                self.receipt.stage,
                RuntimeLaunchStage::Admitted
                    | RuntimeLaunchStage::InputsReady
                    | RuntimeLaunchStage::ResourcesReady
                    | RuntimeLaunchStage::ServicesReady
            )
    }
}

impl RuntimeLaunchExecution {
    /// The provider identity stays with retained work, while receipt.attempt
    /// counts explicit retries. This prevents replaying completed setup writes.
    pub fn effect_attempt(&self) -> u32 {
        self.effect_attempt
    }

    pub fn effect_id(&self, step: &str) -> Result<Id, HostControlError> {
        Id::new(format!(
            "{}{step}",
            effect_prefix(&self.receipt.operation_id, self.effect_attempt)
        ))
    }
}

fn effect_prefix(operation: &Id, attempt: u32) -> String {
    format!("{operation}-{attempt}-")
}

pub(super) fn event_operation(event: &JournalEvent) -> &Id {
    match event {
        JournalEvent::Intent { operation_id, .. }
        | JournalEvent::ProviderObserved { operation_id, .. }
        | JournalEvent::Terminal { operation_id, .. }
        | JournalEvent::AdmissionNonceConsumed { operation_id, .. } => operation_id,
    }
}

pub(super) fn owns_journal_tail(state: &DurableControllerState, event: &JournalEvent) -> bool {
    if matches!(event, JournalEvent::AdmissionNonceConsumed { .. }) {
        return false;
    }
    state.runtime_launches.values().any(|record| {
        let prefix = effect_prefix(&record.receipt.operation_id, record.effect_attempt);
        record.effects_started
            && event_operation(event).as_str().starts_with(&prefix)
            && match event {
                JournalEvent::Intent {
                    idempotency_key, ..
                } => {
                    (record.reserves() || record.cancellation_observation.is_some())
                        && idempotency_key.as_str().starts_with(&prefix)
                }
                JournalEvent::ProviderObserved { .. } => {
                    record.reserves() || record.cancellation_observation.is_some()
                }
                JournalEvent::Terminal { .. } => true,
                JournalEvent::AdmissionNonceConsumed { .. } => false,
            }
    })
}

pub(super) fn key_used(state: &DurableControllerState, key: &Id) -> bool {
    state.runtime_launches.values().any(|record| {
        &record.request.idempotency_key == key
            || record.cancellation_keys.contains(key)
            || record.retry_receipts.contains_key(key)
    })
}

fn check_admission_quota(
    state: &DurableControllerState,
    project: &Id,
    quota: RuntimeControllerQuota,
    retained: Option<&Id>,
) -> Result<(), RuntimeLaunchReason> {
    let environments = state
        .environments
        .values()
        .filter(|environment| Some(&environment.environment_id) != retained);
    let fresh = state
        .fresh_pending
        .as_ref()
        .and_then(|key| state.fresh_creations.get(key));
    let total = environments.clone().count()
        + state.reserved_runtime_environments(None)
        + usize::from(fresh.is_some());
    let running = environments
        .clone()
        .filter(|environment| environment.running)
        .count()
        + state.reserved_runtime_running(None)
        + usize::from(fresh.is_some());
    let project_total = environments
        .clone()
        .filter(|environment| &environment.project_id == project)
        .count()
        + state.reserved_runtime_environments(Some(project))
        + usize::from(fresh.is_some_and(|creation| &creation.claim.project_id == project));
    let project_running = environments
        .filter(|environment| &environment.project_id == project && environment.running)
        .count()
        + state.reserved_runtime_running(Some(project))
        + usize::from(fresh.is_some_and(|creation| &creation.claim.project_id == project));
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
    let mut sessions = BTreeMap::new();
    let mut environments = BTreeSet::new();
    let mut active_environments = BTreeSet::new();
    for (operation, record) in &state.runtime_launches {
        record.request.validate().map_err(|_| invalid())?;
        let receipt = &record.receipt;
        match (&record.request.reconfigure, &record.prior_environment) {
            (Some(target), Some(prior))
                if prior.validate().is_ok()
                    && prior.environment_id == target.environment_id
                    && prior.profile_generation == target.profile_generation
                    && prior.environment_generation == target.environment_generation
                    && prior.project_id == record.request.project_id
                    && prior.runtime_id == record.request.runtime_id
                    && target.environment_id == receipt.environment_id
                    && target.environment_instance_id == record.environment_instance_id => {}
            (None, None) => {}
            _ => return Err(invalid()),
        }
        let selected_private_publication = record
            .retry_receipts
            .values()
            .filter_map(|saved| {
                saved
                    .inputs
                    .as_ref()
                    .map(|inputs| (saved.receipt.attempt, &inputs.publication_id))
            })
            .max_by_key(|(attempt, _)| *attempt)
            .map(|(_, publication)| publication)
            .or(record.request.publication_id.as_ref());
        if record.request.runtime_id != state.runtime_id
            || record.request.digest().map_err(|_| invalid())? != record.request_digest
            || super::controller::operation_id(&record.request_digest)? != *operation
            || receipt.operation_id != *operation
            || receipt.runtime_id != record.request.runtime_id
            || receipt.project_id != record.request.project_id
            || receipt.idempotency_key != record.request.idempotency_key
            || (record.effect_attempt == 1
                && receipt.definition_revision != record.request.definition_revision)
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
            || record
                .request
                .session_public_key
                .as_ref()
                .is_some_and(|key| {
                    sessions
                        .insert(key, &receipt.environment_id)
                        .is_some_and(|environment| environment != &receipt.environment_id)
                })
            || selected_private_publication.is_some_and(|id| id != &record.publication_id)
            || (record.prior_environment.is_none() && !environments.insert(&receipt.environment_id))
            || (record.reserves() && !active_environments.insert(&receipt.environment_id))
            || state.receipts.contains_key(&record.request.idempotency_key)
            || state
                .fresh_receipts
                .contains_key(&record.request.idempotency_key)
            || state.pending.as_ref().is_some_and(|pending| {
                pending.request.idempotency_key == record.request.idempotency_key
            })
            || !valid_progress(record)
            || receipt.operation != RuntimeLaunchOperation::CreateRuntimeEnvironment
            || !(1..=receipt.attempt).contains(&record.effect_attempt)
            || Some(record.retry_receipts.len())
                != usize::try_from(receipt.attempt.saturating_sub(1)).ok()
            || (receipt.retryable && !record.can_retry())
        {
            return Err(invalid());
        }
        if (receipt.cancellation_requested
            && (record.cancellation_keys.is_empty()
                || receipt.stage == RuntimeLaunchStage::Completed))
            || record.removal_key.as_ref().is_some_and(|key| {
                !record.cancellation_keys.contains(key)
                    || !receipt.cancellation_requested
                    || receipt.retryable
            })
            || record.cancellation_observation.is_some_and(|observed| {
                !receipt.cancellation_requested
                    || observed == RuntimeLaunchDisposition::Reserved
                    || observed != receipt.disposition
                    || !matches!(
                        receipt.stage,
                        RuntimeLaunchStage::FailedNoEffect
                            | RuntimeLaunchStage::FailedRetained
                            | RuntimeLaunchStage::Uncertain
                    )
            })
        {
            return Err(invalid());
        }
        let mut retry_attempts = BTreeSet::new();
        for (key, saved) in &record.retry_receipts {
            let prior = &saved.receipt;
            if saved.inputs.as_ref().is_some_and(|inputs| {
                Id::new(inputs.publication_id.as_str()).is_err()
                    || inputs.definition_revision != prior.definition_revision
                    || prior.attempt > record.effect_attempt
            }) {
                return Err(invalid());
            }
            if prior
                .validate_for_session(record.request.session_public_key.is_some())
                .is_err()
                || prior.operation != RuntimeLaunchOperation::RetryRuntimeEnvironment
                || &prior.idempotency_key != key
                || prior.operation_id != *operation
                || prior.environment_id != receipt.environment_id
                || prior.project_id != receipt.project_id
                || prior.runtime_id != receipt.runtime_id
                || !(2..=receipt.attempt).contains(&prior.attempt)
                || !retry_attempts.insert(prior.attempt)
                || prior.cancellation_requested
                || prior.reason.is_some()
                || prior.retryable
                || !matches!(
                    prior.stage,
                    RuntimeLaunchStage::Admitted
                        | RuntimeLaunchStage::InputsReady
                        | RuntimeLaunchStage::ResourcesReady
                        | RuntimeLaunchStage::ServicesReady
                )
            {
                return Err(invalid());
            }
        }
        for key in record
            .cancellation_keys
            .iter()
            .chain(record.retry_receipts.keys())
        {
            Id::new(key.as_str()).map_err(|_| invalid())?;
            if !keys.insert(key)
                || state.receipts.contains_key(key)
                || state.fresh_receipts.contains_key(key)
                || state.fresh_creations.contains_key(key)
                || super::publication::publication_key_used(state, key)
                || state
                    .pending
                    .as_ref()
                    .is_some_and(|pending| &pending.request.idempotency_key == key)
            {
                return Err(invalid());
            }
        }
        super::publication::validate_launch_publication(state, record)?;
    }
    let reservations = state
        .runtime_launches
        .values()
        .filter(|record| record.reserves())
        .count();
    if reservations > MAX_QUEUE
        || state.environments.len()
            + state.reserved_runtime_environments(None)
            + usize::from(state.fresh_pending.is_some())
            > state.installation_quota.max_environments as usize
        || state
            .environments
            .values()
            .filter(|env| env.running)
            .count()
            + state.reserved_runtime_running(None)
            + usize::from(state.fresh_pending.is_some())
            > state.installation_quota.max_running_environments as usize
    {
        return Err(invalid());
    }
    Ok(())
}

fn valid_progress(record: &RuntimeLaunchRecord) -> bool {
    use RuntimeLaunchStage::*;
    let receipt = &record.receipt;
    let has_session = record.request.session_public_key.is_some();
    if receipt.validate_for_session(has_session).is_err() {
        return false;
    }
    if matches!(receipt.stage, FailedNoEffect | FailedRetained | Uncertain) {
        let retained = record
            .checkpoint
            .as_ref()
            .is_some_and(|checkpoint| matches!(checkpoint.stage, ResourcesReady | ServicesReady));
        return receipt.reason.is_some()
            && match receipt.stage {
                FailedNoEffect => {
                    (!record.effects_started
                        || record.cancellation_observation
                            == Some(RuntimeLaunchDisposition::Absent))
                        && !retained
                        && receipt.disposition == RuntimeLaunchDisposition::Absent
                }
                FailedRetained => {
                    record.effects_started
                        && retained
                        && receipt.disposition == RuntimeLaunchDisposition::Retained
                }
                Uncertain => {
                    record.effects_started
                        && receipt.disposition == RuntimeLaunchDisposition::Uncertain
                }
                _ => false,
            }
            && match &record.checkpoint {
                None => receipt.session_endpoint.is_none(),
                Some(checkpoint) => {
                    checkpoint.validate(has_session).is_ok()
                        && checkpoint.stage != Completed
                        && checkpoint.session_endpoint == receipt.session_endpoint
                }
            };
    }
    let disposition = match receipt.stage {
        Admitted | InputsReady => RuntimeLaunchDisposition::Reserved,
        ResourcesReady | ServicesReady | Completed if record.effects_started => {
            RuntimeLaunchDisposition::Retained
        }
        _ => return false,
    };
    receipt.reason.is_none()
        && receipt.disposition == disposition
        && match &record.checkpoint {
            None => receipt.stage == Admitted && receipt.session_endpoint.is_none(),
            Some(checkpoint) => {
                checkpoint.validate(has_session).is_ok()
                    && checkpoint.stage == receipt.stage
                    && checkpoint.session_endpoint == receipt.session_endpoint
            }
        }
}
