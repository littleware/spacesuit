//! Runtime-owned launch admission. Only the Controller owner mutates this state;
//! provider effects and their checkpoints are separate from public requests.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{HostControlError, Id, JournalEvent, JournalRecord},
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
    MigrationRequired,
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
        // Replay follows the original creation identity. Only a latest-based
        // creation may select newer inputs on an explicit, no-effect retry.
        let revision_matches = self.definition_revision == request.definition_revision
            || (request.publication_id.is_none()
                && self.attempt > 1
                && self.definition_revision > request.definition_revision);
        if self.operation != RuntimeLaunchOperation::CreateRuntimeEnvironment
            || self.runtime_id != request.runtime_id
            || self.project_id != request.project_id
            || self.idempotency_key != request.idempotency_key
            || !revision_matches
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
    pub retry_receipts: BTreeMap<Id, RuntimeLaunchReceipt>,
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
        Ok(RuntimeLaunchExecution {
            request,
            receipt: record.receipt.clone(),
            environment_instance_id: record.environment_instance_id.clone(),
            deadline_ms: record.deadline_ms,
            checkpoint: record.checkpoint.clone(),
            effects_started: record.effects_started,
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
            if record.receipt.cancellation_requested {
                return Err(OperationConflict);
            }
            if now_ms >= record.deadline_ms {
                return Err(RuntimeUnavailable);
            }
            if self
                .unsettled_launch_effects(operation)
                .iter()
                .any(|pending| *pending != effect)
            {
                return Err(OperationConflict);
            }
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
                    Some(JournalEvent::Intent { .. })
                ) | (
                    JournalEvent::Terminal { .. },
                    Some(JournalEvent::Intent { .. } | JournalEvent::ProviderObserved { .. }),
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
            super::publication::handoff_launch_publication(
                &mut next,
                &record.publication_id,
                operation,
                &receipt.environment_id,
            )
            .map_err(|_| RuntimeLaunchReason::InputUnavailable)?;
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
                    | (ResourcesReady, ServicesReady)
                    | (ServicesReady, Completed)
            )
            || (checkpoint.stage != InputsReady && !record.effects_started)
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
                            || environment.ownership.creation_nonce != *operation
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
        if key_used(&self.state, &request.idempotency_key)
            || self.state.runtime_launches.values().any(|record| {
                request.session_public_key.is_some()
                    && record.request.session_public_key == request.session_public_key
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
        let configuration = definition
            .configuration
            .into_document()
            .map_err(|_| InputUnavailable)?;
        if super::runtime_inputs_require_native_owner(&configuration, &definition.live_bindings) {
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
                checkpoint: None,
                effects_started: false,
                cancellation_keys: BTreeSet::new(),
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
        self.retry_native_runtime_launch(runtime, project, operation, request_key, now_ms)
    }

    pub fn retry_native_runtime_launch(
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
        if let Some(receipt) = record.retry_receipts.get(&request_key) {
            return Ok(receipt.clone());
        }
        if !record.can_retry() {
            return Err(OperationConflict);
        }
        if now_ms < record.admitted_at_ms {
            return Err(RuntimeUnavailable);
        }
        self.validate_launch_request_key(&request_key)?;

        let mut publication = record.publication_id.clone();
        let mut revision = record.receipt.definition_revision;
        if !record.reserves() {
            // Proven no-effect failures have released their quota and applied
            // inputs. Re-admit atomically; only latest-based creation may follow
            // the new latest definition. An explicit private selection stays exact.
            if record.request.publication_id.is_none() {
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
            if record.request.source_ref.is_some() && !configuration.workspace_is_remote() {
                return Err(OperationConflict);
            }
            check_admission_quota(&self.state, project, definition.project_quota)?;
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
        retried.retry_receipts.insert(request_key, receipt.clone());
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
                super::publication::release_absent_launch_publication(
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
        if observed == Absent {
            super::publication::release_absent_launch_publication(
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
        Ok(receipt)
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
            super::publication::release_absent_launch_publication(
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
        (!self.receipt.cancellation_requested || self.cancellation_observation.is_some())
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

    fn requires_executor(&self) -> bool {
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
            || receipt.definition_revision < record.request.definition_revision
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
                .is_some_and(|key| !sessions.insert(key))
            || record
                .request
                .publication_id
                .as_ref()
                .is_some_and(|id| id != &record.publication_id)
            || !environments.insert(&receipt.environment_id)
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
        for (key, prior) in &record.retry_receipts {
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
                || prior.definition_revision < record.request.definition_revision
                || prior.definition_revision > receipt.definition_revision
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
            + state.reserved_runtime_environments(None)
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
