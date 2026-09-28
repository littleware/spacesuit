use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::{Digest, canonical_json_bytes},
    host_control::Id as HostControlId,
    runtime_control::{
        CancelFreshOperation, CancelFreshRequest, CreateFreshRequest, CreateRuntimeRequest,
        FreshCancelOutcome, FreshOutcome, RetryFreshOperation, RetryFreshRequest,
        RuntimeControllerEnvironmentCapability, RuntimeControllerOperation,
        RuntimeControllerOutcome, RuntimeControllerReceipt, RuntimeControllerRemoteReceipt,
        RuntimeControllerRemoteRequest, RuntimeControllerRequest, RuntimeLaunchOperation,
        RuntimeLaunchStage, RuntimeOperationKind, RuntimeOperationRequest,
    },
};

use crate::{
    AcceptedDriverCompatibility, ProviderIdentity, RadioError, RadioErrorCode, RadioFence, RadioId,
    RadioTimestamp, RuntimeControllerClientErrorCode, ThreadLifecycle,
};

pub const HUB_STATE_VERSION: &str = "4.0.0";
pub const MAX_HUB_EVENT_DEDUP: usize = 4_096;
pub const MAX_HUB_OUTBOX_METADATA: usize = 1_024;
pub const MAX_HUB_LIFECYCLE_JOBS: usize = 256;
pub const MAX_HUB_LIFECYCLE_CYCLES: u8 = 3;
const MAX_PROJECTS: usize = 64;
const MAX_PROVIDERS: usize = 8;
const MAX_ENVIRONMENTS: usize = 256;
const MAX_THREADS: usize = 4_096;
const MAX_ATTACHMENTS: usize = 8_192;
const MAX_ACL_PRINCIPALS: usize = 32;
const MAX_STATE_BYTES: u64 = 4 * 1024 * 1024;
const STATE_FILE: &str = "hub-state.json";
const OWNER_LOCK_FILE: &str = "hub-owner.lock";
const MAX_CREATION_BYTES: usize = 8 * 1024;

fn error(code: RadioErrorCode, message: &'static str) -> RadioError {
    RadioError::new(
        code,
        matches!(
            code,
            RadioErrorCode::Storage | RadioErrorCode::Lease | RadioErrorCode::QueueFull
        ),
        message,
    )
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectNotificationPolicy {
    Off,
    NeedsAttention,
    #[default]
    NeedsAttentionAndCompletion,
}

impl ProjectNotificationPolicy {
    pub(crate) const ALL: [Self; 3] = [
        Self::Off,
        Self::NeedsAttention,
        Self::NeedsAttentionAndCompletion,
    ];
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubRadioMode {
    enabled: bool,
    panic_locked: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    launch_disabled: bool,
}

impl HubRadioMode {
    #[must_use]
    pub const fn enabled(self) -> bool {
        self.enabled
    }

    #[must_use]
    pub const fn panic_locked(self) -> bool {
        self.panic_locked
    }
}

/// Immutable installation identity and a Hub-only reference to its protected credentials.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProviderRegistration {
    pub provider_registration_id: RadioId,
    pub provider_kind: RadioId,
    pub installation_id: RadioId,
    pub tenant_id: RadioId,
    pub application_id: RadioId,
    pub owner_user_id: RadioId,
    pub credential_ref: RadioId,
}

impl HubProviderRegistration {
    #[must_use]
    pub fn identity(&self) -> ProviderIdentity {
        ProviderIdentity::new(
            self.provider_kind.clone(),
            self.installation_id.clone(),
            self.tenant_id.clone(),
            self.application_id.clone(),
        )
    }
}

/// One locally registered project channel. Provider coordinates are opaque route data.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProjectRoute {
    pub project_id: RadioId,
    /// Owner-authored presentation label only. Routing always uses `project_id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    pub project_channel_registration_id: RadioId,
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub default_environment_id: Option<RadioId>,
    pub notification_policy: ProjectNotificationPolicy,
    pub authorized_principals: BTreeSet<RadioId>,
}

/// Durable local launch intent. Provider calls run on the existing live worker.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProjectSetup {
    pub project_id: RadioId,
    pub credential_ref: RadioId,
    pub owner_user_id: Option<RadioId>,
    pub provider_registration_id: Option<RadioId>,
    pub conversation_id: Option<RadioId>,
    pub ready: bool,
    pub failure: Option<HubProjectSetupFailure>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HubProjectSetupFailure {
    Credentials,
    Authority,
    Channel,
    Capacity,
}

/// Hub-only reference to a generation-bound private SSH forced-command session.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubEnvironmentSessionRoute {
    pub host: RadioId,
    pub port: u16,
    pub user: RadioId,
    pub credential_ref: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubEnvironmentRoute {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub route_generation: u64,
    pub environment_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility: AcceptedDriverCompatibility,
    pub session: HubEnvironmentSessionRoute,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubThreadRoute {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub codex_thread_id: RadioId,
    pub driver_route_id: RadioId,
    pub environment_route_generation: u64,
    pub route_generation: u64,
    pub thread_generation: u64,
    pub radio_fence: RadioFence,
    pub lifecycle: ThreadLifecycle,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubAttachmentTarget {
    Reserved { environment_route_generation: u64 },
    Attached { codex_thread_id: RadioId },
}

/// Normalized routing identities only; never a provider wire object or credential.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubProviderAttachment {
    pub provider_attachment_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub provider_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
    pub principal_id: RadioId,
    pub target: HubAttachmentTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) input_after: Option<RadioTimestamp>,
}

/// One exact selection, independent of provider delivery and model input.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum HubCreationTarget {
    Reuse {
        #[serde(rename = "environmentId")]
        environment_id: RadioId,
        #[serde(rename = "routeRevision")]
        route_revision: Digest,
    },
    Fresh {
        request: Box<CreateFreshRequest>,
    },
    Runtime {
        request: Box<CreateRuntimeRequest>,
        #[serde(rename = "credentialRef")]
        credential_ref: RadioId,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum HubCreationProgress {
    Admitted,
    Queued,
    Preparing,
    Connecting,
    Ready,
    Failed,
    Uncertain,
    CancelPending,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum HubCreationReadyDelivery {
    /// Retained root-edit attempt from before Ready used its own reply.
    Attempted,
    RootConfirmed,
    ReplyAttempted,
    Rejected {
        retryable: bool,
    },
    Confirmed,
}

/// Bounded creation metadata in the existing Hub state. A blank task becomes
/// an ordinary attachment reservation; this record never contains its input.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct HubCreationJob {
    pub job_id: RadioId,
    pub content_digest: Digest,
    pub provider_registration_id: RadioId,
    pub provider: ProviderIdentity,
    pub principal_id: RadioId,
    pub project_id: RadioId,
    pub project_channel_registration_id: RadioId,
    pub conversation_id: RadioId,
    pub admitted_at: RadioTimestamp,
    pub target: HubCreationTarget,
    pub progress: HubCreationProgress,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_thread_id: Option<RadioId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_id: Option<RadioId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_operation_id: Option<HostControlId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_attachment_id: Option<RadioId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_key: Option<HostControlId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel_key: Option<HostControlId>,
    #[serde(default)]
    pub cancel_confirmed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<Box<RuntimeControllerRemoteReceipt>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_failure: Option<RuntimeControllerClientErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presented_revision: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_delivery: Option<HubCreationReadyDelivery>,
}

#[cfg_attr(not(unix), allow(dead_code))]
impl HubCreationJob {
    pub(crate) fn ready_publication_pending(&self) -> bool {
        matches!(
            self.ready_delivery,
            Some(HubCreationReadyDelivery::Attempted | HubCreationReadyDelivery::ReplyAttempted)
        )
    }

    pub(crate) fn controller_request(&self) -> Option<RuntimeControllerRemoteRequest> {
        if let HubCreationTarget::Runtime { request, .. } = &self.target {
            // A lost admission reply must first recover the original operation.
            // Cancellation cannot invent an operation ID or another creation.
            let action = self
                .cancel_key
                .as_ref()
                .filter(|_| !self.cancel_confirmed)
                .map(|key| (RuntimeOperationKind::CancelRuntimeEnvironment, key))
                .or_else(|| {
                    self.retry_key
                        .as_ref()
                        .map(|key| (RuntimeOperationKind::RetryRuntimeEnvironment, key))
                });
            return Some(match (action, &self.runtime_operation_id) {
                (Some((operation, key)), Some(operation_id)) => {
                    RuntimeControllerRemoteRequest::RuntimeOperation(RuntimeOperationRequest {
                        contract_version: request.contract_version.clone(),
                        operation,
                        runtime_id: request.runtime_id.clone(),
                        project_id: request.project_id.clone(),
                        operation_id: operation_id.clone(),
                        idempotency_key: key.clone(),
                    })
                }
                _ => RuntimeControllerRemoteRequest::CreateRuntime((**request).clone()),
            });
        }
        let HubCreationTarget::Fresh { request } = &self.target else {
            return None;
        };
        if let Some(idempotency_key) = &self.cancel_key
            && !self.cancel_confirmed
        {
            return Some(RuntimeControllerRemoteRequest::CancelFresh(
                CancelFreshRequest {
                    contract_version: request.contract_version.clone(),
                    operation: CancelFreshOperation::CancelFreshEnvironment,
                    runtime_id: request.runtime_id.clone(),
                    creation_idempotency_key: request.idempotency_key.clone(),
                    idempotency_key: idempotency_key.clone(),
                },
            ));
        }
        Some(match &self.retry_key {
            Some(idempotency_key) => {
                RuntimeControllerRemoteRequest::RetryFresh(RetryFreshRequest {
                    contract_version: request.contract_version.clone(),
                    operation: RetryFreshOperation::RetryFreshEnvironment,
                    runtime_id: request.runtime_id.clone(),
                    creation_idempotency_key: request.idempotency_key.clone(),
                    idempotency_key: idempotency_key.clone(),
                })
            }
            None => RuntimeControllerRemoteRequest::CreateFresh((**request).clone()),
        })
    }

    pub(crate) fn presentation_revision(&self) -> Result<Digest, RadioError> {
        Digest::of_json(&serde_json::json!({
            "progress": self.progress, "environmentId": self.environment_id,
            "receipt": self.receipt, "retryKey": self.retry_key, "cancelKey": self.cancel_key,
            "clientFailure": self.client_failure,
            "readyDelivery": self.ready_delivery,
        }))
        .map_err(|_| {
            error(
                RadioErrorCode::Integrity,
                "creation progress cannot be encoded",
            )
        })
    }

    fn valid_record(&self) -> bool {
        if !serde_json::to_vec(self).is_ok_and(|bytes| bytes.len() <= MAX_CREATION_BYTES)
            || self.ready_delivery.is_some_and(|delivery| {
                self.provider_thread_id.is_none()
                    || !serde_json::to_vec(&delivery).is_ok_and(|bytes| bytes.len() <= 64)
                    || (self.ready_publication_pending() && self.provider_attachment_id.is_none())
            })
            || (self.provider_attachment_id.is_some()
                && (self.provider_thread_id.is_none() || self.environment_id.is_none()))
            || (self.progress == HubCreationProgress::Ready
                && self.provider_attachment_id.is_none())
            || (self.progress == HubCreationProgress::Queued
                && (matches!(self.target, HubCreationTarget::Reuse { .. })
                    || self.provider_thread_id.is_none()
                    || self.environment_id.is_some()
                    || self.provider_attachment_id.is_some()
                    || self.retry_key.is_some()
                    || self.cancel_key.is_some()
                    || self.receipt.is_some()
                    || self.client_failure.is_some()))
        {
            return false;
        }
        match &self.target {
            HubCreationTarget::Reuse { environment_id, .. } => {
                self.environment_id.as_ref() == Some(environment_id)
                    && self.runtime_operation_id.is_none()
                    && self.retry_key.is_none()
                    && self.cancel_key.is_none()
                    && !self.cancel_confirmed
                    && self.receipt.is_none()
            }
            HubCreationTarget::Fresh { request } => {
                if self.runtime_operation_id.is_some()
                    || RuntimeControllerRemoteRequest::CreateFresh((**request).clone())
                        .validate()
                        .is_err()
                    || request.project_id.as_str() != self.project_id.as_str()
                    || (self.cancel_confirmed && self.cancel_key.is_none())
                {
                    return false;
                }
                let Some(receipt) = self.receipt.as_deref() else {
                    return true;
                };
                let mut original = self.clone();
                match receipt {
                    RuntimeControllerRemoteReceipt::Fresh(receipt) => {
                        if receipt.project_id.as_str() != self.project_id.as_str()
                            || receipt.environment_id.as_ref().is_some_and(|environment| {
                                self.environment_id.as_ref().is_none_or(|retained| {
                                    retained.as_str() != environment.as_str()
                                })
                            })
                        {
                            return false;
                        }
                        original.cancel_confirmed = true;
                    }
                    RuntimeControllerRemoteReceipt::FreshCancel(receipt) => {
                        if self.cancel_confirmed != (receipt.outcome != FreshCancelOutcome::Failed)
                        {
                            return false;
                        }
                        original.cancel_confirmed = false;
                    }
                    RuntimeControllerRemoteReceipt::Retained(_)
                    | RuntimeControllerRemoteReceipt::Launch(_) => return false,
                }
                original
                    .controller_request()
                    .is_some_and(|request| receipt.validate_for_request(&request).is_ok())
            }
            HubCreationTarget::Runtime { request, .. } => {
                if request.validate().is_err()
                    || request.project_id.as_str() != self.project_id.as_str()
                    || (self.cancel_confirmed && self.cancel_key.is_none())
                    || self.runtime_operation_id.is_some() != self.environment_id.is_some()
                {
                    return false;
                }
                let Some(receipt) = self.receipt.as_deref() else {
                    return self.retry_key.is_none() || self.runtime_operation_id.is_some();
                };
                let RuntimeControllerRemoteReceipt::Launch(launch) = receipt else {
                    return false;
                };
                if self.runtime_operation_id.as_ref() != Some(&launch.operation_id)
                    || self
                        .environment_id
                        .as_ref()
                        .is_none_or(|id| id.as_str() != launch.environment_id.as_str())
                {
                    return false;
                }
                let mut original = self.clone();
                match launch.operation {
                    RuntimeLaunchOperation::CreateRuntimeEnvironment => {
                        original.retry_key = None;
                        original.cancel_confirmed = true;
                    }
                    RuntimeLaunchOperation::RetryRuntimeEnvironment => {
                        original.cancel_confirmed = true
                    }
                    RuntimeLaunchOperation::CancelRuntimeEnvironment => {
                        original.cancel_confirmed = false
                    }
                    RuntimeLaunchOperation::ObserveOperation => return false,
                }
                original
                    .controller_request()
                    .is_some_and(|request| receipt.validate_for_request(&request).is_ok())
            }
        }
    }

    fn same_ingress(&self, other: &Self) -> bool {
        self.job_id == other.job_id
            && self.content_digest == other.content_digest
            && self.provider_registration_id == other.provider_registration_id
            && self.provider == other.provider
            && self.principal_id == other.principal_id
            && self.project_id == other.project_id
            && self.project_channel_registration_id == other.project_channel_registration_id
            && self.conversation_id == other.conversation_id
            && self.target == other.target
    }

    pub(crate) fn can_retry(&self) -> bool {
        if matches!(self.target, HubCreationTarget::Runtime { .. }) {
            return (self.cancel_key.is_none() || self.progress == HubCreationProgress::Cancelled)
                && matches!(
                    self.progress,
                    HubCreationProgress::Failed
                        | HubCreationProgress::Uncertain
                        | HubCreationProgress::Cancelled
                )
                && (self.client_failure.is_some()
                    || matches!(self.receipt.as_deref(), Some(RuntimeControllerRemoteReceipt::Launch(receipt)) if receipt.retryable));
        }
        self.cancel_key.is_none()
            && matches!(self.target, HubCreationTarget::Fresh { .. })
            && matches!(
                self.progress,
                HubCreationProgress::Failed | HubCreationProgress::Uncertain
            )
            && (self.client_failure.is_some()
                || matches!(self.receipt.as_deref(), Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) if receipt.operation_id.is_some() && receipt.retryable == Some(true)))
    }

    pub(crate) fn can_cancel(&self) -> bool {
        self.cancel_key.is_none() && self.progress != HubCreationProgress::Cancelled
    }
}

/// Delivery bookkeeping only; encrypted presentation content stays in the bounded spool.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubOutboxMetadata {
    pub presentation_id: RadioId,
    pub provider_attachment_id: RadioId,
    pub environment_route_generation: u64,
    pub thread_route_generation: u64,
    pub delivery_attempts: u32,
    pub delivery_unknown: bool,
}

/// The only environment lifecycle operations accepted from a provider. Each
/// action targets one explicitly registered environment; no provider-supplied
/// runtime option crosses this boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HubLifecycleAction {
    Stop,
    Restart,
    Delete,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubLifecycleResult {
    Controller {
        receipt: Box<RuntimeControllerReceipt>,
        recovery_complete: bool,
    },
    ClientFailure {
        failure: RuntimeControllerClientErrorCode,
    },
}

/// Exact proof that the last Controller cycle reached a definitive no-mutation
/// boundary and may be retried. Stop retains its route fence while other
/// running targets reopen. This proof is consumed by one durable transition.
#[derive(Clone, Copy, Debug)]
pub enum HubLifecycleRetryProof<'a> {
    ClientNotSent(RuntimeControllerClientErrorCode),
    ControllerFailed(&'a RuntimeControllerReceipt),
}

/// One bounded Hub-owned provider-to-Controller operation. It contains only
/// normalized route identities, fixed lifecycle intent, controller receipts,
/// and delivery bookkeeping; provider text and engine options are excluded.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubLifecycleJob {
    pub job_id: RadioId,
    /// Reconstruct an admitted request using its original wire version.
    #[serde(default = "retained_controller_contract_version")]
    pub controller_contract_version: String,
    pub project_id: RadioId,
    pub provider_thread_id: RadioId,
    pub content_digest: Digest,
    pub action: HubLifecycleAction,
    pub runtime_id: RadioId,
    pub environment_id: RadioId,
    pub profile_id: RadioId,
    pub profile_generation: u64,
    pub expected_environment_generation: u64,
    pub expected_app_server_process_generation: u64,
    pub controller_capability_running: bool,
    pub controller_capability_revision: Digest,
    pub controller_cycles: u8,
    pub controller_outcome_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<HubLifecycleResult>,
    pub delivery_attempts: u32,
    pub delivery_unknown: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_message_id: Option<RadioId>,
}

impl HubLifecycleJob {
    #[must_use]
    pub(crate) fn blocks_environment_cleanup(&self) -> bool {
        (self.result.is_none() || self.recovery_pending())
            && !(self.action == HubLifecycleAction::Delete
                && self.controller_cycles > 0
                && self.controller_outcome_unknown)
    }

    #[must_use]
    fn blocks_environment_registration(&self) -> bool {
        self.result.is_none()
            || self.recovery_pending()
            || (self.controller_outcome_unknown && !self.presentation_terminal())
    }

    #[must_use]
    pub fn recovery_pending(&self) -> bool {
        (self.action == HubLifecycleAction::Delete && self.controller_outcome_unknown)
            || matches!(
                &self.result,
                Some(HubLifecycleResult::Controller {
                    receipt,
                    recovery_complete: false,
                }) if receipt.outcome == RuntimeControllerOutcome::Restarted
            )
    }

    #[must_use]
    pub fn presentation_pending(&self) -> bool {
        self.result.is_some()
            && !self.recovery_pending()
            && self.provider_message_id.is_none()
            && (self.delivery_attempts == 0 || self.delivery_unknown)
    }

    #[must_use]
    pub fn presentation_terminal(&self) -> bool {
        self.result.is_some() && !self.recovery_pending() && !self.presentation_pending()
    }

    pub fn mutation_request(&self) -> Result<RuntimeControllerRequest, RadioError> {
        let (operation, retain_state) = match self.action {
            HubLifecycleAction::Stop => (RuntimeControllerOperation::StopEnvironment, Some(true)),
            HubLifecycleAction::Restart => (RuntimeControllerOperation::RestartEnvironment, None),
            HubLifecycleAction::Delete => {
                (RuntimeControllerOperation::DeleteEnvironment, Some(false))
            }
        };
        let request = RuntimeControllerRequest {
            contract_version: self.controller_contract_version.clone(),
            operation,
            runtime_id: host_id(&self.runtime_id)?,
            project_id: Some(host_id(&self.project_id)?),
            environment_id: host_id(&self.environment_id)?,
            profile_generation: Some(self.profile_generation),
            expected_environment_generation: Some(self.expected_environment_generation),
            idempotency_key: host_id(&self.derived_id("mutate")?)?,
            retain_state,
        };
        request.validate().map_err(|_| {
            error(
                RadioErrorCode::InvalidState,
                "lifecycle mutation is incomplete",
            )
        })?;
        Ok(request)
    }

    pub fn derived_id(&self, purpose: &'static str) -> Result<RadioId, RadioError> {
        let digest = Digest::of_json(&serde_json::json!({
            "kind": "spacesuit-hub-lifecycle-v1",
            "purpose": purpose,
            "jobId": &self.job_id,
        }))
        .map_err(|_| {
            error(
                RadioErrorCode::Integrity,
                "lifecycle identity is not canonical",
            )
        })?;
        RadioId::new(format!("hub-{purpose}:{}", &digest.as_str()[7..]))
    }
}

fn retained_controller_contract_version() -> String {
    "1.0.0".to_owned()
}

fn host_id(value: &RadioId) -> Result<HostControlId, RadioError> {
    HostControlId::new(value.as_str().to_owned()).map_err(|_| {
        error(
            RadioErrorCode::InvalidState,
            "lifecycle identity is incompatible",
        )
    })
}

fn lifecycle_capability_revision(job: &HubLifecycleJob) -> Result<Digest, RadioError> {
    let capability = RuntimeControllerEnvironmentCapability {
        runtime_id: host_id(&job.runtime_id)?,
        project_id: host_id(&job.project_id)?,
        environment_id: host_id(&job.environment_id)?,
        profile_id: host_id(&job.profile_id)?,
        profile_generation: job.profile_generation,
        environment_generation: job.expected_environment_generation,
        app_server_process_generation: job.expected_app_server_process_generation,
        running: job.controller_capability_running,
        restart_supported: false,
        delete_supported: job.action == HubLifecycleAction::Delete,
    };
    runtime_controller_capability_revision(&capability)
}

pub(crate) fn runtime_controller_capability_revision(
    capability: &RuntimeControllerEnvironmentCapability,
) -> Result<Digest, RadioError> {
    Digest::of_json(&serde_json::json!({
        "runtimeId": &capability.runtime_id,
        "projectId": &capability.project_id,
        "environmentId": &capability.environment_id,
        "profileId": &capability.profile_id,
        "profileGeneration": capability.profile_generation,
        "environmentGeneration": capability.environment_generation,
        "appServerProcessGeneration": capability.app_server_process_generation,
        "running": capability.running,
    }))
    .map_err(|_| {
        error(
            RadioErrorCode::Integrity,
            "lifecycle capability cannot be canonicalized",
        )
    })
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EventReceipt {
    provider_registration_id: RadioId,
    conversation_id: RadioId,
    event_id: RadioId,
    content_digest: Digest,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubState {
    version: String,
    mode: HubRadioMode,
    #[serde(default)]
    notification_control_revision: u64,
    providers: BTreeMap<RadioId, HubProviderRegistration>,
    projects: BTreeMap<RadioId, HubProjectRoute>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    project_setups: BTreeMap<RadioId, HubProjectSetup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    historical_projects: Vec<HubProjectRoute>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_provider_registration_id: Option<RadioId>,
    environments: BTreeMap<RadioId, HubEnvironmentRoute>,
    unavailable_environments: BTreeSet<RadioId>,
    cleanup_pending_environments: BTreeSet<RadioId>,
    threads: BTreeMap<RadioId, HubThreadRoute>,
    attachments: BTreeMap<RadioId, HubProviderAttachment>,
    event_dedup: VecDeque<EventReceipt>,
    outbox: BTreeMap<RadioId, HubOutboxMetadata>,
    lifecycle_jobs: VecDeque<HubLifecycleJob>,
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    creation_jobs: VecDeque<HubCreationJob>,
}

impl Default for HubState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(unix, test))]
impl HubState {
    pub(crate) fn project_setup(&self, project: &RadioId) -> Option<&HubProjectSetup> {
        self.project_setups.get(project)
    }

    #[cfg(unix)]
    pub(crate) fn pending_project_setups(&self) -> impl Iterator<Item = &HubProjectSetup> {
        self.project_setups
            .values()
            .filter(|setup| !setup.ready && setup.failure.is_none())
    }

    #[cfg(unix)]
    pub(crate) fn active_provider(&self) -> Option<&HubProviderRegistration> {
        self.active_provider_registration_id
            .as_ref()
            .and_then(|id| self.providers.get(id))
    }

    pub(crate) fn request_project_setup(
        &mut self,
        project_id: RadioId,
        credential_ref: RadioId,
        owner_user_id: Option<RadioId>,
    ) -> Result<(), RadioError> {
        if !self.mode.enabled || self.mode.panic_locked {
            return Err(error(RadioErrorCode::Disabled, "Radio is disabled"));
        }
        if !self.project_setups.contains_key(&project_id)
            && self.project_setups.len() >= MAX_PROJECTS
        {
            return Err(error(
                RadioErrorCode::QueueFull,
                "project setup bound is full",
            ));
        }
        if let Some(current) = self.project_setups.get_mut(&project_id)
            && current.credential_ref == credential_ref
            && (owner_user_id.is_none() || current.owner_user_id == owner_user_id)
        {
            current.ready = false;
            current.failure = None;
            return Ok(());
        }
        self.project_setups.insert(
            project_id.clone(),
            HubProjectSetup {
                project_id,
                credential_ref,
                owner_user_id,
                provider_registration_id: None,
                conversation_id: None,
                ready: false,
                failure: None,
            },
        );
        Ok(())
    }

    pub(crate) fn reconcile_setup_provider(
        &mut self,
        project_id: &RadioId,
        identity: &ProviderIdentity,
    ) -> Result<HubProviderRegistration, RadioError> {
        let setup = self
            .project_setups
            .get(project_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "project setup is missing"))?;
        let existing = self
            .providers
            .values()
            .find(|provider| provider.identity() == *identity);
        let owner = setup
            .owner_user_id
            .clone()
            .or_else(|| existing.map(|p| p.owner_user_id.clone()))
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Authority,
                    "Slack owner identity is not configured",
                )
            })?;
        if existing.is_some_and(|provider| provider.owner_user_id != owner) {
            return Err(error(
                RadioErrorCode::Authority,
                "configured owner differs from the registered owner",
            ));
        }
        if let Some(project) = self.projects.get(project_id) {
            let provider = &self.providers[&project.provider_registration_id];
            if provider.owner_user_id != owner
                || provider.tenant_id != identity.tenant_id
                || provider.application_id != identity.application_id
                || provider.provider_kind != identity.provider_kind
            {
                return Err(error(
                    RadioErrorCode::Authority,
                    "project belongs to another installation or owner",
                ));
            }
        }
        let provider = match existing {
            Some(provider) => provider.clone(),
            None => {
                // Retire only unused aliases of this authenticated app and
                // configured owner. Referenced history and other installations
                // remain intact, even when they are currently inactive.
                self.providers.retain(|id, old| {
                    old.owner_user_id != owner
                        || old.tenant_id != identity.tenant_id
                        || old.application_id != identity.application_id
                        || old.provider_kind != identity.provider_kind
                        || self
                            .projects
                            .values()
                            .chain(self.historical_projects.iter())
                            .any(|p| &p.provider_registration_id == id)
                        || self
                            .creation_jobs
                            .iter()
                            .any(|j| &j.provider_registration_id == id)
                        || self
                            .project_setups
                            .values()
                            .any(|s| s.provider_registration_id.as_ref() == Some(id))
                });
                if self
                    .active_provider_registration_id
                    .as_ref()
                    .is_some_and(|id| !self.providers.contains_key(id))
                {
                    self.active_provider_registration_id = None;
                }
                let registration = HubProviderRegistration {
                    provider_registration_id: RadioId::new(format!(
                        "provider-{}",
                        identity.installation_id.as_str()
                    ))?,
                    provider_kind: identity.provider_kind.clone(),
                    installation_id: identity.installation_id.clone(),
                    tenant_id: identity.tenant_id.clone(),
                    application_id: identity.application_id.clone(),
                    owner_user_id: owner.clone(),
                    credential_ref: RadioId::new(format!(
                        "slack-{}",
                        identity.installation_id.as_str()
                    ))?,
                };
                self.register_provider(registration.clone())?;
                registration
            }
        };
        let setup = self
            .project_setups
            .get_mut(project_id)
            .expect("checked setup");
        if setup.provider_registration_id.as_ref() != Some(&provider.provider_registration_id) {
            setup.conversation_id = self
                .projects
                .get(project_id)
                .filter(|p| p.provider_registration_id == provider.provider_registration_id)
                .map(|p| p.conversation_id.clone());
        }
        setup.owner_user_id = Some(owner);
        setup.provider_registration_id = Some(provider.provider_registration_id.clone());
        self.active_provider_registration_id = Some(provider.provider_registration_id.clone());
        Ok(provider)
    }

    pub(crate) fn observe_setup_channel(
        &mut self,
        project: &RadioId,
        channel: RadioId,
    ) -> Result<(), RadioError> {
        self.project_setups
            .get_mut(project)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project setup is missing"))?
            .conversation_id = Some(channel);
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn fail_project_setup(
        &mut self,
        project: &RadioId,
        failure: HubProjectSetupFailure,
    ) {
        if let Some(setup) = self.project_setups.get_mut(project) {
            setup.ready = false;
            setup.failure = Some(failure);
        }
    }

    pub(crate) fn complete_project_setup(&mut self, project: &RadioId) -> Result<(), RadioError> {
        let setup = self
            .project_setups
            .get(project)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project setup is missing"))?;
        let provider_id = setup
            .provider_registration_id
            .clone()
            .ok_or_else(|| error(RadioErrorCode::Binding, "setup provider is missing"))?;
        let channel = setup
            .conversation_id
            .clone()
            .ok_or_else(|| error(RadioErrorCode::Binding, "setup channel is missing"))?;
        let owner = setup
            .owner_user_id
            .clone()
            .ok_or_else(|| error(RadioErrorCode::Authority, "setup owner is missing"))?;
        let mut route = self
            .projects
            .get(project)
            .cloned()
            .unwrap_or(HubProjectRoute {
                project_id: project.clone(),
                display_name: Some(project.as_str().chars().take(150).collect()),
                project_channel_registration_id: RadioId::new(format!(
                    "project-{}",
                    Digest::of_bytes(project.as_str().as_bytes())
                        .as_str()
                        .trim_start_matches("sha256:")
                ))?,
                provider_registration_id: provider_id.clone(),
                conversation_id: channel.clone(),
                default_environment_id: None,
                notification_policy: ProjectNotificationPolicy::default(),
                authorized_principals: BTreeSet::from([owner.clone()]),
            });
        if self
            .projects
            .values()
            .chain(self.historical_projects.iter())
            .any(|p| {
                p.project_id != *project
                    && p.provider_registration_id == provider_id
                    && p.conversation_id == channel
            })
        {
            return Err(error(
                RadioErrorCode::Authority,
                "channel belongs to another project",
            ));
        }
        if route.provider_registration_id != provider_id || route.conversation_id != channel {
            self.historical_projects.push(route.clone());
        }
        route.provider_registration_id = provider_id;
        route.conversation_id = channel;
        route.authorized_principals.insert(owner);
        if self.projects.contains_key(project) {
            self.notification_control_revision = self.next_notification_control_revision()?;
            self.projects.insert(project.clone(), route);
        } else {
            self.register_project(route)?;
        }
        self.historical_projects.retain(|p| {
            self.attachments.values().any(|a| {
                a.project_id == p.project_id
                    && a.provider_registration_id == p.provider_registration_id
                    && a.conversation_id == p.conversation_id
            }) || self.creation_jobs.iter().any(|j| {
                j.project_id == p.project_id
                    && j.provider_registration_id == p.provider_registration_id
                    && j.conversation_id == p.conversation_id
            })
        });
        self.historical_projects.dedup();
        self.project_setups
            .get_mut(project)
            .expect("checked setup")
            .ready = true;
        Ok(())
    }
}

impl HubState {
    #[must_use]
    pub fn new() -> Self {
        Self {
            version: HUB_STATE_VERSION.into(),
            mode: HubRadioMode::default(),
            notification_control_revision: 0,
            providers: BTreeMap::new(),
            projects: BTreeMap::new(),
            project_setups: BTreeMap::new(),
            historical_projects: Vec::new(),
            active_provider_registration_id: None,
            environments: BTreeMap::new(),
            unavailable_environments: BTreeSet::new(),
            cleanup_pending_environments: BTreeSet::new(),
            threads: BTreeMap::new(),
            attachments: BTreeMap::new(),
            event_dedup: VecDeque::new(),
            outbox: BTreeMap::new(),
            lifecycle_jobs: VecDeque::new(),
            creation_jobs: VecDeque::new(),
        }
    }

    pub fn local_enable(&mut self) {
        self.mode = HubRadioMode {
            enabled: true,
            panic_locked: false,
            launch_disabled: false,
        };
    }

    #[cfg(any(unix, test))]
    pub(crate) fn enable_for_launch(&mut self) -> Result<(), RadioError> {
        if self.mode.panic_locked || self.mode.launch_disabled {
            return Err(error(
                RadioErrorCode::Disabled,
                "Radio was explicitly disabled",
            ));
        }
        self.local_enable();
        Ok(())
    }

    pub fn local_disable(&mut self) {
        self.mode.enabled = false;
        self.mode.launch_disabled = true;
    }

    pub fn local_panic(&mut self) {
        self.mode = HubRadioMode {
            enabled: false,
            panic_locked: true,
            launch_disabled: true,
        };
    }

    #[must_use]
    pub const fn mode(&self) -> HubRadioMode {
        self.mode
    }

    #[must_use]
    #[cfg(any(unix, test))]
    pub(crate) const fn notification_control_revision(&self) -> u64 {
        self.notification_control_revision
    }

    fn next_notification_control_revision(&self) -> Result<u64, RadioError> {
        self.notification_control_revision
            .checked_add(1)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Conflict,
                    "notification control revision is exhausted",
                )
            })
    }

    pub fn register_provider(
        &mut self,
        registration: HubProviderRegistration,
    ) -> Result<(), RadioError> {
        if self
            .providers
            .contains_key(&registration.provider_registration_id)
            || self.providers.values().any(|old| {
                old.provider_kind == registration.provider_kind
                    && old.installation_id == registration.installation_id
                    && old.tenant_id == registration.tenant_id
                    && old.application_id == registration.application_id
                    || old.credential_ref == registration.credential_ref
            })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "provider registration conflicts",
            ));
        }
        if self.providers.len() == MAX_PROVIDERS {
            return Err(error(RadioErrorCode::QueueFull, "provider bound is full"));
        }
        self.providers
            .insert(registration.provider_registration_id.clone(), registration);
        Ok(())
    }

    pub fn register_project(&mut self, route: HubProjectRoute) -> Result<(), RadioError> {
        if !self.providers.contains_key(&route.provider_registration_id)
            || route.authorized_principals.is_empty()
            || route.authorized_principals.len() > MAX_ACL_PRINCIPALS
            || route.display_name.as_deref().is_none_or(|name| {
                !(1..=150).contains(&name.chars().count()) || name.chars().any(char::is_control)
            })
        {
            return Err(error(RadioErrorCode::Authority, "project ACL is invalid"));
        }
        if self.projects.contains_key(&route.project_id)
            || self.projects.values().any(|old| {
                old.project_channel_registration_id == route.project_channel_registration_id
                    || (old.provider_registration_id == route.provider_registration_id
                        && old.conversation_id == route.conversation_id)
            })
        {
            return Err(error(RadioErrorCode::Conflict, "project route conflicts"));
        }
        if self.projects.len() == MAX_PROJECTS {
            return Err(error(RadioErrorCode::QueueFull, "project bound is full"));
        }
        let revision = self.next_notification_control_revision()?;
        self.projects.insert(route.project_id.clone(), route);
        self.notification_control_revision = revision;
        Ok(())
    }

    pub fn detach_project(&mut self, project_id: &RadioId) -> Result<(), RadioError> {
        if !self.projects.contains_key(project_id) {
            return Err(error(RadioErrorCode::Binding, "project is not registered"));
        }
        if self
            .environments
            .values()
            .any(|route| &route.project_id == project_id)
            || self
                .threads
                .values()
                .any(|route| &route.project_id == project_id)
            || self
                .attachments
                .values()
                .any(|route| &route.project_id == project_id)
            || self.outbox.values().any(|item| {
                self.attachments
                    .get(&item.provider_attachment_id)
                    .is_some_and(|route| &route.project_id == project_id)
            })
            || self
                .lifecycle_jobs
                .iter()
                .any(|job| &job.project_id == project_id && !job.presentation_terminal())
            || self
                .creation_jobs
                .iter()
                .any(|job| &job.project_id == project_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "project still owns routes or delivery state",
            ));
        }
        let revision = self.next_notification_control_revision()?;
        self.lifecycle_jobs
            .retain(|job| &job.project_id != project_id || !job.presentation_terminal());
        self.projects.remove(project_id);
        self.project_setups.remove(project_id);
        self.historical_projects
            .retain(|route| &route.project_id != project_id);
        self.notification_control_revision = revision;
        Ok(())
    }

    pub fn set_notification_policy(
        &mut self,
        project_id: &RadioId,
        policy: ProjectNotificationPolicy,
    ) -> Result<(), RadioError> {
        let project = self
            .projects
            .get(project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project is not registered"))?;
        if project.notification_policy == policy {
            return Ok(());
        }
        let revision = self.next_notification_control_revision()?;
        self.projects
            .get_mut(project_id)
            .expect("checked project remains registered")
            .notification_policy = policy;
        self.notification_control_revision = revision;
        Ok(())
    }

    pub fn set_default_environment(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self
            .environments
            .get(environment_id)
            .is_none_or(|route| &route.project_id != project_id)
        {
            return Err(error(
                RadioErrorCode::Binding,
                "default environment is invalid",
            ));
        }
        self.projects
            .get_mut(project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "project is not registered"))?
            .default_environment_id = Some(environment_id.clone());
        Ok(())
    }

    pub fn project_for_channel(
        &self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        principal_id: &RadioId,
    ) -> Result<&HubProjectRoute, RadioError> {
        let route = self
            .projects
            .values()
            .find(|route| {
                &route.provider_registration_id == provider_registration_id
                    && &route.conversation_id == conversation_id
            })
            .ok_or_else(|| error(RadioErrorCode::Binding, "project channel is not routed"))?;
        if !route.authorized_principals.contains(principal_id) {
            return Err(error(
                RadioErrorCode::Authority,
                "principal is not authorized",
            ));
        }
        Ok(route)
    }

    pub fn bind_environment(
        &mut self,
        expected: Option<u64>,
        route: HubEnvironmentRoute,
    ) -> Result<(), RadioError> {
        let mut next = self.clone();
        let exact_revalidation = next.environments.get(&route.environment_id) == Some(&route);
        if exact_revalidation {
            if expected != Some(route.route_generation)
                || next
                    .cleanup_pending_environments
                    .contains(&route.environment_id)
                || next.lifecycle_jobs.iter().any(|job| {
                    job.environment_id == route.environment_id
                        && job.blocks_environment_registration()
                })
            {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route recovery is incomplete or stale",
                ));
            }
            next.unavailable_environments.remove(&route.environment_id);
        } else {
            next.bind_environment_in_place(expected, route, None)?;
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    fn bind_environment_in_place(
        &mut self,
        expected: Option<u64>,
        route: HubEnvironmentRoute,
        lifecycle_owner: Option<&RadioId>,
    ) -> Result<(), RadioError> {
        if !self.projects.contains_key(&route.project_id)
            || route.route_generation == 0
            || route.environment_generation == 0
            || route.app_server_process_generation == 0
            || route.session.port == 0
        {
            return Err(error(
                RadioErrorCode::Binding,
                "environment route is invalid",
            ));
        }
        let key = route.environment_id.clone();
        if self.environments.iter().any(|(id, old)| {
            id != &key
                && (old.app_server_instance_id == route.app_server_instance_id
                    || old.session.credential_ref == route.session.credential_ref)
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route identity conflicts",
            ));
        }
        let prior_route_generation = if let Some(old) = self.environments.get(&key) {
            if old.project_id != route.project_id {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment identity cannot move between projects",
                ));
            }
            if self.lifecycle_jobs.iter().any(|job| {
                job.environment_id == key
                    && job.blocks_environment_registration()
                    && lifecycle_owner != Some(&job.job_id)
            }) {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route recovery is incomplete",
                ));
            }
            if self.cleanup_pending_environments.contains(&key) {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment cleanup is incomplete",
                ));
            }
            // The Hub serializes its route changes. Runtime generations are
            // observations refreshed by verified registration, not Hub revisions.
            if expected != Some(old.route_generation)
                || route.route_generation <= old.route_generation
            {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "environment route is stale",
                ));
            }
            Some(old.route_generation)
        } else if expected.is_some() {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is missing",
            ));
        } else if self.environments.len() == MAX_ENVIRONMENTS {
            return Err(error(
                RadioErrorCode::QueueFull,
                "environment bound is full",
            ));
        } else {
            None
        };
        let next_route_generation = route.route_generation;
        self.environments.insert(key.clone(), route);
        if prior_route_generation.is_some() {
            self.cascade_environment_route(&key, next_route_generation)?;
        }
        // A forward local registration is direct proof that the environment
        // session is running again. Controller-owned rebases remain fenced
        // until their explicit recovery path completes.
        if lifecycle_owner.is_none() {
            self.unavailable_environments.remove(&key);
        }
        Ok(())
    }

    /// Rebase every Hub-owned dependent fence after an environment route
    /// moves forward. Provider coordinates and Codex thread identities do not
    /// change; only the routing generations needed to prevent stale delivery
    /// are advanced.
    fn cascade_environment_route(
        &mut self,
        environment_id: &RadioId,
        environment_route_generation: u64,
    ) -> Result<(), RadioError> {
        let next_thread_routes = self
            .threads
            .iter()
            .filter(|(_, route)| &route.environment_id == environment_id)
            .map(|(thread_id, route)| {
                route
                    .route_generation
                    .checked_add(1)
                    .map(|generation| (thread_id.clone(), generation))
                    .ok_or_else(|| {
                        error(
                            RadioErrorCode::Conflict,
                            "thread route generation overflowed",
                        )
                    })
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;

        for (thread_id, route_generation) in &next_thread_routes {
            let route = self
                .threads
                .get_mut(thread_id)
                .expect("selected environment thread remains present");
            route.environment_route_generation = environment_route_generation;
            route.route_generation = *route_generation;
        }
        for attachment in self
            .attachments
            .values_mut()
            .filter(|attachment| &attachment.environment_id == environment_id)
        {
            if let HubAttachmentTarget::Reserved {
                environment_route_generation: reserved_generation,
            } = &mut attachment.target
            {
                *reserved_generation = environment_route_generation;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bind_thread(
        &mut self,
        project_id: RadioId,
        environment_id: RadioId,
        codex_thread_id: RadioId,
        driver_route_id: RadioId,
        expected: Option<u64>,
        route_generation: u64,
        thread_generation: u64,
        radio_fence: RadioFence,
    ) -> Result<(), RadioError> {
        let environment = self
            .environments
            .get(&environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "thread environment is missing"))?;
        if environment.project_id != project_id || route_generation == 0 || thread_generation == 0 {
            return Err(error(RadioErrorCode::Binding, "thread route is invalid"));
        }
        if self
            .threads
            .iter()
            .any(|(id, route)| id != &codex_thread_id && route.driver_route_id == driver_route_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "driver route belongs to another thread",
            ));
        }
        if let Some(old) = self.threads.get(&codex_thread_id) {
            if old.project_id != project_id || old.environment_id != environment_id {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "thread identity cannot move between environments",
                ));
            }
            if expected != Some(old.route_generation)
                || route_generation <= old.route_generation
                || thread_generation < old.thread_generation
                || radio_fence < old.radio_fence
            {
                return Err(error(RadioErrorCode::Conflict, "thread route is stale"));
            }
        } else if expected.is_some() {
            return Err(error(RadioErrorCode::Conflict, "thread route is missing"));
        } else if self.threads.len() == MAX_THREADS {
            return Err(error(RadioErrorCode::QueueFull, "thread bound is full"));
        }
        self.threads.insert(
            codex_thread_id.clone(),
            HubThreadRoute {
                project_id,
                environment_id,
                codex_thread_id,
                driver_route_id,
                environment_route_generation: environment.route_generation,
                route_generation,
                thread_generation,
                radio_fence,
                lifecycle: ThreadLifecycle::Active,
            },
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tombstone_thread(
        &mut self,
        codex_thread_id: &RadioId,
        driver_route_id: &RadioId,
        environment_route_generation: u64,
        thread_generation: u64,
        radio_fence: RadioFence,
        lifecycle: ThreadLifecycle,
    ) -> Result<bool, RadioError> {
        if !lifecycle.is_terminal() || thread_generation == 0 {
            return Err(error(
                RadioErrorCode::InvalidState,
                "thread tombstone is invalid",
            ));
        }
        let route = self
            .threads
            .get_mut(codex_thread_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "thread tombstone route is missing"))?;
        if &route.driver_route_id != driver_route_id {
            return Err(error(
                RadioErrorCode::Conflict,
                "thread tombstone belongs to another driver route",
            ));
        }
        if environment_route_generation < route.environment_route_generation
            || thread_generation < route.thread_generation
            || radio_fence < route.radio_fence
        {
            return Ok(false);
        }
        if environment_route_generation != route.environment_route_generation
            || radio_fence != route.radio_fence
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "thread tombstone generation is ahead of its route",
            ));
        }
        if route.lifecycle == ThreadLifecycle::Deleted
            || (thread_generation == route.thread_generation && lifecycle <= route.lifecycle)
        {
            return Ok(false);
        }
        route.route_generation = route.route_generation.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "thread route generation overflowed",
            )
        })?;
        route.thread_generation = thread_generation;
        route.lifecycle = lifecycle.max(route.lifecycle);
        Ok(true)
    }

    pub fn reserve_provider_attachment(
        &mut self,
        attachment: HubProviderAttachment,
    ) -> Result<(), RadioError> {
        if attachment.input_after.is_some() {
            return Err(error(
                RadioErrorCode::Authority,
                "new reservation has no confirmed Ready publication",
            ));
        }
        if self
            .attachments
            .contains_key(&attachment.provider_attachment_id)
            || self.attachments.values().any(|old| {
                old.provider_registration_id == attachment.provider_registration_id
                    && old.conversation_id == attachment.conversation_id
                    && old.provider_thread_id == attachment.provider_thread_id
            })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment route conflicts",
            ));
        }
        if self.attachments.len() == MAX_ATTACHMENTS {
            return Err(error(RadioErrorCode::QueueFull, "attachment bound is full"));
        }
        let HubAttachmentTarget::Reserved {
            environment_route_generation,
        } = attachment.target
        else {
            return Err(error(
                RadioErrorCode::Binding,
                "new attachment is not a reservation",
            ));
        };
        let project = self.projects.get(&attachment.project_id);
        let environment = self.environments.get(&attachment.environment_id);
        if project.is_none_or(|route| {
            route.provider_registration_id != attachment.provider_registration_id
                || route.conversation_id != attachment.conversation_id
                || !route
                    .authorized_principals
                    .contains(&attachment.principal_id)
        }) || environment.is_none_or(|route| {
            route.project_id != attachment.project_id
                || route.route_generation != environment_route_generation
        }) {
            return Err(error(
                RadioErrorCode::Authority,
                "attachment reservation is unauthorized",
            ));
        }
        self.attachments
            .insert(attachment.provider_attachment_id.clone(), attachment);
        Ok(())
    }

    pub fn finalize_provider_attachment(
        &mut self,
        attachment_id: &RadioId,
        codex_thread_id: &RadioId,
        expected_thread_route: u64,
    ) -> Result<(), RadioError> {
        let attachment = self
            .attachments
            .get_mut(attachment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "attachment reservation is missing"))?;
        let HubAttachmentTarget::Reserved {
            environment_route_generation,
        } = attachment.target
        else {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment was already finalized",
            ));
        };
        let thread = self.threads.get(codex_thread_id);
        if thread.is_none_or(|route| {
            route.project_id != attachment.project_id
                || route.environment_id != attachment.environment_id
                || route.environment_route_generation != environment_route_generation
                || route.route_generation != expected_thread_route
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "attachment finalization is stale",
            ));
        }
        attachment.target = HubAttachmentTarget::Attached {
            codex_thread_id: codex_thread_id.clone(),
        };
        Ok(())
    }

    /// Atomically attach one new provider root to an existing active Codex
    /// thread in the same current environment route. The caller must have
    /// discovered the thread through that exact authenticated environment.
    pub fn attach_existing_provider_root(
        &mut self,
        attachment: HubProviderAttachment,
        codex_thread_id: RadioId,
        observed_thread_generation: u64,
    ) -> Result<HubThreadRoute, RadioError> {
        if observed_thread_generation == 0 {
            return Err(error(
                RadioErrorCode::Conflict,
                "observed thread generation is invalid",
            ));
        }
        let already_reserved = if let Some(existing) =
            self.attachments.get(&attachment.provider_attachment_id)
        {
            let same_identity = existing.project_id == attachment.project_id
                && existing.environment_id == attachment.environment_id
                && existing.provider_registration_id == attachment.provider_registration_id
                && existing.conversation_id == attachment.conversation_id
                && existing.provider_thread_id == attachment.provider_thread_id
                && existing.principal_id == attachment.principal_id;
            if !same_identity {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "provider attachment identity was reused",
                ));
            }
            match (&existing.target, &attachment.target) {
                (
                    HubAttachmentTarget::Attached {
                        codex_thread_id: existing_thread_id,
                    },
                    _,
                ) if existing_thread_id == &codex_thread_id => {
                    return self
                        .threads
                        .get(&codex_thread_id)
                        .filter(|route| {
                            route.driver_route_id == attachment.provider_attachment_id
                                && route.lifecycle == ThreadLifecycle::Active
                        })
                        .cloned()
                        .ok_or_else(|| {
                            error(
                                RadioErrorCode::Conflict,
                                "existing provider attachment has no active thread route",
                            )
                        });
                }
                (HubAttachmentTarget::Reserved { .. }, target) if &existing.target == target => {
                    true
                }
                _ => {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "provider attachment identity was reused",
                    ));
                }
            }
        } else {
            false
        };
        if self.attachments.values().any(|existing| {
            matches!(
                &existing.target,
                HubAttachmentTarget::Attached {
                    codex_thread_id: existing_thread_id,
                } if existing_thread_id == &codex_thread_id
            )
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "Codex thread is already attached to a provider root",
            ));
        }
        let (expected_route, next_route_generation, next_radio_fence) =
            match self.threads.get(&codex_thread_id) {
                Some(route) => {
                    if route.project_id != attachment.project_id
                        || route.environment_id != attachment.environment_id
                    {
                        return Err(error(
                            RadioErrorCode::Authority,
                            "Codex thread belongs to another project or environment",
                        ));
                    }
                    if route.lifecycle != ThreadLifecycle::Active {
                        return Err(error(
                            RadioErrorCode::InvalidState,
                            "Codex thread is not active",
                        ));
                    }
                    if self
                        .environments
                        .get(&route.environment_id)
                        .is_none_or(|environment| {
                            route.environment_route_generation != environment.route_generation
                        })
                        || observed_thread_generation < route.thread_generation
                    {
                        return Err(error(
                            RadioErrorCode::Conflict,
                            "Codex thread attachment observation is stale",
                        ));
                    }
                    (
                        Some(route.route_generation),
                        route.route_generation.checked_add(1).ok_or_else(|| {
                            error(
                                RadioErrorCode::Conflict,
                                "thread route generation overflowed",
                            )
                        })?,
                        route.radio_fence.successor()?,
                    )
                }
                None => (None, 1, RadioFence::new(1)?),
            };
        let driver_route_id = attachment.provider_attachment_id.clone();
        let project_id = attachment.project_id.clone();
        let environment_id = attachment.environment_id.clone();
        let mut next = self.clone();
        if !already_reserved {
            next.reserve_provider_attachment(attachment)?;
        }
        next.bind_thread(
            project_id,
            environment_id,
            codex_thread_id.clone(),
            driver_route_id.clone(),
            expected_route,
            next_route_generation,
            observed_thread_generation,
            next_radio_fence,
        )?;
        next.finalize_provider_attachment(
            &driver_route_id,
            &codex_thread_id,
            next_route_generation,
        )?;
        let route = next
            .threads
            .get(&codex_thread_id)
            .expect("newly attached thread route is present")
            .clone();
        *self = next;
        Ok(route)
    }

    #[must_use]
    pub fn provider(&self, id: &RadioId) -> Option<&HubProviderRegistration> {
        self.providers.get(id)
    }

    #[must_use]
    pub fn project(&self, id: &RadioId) -> Option<&HubProjectRoute> {
        self.projects.get(id)
    }

    #[must_use]
    pub fn environment(&self, id: &RadioId) -> Option<&HubEnvironmentRoute> {
        self.environments.get(id)
    }

    #[must_use]
    pub fn environment_ready(&self, id: &RadioId) -> bool {
        self.environments.contains_key(id) && !self.unavailable_environments.contains(id)
    }

    pub fn set_environment_ready(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        ready: bool,
    ) -> Result<bool, RadioError> {
        self.environments
            .get(environment_id)
            .filter(|environment| &environment.project_id == project_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if ready && self.cleanup_pending_environments.contains(environment_id) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment cleanup is incomplete",
            ));
        }
        Ok(if ready {
            self.unavailable_environments.remove(environment_id)
        } else {
            self.unavailable_environments.insert(environment_id.clone())
        })
    }

    /// Fence one exact environment route after its local runtime stops. Exact
    /// retries are idempotent; a moved route cannot be fenced by stale work.
    /// An admitted Delete already owns this fence and may finish its cleanup.
    pub fn mark_environment_unavailable(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: u64,
    ) -> Result<bool, RadioError> {
        let route = self
            .environments
            .get(environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if expected_route_generation == 0
            || &route.project_id != project_id
            || route.route_generation != expected_route_generation
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is stale",
            ));
        }
        if self
            .lifecycle_jobs
            .iter()
            .any(|job| &job.environment_id == environment_id && job.blocks_environment_cleanup())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle work is still active",
            ));
        }
        if self.unavailable_environments.contains(environment_id) {
            return Ok(false);
        }

        let mut next = self.clone();
        next.unavailable_environments.insert(environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(true)
    }

    #[must_use]
    pub fn environment_cleanup_pending(&self, environment_id: &RadioId) -> bool {
        self.cleanup_pending_environments.contains(environment_id)
    }

    /// Durably fence one exact unavailable route before its Hub-owned physical
    /// artifacts are removed. The retained route and attachment records make
    /// every crash-boundary retry exact and idempotent.
    pub fn begin_environment_cleanup(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: u64,
        expected_credential_ref: &RadioId,
    ) -> Result<bool, RadioError> {
        if self
            .creation_jobs
            .iter()
            .any(|job| job.environment_id.as_ref() == Some(environment_id))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment creation has not settled",
            ));
        }
        let route = self
            .environments
            .get(environment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "environment route is missing"))?;
        if expected_route_generation == 0
            || &route.project_id != project_id
            || route.route_generation != expected_route_generation
            || &route.session.credential_ref != expected_credential_ref
            || !self.unavailable_environments.contains(environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment cleanup fence is stale",
            ));
        }
        if self
            .lifecycle_jobs
            .iter()
            .any(|job| &job.environment_id == environment_id && job.blocks_environment_cleanup())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle work is still active",
            ));
        }
        if self.cleanup_pending_environments.contains(environment_id) {
            return Ok(false);
        }

        let mut next = self.clone();
        next.cleanup_pending_environments
            .insert(environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(true)
    }

    /// Remove one exact environment route and every Hub record owned only by
    /// that environment. Provider and project registrations, notification
    /// policy, and project-channel event deduplication remain installed.
    ///
    /// A missing route is an absence-fenced cleanup of any retained lifecycle
    /// metadata and returns `None`. A present route requires its exact
    /// generation and returns the Hub-owned SSH credential reference.
    pub fn unregister_environment(
        &mut self,
        project_id: &RadioId,
        environment_id: &RadioId,
        expected_route_generation: Option<u64>,
        expected_credential_ref: &RadioId,
    ) -> Result<Option<RadioId>, RadioError> {
        if self
            .creation_jobs
            .iter()
            .any(|job| job.environment_id.as_ref() == Some(environment_id))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment creation has not settled",
            ));
        }
        if !self.projects.contains_key(project_id) || expected_route_generation == Some(0) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment route is stale",
            ));
        }
        let credential_ref = match self.environments.get(environment_id) {
            Some(route) => {
                if &route.project_id != project_id
                    || expected_route_generation != Some(route.route_generation)
                    || &route.session.credential_ref != expected_credential_ref
                    || !self.cleanup_pending_environments.contains(environment_id)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "environment route is stale",
                    ));
                }
                Some(route.session.credential_ref.clone())
            }
            None => None,
        };
        if self.environments.iter().any(|(id, route)| {
            id != environment_id && &route.session.credential_ref == expected_credential_ref
        }) {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment credential is still owned by another environment",
            ));
        }
        let attachment_ids = self
            .attachments
            .values()
            .filter(|attachment| &attachment.environment_id == environment_id)
            .map(|attachment| attachment.provider_attachment_id.clone())
            .collect::<BTreeSet<_>>();
        let mut next = self.clone();
        if let Some(project) = next.projects.get_mut(project_id)
            && project.default_environment_id.as_ref() == Some(environment_id)
        {
            project.default_environment_id = None;
        }
        next.unavailable_environments.remove(environment_id);
        next.cleanup_pending_environments.remove(environment_id);
        next.outbox
            .retain(|_, item| !attachment_ids.contains(&item.provider_attachment_id));
        next.attachments
            .retain(|_, attachment| &attachment.environment_id != environment_id);
        next.threads
            .retain(|_, thread| &thread.environment_id != environment_id);
        next.lifecycle_jobs.retain(|job| {
            &job.environment_id != environment_id
                || (job.action == HubLifecycleAction::Delete
                    && &job.project_id == project_id
                    && job.controller_cycles > 0
                    && !job.presentation_terminal())
        });
        next.environments.remove(environment_id);
        next.validate()?;
        *self = next;
        Ok(credential_ref)
    }

    #[must_use]
    pub fn thread(&self, id: &RadioId) -> Option<&HubThreadRoute> {
        self.threads.get(id)
    }

    #[must_use]
    pub fn provider_attachment(&self, id: &RadioId) -> Option<&HubProviderAttachment> {
        self.attachments.get(id)
    }

    #[must_use]
    pub fn provider_attachment_for_thread(
        &self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
    ) -> Option<&HubProviderAttachment> {
        self.attachments.values().find(|attachment| {
            &attachment.provider_registration_id == provider_registration_id
                && &attachment.conversation_id == conversation_id
                && &attachment.provider_thread_id == provider_thread_id
        })
    }

    pub fn project_routes(&self) -> impl Iterator<Item = &HubProjectRoute> {
        self.projects.values()
    }

    pub fn provider_registrations(&self) -> impl Iterator<Item = &HubProviderRegistration> {
        self.providers.values()
    }

    pub fn environment_routes(&self) -> impl Iterator<Item = &HubEnvironmentRoute> {
        self.environments.values()
    }

    pub fn thread_routes(&self) -> impl Iterator<Item = &HubThreadRoute> {
        self.threads.values()
    }

    pub fn provider_attachments(&self) -> impl Iterator<Item = &HubProviderAttachment> {
        self.attachments.values()
    }

    pub fn pending_outbound(&self) -> impl Iterator<Item = &HubOutboxMetadata> {
        self.outbox.values()
    }

    pub fn lifecycle_jobs(&self) -> impl Iterator<Item = &HubLifecycleJob> {
        self.lifecycle_jobs.iter()
    }

    #[must_use]
    pub fn lifecycle_job(&self, job_id: &RadioId) -> Option<&HubLifecycleJob> {
        self.lifecycle_jobs.iter().find(|job| &job.job_id == job_id)
    }

    #[must_use]
    pub fn provider_count(&self) -> usize {
        self.providers.len()
    }

    #[must_use]
    pub fn project_count(&self) -> usize {
        self.projects.len()
    }

    #[must_use]
    pub fn environment_count(&self) -> usize {
        self.environments.len()
    }

    #[must_use]
    pub fn thread_count(&self) -> usize {
        self.threads.len()
    }

    #[must_use]
    pub fn attachment_count(&self) -> usize {
        self.attachments.len()
    }

    #[must_use]
    pub fn outbox_count(&self) -> usize {
        self.outbox.len()
    }

    pub fn remember_event(
        &mut self,
        provider_registration_id: &RadioId,
        conversation_id: &RadioId,
        event_id: RadioId,
        content_digest: Digest,
    ) -> Result<bool, RadioError> {
        if !self.projects.values().any(|route| {
            &route.provider_registration_id == provider_registration_id
                && &route.conversation_id == conversation_id
        }) {
            return Err(error(
                RadioErrorCode::Binding,
                "event channel is not routed",
            ));
        }
        if let Some(old) = self.event_dedup.iter().find(|old| {
            &old.provider_registration_id == provider_registration_id
                && &old.conversation_id == conversation_id
                && old.event_id == event_id
        }) {
            return if old.content_digest == content_digest {
                Ok(false)
            } else {
                Err(error(RadioErrorCode::Conflict, "event identity was reused"))
            };
        }
        if self.event_dedup.len() == MAX_HUB_EVENT_DEDUP {
            self.event_dedup.pop_front();
        }
        self.event_dedup.push_back(EventReceipt {
            provider_registration_id: provider_registration_id.clone(),
            conversation_id: conversation_id.clone(),
            event_id,
            content_digest,
        });
        Ok(true)
    }

    /// Durably accept one exact Hub-owned lifecycle operation. Exact provider
    /// redelivery is idempotent; identity reuse with changed content is not.
    #[cfg(any(unix, test))]
    pub(crate) fn accept_lifecycle_job(
        &mut self,
        job: HubLifecycleJob,
    ) -> Result<bool, RadioError> {
        if let Some(old) = self
            .lifecycle_jobs
            .iter()
            .find(|old| old.job_id == job.job_id)
        {
            return if same_lifecycle_ingress(old, &job) {
                Ok(false)
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle event identity was reused",
                ))
            };
        }
        if self
            .lifecycle_jobs
            .iter()
            .rev()
            .any(|old| old.environment_id == job.environment_id && !old.presentation_terminal())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "environment lifecycle operation is already in progress",
            ));
        }
        self.validate_new_lifecycle_job(&job)?;
        if self.creation_jobs.len()
            + self
                .lifecycle_jobs
                .iter()
                .filter(|job| !job.presentation_terminal())
                .count()
            >= MAX_HUB_LIFECYCLE_JOBS
        {
            return Err(error(
                RadioErrorCode::QueueFull,
                "creation and lifecycle capacity is full",
            ));
        }
        if self.lifecycle_jobs.len() == MAX_HUB_LIFECYCLE_JOBS {
            let delivered = self
                .lifecycle_jobs
                .iter()
                .position(HubLifecycleJob::presentation_terminal)
                .ok_or_else(|| {
                    error(
                        RadioErrorCode::QueueFull,
                        "lifecycle operation bound is full",
                    )
                })?;
            self.lifecycle_jobs.remove(delivered);
        }
        self.lifecycle_jobs.push_back(job);
        Ok(true)
    }

    pub fn record_lifecycle_controller_cycle(
        &mut self,
        job_id: &RadioId,
    ) -> Result<u8, RadioError> {
        let (environment_id, cycles) = {
            let job = self.lifecycle_job_mut(job_id)?;
            if job.result.is_some() {
                return Ok(job.controller_cycles);
            }
            if job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES {
                return Err(error(
                    RadioErrorCode::InvalidState,
                    "lifecycle controller cycle is not allowed",
                ));
            }
            job.controller_cycles += 1;
            job.controller_outcome_unknown = true;
            (job.environment_id.clone(), job.controller_cycles)
        };
        if self.environments.contains_key(&environment_id) {
            self.unavailable_environments.insert(environment_id);
        }
        Ok(cycles)
    }

    /// Close new work for one exact lifecycle target before waiting for its
    /// already-admitted driver work to finish. This is a durable pre-dispatch
    /// fence: no Controller cycle has started and an exact retry is idempotent.
    pub fn fence_lifecycle_environment(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if job.result.is_some()
            || job.controller_outcome_unknown
            || job.controller_cycles >= MAX_HUB_LIFECYCLE_CYCLES
            || !latest_lifecycle_job_is(self, &job)
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| {
                    route.project_id != job.project_id
                        || route.environment_generation != job.expected_environment_generation
                        || route.app_server_process_generation
                            != job.expected_app_server_process_generation
                })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle environment fence is stale",
            ));
        }
        if self.unavailable_environments.contains(&job.environment_id) {
            return Ok(());
        }

        let mut next = self.clone();
        next.unavailable_environments
            .insert(job.environment_id.clone());
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Retry an unchanged lifecycle only after exact proof that the preceding
    /// Controller cycle made no mutation. Stop retains its route fence; its
    /// exhausted final cycle becomes a terminal failure. The cycle count and
    /// idempotency identity remain durable and unknown outcomes cannot reopen.
    pub fn reopen_lifecycle_for_retry(
        &mut self,
        job_id: &RadioId,
        proof: HubLifecycleRetryProof<'_>,
    ) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if (job.result.is_some()
            && !(job.action == HubLifecycleAction::Stop
                && job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES))
            || job.controller_cycles == 0
            || !latest_lifecycle_job_is(self, &job)
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| {
                    route.project_id != job.project_id
                        || route.environment_generation != job.expected_environment_generation
                        || route.app_server_process_generation
                            != job.expected_app_server_process_generation
                })
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle retry proof is stale",
            ));
        }
        match proof {
            HubLifecycleRetryProof::ClientNotSent(
                RuntimeControllerClientErrorCode::Unavailable,
            ) => {}
            HubLifecycleRetryProof::ControllerFailed(receipt)
                if receipt.outcome == RuntimeControllerOutcome::Failed
                    && receipt.retryable == Some(true)
                    && job
                        .mutation_request()
                        .is_ok_and(|request| receipt.validate_for_request(&request).is_ok()) => {}
            HubLifecycleRetryProof::ClientNotSent(_)
            | HubLifecycleRetryProof::ControllerFailed(_) => {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle retry proof is not definitive",
                ));
            }
        }
        if job.action == HubLifecycleAction::Stop
            && job.controller_cycles == MAX_HUB_LIFECYCLE_CYCLES
        {
            return match proof {
                HubLifecycleRetryProof::ClientNotSent(failure) => self
                    .complete_lifecycle_controller(
                        job_id,
                        HubLifecycleResult::ClientFailure { failure },
                    ),
                HubLifecycleRetryProof::ControllerFailed(receipt) => {
                    self.apply_lifecycle_receipt(job_id, receipt.clone())
                }
            };
        }
        if !job.controller_outcome_unknown {
            return if self.environment_ready(&job.environment_id)
                != (job.action == HubLifecycleAction::Restart && job.controller_capability_running)
            {
                Err(error(
                    RadioErrorCode::Integrity,
                    "reopened lifecycle route changed availability",
                ))
            } else {
                Ok(())
            };
        }
        if !self.unavailable_environments.contains(&job.environment_id) {
            return Err(error(
                RadioErrorCode::Integrity,
                "unknown lifecycle outcome is not fenced",
            ));
        }

        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.controller_outcome_unknown = false;
        if job.action == HubLifecycleAction::Restart && job.controller_capability_running {
            next.unavailable_environments.remove(&job.environment_id);
        } else {
            next.unavailable_environments
                .insert(job.environment_id.clone());
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Atomically apply one exact Runtime Controller receipt. Successful
    /// restart receipts move the environment route and every dependent
    /// Hub fence forward together, but deliberately leave the environment
    /// unavailable until the caller proves service recovery.
    pub fn apply_lifecycle_receipt(
        &mut self,
        job_id: &RadioId,
        receipt: RuntimeControllerReceipt,
    ) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if job.action == HubLifecycleAction::Delete {
            return self.apply_delete_receipt(&job, receipt);
        }
        if let Some(old) = &job.result {
            return match old {
                HubLifecycleResult::Controller {
                    receipt: old_receipt,
                    ..
                } if old_receipt.as_ref() == &receipt => Ok(()),
                _ => Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                )),
            };
        }
        if !latest_lifecycle_job_is(self, &job) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is stale",
            ));
        }
        let route = self
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Binding,
                    "lifecycle environment route is missing",
                )
            })?;
        if job.controller_cycles == 0
            || !job.controller_outcome_unknown
            || !self.unavailable_environments.contains(&job.environment_id)
            || route.environment_generation != job.expected_environment_generation
            || route.app_server_process_generation != job.expected_app_server_process_generation
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller cycle is not durably fenced",
            ));
        }
        let request = job.mutation_request()?;
        receipt.validate_for_request(&request).map_err(|_| {
            error(
                RadioErrorCode::Conflict,
                "lifecycle controller receipt is crossed",
            )
        })?;
        let result = HubLifecycleResult::Controller {
            receipt: Box::new(receipt.clone()),
            recovery_complete: false,
        };
        if !lifecycle_result_matches(&job, &result) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is crossed",
            ));
        }

        let mut next = self.clone();
        match receipt.outcome {
            RuntimeControllerOutcome::Restarted => {
                let mut route = next
                    .environments
                    .get(&job.environment_id)
                    .filter(|route| route.project_id == job.project_id)
                    .cloned()
                    .ok_or_else(|| {
                        error(
                            RadioErrorCode::Binding,
                            "lifecycle environment route is missing",
                        )
                    })?;
                if receipt.environment_generation
                    != job.expected_environment_generation.checked_add(1)
                    || receipt.app_server_process_generation
                        != job.expected_app_server_process_generation.checked_add(1)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "lifecycle controller receipt is stale",
                    ));
                }
                let expected_route_generation = route.route_generation;
                route.route_generation =
                    route.route_generation.checked_add(1).ok_or_else(|| {
                        error(
                            RadioErrorCode::Conflict,
                            "environment route generation overflowed",
                        )
                    })?;
                route.environment_generation = receipt
                    .environment_generation
                    .expect("validated running receipt has an environment generation");
                route.app_server_process_generation = receipt
                    .app_server_process_generation
                    .expect("validated running receipt has an app-server generation");
                next.bind_environment_in_place(
                    Some(expected_route_generation),
                    route,
                    Some(job_id),
                )?;
            }
            RuntimeControllerOutcome::StoppedRetained => {
                if receipt.environment_generation != Some(job.expected_environment_generation)
                    || receipt.app_server_process_generation
                        != Some(job.expected_app_server_process_generation)
                {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "lifecycle controller receipt is stale",
                    ));
                }
            }
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {}
            RuntimeControllerOutcome::Observed
            | RuntimeControllerOutcome::Pending
            | RuntimeControllerOutcome::Deleted => {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result is crossed",
                ));
            }
        }
        let controller_outcome_unknown = receipt.outcome == RuntimeControllerOutcome::Uncertain;
        let next_job = next.lifecycle_job_mut(job_id)?;
        next_job.result = Some(result);
        next_job.controller_outcome_unknown = controller_outcome_unknown;
        if next.environments.contains_key(&job.environment_id) {
            if receipt.outcome == RuntimeControllerOutcome::Failed
                && job.action == HubLifecycleAction::Restart
            {
                if job.controller_capability_running {
                    next.unavailable_environments.remove(&job.environment_id);
                } else {
                    next.unavailable_environments
                        .insert(job.environment_id.clone());
                }
            } else {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    fn apply_delete_receipt(
        &mut self,
        job: &HubLifecycleJob,
        receipt: RuntimeControllerReceipt,
    ) -> Result<(), RadioError> {
        let result = HubLifecycleResult::Controller {
            receipt: Box::new(receipt.clone()),
            recovery_complete: false,
        };
        if job.result.as_ref() == Some(&result) {
            return Ok(());
        }
        if !latest_lifecycle_job_is(self, job)
            || job.controller_cycles == 0
            || !job.controller_outcome_unknown
            || !lifecycle_result_matches(job, &result)
            || !lifecycle_capability_facts_match(self, job)
            || self.environments.contains_key(&job.environment_id)
                && !self.unavailable_environments.contains(&job.environment_id)
            || receipt.outcome == RuntimeControllerOutcome::Deleted
                && self.environments.contains_key(&job.environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "Delete completion is outside its original cleanup",
            ));
        }
        let mut next = self.clone();
        let next_job = next.lifecycle_job_mut(&job.job_id)?;
        next_job.controller_outcome_unknown = matches!(
            receipt.outcome,
            RuntimeControllerOutcome::Pending | RuntimeControllerOutcome::Uncertain
        );
        next_job.result = Some(result);
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Open a successfully relaunched environment only after its thread and
    /// driver services have been restored against the rebased route.
    pub fn complete_lifecycle_recovery(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if !latest_lifecycle_job_is(self, &job) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle recovery is stale",
            ));
        }
        let HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } = job.result.as_ref().ok_or_else(|| {
            error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery has no controller receipt",
            )
        })?
        else {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery is not available",
            ));
        };
        if *recovery_complete {
            return Ok(());
        }
        if receipt.outcome != RuntimeControllerOutcome::Restarted {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle recovery is not available",
            ));
        }
        let route = self
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Binding,
                    "lifecycle environment route is missing",
                )
            })?;
        if receipt.environment_generation != Some(route.environment_generation)
            || receipt.app_server_process_generation != Some(route.app_server_process_generation)
            || !self.unavailable_environments.contains(&job.environment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle recovery route is stale",
            ));
        }

        let mut next = self.clone();
        let HubLifecycleResult::Controller {
            recovery_complete, ..
        } = next
            .lifecycle_job_mut(job_id)?
            .result
            .as_mut()
            .expect("validated lifecycle result remains present")
        else {
            unreachable!("validated lifecycle result remains a controller receipt")
        };
        *recovery_complete = true;
        next.unavailable_environments.remove(&job.environment_id);
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Reject an admitted lifecycle before any Controller cycle. A Stop keeps
    /// its existing exact route unavailable; other untouched lifecycle targets
    /// retain the availability recorded at admission.
    pub fn reject_lifecycle_while_busy(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        let result = HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        };
        if let Some(old) = &job.result {
            return if old == &result {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                ))
            };
        }
        if !latest_lifecycle_job_is(self, &job)
            || job.controller_cycles != 0
            || job.controller_outcome_unknown
            || self
                .environments
                .get(&job.environment_id)
                .is_none_or(|route| route.project_id != job.project_id)
            || (self.environment_ready(&job.environment_id) != job.controller_capability_running
                && (job.action == HubLifecycleAction::Restart
                    || self.environment_ready(&job.environment_id)))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle busy rejection is stale",
            ));
        }

        let mut next = self.clone();
        next.lifecycle_job_mut(job_id)?.result = Some(result);
        if job.action == HubLifecycleAction::Restart && job.controller_capability_running {
            next.unavailable_environments.remove(&job.environment_id);
        } else {
            next.unavailable_environments
                .insert(job.environment_id.clone());
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    /// Persist a terminal client-side failure, or delegate a controller
    /// receipt to its atomic route-transition path.
    pub fn complete_lifecycle_controller(
        &mut self,
        job_id: &RadioId,
        result: HubLifecycleResult,
    ) -> Result<(), RadioError> {
        if let HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } = result
        {
            if recovery_complete {
                return Err(error(
                    RadioErrorCode::InvalidState,
                    "lifecycle recovery cannot be pre-completed",
                ));
            }
            return self.apply_lifecycle_receipt(job_id, *receipt);
        }

        let job = self
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))?;
        if result
            == (HubLifecycleResult::ClientFailure {
                failure: RuntimeControllerClientErrorCode::Rejected,
            })
            && job.result.is_none()
            && job.controller_cycles == 0
        {
            return self.reject_lifecycle_while_busy(job_id);
        }
        if let Some(old) = &job.result
            && !(job.action == HubLifecycleAction::Delete
                && job.controller_outcome_unknown
                && result
                    == (HubLifecycleResult::ClientFailure {
                        failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                    }))
        {
            return if old == &result {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle controller result changed",
                ))
            };
        }
        if !latest_lifecycle_job_is(self, &job) || !lifecycle_result_matches(&job, &result) {
            return Err(error(
                RadioErrorCode::Conflict,
                "lifecycle controller result is crossed",
            ));
        }
        let HubLifecycleResult::ClientFailure { failure } = &result else {
            unreachable!("controller receipt results return through apply_lifecycle_receipt")
        };
        let outcome_unknown = *failure == RuntimeControllerClientErrorCode::OutcomeUnknown;
        if outcome_unknown
            && (job.controller_cycles == 0
                || !job.controller_outcome_unknown
                || (self.environments.contains_key(&job.environment_id)
                    && !self.unavailable_environments.contains(&job.environment_id)))
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "unknown lifecycle outcome is not durably fenced",
            ));
        }
        let mut next = self.clone();
        let next_job = next.lifecycle_job_mut(job_id)?;
        next_job.result = Some(result);
        next_job.controller_outcome_unknown = outcome_unknown;
        if next.environments.contains_key(&job.environment_id) {
            if outcome_unknown || job.action != HubLifecycleAction::Restart {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            } else if job.controller_capability_running {
                next.unavailable_environments.remove(&job.environment_id);
            } else {
                next.unavailable_environments
                    .insert(job.environment_id.clone());
            }
        }
        next.validate()?;
        *self = next;
        Ok(())
    }

    pub fn record_lifecycle_delivery_attempt(
        &mut self,
        job_id: &RadioId,
        delivery_unknown: bool,
    ) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if !job.presentation_pending() {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation is not pending",
            ));
        }
        job.delivery_attempts = job.delivery_attempts.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "lifecycle delivery attempt count overflowed",
            )
        })?;
        job.delivery_unknown = delivery_unknown;
        Ok(())
    }

    pub fn complete_lifecycle_delivery(
        &mut self,
        job_id: &RadioId,
        provider_message_id: RadioId,
    ) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if job.result.is_none() || job.recovery_pending() || job.delivery_attempts == 0 {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation has not been attempted",
            ));
        }
        if let Some(old) = &job.provider_message_id {
            return if old == &provider_message_id {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "lifecycle provider message identity changed",
                ))
            };
        }
        job.provider_message_id = Some(provider_message_id);
        job.delivery_unknown = false;
        self.retire_delivered_delete(job_id);
        Ok(())
    }

    /// Record a provider-declared permanent presentation failure. The
    /// deterministic presentation identity remains in the bounded job log for
    /// exact ingress deduplication, but it no longer blocks later work.
    pub fn fail_lifecycle_delivery(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self.lifecycle_job_mut(job_id)?;
        if job.result.is_none()
            || job.recovery_pending()
            || job.provider_message_id.is_some()
            || job.delivery_attempts == 0
        {
            return Err(error(
                RadioErrorCode::InvalidState,
                "lifecycle presentation failure is not pending",
            ));
        }
        job.delivery_unknown = false;
        self.retire_delivered_delete(job_id);
        Ok(())
    }

    fn retire_delivered_delete(&mut self, job_id: &RadioId) {
        self.lifecycle_jobs.retain(|job| {
            &job.job_id != job_id
                || !matches!(
                    &job.result,
                    Some(HubLifecycleResult::Controller { receipt, .. })
                        if receipt.outcome == RuntimeControllerOutcome::Deleted
                )
        });
    }

    fn lifecycle_job_mut(&mut self, job_id: &RadioId) -> Result<&mut HubLifecycleJob, RadioError> {
        self.lifecycle_jobs
            .iter_mut()
            .find(|job| &job.job_id == job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "lifecycle job is missing"))
    }

    #[cfg(any(unix, test))]
    fn validate_new_lifecycle_job(&self, job: &HubLifecycleJob) -> Result<(), RadioError> {
        self.projects.get(&job.project_id).ok_or_else(|| {
            error(
                RadioErrorCode::Binding,
                "lifecycle project is not registered",
            )
        })?;
        let route = self.environments.get(&job.environment_id);
        let retries_failed_stop = job.action != HubLifecycleAction::Restart
            && job.controller_capability_running
            && !self.environment_ready(&job.environment_id)
            && self
                .lifecycle_jobs
                .iter()
                .rev()
                .find(|previous| previous.environment_id == job.environment_id)
                .is_some_and(|previous| {
                    let failed = match previous.result.as_ref() {
                        Some(HubLifecycleResult::ClientFailure { .. }) => true,
                        Some(HubLifecycleResult::Controller { receipt, .. }) => {
                            receipt.outcome == RuntimeControllerOutcome::Failed
                        }
                        None => false,
                    };
                    previous.action == job.action
                        && previous.presentation_terminal()
                        && !previous.controller_outcome_unknown
                        && previous.project_id == job.project_id
                        && previous.runtime_id == job.runtime_id
                        && previous.profile_id == job.profile_id
                        && previous.profile_generation == job.profile_generation
                        && previous.expected_environment_generation
                            == job.expected_environment_generation
                        && previous.expected_app_server_process_generation
                            == job.expected_app_server_process_generation
                        && failed
                });
        if route.is_none_or(|route| {
            route.project_id != job.project_id
                || route.environment_generation != job.expected_environment_generation
                || route.app_server_process_generation != job.expected_app_server_process_generation
        }) || job.profile_generation == 0
            || self
                .cleanup_pending_environments
                .contains(&job.environment_id)
            || job.expected_environment_generation == 0
            || job.expected_app_server_process_generation == 0
            || (self.environment_ready(&job.environment_id) != job.controller_capability_running
                && !retries_failed_stop)
            || !lifecycle_capability_revision(job)
                .is_ok_and(|revision| revision == job.controller_capability_revision)
            || job.controller_cycles != 0
            || job.controller_outcome_unknown
            || job.result.is_some()
            || job.delivery_attempts != 0
            || job.delivery_unknown
            || job.provider_message_id.is_some()
        {
            return Err(error(
                RadioErrorCode::Authority,
                "lifecycle job is outside its registered route",
            ));
        }
        Ok(())
    }

    pub fn queue_outbound(&mut self, item: HubOutboxMetadata) -> Result<(), RadioError> {
        if item.delivery_attempts != 0 || item.delivery_unknown {
            return Err(error(
                RadioErrorCode::Conflict,
                "new outbox item has delivery history",
            ));
        }
        self.validate_outbox(&item)?;
        if let Some(old) = self.outbox.get(&item.presentation_id) {
            return if old == &item {
                Ok(())
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "presentation ID was reused",
                ))
            };
        }
        if self.outbox.len() == MAX_HUB_OUTBOX_METADATA {
            return Err(error(RadioErrorCode::QueueFull, "outbox bound is full"));
        }
        self.outbox.insert(item.presentation_id.clone(), item);
        Ok(())
    }

    pub fn record_delivery_attempt(
        &mut self,
        presentation_id: &RadioId,
        delivery_unknown: bool,
    ) -> Result<(), RadioError> {
        let item = self
            .outbox
            .get_mut(presentation_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "presentation is not queued"))?;
        item.delivery_attempts = item.delivery_attempts.checked_add(1).ok_or_else(|| {
            error(
                RadioErrorCode::Conflict,
                "delivery attempt count overflowed",
            )
        })?;
        item.delivery_unknown = delivery_unknown;
        Ok(())
    }

    pub fn complete_outbound(&mut self, presentation_id: &RadioId) -> Result<(), RadioError> {
        self.outbox
            .remove(presentation_id)
            .map(|_| ())
            .ok_or_else(|| error(RadioErrorCode::Binding, "presentation is not queued"))
    }

    fn validate_outbox(&self, item: &HubOutboxMetadata) -> Result<(), RadioError> {
        let attachment = self
            .attachments
            .get(&item.provider_attachment_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "outbox attachment is missing"))?;
        let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target else {
            return Err(error(
                RadioErrorCode::Conflict,
                "outbox attachment is not finalized",
            ));
        };
        if self
            .environments
            .get(&attachment.environment_id)
            .is_none_or(|route| route.route_generation != item.environment_route_generation)
            || self.threads.get(codex_thread_id).is_none_or(|route| {
                route.environment_route_generation != item.environment_route_generation
                    || route.route_generation != item.thread_route_generation
            })
        {
            return Err(error(RadioErrorCode::Conflict, "outbox route is stale"));
        }
        Ok(())
    }

    fn bytes(&self) -> Result<Vec<u8>, RadioError> {
        self.validate()?;
        let value = serde_json::to_value(self)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state is not serializable"))?;
        let bytes = canonical_json_bytes(&value)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state is not canonical"))?;
        // Preserve room for the immutable timestamp and presentation revision
        // during every intervening commit, before Slack can accept Ready.
        let pending_ready = self
            .creation_jobs
            .iter()
            .filter(|job| job.ready_publication_pending())
            .count();
        if bytes.len() as u64 + pending_ready as u64 * 164 > MAX_STATE_BYTES {
            return Err(error(
                RadioErrorCode::QueueFull,
                "Hub Ready confirmation capacity is full",
            ));
        }
        Ok(bytes)
    }

    fn restore(bytes: &[u8]) -> Result<Self, RadioError> {
        let value =
            crate::storage_compat::metadata(bytes, crate::storage_compat::MetadataKind::Hub)?;
        let state: Self = serde_json::from_value(value)
            .map_err(|_| error(RadioErrorCode::Integrity, "Hub state JSON is not strict"))?;
        state.validate()?;
        Ok(state)
    }

    fn validate(&self) -> Result<(), RadioError> {
        let invalid = self.version != HUB_STATE_VERSION
            || (self.mode.enabled && (self.mode.panic_locked || self.mode.launch_disabled))
            || self.providers.len() > MAX_PROVIDERS
            || self.projects.len() > MAX_PROJECTS
            || self.project_setups.len() > MAX_PROJECTS
            || self.historical_projects.len() > MAX_ATTACHMENTS + MAX_HUB_LIFECYCLE_JOBS
            || self
                .active_provider_registration_id
                .as_ref()
                .is_some_and(|id| !self.providers.contains_key(id))
            || self.project_setups.iter().any(|(id, setup)| {
                id != &setup.project_id
                    || setup
                        .provider_registration_id
                        .as_ref()
                        .is_some_and(|provider| !self.providers.contains_key(provider))
                    || (setup.ready
                        && (setup.failure.is_some()
                            || self.projects.get(id).is_none_or(|route| {
                                Some(&route.provider_registration_id)
                                    != setup.provider_registration_id.as_ref()
                                    || Some(&route.conversation_id)
                                        != setup.conversation_id.as_ref()
                                    || setup.owner_user_id.as_ref().is_none_or(|owner| {
                                        !route.authorized_principals.contains(owner)
                                    })
                            })))
            })
            || self.historical_projects.iter().any(|route| {
                !self.projects.contains_key(&route.project_id)
                    || !self.providers.contains_key(&route.provider_registration_id)
                    || route.authorized_principals.is_empty()
                    || route.authorized_principals.len() > MAX_ACL_PRINCIPALS
            })
            || self.environments.len() > MAX_ENVIRONMENTS
            || self.unavailable_environments.len() > self.environments.len()
            || self.cleanup_pending_environments.len() > self.unavailable_environments.len()
            || self.threads.len() > MAX_THREADS
            || self.attachments.len() > MAX_ATTACHMENTS
            || self.event_dedup.len() > MAX_HUB_EVENT_DEDUP
            || self.outbox.len() > MAX_HUB_OUTBOX_METADATA
            || self.lifecycle_jobs.len() > MAX_HUB_LIFECYCLE_JOBS
            || self.creation_jobs.len()
                + self
                    .lifecycle_jobs
                    .iter()
                    .filter(|job| !job.presentation_terminal())
                    .count()
                > MAX_HUB_LIFECYCLE_JOBS
            || self.creation_jobs.iter().any(|job| {
                !job.valid_record()
                    || !self.projects.contains_key(&job.project_id)
                    || !self.providers.contains_key(&job.provider_registration_id)
                    || job.provider_attachment_id.as_ref().is_some_and(|id| {
                        self.attachments.get(id).is_none_or(|attachment| {
                            attachment.project_id != job.project_id
                                || attachment.provider_registration_id
                                    != job.provider_registration_id
                                || attachment.conversation_id != job.conversation_id
                                || Some(&attachment.provider_thread_id)
                                    != job.provider_thread_id.as_ref()
                                || Some(&attachment.environment_id) != job.environment_id.as_ref()
                                || attachment.principal_id != job.principal_id
                                || (attachment.input_after.is_some()
                                    != (job.ready_delivery
                                        == Some(HubCreationReadyDelivery::Confirmed)))
                        })
                    })
            })
            || creation_jobs_collide(&self.creation_jobs)
            || self
                .providers
                .iter()
                .any(|(id, registration)| id != &registration.provider_registration_id)
            || provider_registrations_collide(self.providers.values())
            || self.projects.iter().any(|(id, route)| {
                id != &route.project_id
                    || !self.providers.contains_key(&route.provider_registration_id)
                    || route.authorized_principals.is_empty()
                    || route.authorized_principals.len() > MAX_ACL_PRINCIPALS
                    || route.display_name.as_deref().is_some_and(|name| {
                        !(1..=150).contains(&name.chars().count())
                            || name.chars().any(char::is_control)
                    })
                    || route
                        .default_environment_id
                        .as_ref()
                        .is_some_and(|environment_id| {
                            self.environments
                                .get(environment_id)
                                .is_none_or(|environment| {
                                    environment.project_id != route.project_id
                                })
                        })
            })
            || project_routes_collide(self.projects.values())
            || self.environments.iter().any(|(id, route)| {
                id != &route.environment_id
                    || route.route_generation == 0
                    || route.environment_generation == 0
                    || route.app_server_process_generation == 0
                    || route.session.port == 0
                    || route.driver_compatibility.validate().is_err()
                    || !self.projects.contains_key(&route.project_id)
            })
            || environment_routes_collide(self.environments.values())
            || self
                .unavailable_environments
                .iter()
                .any(|id| !self.environments.contains_key(id))
            || self
                .cleanup_pending_environments
                .iter()
                .any(|id| !self.unavailable_environments.contains(id))
            || self.threads.iter().any(|(id, route)| {
                id != &route.codex_thread_id
                    || route.route_generation == 0
                    || route.thread_generation == 0
                    || self
                        .environments
                        .get(&route.environment_id)
                        .is_none_or(|environment| {
                            environment.project_id != route.project_id
                                || route.environment_route_generation > environment.route_generation
                        })
            })
            || thread_routes_collide(self.threads.values())
            || self.attachments.iter().any(|(id, attachment)| {
                id != &attachment.provider_attachment_id || !attachment_matches(self, attachment)
            })
            || attachment_routes_collide(self.attachments.values())
            || self.event_dedup.iter().any(|receipt| {
                !self.projects.values().any(|route| {
                    route.provider_registration_id == receipt.provider_registration_id
                        && route.conversation_id == receipt.conversation_id
                })
            })
            || event_receipts_collide(&self.event_dedup)
            || self.outbox.iter().any(|(id, item)| {
                id != &item.presentation_id
                    || item.environment_route_generation == 0
                    || item.thread_route_generation == 0
                    || self
                        .attachments
                        .get(&item.provider_attachment_id)
                        .is_none_or(|attachment| {
                            !matches!(attachment.target, HubAttachmentTarget::Attached { .. })
                        })
            })
            || self
                .lifecycle_jobs
                .iter()
                .any(|job| !lifecycle_job_matches(self, job))
            || lifecycle_jobs_collide(&self.lifecycle_jobs);
        if invalid {
            Err(error(
                RadioErrorCode::Integrity,
                "Hub state is inconsistent",
            ))
        } else {
            Ok(())
        }
    }
}

#[cfg_attr(not(unix), allow(dead_code))]
impl HubState {
    pub(crate) fn creation_jobs(&self) -> impl Iterator<Item = &HubCreationJob> {
        self.creation_jobs.iter()
    }

    pub(crate) fn creation_job(&self, job_id: &RadioId) -> Option<&HubCreationJob> {
        self.creation_jobs.iter().find(|job| &job.job_id == job_id)
    }

    pub(crate) fn creation_for_root(
        &self,
        provider: &RadioId,
        conversation: &RadioId,
        root: &RadioId,
    ) -> Option<&HubCreationJob> {
        self.creation_jobs.iter().find(|job| {
            &job.provider_registration_id == provider
                && &job.conversation_id == conversation
                && job.provider_thread_id.as_ref() == Some(root)
        })
    }

    /// Check an admitted native operation before expiring or re-resolving its
    /// original selection. The live caller still authenticates the principal.
    pub(crate) fn creation_seen(
        &self,
        provider: &RadioId,
        job_id: &RadioId,
        digest: &Digest,
    ) -> Result<bool, RadioError> {
        let previous = self
            .creation_job(job_id)
            .filter(|job| &job.provider_registration_id == provider)
            .map(|job| &job.content_digest)
            .or_else(|| {
                self.event_dedup
                    .iter()
                    .find(|event| {
                        &event.provider_registration_id == provider && &event.event_id == job_id
                    })
                    .map(|event| &event.content_digest)
            });
        match previous {
            Some(previous) if previous != digest => Err(error(
                RadioErrorCode::Conflict,
                "creation identity was reused with a changed selection",
            )),
            Some(_) => Ok(true),
            None => Ok(false),
        }
    }

    pub(crate) fn creation_authority_current(&self, job: &HubCreationJob) -> bool {
        self.mode.enabled()
            && self
                .providers
                .get(&job.provider_registration_id)
                .is_some_and(|provider| {
                    provider.installation_id == job.provider.installation_id
                        && provider.tenant_id == job.provider.tenant_id
                        && provider.application_id == job.provider.application_id
                        && provider.owner_user_id == job.principal_id
                })
            && self.projects.get(&job.project_id).is_some_and(|project| {
                project.provider_registration_id == job.provider_registration_id
                    && project.project_channel_registration_id
                        == job.project_channel_registration_id
                    && project.conversation_id == job.conversation_id
                    && project.authorized_principals.contains(&job.principal_id)
            })
    }

    pub(crate) fn creation_target_ready(&self, job: &HubCreationJob) -> bool {
        if !self.creation_authority_current(job) {
            return false;
        }
        let Some(environment) = job
            .environment_id
            .as_ref()
            .and_then(|id| self.environment(id))
        else {
            return false;
        };
        if environment.project_id != job.project_id
            || !self.environment_ready(&environment.environment_id)
        {
            return false;
        }
        match &job.target {
            HubCreationTarget::Reuse {
                environment_id,
                route_revision,
            } => {
                &environment.environment_id == environment_id
                    && Self::creation_route_revision(environment)
                        .is_ok_and(|current| &current == route_revision)
            }
            HubCreationTarget::Fresh { request } => {
                let Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) = job.receipt.as_deref()
                else {
                    return false;
                };
                receipt.outcome == FreshOutcome::Created
                    && receipt.environment_generation == Some(environment.environment_generation)
                    && receipt.app_server_process_generation
                        == Some(environment.app_server_process_generation)
                    && receipt.runtime_id == request.runtime_id
                    && receipt.project_id.as_str() == environment.project_id.as_str()
                    && receipt
                        .environment_id
                        .as_ref()
                        .is_some_and(|id| id.as_str() == environment.environment_id.as_str())
            }
            HubCreationTarget::Runtime {
                request,
                credential_ref,
            } => {
                matches!(job.receipt.as_deref(), Some(RuntimeControllerRemoteReceipt::Launch(receipt))
                    if receipt.stage == RuntimeLaunchStage::Completed
                        && !receipt.cancellation_requested
                        && receipt.runtime_id == request.runtime_id
                        && receipt.project_id.as_str() == environment.project_id.as_str()
                        && receipt.environment_id.as_str() == environment.environment_id.as_str()
                        && environment.session.credential_ref == *credential_ref
                        && receipt.session_endpoint.as_ref().is_some_and(|endpoint|
                            endpoint.container_id.as_str() == environment.session.host.as_str()
                                && endpoint.port == environment.session.port
                                && endpoint.user == environment.session.user.as_str()))
            }
        }
    }

    pub(crate) fn creation_route_revision(
        environment: &HubEnvironmentRoute,
    ) -> Result<Digest, RadioError> {
        let value = serde_json::to_value(environment).map_err(|_| {
            error(
                RadioErrorCode::Integrity,
                "creation route cannot be encoded",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            error(
                RadioErrorCode::Integrity,
                "creation route cannot be canonicalized",
            )
        })
    }

    pub(crate) fn admit_creation(&mut self, job: HubCreationJob) -> Result<bool, RadioError> {
        if let Some(old) = self.creation_job(&job.job_id) {
            return if old.same_ingress(&job) {
                Ok(false)
            } else {
                Err(error(
                    RadioErrorCode::Conflict,
                    "creation identity conflicts",
                ))
            };
        }
        if self.creation_seen(
            &job.provider_registration_id,
            &job.job_id,
            &job.content_digest,
        )? {
            return Ok(false);
        }
        if !self.creation_authority_current(&job)
            || job.progress != HubCreationProgress::Admitted
            || job.provider_thread_id.is_some()
            || job.provider_attachment_id.is_some()
            || job.retry_key.is_some()
            || job.cancel_key.is_some()
            || job.cancel_confirmed
            || job.runtime_operation_id.is_some()
            || job.receipt.is_some()
            || job.presented_revision.is_some()
        {
            return Err(error(
                RadioErrorCode::Authority,
                "creation admission is invalid",
            ));
        }
        match &job.target {
            HubCreationTarget::Reuse { environment_id, .. }
                if job.environment_id.as_ref() == Some(environment_id)
                    && self.creation_target_ready(&job) => {}
            HubCreationTarget::Fresh { request }
                if job.environment_id.is_none()
                    && request.project_id.as_str() == job.project_id.as_str()
                    && RuntimeControllerRemoteRequest::CreateFresh((**request).clone())
                        .validate()
                        .is_ok() => {}
            HubCreationTarget::Runtime { request, .. }
                if job.environment_id.is_none()
                    && request.project_id.as_str() == job.project_id.as_str()
                    && request.validate().is_ok() => {}
            _ => {
                return Err(error(
                    RadioErrorCode::Authority,
                    "creation target is invalid",
                ));
            }
        }
        if self.creation_jobs.len()
            + self
                .lifecycle_jobs
                .iter()
                .filter(|job| !job.presentation_terminal())
                .count()
            >= MAX_HUB_LIFECYCLE_JOBS
        {
            return Err(error(
                RadioErrorCode::QueueFull,
                "creation and lifecycle capacity is full",
            ));
        }
        if !job.valid_record() {
            return Err(error(
                RadioErrorCode::QueueFull,
                "creation metadata is invalid or exceeds its bound",
            ));
        }
        self.creation_jobs.push_back(job);
        Ok(true)
    }

    fn creation_job_mut(&mut self, job_id: &RadioId) -> Result<&mut HubCreationJob, RadioError> {
        self.creation_jobs
            .iter_mut()
            .find(|job| &job.job_id == job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))
    }

    pub(crate) fn record_creation_root(
        &mut self,
        job_id: &RadioId,
        root: RadioId,
    ) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        if job
            .provider_thread_id
            .as_ref()
            .is_some_and(|previous| previous != &root)
        {
            return Err(error(RadioErrorCode::Conflict, "creation root changed"));
        }
        job.provider_thread_id = Some(root);
        if job.progress == HubCreationProgress::Admitted {
            job.progress = match job.target {
                HubCreationTarget::Reuse { .. } => HubCreationProgress::Connecting,
                HubCreationTarget::Fresh { .. } | HubCreationTarget::Runtime { .. } => {
                    HubCreationProgress::Queued
                }
            };
        }
        Ok(())
    }

    /// Commit this marker before submitting the first Controller request. Once
    /// durable, recovery must treat the request as possibly sent.
    pub(crate) fn mark_creation_dispatched(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        if job.progress != HubCreationProgress::Queued
            || matches!(job.target, HubCreationTarget::Reuse { .. })
            || !job.valid_record()
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation is not queued for dispatch",
            ));
        }
        job.progress = HubCreationProgress::Preparing;
        Ok(())
    }

    pub(crate) fn record_creation_result(
        &mut self,
        job_id: &RadioId,
        request: &RuntimeControllerRemoteRequest,
        receipt: RuntimeControllerRemoteReceipt,
    ) -> Result<(), RadioError> {
        let mut next = self.clone();
        let job = next.creation_job_mut(job_id)?;
        if matches!(
            job.progress,
            HubCreationProgress::Admitted
                | HubCreationProgress::Queued
                | HubCreationProgress::Ready
                | HubCreationProgress::Cancelled
        ) || job.controller_request().as_ref() != Some(request)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation result is crossed",
            ));
        }
        receipt
            .validate_for_request(request)
            .map_err(|_| error(RadioErrorCode::Conflict, "creation receipt is invalid"))?;
        match &receipt {
            RuntimeControllerRemoteReceipt::Fresh(receipt) => {
                if receipt.project_id.as_str() != job.project_id.as_str() {
                    return Err(error(
                        RadioErrorCode::Conflict,
                        "creation receipt changed its project",
                    ));
                }
                if let Some(environment_id) = &receipt.environment_id {
                    let id = RadioId::new(environment_id.as_str().to_owned())?;
                    if job.environment_id.as_ref().is_some_and(|old| old != &id) {
                        return Err(error(
                            RadioErrorCode::Conflict,
                            "creation environment changed",
                        ));
                    }
                    job.environment_id = Some(id);
                }
                job.progress = match receipt.outcome {
                    FreshOutcome::Created | FreshOutcome::Failed
                        if job.cancel_key.is_some() && job.cancel_confirmed =>
                    {
                        HubCreationProgress::Cancelled
                    }
                    FreshOutcome::Pending | FreshOutcome::Uncertain
                        if receipt.cancellation_requested == Some(true) =>
                    {
                        HubCreationProgress::CancelPending
                    }
                    FreshOutcome::Pending => HubCreationProgress::Preparing,
                    FreshOutcome::Created => {
                        if receipt.cancellation_requested == Some(true) {
                            HubCreationProgress::Cancelled
                        } else {
                            HubCreationProgress::Connecting
                        }
                    }
                    FreshOutcome::Failed => HubCreationProgress::Failed,
                    FreshOutcome::Uncertain => HubCreationProgress::Uncertain,
                    FreshOutcome::Cancelled => HubCreationProgress::Cancelled,
                };
            }
            RuntimeControllerRemoteReceipt::FreshCancel(receipt) => {
                job.cancel_confirmed = receipt.outcome != FreshCancelOutcome::Failed;
                job.progress = match receipt.outcome {
                    FreshCancelOutcome::Cancelled => HubCreationProgress::Cancelled,
                    FreshCancelOutcome::ReconciliationRequired => {
                        HubCreationProgress::CancelPending
                    }
                    FreshCancelOutcome::AlreadyTerminal => HubCreationProgress::Preparing,
                    FreshCancelOutcome::Failed => HubCreationProgress::Failed,
                };
            }
            RuntimeControllerRemoteReceipt::Launch(receipt) => {
                if receipt.project_id.as_str() != job.project_id.as_str()
                    || job
                        .runtime_operation_id
                        .as_ref()
                        .is_some_and(|id| id != &receipt.operation_id)
                    || job
                        .environment_id
                        .as_ref()
                        .is_some_and(|id| id.as_str() != receipt.environment_id.as_str())
                {
                    return Err(error(RadioErrorCode::Conflict, "creation identity changed"));
                }
                job.runtime_operation_id = Some(receipt.operation_id.clone());
                job.environment_id =
                    Some(RadioId::new(receipt.environment_id.as_str().to_owned())?);
                let settled = matches!(
                    receipt.stage,
                    RuntimeLaunchStage::Completed
                        | RuntimeLaunchStage::FailedNoEffect
                        | RuntimeLaunchStage::FailedRetained
                );
                if receipt.operation == RuntimeLaunchOperation::CancelRuntimeEnvironment {
                    job.cancel_confirmed = true;
                }
                job.progress =
                    if (receipt.cancellation_requested || job.cancel_confirmed) && settled {
                        HubCreationProgress::Cancelled
                    } else if job.cancel_key.is_some() || receipt.cancellation_requested {
                        HubCreationProgress::CancelPending
                    } else {
                        match receipt.stage {
                            RuntimeLaunchStage::Completed => HubCreationProgress::Connecting,
                            RuntimeLaunchStage::FailedNoEffect
                            | RuntimeLaunchStage::FailedRetained => HubCreationProgress::Failed,
                            RuntimeLaunchStage::Uncertain => HubCreationProgress::Uncertain,
                            _ => HubCreationProgress::Preparing,
                        }
                    };
            }
            RuntimeControllerRemoteReceipt::Retained(_) => {
                return Err(error(
                    RadioErrorCode::Conflict,
                    "creation received a result for another lifecycle",
                ));
            }
        }
        job.receipt = Some(Box::new(receipt));
        job.client_failure = None;
        next.validate()?;
        *self = next;
        Ok(())
    }

    pub(crate) fn request_creation_retry(
        &mut self,
        job_id: &RadioId,
        key: HostControlId,
    ) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        if !job.can_retry() {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation cannot retry in its current state",
            ));
        }
        // An unacknowledged transport result repeats the exact request. Only a
        // known admitted failed attempt can receive a new explicit retry key.
        if job.client_failure.is_none()
            && (job.runtime_operation_id.is_some()
                || matches!(job.receipt.as_deref(), Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) if receipt.operation_id.is_some()))
        {
            job.retry_key = Some(key);
        }
        if matches!(job.target, HubCreationTarget::Runtime { .. }) {
            job.cancel_key = None;
            job.cancel_confirmed = false;
        }
        job.receipt = None;
        job.client_failure = None;
        job.progress = HubCreationProgress::Preparing;
        Ok(())
    }

    pub(crate) fn request_creation_cancel(
        &mut self,
        job_id: &RadioId,
        key: HostControlId,
    ) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if !job.can_cancel() {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation cancellation is no longer available",
            ));
        }
        self.unused_creation_attachment(job)?;
        let locally_cancellable = matches!(job.target, HubCreationTarget::Reuse { .. })
            || matches!(
                job.progress,
                HubCreationProgress::Admitted | HubCreationProgress::Queued
            )
            || (job.progress == HubCreationProgress::Failed
                && job.client_failure.is_none()
                && job.retry_key.is_none()
                && job.environment_id.is_none()
                && matches!(job.receipt.as_deref(), Some(RuntimeControllerRemoteReceipt::Fresh(receipt))
                    if receipt.operation_id.is_none() && receipt.attempt.is_none()));
        let job = self.creation_job_mut(job_id)?;
        if locally_cancellable {
            job.progress = HubCreationProgress::Cancelled;
        } else {
            job.cancel_key = Some(key);
            job.progress = HubCreationProgress::CancelPending;
        }
        Ok(())
    }

    fn unused_creation_attachment<'a>(
        &'a self,
        job: &HubCreationJob,
    ) -> Result<Option<&'a HubProviderAttachment>, RadioError> {
        let Some(attachment_id) = &job.provider_attachment_id else {
            return Ok(None);
        };
        let attachment = self
            .attachments
            .get(attachment_id)
            .filter(|attachment| {
                attachment.provider_attachment_id == *attachment_id
                    && attachment.project_id == job.project_id
                    && attachment.provider_registration_id == job.provider_registration_id
                    && attachment.conversation_id == job.conversation_id
                    && Some(&attachment.provider_thread_id) == job.provider_thread_id.as_ref()
                    && Some(&attachment.environment_id) == job.environment_id.as_ref()
                    && attachment.principal_id == job.principal_id
                    && matches!(attachment.target, HubAttachmentTarget::Reserved { .. })
            })
            .ok_or_else(|| {
                error(
                    RadioErrorCode::Conflict,
                    "creation no longer owns an unused reservation",
                )
            })?;
        if self
            .threads
            .values()
            .any(|thread| thread.driver_route_id == *attachment_id)
            || self
                .outbox
                .values()
                .any(|item| item.provider_attachment_id == *attachment_id)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation reservation already has task work",
            ));
        }
        Ok(Some(attachment))
    }

    /// The live coordinator first stops the matching service and verifies its
    /// empty core state, then removes only that reservation's local artifacts.
    pub(crate) fn release_cancelled_creation_attachment(
        &mut self,
        job_id: &RadioId,
    ) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if job.progress != HubCreationProgress::Cancelled || job.ready_publication_pending() {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation cancellation is not settled",
            ));
        }
        let attachment_id = self
            .unused_creation_attachment(job)?
            .map(|attachment| attachment.provider_attachment_id.clone());
        if let Some(attachment_id) = attachment_id {
            self.attachments.remove(&attachment_id);
            self.creation_job_mut(job_id)?.provider_attachment_id = None;
        }
        Ok(())
    }

    pub(crate) fn record_creation_client_failure(
        &mut self,
        job_id: &RadioId,
        failure: RuntimeControllerClientErrorCode,
    ) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        job.client_failure = Some(failure);
        job.progress = if job.cancel_key.is_some() {
            HubCreationProgress::CancelPending
        } else if matches!(
            failure,
            RuntimeControllerClientErrorCode::OutcomeUnknown
                | RuntimeControllerClientErrorCode::Protocol
        ) {
            HubCreationProgress::Uncertain
        } else {
            HubCreationProgress::Failed
        };
        Ok(())
    }

    pub(crate) fn reserve_creation_attachment(
        &mut self,
        job_id: &RadioId,
        attachment: HubProviderAttachment,
    ) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if !self.creation_target_ready(job)
            || job.progress != HubCreationProgress::Connecting
            || job.provider_thread_id.as_ref() != Some(&attachment.provider_thread_id)
            || job.environment_id.as_ref() != Some(&attachment.environment_id)
            || job.project_id != attachment.project_id
            || job.provider_registration_id != attachment.provider_registration_id
            || job.principal_id != attachment.principal_id
            || job.conversation_id != attachment.conversation_id
        {
            return Err(error(
                RadioErrorCode::Authority,
                "creation attachment is crossed or not ready",
            ));
        }
        if job.provider_attachment_id.as_ref() == Some(&attachment.provider_attachment_id)
            && self.provider_attachment(&attachment.provider_attachment_id) == Some(&attachment)
        {
            return Ok(());
        }
        let attachment_id = attachment.provider_attachment_id.clone();
        self.reserve_provider_attachment(attachment)?;
        self.creation_job_mut(job_id)?.provider_attachment_id = Some(attachment_id);
        Ok(())
    }

    pub(crate) fn mark_creation_ready(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if !self.creation_target_ready(job)
            || job.progress != HubCreationProgress::Connecting
            || job.provider_attachment_id.is_none()
        {
            return Err(error(
                RadioErrorCode::Authority,
                "creation is not ready for its first message",
            ));
        }
        self.creation_job_mut(job_id)?.progress = HubCreationProgress::Ready;
        Ok(())
    }

    pub(crate) fn record_creation_presentation(
        &mut self,
        job_id: &RadioId,
        revision: Digest,
    ) -> Result<(), RadioError> {
        self.creation_job_mut(job_id)?.presented_revision = Some(revision);
        Ok(())
    }

    pub(crate) fn begin_creation_ready_delivery(
        &mut self,
        job_id: &RadioId,
    ) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if job.progress != HubCreationProgress::Ready
            || !matches!(
                job.ready_delivery,
                None | Some(
                    HubCreationReadyDelivery::RootConfirmed
                        | HubCreationReadyDelivery::Rejected { retryable: true }
                )
            )
            || self.unused_creation_attachment(job)?.is_none()
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "Ready publication cannot start",
            ));
        }
        let mut next = self.clone();
        next.creation_job_mut(job_id)?.ready_delivery =
            Some(HubCreationReadyDelivery::ReplyAttempted);
        next.bytes()?;
        *self = next;
        Ok(())
    }

    pub(crate) fn reject_creation_ready_delivery(
        &mut self,
        job_id: &RadioId,
        retryable: bool,
    ) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        if job.ready_delivery != Some(HubCreationReadyDelivery::ReplyAttempted) {
            return Err(error(
                RadioErrorCode::Conflict,
                "Ready rejection has no exact attempted reply",
            ));
        }
        job.ready_delivery = Some(HubCreationReadyDelivery::Rejected { retryable });
        Ok(())
    }

    pub(crate) fn confirm_creation_ready_root(
        &mut self,
        job_id: &RadioId,
    ) -> Result<(), RadioError> {
        let job = self.creation_job_mut(job_id)?;
        if job.ready_delivery != Some(HubCreationReadyDelivery::Attempted) {
            return Err(error(
                RadioErrorCode::Conflict,
                "Ready root confirmation has no retained edit attempt",
            ));
        }
        job.ready_delivery = Some(HubCreationReadyDelivery::RootConfirmed);
        Ok(())
    }

    pub(crate) fn confirm_creation_ready_delivery(
        &mut self,
        job_id: &RadioId,
        input_after: RadioTimestamp,
    ) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        let attachment = self.unused_creation_attachment(job)?.ok_or_else(|| {
            error(
                RadioErrorCode::Binding,
                "Ready confirmation has no reservation",
            )
        })?;
        if job.ready_delivery == Some(HubCreationReadyDelivery::Confirmed)
            && attachment.input_after.as_ref() == Some(&input_after)
        {
            return Ok(());
        }
        if job.ready_delivery != Some(HubCreationReadyDelivery::ReplyAttempted)
            || attachment.input_after.is_some()
            || !valid_input_after(attachment, &input_after)
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "Ready confirmation changed its boundary",
            ));
        }
        let attachment_id = attachment.provider_attachment_id.clone();
        self.attachments
            .get_mut(&attachment_id)
            .expect("checked reservation")
            .input_after = Some(input_after);
        self.creation_job_mut(job_id)?.ready_delivery = Some(HubCreationReadyDelivery::Confirmed);
        Ok(())
    }

    pub(crate) fn settle_creation(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self
            .creation_job(job_id)
            .cloned()
            .ok_or_else(|| error(RadioErrorCode::Binding, "creation is unavailable"))?;
        if !matches!(
            job.progress,
            HubCreationProgress::Ready | HubCreationProgress::Cancelled
        ) || job.presented_revision.as_ref() != Some(&job.presentation_revision()?)
            || job.ready_publication_pending()
            || (job.progress == HubCreationProgress::Ready
                && (job.ready_delivery != Some(HubCreationReadyDelivery::Confirmed)
                    || self
                        .unused_creation_attachment(&job)?
                        .is_none_or(|attachment| attachment.input_after.is_none())))
            || (job.progress == HubCreationProgress::Cancelled
                && job.provider_attachment_id.is_some())
        {
            return Err(error(
                RadioErrorCode::Conflict,
                "creation handoff is not settled",
            ));
        }
        self.remember_event(
            &job.provider_registration_id,
            &job.conversation_id,
            job.job_id.clone(),
            job.content_digest.clone(),
        )?;
        self.creation_jobs
            .retain(|candidate| &candidate.job_id != job_id);
        Ok(())
    }
}

fn creation_jobs_collide(jobs: &VecDeque<HubCreationJob>) -> bool {
    let mut identities = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut creations = BTreeSet::new();
    jobs.iter().any(|job| {
        !identities.insert(&job.job_id)
            || job.provider_thread_id.as_ref().is_some_and(|root| !roots.insert((&job.provider_registration_id, &job.conversation_id, root)))
            || matches!(&job.target, HubCreationTarget::Fresh { request } if !creations.insert((&request.runtime_id, &request.idempotency_key)))
            || matches!(&job.target, HubCreationTarget::Runtime { request, .. } if !creations.insert((&request.runtime_id, &request.idempotency_key)))
    })
}

fn project_routes_collide<'a>(routes: impl Iterator<Item = &'a HubProjectRoute>) -> bool {
    let mut registrations = BTreeSet::new();
    let mut channels = BTreeSet::new();
    routes.into_iter().any(|route| {
        !registrations.insert(&route.project_channel_registration_id)
            || !channels.insert((&route.provider_registration_id, &route.conversation_id))
    })
}

fn provider_registrations_collide<'a>(
    registrations: impl Iterator<Item = &'a HubProviderRegistration>,
) -> bool {
    let mut identities = BTreeSet::new();
    let mut credentials = BTreeSet::new();
    registrations.into_iter().any(|registration| {
        !identities.insert((
            &registration.provider_kind,
            &registration.installation_id,
            &registration.tenant_id,
            &registration.application_id,
        )) || !credentials.insert(&registration.credential_ref)
    })
}

fn environment_routes_collide<'a>(
    environments: impl Iterator<Item = &'a HubEnvironmentRoute>,
) -> bool {
    let mut app_servers = BTreeSet::new();
    let mut credentials = BTreeSet::new();
    environments.into_iter().any(|environment| {
        !app_servers.insert(&environment.app_server_instance_id)
            || !credentials.insert(&environment.session.credential_ref)
    })
}

fn thread_routes_collide<'a>(threads: impl Iterator<Item = &'a HubThreadRoute>) -> bool {
    let mut driver_routes = BTreeSet::new();
    threads
        .into_iter()
        .any(|thread| !driver_routes.insert(&thread.driver_route_id))
}

fn attachment_matches(state: &HubState, attachment: &HubProviderAttachment) -> bool {
    if attachment
        .input_after
        .as_ref()
        .is_some_and(|after| !valid_input_after(attachment, after))
    {
        return false;
    }
    let project_matches = state
        .projects
        .get(&attachment.project_id)
        .into_iter()
        .chain(state.historical_projects.iter())
        .any(|project| {
            project.project_id == attachment.project_id
                && project.provider_registration_id == attachment.provider_registration_id
                && project.conversation_id == attachment.conversation_id
                && project
                    .authorized_principals
                    .contains(&attachment.principal_id)
        });
    let environment_matches = state
        .environments
        .get(&attachment.environment_id)
        .is_some_and(|environment| {
            environment.project_id == attachment.project_id
                && match &attachment.target {
                    HubAttachmentTarget::Reserved {
                        environment_route_generation,
                    } => *environment_route_generation > 0,
                    HubAttachmentTarget::Attached { .. } => true,
                }
        });
    let thread_matches = match &attachment.target {
        HubAttachmentTarget::Reserved { .. } => true,
        HubAttachmentTarget::Attached { codex_thread_id } => {
            state.threads.get(codex_thread_id).is_some_and(|thread| {
                thread.project_id == attachment.project_id
                    && thread.environment_id == attachment.environment_id
            })
        }
    };
    project_matches && environment_matches && thread_matches
}

fn valid_input_after(attachment: &HubProviderAttachment, after: &RadioTimestamp) -> bool {
    serde_json::to_vec(after).is_ok_and(|bytes| bytes.len() <= 64)
        && crate::slack_transport::slack_timestamp(&attachment.provider_thread_id)
            .is_ok_and(|root| after.instant() > root.instant())
}

fn attachment_routes_collide<'a>(
    attachments: impl Iterator<Item = &'a HubProviderAttachment>,
) -> bool {
    let mut coordinates = BTreeSet::new();
    attachments.into_iter().any(|attachment| {
        !coordinates.insert((
            &attachment.provider_registration_id,
            &attachment.conversation_id,
            &attachment.provider_thread_id,
        ))
    })
}

fn event_receipts_collide(receipts: &VecDeque<EventReceipt>) -> bool {
    let mut identities = BTreeSet::new();
    receipts.iter().any(|receipt| {
        !identities.insert((
            &receipt.provider_registration_id,
            &receipt.conversation_id,
            &receipt.event_id,
        ))
    })
}

#[cfg(any(unix, test))]
fn same_lifecycle_ingress(left: &HubLifecycleJob, right: &HubLifecycleJob) -> bool {
    left.job_id == right.job_id
        && left.project_id == right.project_id
        && left.provider_thread_id == right.provider_thread_id
        && left.content_digest == right.content_digest
        && left.action == right.action
        && left.runtime_id == right.runtime_id
        && left.environment_id == right.environment_id
        && left.profile_id == right.profile_id
        && left.profile_generation == right.profile_generation
        && left.expected_environment_generation == right.expected_environment_generation
        && left.expected_app_server_process_generation
            == right.expected_app_server_process_generation
        && left.controller_capability_running == right.controller_capability_running
        && left.controller_capability_revision == right.controller_capability_revision
}

fn latest_lifecycle_job_is(state: &HubState, job: &HubLifecycleJob) -> bool {
    state
        .lifecycle_jobs
        .iter()
        .rev()
        .find(|candidate| candidate.environment_id == job.environment_id)
        .is_some_and(|latest| latest.job_id == job.job_id)
}

fn lifecycle_availability_matches(state: &HubState, job: &HubLifecycleJob) -> bool {
    if !latest_lifecycle_job_is(state, job) {
        return true;
    }
    if completed_lifecycle_is_locally_revalidated(state, job) {
        return true;
    }
    if terminal_unknown_lifecycle_is_superseded(state, job) {
        return state.environments.contains_key(&job.environment_id)
            && !state.unavailable_environments.contains(&job.environment_id);
    }
    let environment_exists = state.environments.contains_key(&job.environment_id);
    let unavailable = state.unavailable_environments.contains(&job.environment_id);
    let expected_availability =
        environment_exists && unavailable != job.controller_capability_running;
    match &job.result {
        None if !job.controller_outcome_unknown => {
            expected_availability || lifecycle_waits_for_quiescence(state, job)
        }
        None => !environment_exists || unavailable,
        Some(HubLifecycleResult::Controller {
            receipt,
            recovery_complete: true,
        }) if receipt.outcome == RuntimeControllerOutcome::Restarted => {
            environment_exists && !unavailable
        }
        Some(HubLifecycleResult::Controller { receipt, .. })
            if receipt.outcome == RuntimeControllerOutcome::Failed =>
        {
            expected_availability
        }
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
        }) => !environment_exists || unavailable,
        Some(HubLifecycleResult::ClientFailure { .. }) => expected_availability,
        _ => !environment_exists || unavailable,
    }
}

fn lifecycle_waits_for_quiescence(state: &HubState, job: &HubLifecycleJob) -> bool {
    job.result.is_none()
        && !job.controller_outcome_unknown
        && job.controller_cycles < MAX_HUB_LIFECYCLE_CYCLES
        && state.environments.contains_key(&job.environment_id)
        && state.unavailable_environments.contains(&job.environment_id)
}

fn lifecycle_job_matches(state: &HubState, job: &HubLifecycleJob) -> bool {
    if !state.projects.contains_key(&job.project_id)
        || job.profile_generation == 0
        || job.expected_environment_generation == 0
        || job.expected_app_server_process_generation == 0
        || job.controller_cycles > MAX_HUB_LIFECYCLE_CYCLES
        || job.mutation_request().is_err()
        || !lifecycle_capability_revision(job)
            .is_ok_and(|revision| revision == job.controller_capability_revision)
        || !lifecycle_controller_outcome_matches(job)
        || !lifecycle_capability_facts_match(state, job)
        || !lifecycle_availability_matches(state, job)
        || (job.result.is_none()
            && (job.delivery_attempts != 0
                || job.delivery_unknown
                || job.provider_message_id.is_some()))
        || (job.delivery_unknown && job.delivery_attempts == 0)
        || (job.provider_message_id.is_some()
            && (job.result.is_none() || job.delivery_attempts == 0 || job.delivery_unknown))
    {
        return false;
    }
    job.result
        .as_ref()
        .is_none_or(|result| lifecycle_result_matches(job, result))
}

fn lifecycle_controller_outcome_matches(job: &HubLifecycleJob) -> bool {
    if job.controller_cycles == 0 && job.controller_outcome_unknown {
        return false;
    }
    match &job.result {
        None => true,
        Some(HubLifecycleResult::Controller { receipt, .. }) => {
            job.controller_outcome_unknown
                == matches!(
                    receipt.outcome,
                    RuntimeControllerOutcome::Uncertain | RuntimeControllerOutcome::Pending
                )
        }
        Some(HubLifecycleResult::ClientFailure { failure }) => {
            job.controller_outcome_unknown
                == (*failure == RuntimeControllerClientErrorCode::OutcomeUnknown)
        }
    }
}

fn lifecycle_capability_facts_match(state: &HubState, job: &HubLifecycleJob) -> bool {
    if !latest_lifecycle_job_is(state, job) {
        return true;
    }
    if completed_lifecycle_is_locally_revalidated(state, job) {
        return true;
    }
    if terminal_unknown_lifecycle_is_superseded(state, job) {
        return true;
    }
    let Some(route) = state
        .environments
        .get(&job.environment_id)
        .filter(|route| route.project_id == job.project_id)
    else {
        return job.action == HubLifecycleAction::Delete && job.controller_cycles > 0;
    };
    match &job.result {
        Some(HubLifecycleResult::Controller { receipt, .. })
            if receipt.outcome == RuntimeControllerOutcome::Restarted =>
        {
            receipt.environment_generation == Some(route.environment_generation)
                && receipt.app_server_process_generation
                    == Some(route.app_server_process_generation)
        }
        _ => {
            route.environment_generation == job.expected_environment_generation
                && route.app_server_process_generation == job.expected_app_server_process_generation
        }
    }
}

fn completed_lifecycle_is_locally_revalidated(state: &HubState, job: &HubLifecycleJob) -> bool {
    // Once a Controller result no longer blocks registration, the lifecycle
    // job is history rather than the owner of current route availability.
    // A later local stop or removal may fence that same current route without
    // contradicting the earlier result. Identity and generations must still
    // be current and monotonic.
    job.result.is_some()
        && !job.controller_outcome_unknown
        && !job.blocks_environment_registration()
        && state
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .is_some_and(|route| {
                route.environment_generation >= job.expected_environment_generation
                    && route.app_server_process_generation
                        >= job.expected_app_server_process_generation
            })
}

fn terminal_unknown_lifecycle_is_superseded(state: &HubState, job: &HubLifecycleJob) -> bool {
    matches!(
        job.result,
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
        })
    ) && job.presentation_terminal()
        && state
            .environments
            .get(&job.environment_id)
            .filter(|route| route.project_id == job.project_id)
            .is_some_and(|route| {
                route.environment_generation >= job.expected_environment_generation
                    && route.app_server_process_generation
                        >= job.expected_app_server_process_generation
                    && (route.environment_generation > job.expected_environment_generation
                        || route.app_server_process_generation
                            > job.expected_app_server_process_generation)
            })
}

fn lifecycle_result_matches(job: &HubLifecycleJob, result: &HubLifecycleResult) -> bool {
    match result {
        HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        } => {
            job.mutation_request()
                .is_ok_and(|request| receipt.validate_for_request(&request).is_ok())
                && matches!(
                    (job.action, &receipt.outcome),
                    (
                        HubLifecycleAction::Stop,
                        &RuntimeControllerOutcome::StoppedRetained
                    ) | (
                        HubLifecycleAction::Delete,
                        &RuntimeControllerOutcome::Pending | &RuntimeControllerOutcome::Deleted
                    ) | (
                        HubLifecycleAction::Restart,
                        &RuntimeControllerOutcome::Restarted
                    ) | (
                        _,
                        &RuntimeControllerOutcome::Failed | &RuntimeControllerOutcome::Uncertain
                    )
                )
                && match receipt.outcome {
                    RuntimeControllerOutcome::StoppedRetained => {
                        receipt.app_server_process_generation
                            == Some(job.expected_app_server_process_generation)
                    }
                    RuntimeControllerOutcome::Restarted => {
                        receipt.app_server_process_generation
                            == job.expected_app_server_process_generation.checked_add(1)
                    }
                    RuntimeControllerOutcome::Failed
                    | RuntimeControllerOutcome::Uncertain
                    | RuntimeControllerOutcome::Pending
                    | RuntimeControllerOutcome::Deleted => true,
                    RuntimeControllerOutcome::Observed => false,
                }
                && (!recovery_complete
                    || matches!(
                        (job.action, &receipt.outcome),
                        (
                            HubLifecycleAction::Restart,
                            &RuntimeControllerOutcome::Restarted
                        )
                    ))
        }
        HubLifecycleResult::ClientFailure { .. } => true,
    }
}

fn lifecycle_jobs_collide(jobs: &VecDeque<HubLifecycleJob>) -> bool {
    let mut job_ids = BTreeSet::new();
    jobs.iter().any(|job| !job_ids.insert(&job.job_id))
}

#[derive(Debug)]
pub struct HubStateStore(PathBuf);

/// Lifetime lease for the one Hub process that owns an installation state
/// root. The OS releases the lock if that process exits unexpectedly.
#[derive(Debug)]
pub struct HubOwnerLease {
    _file: File,
}

impl Drop for HubOwnerLease {
    fn drop(&mut self) {
        // Release ownership explicitly: a concurrently spawned child may
        // briefly inherit the open description until its close-on-exec runs.
        let _ = self._file.unlock();
    }
}

impl HubStateStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, RadioError> {
        let root = root.into();
        if !root.is_absolute() || !safe_directory(&root)? {
            return Err(error(RadioErrorCode::Storage, "Hub state root is unsafe"));
        }
        Ok(Self(root))
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.0
    }

    pub fn acquire_owner_lease(&self) -> Result<HubOwnerLease, RadioError> {
        fs::create_dir_all(&self.0).map_err(|_| storage("Hub state root cannot be created"))?;
        if !safe_directory(&self.0)? {
            return Err(error(RadioErrorCode::Integrity, "Hub state root is unsafe"));
        }
        let path = self.0.join(OWNER_LOCK_FILE);
        let lease = acquire_lock(&path).map_err(|failure| {
            if failure.code == RadioErrorCode::Lease {
                error(
                    RadioErrorCode::Lease,
                    "Hub state already has an active owner",
                )
            } else {
                failure
            }
        })?;
        Ok(HubOwnerLease { _file: lease })
    }

    pub fn write(&self, state: &HubState) -> Result<(), RadioError> {
        fs::create_dir_all(&self.0).map_err(|_| storage("Hub state root cannot be created"))?;
        if !safe_directory(&self.0)? {
            return Err(error(RadioErrorCode::Integrity, "Hub state root is unsafe"));
        }
        let paths = StatePaths::new(&self.0);
        let lock = acquire_lock(&paths.lock)?;
        recover(&paths)?;
        let bytes = state.bytes()?;
        if bytes.len() as u64 > MAX_STATE_BYTES {
            return Err(error(RadioErrorCode::QueueFull, "Hub state is too large"));
        }
        reject_existing(&paths.stage)?;
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&paths.stage)
            .map_err(|_| storage("Hub state stage cannot be created"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| storage("Hub state stage cannot be written"))?;
        if paths.current.exists() {
            fs::rename(&paths.current, &paths.previous)
                .map_err(|_| storage("Hub state backup failed"))?;
        }
        fs::rename(&paths.stage, &paths.current)
            .map_err(|_| storage("Hub state publish failed"))?;
        sync_directory(&self.0);
        remove_file(&paths.previous)?;
        File::unlock(&lock).map_err(|_| storage("Hub state unlock failed"))
    }

    pub fn read(&self) -> Result<Option<HubState>, RadioError> {
        if !self.0.exists() {
            return Ok(None);
        }
        let paths = StatePaths::new(&self.0);
        let lock = acquire_lock(&paths.lock)?;
        recover(&paths)?;
        let mut file = match File::open(&paths.current) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Explicitly unlock before initial publication: another thread
                // may have spawned a child that briefly inherited this handle.
                File::unlock(&lock).map_err(|_| storage("Hub state unlock failed"))?;
                return Ok(None);
            }
            Err(_) => return Err(storage("Hub state cannot be read")),
        };
        if file
            .metadata()
            .map_err(|_| storage("Hub state cannot be inspected"))?
            .len()
            > MAX_STATE_BYTES
        {
            return Err(error(RadioErrorCode::Integrity, "Hub state is too large"));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|_| storage("Hub state cannot be read"))?;
        let state = HubState::restore(&bytes)?;
        File::unlock(&lock).map_err(|_| storage("Hub state unlock failed"))?;
        Ok(Some(state))
    }
}

struct StatePaths {
    current: PathBuf,
    stage: PathBuf,
    previous: PathBuf,
    lock: PathBuf,
}

impl StatePaths {
    fn new(root: &Path) -> Self {
        Self {
            current: root.join(STATE_FILE),
            stage: root.join("hub-state.json.new"),
            previous: root.join("hub-state.json.previous"),
            lock: root.join("hub-state.lock"),
        }
    }
}

fn storage(message: &'static str) -> RadioError {
    error(RadioErrorCode::Storage, message)
}

fn safe_directory(path: &Path) -> Result<bool, RadioError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir() && !metadata.file_type().is_symlink()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(_) => Err(storage("Hub state root cannot be inspected")),
    }
}

fn reject_existing(path: &Path) -> Result<(), RadioError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(error(
            RadioErrorCode::Integrity,
            "Hub state path already exists",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Hub state path cannot be inspected")),
    }
}

fn acquire_lock(path: &Path) -> Result<File, RadioError> {
    if path
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err(error(RadioErrorCode::Integrity, "Hub state lock is unsafe"));
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| storage("Hub state lock cannot be opened"))?;
    file.try_lock()
        .map_err(|_| error(RadioErrorCode::Lease, "Hub state is locked"))?;
    Ok(file)
}

fn recover(paths: &StatePaths) -> Result<(), RadioError> {
    for path in [&paths.current, &paths.stage, &paths.previous] {
        if path
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.file_type().is_symlink() || !metadata.is_file())
        {
            return Err(error(RadioErrorCode::Integrity, "Hub state path is unsafe"));
        }
    }
    if paths.current.exists() {
        remove_file(&paths.stage)?;
        remove_file(&paths.previous)
    } else if paths.previous.exists() {
        fs::rename(&paths.previous, &paths.current)
            .map_err(|_| storage("Hub state recovery failed"))?;
        remove_file(&paths.stage)
    } else {
        remove_file(&paths.stage)
    }
}

fn remove_file(path: &Path) -> Result<(), RadioError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(storage("Hub state cleanup failed")),
    }
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = File::open(path) {
        let _ = directory.sync_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::runtime_control::{
        CreateFreshOperation, FreshCancelReceipt, FreshReceipt, FreshReceiptOperation,
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerErrorCode,
    };

    fn creation_state() -> HubState {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state.local_enable();
        state
    }

    #[test]
    fn project_setup_relaunch_preserves_preferences_defaults_and_admitted_work() {
        let mut state = creation_state();
        state
            .bind_environment(None, environment("p1", "e1", 1))
            .unwrap();
        state.set_default_environment(&id("p1"), &id("e1")).unwrap();
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        let job = fresh_creation("retained-creation");
        state.admit_creation(job.clone()).unwrap();
        let original_project = state.project(&id("p1")).unwrap().clone();
        state
            .request_project_setup(id("p1"), id("configured-slack"), Some(id("owner")))
            .unwrap();
        let identity = provider().identity();
        let registered = state
            .reconcile_setup_provider(&id("p1"), &identity)
            .unwrap();
        assert_eq!(registered, provider());
        state
            .observe_setup_channel(&id("p1"), id("replacement-channel"))
            .unwrap();
        let mut state = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert!(!state.project_setup(&id("p1")).unwrap().ready);
        state.complete_project_setup(&id("p1")).unwrap();
        let project = state.project(&id("p1")).unwrap();
        assert_eq!(project.default_environment_id, Some(id("e1")));
        assert_eq!(project.notification_policy, ProjectNotificationPolicy::Off);
        assert_eq!(
            project.project_channel_registration_id,
            original_project.project_channel_registration_id
        );
        assert_eq!(state.creation_job(&job.job_id).unwrap(), &job);
        assert_eq!(state.historical_projects, [original_project]);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        state
            .request_project_setup(id("p1"), id("configured-slack"), None)
            .unwrap();
        assert_eq!(
            state.project_setup(&id("p1")).unwrap().conversation_id,
            Some(id("replacement-channel"))
        );
        state.complete_project_setup(&id("p1")).unwrap();
        assert_eq!(state.provider_registrations().count(), 1);
        assert_eq!(state.historical_projects.len(), 1);
        assert_eq!(state.creation_job(&job.job_id).unwrap(), &job);
    }

    #[test]
    fn project_setup_retires_unused_matching_aliases_and_rejects_foreign_authority() {
        let mut state = HubState::new();
        state.local_enable();
        for n in 0..MAX_PROVIDERS {
            let mut old = provider();
            old.provider_registration_id = id(format!("old-provider-{n}"));
            old.installation_id = id(format!("old-installation-{n}"));
            old.credential_ref = id(format!("old-credential-{n}"));
            state.register_provider(old).unwrap();
        }
        state
            .request_project_setup(id("p1"), id("configured-slack"), Some(id("owner")))
            .unwrap();
        state
            .reconcile_setup_provider(&id("p1"), &provider().identity())
            .unwrap();
        assert_eq!(state.provider_registrations().count(), 1);
        state
            .observe_setup_channel(&id("p1"), id("new-channel"))
            .unwrap();
        state.complete_project_setup(&id("p1")).unwrap();
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        state
            .request_project_setup(id("p1"), id("configured-slack"), Some(id("another-owner")))
            .unwrap();
        assert_eq!(
            state
                .reconcile_setup_provider(&id("p1"), &provider().identity())
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut fresh = HubState::new();
        fresh.local_enable();
        fresh
            .request_project_setup(id("p1"), id("configured-slack"), None)
            .unwrap();
        assert_eq!(
            fresh
                .reconcile_setup_provider(&id("p1"), &provider().identity())
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        fresh.local_disable();
        assert!(fresh.enable_for_launch().is_err());
        let mut fresh = HubState::restore(&fresh.bytes().unwrap()).unwrap();
        assert!(fresh.enable_for_launch().is_err());
        fresh.local_enable();
        fresh.enable_for_launch().unwrap();
        fresh.local_panic();
        assert!(fresh.enable_for_launch().is_err());
    }

    #[test]
    fn project_setup_upgrade_reads_actual_v2_state_without_rewriting_work() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/hub-v2.json")).unwrap();
        let state = HubState::restore(&serde_json::to_vec(&original).unwrap()).unwrap();
        let current: serde_json::Value = serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        let mut expected = original;
        expected["version"] = serde_json::json!(HUB_STATE_VERSION);
        expected
            .as_object_mut()
            .unwrap()
            .remove("lifecycleProfiles");
        assert_eq!(current, expected);
    }

    #[test]
    fn creation_queued_cancel_is_local_and_dispatch_marker_restores_possible_host_effects() {
        for root_confirmed in [false, true] {
            let mut state = creation_state();
            let job = fresh_creation("creation-before-dispatch");
            state.admit_creation(job.clone()).unwrap();
            if root_confirmed {
                state
                    .record_creation_root(&job.job_id, id("before-dispatch-root"))
                    .unwrap();
                assert_eq!(
                    state.creation_job(&job.job_id).unwrap().progress,
                    HubCreationProgress::Queued
                );
            }
            let mut restored = HubState::restore(&state.bytes().unwrap()).unwrap();
            let request = restored
                .creation_job(&job.job_id)
                .unwrap()
                .controller_request()
                .unwrap();
            assert!(
                restored
                    .record_creation_result(
                        &job.job_id,
                        &request,
                        RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                            &request,
                            FreshOutcome::Created
                        ))
                    )
                    .is_err()
            );
            restored
                .request_creation_cancel(
                    &job.job_id,
                    HostControlId::new("unused-local-cancel").unwrap(),
                )
                .unwrap();
            let cancelled = restored.creation_job(&job.job_id).unwrap();
            assert_eq!(cancelled.progress, HubCreationProgress::Cancelled);
            assert!(cancelled.cancel_key.is_none());
            assert!(cancelled.environment_id.is_none());
            assert!(restored.mark_creation_dispatched(&job.job_id).is_err());
            assert!(
                restored
                    .record_creation_result(
                        &job.job_id,
                        &request,
                        RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                            &request,
                            FreshOutcome::Created
                        ))
                    )
                    .is_err()
            );
            assert_eq!(
                HubState::restore(&restored.bytes().unwrap()).unwrap(),
                restored
            );
        }
        let mut state = creation_state();
        let job = fresh_creation("creation-marked-dispatched");
        state.admit_creation(job.clone()).unwrap();
        assert!(state.mark_creation_dispatched(&job.job_id).is_err());
        state
            .record_creation_root(&job.job_id, id("dispatched-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let mut restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert_eq!(
            restored.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Preparing
        );
        restored
            .request_creation_cancel(
                &job.job_id,
                HostControlId::new("possible-effects-cancel").unwrap(),
            )
            .unwrap();
        assert!(
            matches!(restored.creation_job(&job.job_id).unwrap().controller_request(), Some(RuntimeControllerRemoteRequest::CancelFresh(request))
            if request.creation_idempotency_key.as_str() == "creation-marked-dispatched")
        );
    }

    #[test]
    fn creation_unadmitted_rejection_requires_a_new_form_and_cancels_locally() {
        let mut state = creation_state();
        let job = fresh_creation("creation-rejected");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("rejected-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let request = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        let mut receipt = fresh_result(&request, FreshOutcome::Failed);
        receipt.operation_id = None;
        receipt.environment_id = None;
        receipt.attempt = None;
        receipt.cancellation_requested = None;
        state
            .record_creation_result(
                &job.job_id,
                &request,
                RuntimeControllerRemoteReceipt::Fresh(receipt),
            )
            .unwrap();
        assert!(!state.creation_job(&job.job_id).unwrap().can_retry());
        assert!(
            state
                .request_creation_retry(&job.job_id, HostControlId::new("invalid-retry").unwrap())
                .is_err()
        );
        let mut uncertain = state.clone();
        uncertain
            .record_creation_client_failure(
                &job.job_id,
                RuntimeControllerClientErrorCode::OutcomeUnknown,
            )
            .unwrap();
        assert!(uncertain.creation_job(&job.job_id).unwrap().can_retry());
        uncertain
            .request_creation_cancel(&job.job_id, HostControlId::new("uncertain-cancel").unwrap())
            .unwrap();
        assert_eq!(
            uncertain.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::CancelPending
        );
        state
            .request_creation_cancel(
                &job.job_id,
                HostControlId::new("unused-rejection-cancel").unwrap(),
            )
            .unwrap();
        let cancelled = state.creation_job(&job.job_id).unwrap();
        assert_eq!(cancelled.progress, HubCreationProgress::Cancelled);
        assert!(cancelled.cancel_key.is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn creation_cancelled_reuse_releases_only_its_unused_reserved_attachment_after_cleanup() {
        let mut state = lifecycle_state();
        state.local_enable();
        let job = reuse_creation(&state, "creation-unused-reservation");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("unused-reservation-root"))
            .unwrap();
        let attachment = creation_attachment(state.creation_job(&job.job_id).unwrap());
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        state
            .set_environment_ready(&job.project_id, &attachment.environment_id, false)
            .unwrap();
        assert!(
            state
                .release_cancelled_creation_attachment(&job.job_id)
                .is_err()
        );
        let unrelated = reservation("other-reservation", "p1", "environment-p1");
        state
            .reserve_provider_attachment(unrelated.clone())
            .unwrap();
        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("other-thread"),
                id("other-reservation"),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(&unrelated.provider_attachment_id, &id("other-thread"), 1)
            .unwrap();
        let environment = state
            .environment(&attachment.environment_id)
            .unwrap()
            .clone();

        assert!(state.creation_job(&job.job_id).unwrap().can_cancel());
        state
            .request_creation_cancel(
                &job.job_id,
                HostControlId::new("unused-reservation-cancel").unwrap(),
            )
            .unwrap();
        assert_eq!(
            state.provider_attachment(&attachment.provider_attachment_id),
            Some(&attachment)
        );
        let revision = state
            .creation_job(&job.job_id)
            .unwrap()
            .presentation_revision()
            .unwrap();
        state
            .record_creation_presentation(&job.job_id, revision)
            .unwrap();
        assert!(state.settle_creation(&job.job_id).is_err());
        let cancelled = HubState::restore(&state.bytes().unwrap()).unwrap();
        for conflict in 0..4 {
            let mut crossed = cancelled.clone();
            match conflict {
                0 => {
                    crossed
                        .attachments
                        .get_mut(&attachment.provider_attachment_id)
                        .unwrap()
                        .provider_thread_id = id("crossed-root")
                }
                1 => {
                    crossed
                        .attachments
                        .get_mut(&attachment.provider_attachment_id)
                        .unwrap()
                        .target = HubAttachmentTarget::Attached {
                        codex_thread_id: id("other-thread"),
                    }
                }
                2 => {
                    crossed
                        .threads
                        .get_mut(&id("other-thread"))
                        .unwrap()
                        .driver_route_id = attachment.provider_attachment_id.clone()
                }
                _ => {
                    crossed.outbox.insert(
                        id("pending-output"),
                        HubOutboxMetadata {
                            presentation_id: id("pending-output"),
                            provider_attachment_id: attachment.provider_attachment_id.clone(),
                            environment_route_generation: 1,
                            thread_route_generation: 1,
                            delivery_attempts: 0,
                            delivery_unknown: false,
                        },
                    );
                }
            }
            let before = crossed.clone();
            assert!(
                crossed
                    .release_cancelled_creation_attachment(&job.job_id)
                    .is_err()
            );
            assert_eq!(crossed, before);
        }
        let mut restored = cancelled;
        restored
            .release_cancelled_creation_attachment(&job.job_id)
            .unwrap();
        restored
            .release_cancelled_creation_attachment(&job.job_id)
            .unwrap();
        assert!(
            restored
                .provider_attachment(&attachment.provider_attachment_id)
                .is_none()
        );
        assert!(
            restored
                .provider_attachment(&unrelated.provider_attachment_id)
                .is_some()
        );
        assert!(restored.thread(&id("other-thread")).is_some());
        assert_eq!(
            restored.environment(&attachment.environment_id),
            Some(&environment)
        );

        restored.settle_creation(&job.job_id).unwrap();
        assert_eq!(
            HubState::restore(&restored.bytes().unwrap()).unwrap(),
            restored
        );
    }

    #[test]
    fn creation_fresh_cancel_after_reservation_retains_environment_and_releases_the_empty_task() {
        let mut state = creation_state();
        let job = fresh_creation("creation-fresh-reserved");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("fresh-reserved-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let original = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        state
            .record_creation_result(
                &job.job_id,
                &original,
                RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                    &original,
                    FreshOutcome::Created,
                )),
            )
            .unwrap();
        state
            .bind_environment(None, environment("p1", "fresh-environment", 1))
            .unwrap();
        let attachment = creation_attachment(state.creation_job(&job.job_id).unwrap());
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        state
            .set_environment_ready(&job.project_id, &attachment.environment_id, false)
            .unwrap();
        state
            .request_creation_cancel(
                &job.job_id,
                HostControlId::new("fresh-reserved-cancel").unwrap(),
            )
            .unwrap();
        let cancellation = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        state
            .record_creation_result(
                &job.job_id,
                &cancellation,
                RuntimeControllerRemoteReceipt::FreshCancel(fresh_cancel_result(
                    &cancellation,
                    FreshCancelOutcome::AlreadyTerminal,
                )),
            )
            .unwrap();
        state
            .record_creation_result(
                &job.job_id,
                &original,
                RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                    &original,
                    FreshOutcome::Created,
                )),
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Cancelled
        );
        assert!(
            state
                .provider_attachment(&attachment.provider_attachment_id)
                .is_some()
        );
        state
            .release_cancelled_creation_attachment(&job.job_id)
            .unwrap();
        assert!(
            state
                .provider_attachment(&attachment.provider_attachment_id)
                .is_none()
        );
        assert!(state.environment(&attachment.environment_id).is_some());

        assert!(state.thread_routes().next().is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    fn fresh_creation(name: &str) -> HubCreationJob {
        let registration = provider();
        HubCreationJob {
            ready_delivery: None,
            job_id: id(name),
            content_digest: Digest::of_text(name),
            provider_registration_id: registration.provider_registration_id,
            provider: ProviderIdentity::slack(
                registration.installation_id,
                registration.tenant_id,
                registration.application_id,
            ),
            principal_id: id("owner"),
            project_id: id("p1"),
            project_channel_registration_id: id("channel-route-p1"),
            conversation_id: id("channel-p1"),
            admitted_at: RadioTimestamp::new("2026-09-05T12:00:00Z").unwrap(),
            target: HubCreationTarget::Fresh {
                request: Box::new(CreateFreshRequest {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    operation: CreateFreshOperation::CreateFreshEnvironment,
                    runtime_id: HostControlId::new("local-runtime").unwrap(),
                    host_id: HostControlId::new("host-1").unwrap(),
                    host_generation: 1,
                    project_id: HostControlId::new("p1").unwrap(),
                    template_id: HostControlId::new("template-1").unwrap(),
                    template_revision: Digest::of_text("template"),
                    idempotency_key: HostControlId::new(name).unwrap(),
                    source_ref: None,
                }),
            },
            progress: HubCreationProgress::Admitted,
            provider_thread_id: None,
            environment_id: None,
            runtime_operation_id: None,
            provider_attachment_id: None,
            retry_key: None,
            cancel_key: None,
            cancel_confirmed: false,
            receipt: None,
            client_failure: None,
            presented_revision: None,
        }
    }

    fn runtime_creation(name: &str) -> HubCreationJob {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use spacesuit_core::runtime_control::CreateRuntimeOperation;
        let mut key = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
        key.extend([7; 32]);
        let mut job = fresh_creation(name);
        job.target = HubCreationTarget::Runtime {
            request: Box::new(CreateRuntimeRequest {
                contract_version: "5.0.0".to_owned(),
                operation: CreateRuntimeOperation::Create,
                runtime_id: HostControlId::new("local-runtime").unwrap(),
                project_id: HostControlId::new("p1").unwrap(),
                definition_revision: 1,
                idempotency_key: HostControlId::new(name).unwrap(),
                source_ref: None,
                session_public_key: format!("ssh-ed25519 {}", STANDARD.encode(key)),
            }),
            credential_ref: id(format!("session-{name}")),
        };
        job
    }

    fn runtime_result(
        request: &RuntimeControllerRemoteRequest,
        stage: RuntimeLaunchStage,
    ) -> spacesuit_core::runtime_control::RuntimeLaunchReceipt {
        use spacesuit_core::runtime_control::{
            RuntimeLaunchDisposition, RuntimeLaunchReason, RuntimeLaunchReceipt,
        };
        let (operation, attempt) = match request {
            RuntimeControllerRemoteRequest::CreateRuntime(_) => {
                (RuntimeLaunchOperation::CreateRuntimeEnvironment, 1)
            }
            RuntimeControllerRemoteRequest::RuntimeOperation(request) => match request.operation {
                RuntimeOperationKind::RetryRuntimeEnvironment => {
                    (RuntimeLaunchOperation::RetryRuntimeEnvironment, 2)
                }
                RuntimeOperationKind::CancelRuntimeEnvironment => {
                    (RuntimeLaunchOperation::CancelRuntimeEnvironment, 1)
                }
                RuntimeOperationKind::ObserveOperation => {
                    (RuntimeLaunchOperation::ObserveOperation, 1)
                }
            },
            _ => panic!("runtime creation request expected"),
        };
        let failed = matches!(
            stage,
            RuntimeLaunchStage::FailedNoEffect
                | RuntimeLaunchStage::FailedRetained
                | RuntimeLaunchStage::Uncertain
        );
        RuntimeLaunchReceipt {
            contract_version: "5.0.0".to_owned(),
            operation,
            runtime_id: request.runtime_id().clone(),
            project_id: HostControlId::new("p1").unwrap(),
            idempotency_key: request.idempotency_key().clone(),
            operation_id: match request {
                RuntimeControllerRemoteRequest::CreateRuntime(request) => {
                    spacesuit_core::runtime_control::RuntimeLaunchRequest::from(request.clone())
                        .operation_id()
                        .unwrap()
                }
                RuntimeControllerRemoteRequest::RuntimeOperation(request) => {
                    request.operation_id.clone()
                }
                _ => unreachable!(),
            },
            environment_id: HostControlId::new("runtime-environment").unwrap(),
            definition_revision: 1,
            stage,
            attempt,
            cancellation_requested: operation == RuntimeLaunchOperation::CancelRuntimeEnvironment,
            disposition: match stage {
                RuntimeLaunchStage::Admitted | RuntimeLaunchStage::InputsReady => {
                    RuntimeLaunchDisposition::Reserved
                }
                RuntimeLaunchStage::FailedNoEffect => RuntimeLaunchDisposition::Absent,
                RuntimeLaunchStage::Uncertain => RuntimeLaunchDisposition::Uncertain,
                _ => RuntimeLaunchDisposition::Retained,
            },
            retryable: failed,
            reason: failed.then_some(RuntimeLaunchReason::RuntimeUnavailable),
            session_endpoint: None,
        }
    }

    // TC-INT-HOST-CONTROL-001/I09: interruption preserves the original creation,
    // key and environment across lost replies, cancellation and explicit retry.
    #[test]
    fn runtime_creation_recovers_identity_before_cancellation_and_retry() {
        let mut state = creation_state();
        let job = runtime_creation("runtime-recovery");
        let create = job.controller_request().unwrap();
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("root-1"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        state
            .record_creation_client_failure(
                &job.job_id,
                RuntimeControllerClientErrorCode::OutcomeUnknown,
            )
            .unwrap();
        state
            .request_creation_cancel(&job.job_id, HostControlId::new("cancel-1").unwrap())
            .unwrap();
        state = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert_eq!(
            state
                .creation_job(&job.job_id)
                .unwrap()
                .controller_request(),
            Some(create.clone())
        );
        let admitted = runtime_result(&create, RuntimeLaunchStage::Admitted);
        state
            .record_creation_result(
                &job.job_id,
                &create,
                RuntimeControllerRemoteReceipt::Launch(admitted.clone()),
            )
            .unwrap();
        state = HubState::restore(&state.bytes().unwrap()).unwrap();
        let cancel = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        assert!(
            matches!(&cancel, RuntimeControllerRemoteRequest::RuntimeOperation(request)
            if request.operation == RuntimeOperationKind::CancelRuntimeEnvironment && request.operation_id == admitted.operation_id)
        );
        let cancelled = runtime_result(&cancel, RuntimeLaunchStage::FailedNoEffect);
        state
            .record_creation_result(
                &job.job_id,
                &cancel,
                RuntimeControllerRemoteReceipt::Launch(cancelled),
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Cancelled
        );
        state
            .request_creation_retry(&job.job_id, HostControlId::new("retry-1").unwrap())
            .unwrap();
        state = HubState::restore(&state.bytes().unwrap()).unwrap();
        let retained = state.creation_job(&job.job_id).unwrap();
        assert_eq!(retained.target, job.target);
        assert_eq!(retained.provider_thread_id, Some(id("root-1")));
        assert_eq!(
            retained.environment_id.as_ref().unwrap().as_str(),
            admitted.environment_id.as_str()
        );
        let retry = retained.controller_request().unwrap();
        assert!(
            matches!(&retry, RuntimeControllerRemoteRequest::RuntimeOperation(request)
            if request.operation == RuntimeOperationKind::RetryRuntimeEnvironment && request.operation_id == admitted.operation_id)
        );
        let before = state.bytes().unwrap();
        let mut crossed = runtime_result(&retry, RuntimeLaunchStage::InputsReady);
        crossed.environment_id = HostControlId::new("other-environment").unwrap();
        assert!(
            state
                .record_creation_result(
                    &job.job_id,
                    &retry,
                    RuntimeControllerRemoteReceipt::Launch(crossed)
                )
                .is_err()
        );
        assert_eq!(state.bytes().unwrap(), before);
        let retrying = runtime_result(&retry, RuntimeLaunchStage::InputsReady);
        state
            .record_creation_result(
                &job.job_id,
                &retry,
                RuntimeControllerRemoteReceipt::Launch(retrying),
            )
            .unwrap();
        assert!(state.thread_routes().next().is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    // TC-INT-HOST-CONTROL-001/I09: provider readiness requires the exact bound
    // session and one blank attachment; it never starts model work.
    #[test]
    fn runtime_creation_requires_its_bound_session_before_ready() {
        use spacesuit_core::runtime_control::{RuntimeSessionEndpoint, RuntimeSessionKind};
        let mut state = creation_state();
        let job = runtime_creation("runtime-ready");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("root-1"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let create = job.controller_request().unwrap();
        let mut completed = runtime_result(&create, RuntimeLaunchStage::Completed);
        let HubCreationTarget::Runtime {
            request,
            credential_ref,
        } = &job.target
        else {
            unreachable!()
        };
        completed.session_endpoint = Some(RuntimeSessionEndpoint {
            kind: RuntimeSessionKind::DockerPrivateSession,
            container_id: HostControlId::new("runtime-container").unwrap(),
            network_id: HostControlId::new("runtime-network").unwrap(),
            port: 22,
            host_public_key: request.session_public_key.clone(),
            user: "developer".into(),
            environment_generation: 1,
            app_server_instance_id: HostControlId::new("app-server").unwrap(),
            app_server_process_generation: 1,
            plan_fingerprint: Digest::of_text("plan"),
            codex_release: "0.116.0".into(),
            codex_runtime_digest: Digest::of_text("codex"),
            architecture: spacesuit_core::operations::TargetArchitecture::Amd64,
        });
        state
            .record_creation_result(
                &job.job_id,
                &create,
                RuntimeControllerRemoteReceipt::Launch(completed),
            )
            .unwrap();
        state = HubState::restore(&state.bytes().unwrap()).unwrap();
        let pending = state.creation_job(&job.job_id).unwrap().clone();
        assert!(!state.creation_target_ready(&pending));
        let mut route = environment("p1", "runtime-environment", 1);
        route.session.host = id("runtime-container");
        route.session.port = 22;
        route.session.user = id("developer");
        route.session.credential_ref = credential_ref.clone();
        state.bind_environment(None, route).unwrap();
        assert!(state.creation_target_ready(&pending));
        let attachment = creation_attachment(&pending);
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        state.mark_creation_ready(&job.job_id).unwrap();
        assert!(state.thread_routes().next().is_none());
        assert_eq!(state.provider_attachments().count(), 1);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        // Cancelling a completed creation retires only its unused attachment.
        state
            .request_creation_cancel(&job.job_id, HostControlId::new("cancel-ready").unwrap())
            .unwrap();
        let cancel = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        let mut receipt = match state
            .creation_job(&job.job_id)
            .unwrap()
            .receipt
            .as_deref()
            .unwrap()
        {
            RuntimeControllerRemoteReceipt::Launch(receipt) => receipt.clone(),
            _ => unreachable!(),
        };
        receipt.operation = RuntimeLaunchOperation::CancelRuntimeEnvironment;
        receipt.idempotency_key = cancel.idempotency_key().clone();
        state
            .record_creation_result(
                &job.job_id,
                &cancel,
                RuntimeControllerRemoteReceipt::Launch(receipt),
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Cancelled
        );
        assert!(state.environment(&attachment.environment_id).is_some());
    }

    fn reuse_creation(state: &HubState, name: &str) -> HubCreationJob {
        let mut job = fresh_creation(name);
        let environment = state.environment(&id("environment-p1")).unwrap();
        job.target = HubCreationTarget::Reuse {
            environment_id: environment.environment_id.clone(),
            route_revision: HubState::creation_route_revision(environment).unwrap(),
        };
        job.environment_id = Some(environment.environment_id.clone());
        job
    }

    fn creation_attachment(job: &HubCreationJob) -> HubProviderAttachment {
        HubProviderAttachment {
            input_after: None,
            provider_attachment_id: id(format!("attachment-{}", job.job_id)),
            project_id: job.project_id.clone(),
            environment_id: job.environment_id.clone().unwrap(),
            provider_registration_id: job.provider_registration_id.clone(),
            conversation_id: job.conversation_id.clone(),
            provider_thread_id: job.provider_thread_id.clone().unwrap(),
            principal_id: job.principal_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: 1,
            },
        }
    }

    fn fresh_result(
        request: &RuntimeControllerRemoteRequest,
        outcome: FreshOutcome,
    ) -> FreshReceipt {
        let (operation, creation_key, attempt) = match request {
            RuntimeControllerRemoteRequest::CreateFresh(request) => (
                FreshReceiptOperation::Create,
                request.idempotency_key.clone(),
                1,
            ),
            RuntimeControllerRemoteRequest::RetryFresh(request) => (
                FreshReceiptOperation::Retry,
                request.creation_idempotency_key.clone(),
                2,
            ),
            _ => panic!("expected a Fresh attempt"),
        };
        FreshReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation,
            idempotency_key: request.idempotency_key().clone(),
            runtime_id: request.runtime_id().clone(),
            project_id: HostControlId::new("p1").unwrap(),
            outcome,
            creation_idempotency_key: creation_key,
            operation_id: Some(HostControlId::new("fresh-operation-1").unwrap()),
            environment_id: Some(HostControlId::new("fresh-environment").unwrap()),
            profile_id: (outcome == FreshOutcome::Created)
                .then(|| HostControlId::new("profile-p1-fresh-environment").unwrap()),
            profile_generation: (outcome == FreshOutcome::Created).then_some(1),
            environment_generation: (outcome == FreshOutcome::Created).then_some(1),
            app_server_process_generation: (outcome == FreshOutcome::Created).then_some(1),
            ownership_fingerprint: (outcome == FreshOutcome::Created)
                .then(|| Digest::of_text("fresh-owned-resources")),
            cancellation_requested: Some(false),
            error_code: match outcome {
                FreshOutcome::Failed => Some(RuntimeControllerErrorCode::Runtime),
                FreshOutcome::Uncertain => Some(RuntimeControllerErrorCode::Uncertain),
                _ => None,
            },
            retryable: matches!(outcome, FreshOutcome::Failed | FreshOutcome::Uncertain)
                .then_some(true),
            attempt: Some(attempt),
        }
    }

    fn fresh_cancel_result(
        request: &RuntimeControllerRemoteRequest,
        outcome: FreshCancelOutcome,
    ) -> FreshCancelReceipt {
        let RuntimeControllerRemoteRequest::CancelFresh(request) = request else {
            panic!("expected cancellation")
        };
        FreshCancelReceipt {
            contract_version: request.contract_version.clone(),
            operation: request.operation,
            idempotency_key: request.idempotency_key.clone(),
            creation_idempotency_key: request.creation_idempotency_key.clone(),
            runtime_id: request.runtime_id.clone(),
            outcome,
            operation_id: Some(HostControlId::new("fresh-operation-1").unwrap()),
            error_code: None,
            retryable: None,
        }
    }

    #[test]
    fn creation_admission_is_durable_and_deduplicates_before_rechecking_expired_selection() {
        let mut state = creation_state();
        let job = fresh_creation("creation-1");
        assert!(state.admit_creation(job.clone()).unwrap());
        let original = state.bytes().unwrap();
        let mut restored = HubState::restore(&original).unwrap();
        assert_eq!(restored.creation_job(&job.job_id), Some(&job));
        assert!(restored.provider_attachments().next().is_none());
        assert!(restored.thread_routes().next().is_none());
        restored.local_disable();
        let mut redelivery = job.clone();
        redelivery.admitted_at = RadioTimestamp::new("2026-09-06T12:00:00Z").unwrap();
        let before = restored.bytes().unwrap();
        assert!(!restored.admit_creation(redelivery.clone()).unwrap());
        assert!(
            restored
                .creation_seen(
                    &job.provider_registration_id,
                    &job.job_id,
                    &job.content_digest
                )
                .unwrap()
        );
        assert_eq!(restored.bytes().unwrap(), before);
        redelivery.content_digest = Digest::of_text("changed-native-selection");
        assert_eq!(
            restored.admit_creation(redelivery).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(
            restored
                .creation_seen(
                    &job.provider_registration_id,
                    &job.job_id,
                    &Digest::of_text("changed-native-selection")
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(restored.bytes().unwrap(), before);
        let mut changed = job.clone();
        let HubCreationTarget::Fresh { request } = &mut changed.target else {
            unreachable!()
        };
        request.source_ref = Some(
            spacesuit_core::workspace::WorkspaceRef::new(
                spacesuit_core::workspace::WorkspaceRefKind::Branch,
                "feature/source",
            )
            .unwrap(),
        );
        assert_eq!(
            restored.admit_creation(changed).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(restored.bytes().unwrap(), before);
    }

    #[test]
    fn creation_reuse_reserves_only_the_exact_ready_root_and_settles_without_a_codex_thread() {
        let mut state = lifecycle_state();
        state.local_enable();
        let job = reuse_creation(&state, "creation-reuse");
        state.admit_creation(job.clone()).unwrap();
        assert!(state.mark_creation_ready(&job.job_id).is_err());
        state
            .record_creation_root(&job.job_id, id("1700000000.000001"))
            .unwrap();
        let pending = state.creation_job(&job.job_id).unwrap();
        assert_eq!(pending.progress, HubCreationProgress::Connecting);
        assert!(state.thread_routes().next().is_none());
        let mut attachment = creation_attachment(pending);
        let before = state.bytes().unwrap();
        for changed in 0..4 {
            let mut crossed = attachment.clone();
            match changed {
                0 => crossed.environment_id = id("other-environment"),
                1 => crossed.provider_thread_id = id("other-root"),
                2 => crossed.principal_id = id("other-owner"),
                _ => {
                    crossed.target = HubAttachmentTarget::Reserved {
                        environment_route_generation: 2,
                    }
                }
            }
            assert!(
                state
                    .reserve_creation_attachment(&job.job_id, crossed)
                    .is_err()
            );
            assert_eq!(state.bytes().unwrap(), before);
        }
        state
            .set_environment_ready(&job.project_id, &attachment.environment_id, false)
            .unwrap();
        assert!(
            state
                .reserve_creation_attachment(&job.job_id, attachment.clone())
                .is_err()
        );
        state
            .set_environment_ready(&job.project_id, &attachment.environment_id, true)
            .unwrap();
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        assert_eq!(
            state.provider_attachment(&attachment.provider_attachment_id),
            Some(&attachment)
        );
        assert!(state.creation_job(&job.job_id).unwrap().can_cancel());
        assert!(state.settle_creation(&job.job_id).is_err());
        state.mark_creation_ready(&job.job_id).unwrap();
        assert!(state.creation_job(&job.job_id).unwrap().can_cancel());
        assert!(state.thread_routes().next().is_none());
        assert!(state.settle_creation(&job.job_id).is_err());
        state.begin_creation_ready_delivery(&job.job_id).unwrap();
        assert!(state.begin_creation_ready_delivery(&job.job_id).is_err());
        let unconfirmed_revision = state
            .creation_job(&job.job_id)
            .unwrap()
            .presentation_revision()
            .unwrap();
        state
            .record_creation_presentation(&job.job_id, unconfirmed_revision)
            .unwrap();
        assert!(state.settle_creation(&job.job_id).is_err());
        let cutoff = crate::slack_transport::slack_timestamp(&id("1700000002.000003")).unwrap();
        state
            .confirm_creation_ready_delivery(&job.job_id, cutoff.clone())
            .unwrap();
        state
            .confirm_creation_ready_delivery(&job.job_id, cutoff.clone())
            .unwrap();
        assert!(
            state
                .confirm_creation_ready_delivery(
                    &job.job_id,
                    RadioTimestamp::new("2026-09-07T00:00:00Z").unwrap()
                )
                .is_err()
        );
        attachment.input_after = Some(cutoff);
        let revision = state
            .creation_job(&job.job_id)
            .unwrap()
            .presentation_revision()
            .unwrap();
        state
            .record_creation_presentation(&job.job_id, revision)
            .unwrap();
        state.settle_creation(&job.job_id).unwrap();
        let mut restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert!(restored.creation_job(&job.job_id).is_none());
        assert_eq!(
            restored.provider_attachment(&attachment.provider_attachment_id),
            Some(&attachment)
        );
        assert!(!restored.admit_creation(job.clone()).unwrap());
        assert!(
            restored
                .creation_seen(
                    &job.provider_registration_id,
                    &job.job_id,
                    &job.content_digest
                )
                .unwrap()
        );
    }

    #[test]
    fn creation_cancel_retains_its_reservation_until_the_ready_reply_is_reconciled() {
        for accepted in [false, true] {
            let mut state = lifecycle_state();
            state.local_enable();
            let job = reuse_creation(&state, "cancel-publication");
            state.admit_creation(job.clone()).unwrap();
            state
                .record_creation_root(&job.job_id, id("1700000000.000001"))
                .unwrap();
            let attachment = creation_attachment(state.creation_job(&job.job_id).unwrap());
            state
                .reserve_creation_attachment(&job.job_id, attachment.clone())
                .unwrap();
            state.mark_creation_ready(&job.job_id).unwrap();
            state.begin_creation_ready_delivery(&job.job_id).unwrap();
            let mut restored = HubState::restore(&state.bytes().unwrap()).unwrap();
            restored
                .request_creation_cancel(&job.job_id, HostControlId::new("cancel-ready").unwrap())
                .unwrap();
            assert_eq!(
                restored.creation_job(&job.job_id).unwrap().progress,
                HubCreationProgress::Cancelled
            );
            assert!(
                restored
                    .release_cancelled_creation_attachment(&job.job_id)
                    .is_err()
            );
            assert_eq!(
                restored.provider_attachment(&attachment.provider_attachment_id),
                Some(&attachment)
            );
            assert!(restored.thread_routes().next().is_none());
            if accepted {
                let cutoff =
                    crate::slack_transport::slack_timestamp(&id("1700000002.000003")).unwrap();
                restored
                    .confirm_creation_ready_delivery(&job.job_id, cutoff)
                    .unwrap();
            } else {
                restored
                    .reject_creation_ready_delivery(&job.job_id, false)
                    .unwrap();
            }
            restored
                .release_cancelled_creation_attachment(&job.job_id)
                .unwrap();
            let revision = restored
                .creation_job(&job.job_id)
                .unwrap()
                .presentation_revision()
                .unwrap();
            restored
                .record_creation_presentation(&job.job_id, revision)
                .unwrap();
            restored.settle_creation(&job.job_id).unwrap();
            assert!(
                restored
                    .provider_attachment(&attachment.provider_attachment_id)
                    .is_none()
            );
            assert_eq!(
                HubState::restore(&restored.bytes().unwrap()).unwrap(),
                restored
            );
        }
    }

    #[test]
    fn creation_upgrade_reconciles_the_retained_root_before_a_reply_or_cancellation() {
        for cancel in [false, true] {
            let mut state = lifecycle_state();
            state.local_enable();
            let job = reuse_creation(&state, "upgrade-ready-publication");
            state.admit_creation(job.clone()).unwrap();
            state
                .record_creation_root(&job.job_id, id("1700000000.000001"))
                .unwrap();
            let attachment = creation_attachment(state.creation_job(&job.job_id).unwrap());
            state
                .reserve_creation_attachment(&job.job_id, attachment.clone())
                .unwrap();
            state.mark_creation_ready(&job.job_id).unwrap();
            state.creation_job_mut(&job.job_id).unwrap().ready_delivery =
                Some(HubCreationReadyDelivery::Attempted);
            let mut restored = HubState::restore(&state.bytes().unwrap()).unwrap();
            let cutoff = crate::slack_transport::slack_timestamp(&id("1700000000.000003")).unwrap();
            assert!(restored.begin_creation_ready_delivery(&job.job_id).is_err());
            assert!(
                restored
                    .confirm_creation_ready_delivery(&job.job_id, cutoff.clone())
                    .is_err()
            );
            if cancel {
                restored
                    .request_creation_cancel(
                        &job.job_id,
                        HostControlId::new("cancel-upgrade").unwrap(),
                    )
                    .unwrap();
                assert!(
                    restored
                        .release_cancelled_creation_attachment(&job.job_id)
                        .is_err()
                );
            }
            restored.confirm_creation_ready_root(&job.job_id).unwrap();
            let mut restored = HubState::restore(&restored.bytes().unwrap()).unwrap();
            assert!(
                restored
                    .provider_attachment(&attachment.provider_attachment_id)
                    .unwrap()
                    .input_after
                    .is_none()
            );
            if cancel {
                assert!(restored.begin_creation_ready_delivery(&job.job_id).is_err());
                restored
                    .release_cancelled_creation_attachment(&job.job_id)
                    .unwrap();
            } else {
                restored.begin_creation_ready_delivery(&job.job_id).unwrap();
                let mut restored = HubState::restore(&restored.bytes().unwrap()).unwrap();
                assert!(restored.begin_creation_ready_delivery(&job.job_id).is_err());
                restored
                    .confirm_creation_ready_delivery(&job.job_id, cutoff.clone())
                    .unwrap();
                assert_eq!(
                    restored
                        .provider_attachment(&attachment.provider_attachment_id)
                        .unwrap()
                        .input_after,
                    Some(cutoff)
                );
            }
        }
    }

    #[test]
    fn creation_fresh_receipt_requires_exact_request_and_matching_live_generations_before_ready() {
        let mut state = creation_state();
        let job = fresh_creation("creation-fresh");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("provider-fresh-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let request = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        let receipt = fresh_result(&request, FreshOutcome::Created);
        let before = state.bytes().unwrap();
        for changed in 0..5 {
            let mut crossed = receipt.clone();
            match changed {
                0 => crossed.contract_version = "1.0.0".to_owned(),
                1 => crossed.runtime_id = HostControlId::new("other-runtime").unwrap(),
                2 => crossed.project_id = HostControlId::new("other-project").unwrap(),
                3 => {
                    crossed.creation_idempotency_key = HostControlId::new("other-creation").unwrap()
                }
                _ => crossed.idempotency_key = HostControlId::new("other-attempt").unwrap(),
            }
            assert!(
                state
                    .record_creation_result(
                        &job.job_id,
                        &request,
                        RuntimeControllerRemoteReceipt::Fresh(crossed)
                    )
                    .is_err()
            );
            assert_eq!(state.bytes().unwrap(), before);
        }
        state
            .record_creation_result(
                &job.job_id,
                &request,
                RuntimeControllerRemoteReceipt::Fresh(receipt.clone()),
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Connecting
        );
        assert!(!state.creation_target_ready(state.creation_job(&job.job_id).unwrap()));
        state
            .bind_environment(None, environment("p1", "fresh-environment", 1))
            .unwrap();
        assert!(state.creation_target_ready(state.creation_job(&job.job_id).unwrap()));
        for changed in 0..3 {
            let mut crossed = state.clone();
            let Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) =
                crossed.creation_jobs[0].receipt.as_deref_mut()
            else {
                unreachable!()
            };
            match changed {
                0 => receipt.environment_generation = Some(2),
                1 => receipt.app_server_process_generation = Some(2),
                _ => {
                    receipt.environment_id =
                        Some(HostControlId::new("crossed-environment").unwrap())
                }
            }
            assert!(!crossed.creation_target_ready(crossed.creation_job(&job.job_id).unwrap()));
            let attachment = creation_attachment(crossed.creation_job(&job.job_id).unwrap());
            assert!(
                crossed
                    .reserve_creation_attachment(&job.job_id, attachment)
                    .is_err()
            );
        }
        let attachment = creation_attachment(state.creation_job(&job.job_id).unwrap());
        state
            .reserve_creation_attachment(&job.job_id, attachment)
            .unwrap();
        state.mark_creation_ready(&job.job_id).unwrap();
        assert!(state.thread_routes().next().is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn creation_retry_replays_unknown_transport_but_names_a_new_known_failed_attempt() {
        let mut state = creation_state();
        let job = fresh_creation("creation-retry");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("provider-retry-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let create_request = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        assert!(
            state
                .request_creation_retry(&job.job_id, HostControlId::new("too-early").unwrap())
                .is_err()
        );
        state
            .record_creation_client_failure(
                &job.job_id,
                RuntimeControllerClientErrorCode::OutcomeUnknown,
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Uncertain
        );
        assert!(state.creation_job(&job.job_id).unwrap().can_retry());
        state
            .request_creation_retry(&job.job_id, HostControlId::new("transport-retry").unwrap())
            .unwrap();
        assert_eq!(
            state
                .creation_job(&job.job_id)
                .unwrap()
                .controller_request(),
            Some(create_request.clone())
        );
        let failure = fresh_result(&create_request, FreshOutcome::Failed);
        state
            .record_creation_result(
                &job.job_id,
                &create_request,
                RuntimeControllerRemoteReceipt::Fresh(failure),
            )
            .unwrap();
        state
            .request_creation_retry(&job.job_id, HostControlId::new("admitted-retry").unwrap())
            .unwrap();
        let retried = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        assert!(
            matches!(&retried, RuntimeControllerRemoteRequest::RetryFresh(request) if request.creation_idempotency_key.as_str() == "creation-retry" && request.idempotency_key.as_str() == "admitted-retry")
        );
        assert_eq!(
            state
                .creation_job(&job.job_id)
                .unwrap()
                .environment_id
                .as_ref(),
            Some(&id("fresh-environment"))
        );
        assert!(
            state
                .record_creation_result(
                    &job.job_id,
                    &create_request,
                    RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                        &create_request,
                        FreshOutcome::Created
                    ))
                )
                .is_err()
        );
        state
            .record_creation_result(
                &job.job_id,
                &retried,
                RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                    &retried,
                    FreshOutcome::Pending,
                )),
            )
            .unwrap();
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn creation_cancellation_is_exact_and_does_not_start_a_task() {
        let mut state = creation_state();
        let job = fresh_creation("creation-cancel");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("provider-cancel-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        state
            .request_creation_cancel(&job.job_id, HostControlId::new("cancel-1").unwrap())
            .unwrap();
        let cancellation = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        assert!(!state.creation_job(&job.job_id).unwrap().can_retry());
        assert!(!state.creation_job(&job.job_id).unwrap().can_cancel());
        assert!(
            state
                .request_creation_cancel(&job.job_id, HostControlId::new("cancel-2").unwrap())
                .is_err()
        );
        let before = state.bytes().unwrap();
        let mut crossed = fresh_cancel_result(&cancellation, FreshCancelOutcome::Cancelled);
        crossed.creation_idempotency_key = HostControlId::new("other-creation").unwrap();
        assert!(
            state
                .record_creation_result(
                    &job.job_id,
                    &cancellation,
                    RuntimeControllerRemoteReceipt::FreshCancel(crossed)
                )
                .is_err()
        );
        assert_eq!(state.bytes().unwrap(), before);
        state
            .record_creation_result(
                &job.job_id,
                &cancellation,
                RuntimeControllerRemoteReceipt::FreshCancel(fresh_cancel_result(
                    &cancellation,
                    FreshCancelOutcome::Cancelled,
                )),
            )
            .unwrap();
        assert_eq!(
            state.creation_job(&job.job_id).unwrap().progress,
            HubCreationProgress::Cancelled
        );
        assert!(state.provider_attachments().next().is_none());
        assert!(state.thread_routes().next().is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn creation_retry_receipt_cannot_change_the_original_project() {
        let mut state = creation_state();
        let job = fresh_creation("creation-project-fence");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("provider-project-fence-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let original = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        state
            .record_creation_result(
                &job.job_id,
                &original,
                RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                    &original,
                    FreshOutcome::Failed,
                )),
            )
            .unwrap();
        state
            .request_creation_retry(
                &job.job_id,
                HostControlId::new("project-fence-retry").unwrap(),
            )
            .unwrap();
        let retry = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        let mut receipt = fresh_result(&retry, FreshOutcome::Created);
        receipt.project_id = HostControlId::new("other-project").unwrap();
        let before = state.bytes().unwrap();
        assert!(
            state
                .record_creation_result(
                    &job.job_id,
                    &retry,
                    RuntimeControllerRemoteReceipt::Fresh(receipt)
                )
                .is_err()
        );
        assert_eq!(state.bytes().unwrap(), before);
        state
            .record_creation_result(
                &job.job_id,
                &retry,
                RuntimeControllerRemoteReceipt::Fresh(fresh_result(&retry, FreshOutcome::Pending)),
            )
            .unwrap();
        let durable = serde_json::to_value(&state).unwrap();
        for field in ["projectId", "environmentId"] {
            let mut crossed = durable.clone();
            crossed["creationJobs"][0]["receipt"][field] = serde_json::json!("crossed-identity");
            assert!(HubState::restore(&serde_json::to_vec(&crossed).unwrap()).is_err());
        }
    }

    #[test]
    fn creation_failed_cancellation_does_not_replay_an_unadmitted_create() {
        let mut state = creation_state();
        let job = fresh_creation("creation-cancel-failed");
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, id("provider-failed-cancel-root"))
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        state
            .request_creation_cancel(&job.job_id, HostControlId::new("failed-cancel-1").unwrap())
            .unwrap();
        let request = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        let mut receipt = fresh_cancel_result(&request, FreshCancelOutcome::Failed);
        receipt.operation_id = None;
        receipt.error_code = Some(RuntimeControllerErrorCode::Runtime);
        receipt.retryable = Some(true);
        state
            .record_creation_result(
                &job.job_id,
                &request,
                RuntimeControllerRemoteReceipt::FreshCancel(receipt),
            )
            .unwrap();
        let failed = state.creation_job(&job.job_id).unwrap();
        assert_eq!(failed.progress, HubCreationProgress::Failed);
        assert!(!failed.cancel_confirmed);
        assert!(!failed.can_retry());
        assert!(!failed.can_cancel());
        assert_eq!(failed.controller_request(), Some(request));
        assert!(state.provider_attachments().next().is_none());
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        let mut inconsistent = serde_json::to_value(&state).unwrap();
        inconsistent["creationJobs"][0]["cancelConfirmed"] = serde_json::json!(true);
        assert!(HubState::restore(&serde_json::to_vec(&inconsistent).unwrap()).is_err());
    }

    #[test]
    fn creation_confirmed_cancel_reconciles_terminals_without_a_blank_attachment() {
        for cancellation_outcome in [
            FreshCancelOutcome::AlreadyTerminal,
            FreshCancelOutcome::ReconciliationRequired,
        ] {
            for outcome in [
                FreshOutcome::Created,
                FreshOutcome::Failed,
                FreshOutcome::Pending,
                FreshOutcome::Uncertain,
            ] {
                let mut state = creation_state();
                let job = fresh_creation("creation-cancel-reconcile");
                state.admit_creation(job.clone()).unwrap();
                state
                    .record_creation_root(&job.job_id, id("provider-cancel-reconcile-root"))
                    .unwrap();
                state.mark_creation_dispatched(&job.job_id).unwrap();
                let original = state
                    .creation_job(&job.job_id)
                    .unwrap()
                    .controller_request()
                    .unwrap();
                state
                    .record_creation_result(
                        &job.job_id,
                        &original,
                        RuntimeControllerRemoteReceipt::Fresh(fresh_result(
                            &original,
                            FreshOutcome::Pending,
                        )),
                    )
                    .unwrap();
                state
                    .request_creation_cancel(
                        &job.job_id,
                        HostControlId::new("reconcile-cancel").unwrap(),
                    )
                    .unwrap();
                let cancellation = state
                    .creation_job(&job.job_id)
                    .unwrap()
                    .controller_request()
                    .unwrap();
                state
                    .record_creation_result(
                        &job.job_id,
                        &cancellation,
                        RuntimeControllerRemoteReceipt::FreshCancel(fresh_cancel_result(
                            &cancellation,
                            cancellation_outcome,
                        )),
                    )
                    .unwrap();
                assert!(state.creation_job(&job.job_id).unwrap().cancel_confirmed);
                assert_eq!(
                    state
                        .creation_job(&job.job_id)
                        .unwrap()
                        .controller_request(),
                    Some(original.clone())
                );
                let mut receipt = fresh_result(&original, outcome);
                receipt.cancellation_requested = Some(matches!(
                    outcome,
                    FreshOutcome::Pending | FreshOutcome::Uncertain
                ));
                state
                    .record_creation_result(
                        &job.job_id,
                        &original,
                        RuntimeControllerRemoteReceipt::Fresh(receipt),
                    )
                    .unwrap();
                let result = state.creation_job(&job.job_id).unwrap();
                assert_eq!(
                    result.progress,
                    if matches!(outcome, FreshOutcome::Created | FreshOutcome::Failed) {
                        HubCreationProgress::Cancelled
                    } else {
                        HubCreationProgress::CancelPending
                    }
                );
                assert!(!result.can_retry());
                assert!(result.provider_attachment_id.is_none());
                assert!(state.provider_attachments().next().is_none());
                assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
            }
        }
    }

    #[test]
    fn creation_and_legacy_controller_jobs_share_capacity_and_restore_original_versions() {
        let mut state = lifecycle_state();
        state.local_enable();
        let mut retained = lifecycle_job(HubLifecycleAction::Stop);
        retained.controller_contract_version = "1.0.0".to_owned();
        let original_request = retained.mutation_request().unwrap();
        state.accept_lifecycle_job(retained.clone()).unwrap();
        for index in 0..MAX_HUB_LIFECYCLE_JOBS - 1 {
            let mut creation = fresh_creation(&format!("creation-capacity-{index}"));
            if index % 2 == 0
                && let HubCreationTarget::Fresh { request, .. } = &mut creation.target
            {
                request.contract_version = "2.0.0".to_owned();
            }
            assert!(state.admit_creation(creation).unwrap());
        }
        let original_creations = state
            .creation_jobs()
            .map(|job| job.controller_request())
            .collect::<Vec<_>>();
        let before = state.bytes().unwrap();
        assert!(before.len() < MAX_STATE_BYTES as usize);
        assert_eq!(
            state
                .admit_creation(fresh_creation("creation-over-capacity"))
                .unwrap_err()
                .code,
            RadioErrorCode::QueueFull
        );
        assert_eq!(state.bytes().unwrap(), before);
        let mut legacy = serde_json::to_value(&state).unwrap();
        legacy["lifecycleJobs"][0]
            .as_object_mut()
            .unwrap()
            .remove("controllerContractVersion");
        let restored = HubState::restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(restored.creation_jobs().count(), MAX_HUB_LIFECYCLE_JOBS - 1);
        assert_eq!(
            restored
                .lifecycle_job(&retained.job_id)
                .unwrap()
                .mutation_request()
                .unwrap(),
            original_request
        );
        assert_eq!(
            restored
                .lifecycle_job(&retained.job_id)
                .unwrap()
                .mutation_request()
                .unwrap()
                .digest()
                .unwrap(),
            original_request.digest().unwrap()
        );
        assert_eq!(
            restored
                .creation_jobs()
                .map(|job| job.controller_request())
                .collect::<Vec<_>>(),
            original_creations
        );
        assert_eq!(
            HubState::restore(&restored.bytes().unwrap()).unwrap(),
            restored
        );
    }

    #[test]
    fn notification_policy_defaults_to_attention_and_completion() {
        assert_eq!(
            ProjectNotificationPolicy::default(),
            ProjectNotificationPolicy::NeedsAttentionAndCompletion
        );
        assert_eq!(
            ProjectNotificationPolicy::ALL,
            [
                ProjectNotificationPolicy::Off,
                ProjectNotificationPolicy::NeedsAttention,
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
            ]
        );
        assert_eq!(HubState::new().notification_control_revision(), 0);
    }

    // TC-ACC-RADIO-003 / FR-RADIO-011-NOTIFICATIONS.
    #[test]
    fn notification_policy_revision_advances_for_actual_policy_and_registration_changes() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        assert_eq!(state.notification_control_revision(), 0);
        state.register_project(project("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 1);
        state.register_project(project("p2")).unwrap();
        assert_eq!(state.notification_control_revision(), 2);

        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(state.notification_control_revision(), 3);
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.notification_control_revision(), 4);
        assert_eq!(state.project(&id("p1")), Some(&project("p1")));
        assert_eq!(state.project(&id("p2")), Some(&project("p2")));

        let before_no_op = state.bytes().unwrap();
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(state.register_project(project("p1")).is_err());
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(state.detach_project(&id("missing")).is_err());
        assert_eq!(state.bytes().unwrap(), before_no_op);
        assert!(
            state
                .set_notification_policy(&id("missing"), ProjectNotificationPolicy::Off)
                .is_err()
        );
        assert_eq!(state.bytes().unwrap(), before_no_op);

        state.detach_project(&id("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 5);
        let detached = state.bytes().unwrap();
        assert!(state.detach_project(&id("p1")).is_err());
        assert_eq!(state.bytes().unwrap(), detached);
        state.register_project(project("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), 6);
        assert_eq!(state.project(&id("p1")), Some(&project("p1")));
        assert_eq!(state.project(&id("p2")), Some(&project("p2")));
    }

    #[test]
    fn notification_policy_revision_is_unchanged_by_unrelated_or_rejected_operations() {
        let mut state = populated();
        let revision = state.notification_control_revision();
        let original = state.bytes().unwrap();
        assert!(state.detach_project(&id("p1")).is_err());
        let mut invalid = project("p3");
        invalid.authorized_principals.clear();
        assert!(state.register_project(invalid).is_err());
        assert_eq!(state.bytes().unwrap(), original);

        state.local_enable();
        state
            .set_default_environment(&id("p1"), &id("environment-p1"))
            .unwrap();
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), false)
            .unwrap();
        assert_eq!(state.notification_control_revision(), revision);
    }

    #[test]
    fn notification_policy_revision_exhaustion_rejects_before_any_state_or_cleanup_mutation() {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state.notification_control_revision = u64::MAX;
        let original = state.bytes().unwrap();

        assert_eq!(
            state
                .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        assert_eq!(
            state.register_project(project("p2")).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        assert_eq!(
            state.detach_project(&id("p1")).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), original);
        state
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::NeedsAttention)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), original);

        let mut last_policy_change = state.clone();
        last_policy_change.notification_control_revision = u64::MAX - 1;
        last_policy_change
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(last_policy_change.notification_control_revision(), u64::MAX);
        assert_eq!(
            last_policy_change
                .project(&id("p1"))
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::Off
        );

        state.notification_control_revision = u64::MAX - 1;
        state.detach_project(&id("p1")).unwrap();
        assert_eq!(state.notification_control_revision(), u64::MAX);
        assert!(state.project(&id("p1")).is_none());
    }

    #[test]
    fn notification_policy_revision_defaults_only_when_legacy_state_omits_the_field() {
        let mut original = populated();
        let mut legacy = serde_json::to_value(&original).unwrap();
        assert!(
            legacy
                .as_object_mut()
                .unwrap()
                .remove("notificationControlRevision")
                .is_some()
        );
        let mut restored = HubState::restore(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(restored.notification_control_revision(), 0);
        original.notification_control_revision = 0;
        assert_eq!(restored, original);
        assert_eq!(restored.version, HUB_STATE_VERSION);
        restored
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(restored.notification_control_revision(), 1);
        assert_eq!(
            HubState::restore(&restored.bytes().unwrap()).unwrap(),
            restored
        );

        legacy["notificationControlRevision"] = serde_json::json!(null);
        assert!(HubState::restore(&serde_json::to_vec(&legacy).unwrap()).is_err());
        legacy["notificationControlRevision"] = serde_json::json!(-1);
        assert!(HubState::restore(&serde_json::to_vec(&legacy).unwrap()).is_err());
    }

    fn id(value: impl Into<String>) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn project(name: &str) -> HubProjectRoute {
        HubProjectRoute {
            project_id: id(name),
            display_name: Some(format!("Project {name}")),
            project_channel_registration_id: id(format!("channel-route-{name}")),
            provider_registration_id: id("provider-1"),
            conversation_id: id(format!("channel-{name}")),
            default_environment_id: None,
            notification_policy: ProjectNotificationPolicy::NeedsAttention,
            authorized_principals: BTreeSet::from([id("owner")]),
        }
    }

    fn session(environment: &str) -> HubEnvironmentSessionRoute {
        HubEnvironmentSessionRoute {
            host: id("environment.internal"),
            port: 22,
            user: id("spacesuit"),
            credential_ref: id(format!("credential-{environment}")),
        }
    }

    fn provider() -> HubProviderRegistration {
        HubProviderRegistration {
            provider_registration_id: id("provider-1"),
            provider_kind: id("slack"),
            installation_id: id("installation-1"),
            tenant_id: id("tenant-1"),
            application_id: id("application-1"),
            owner_user_id: id("owner"),
            credential_ref: id("provider-credential-1"),
        }
    }

    fn compatibility() -> AcceptedDriverCompatibility {
        AcceptedDriverCompatibility::new(
            "0.150.0",
            Digest::of_text("runtime"),
            crate::DriverArchitecture::LinuxAmd64,
            crate::RequestUserInputCapability::UnsupportedFailVisible,
        )
        .unwrap()
    }

    fn environment(project: &str, environment: &str, generation: u64) -> HubEnvironmentRoute {
        HubEnvironmentRoute {
            project_id: id(project),
            environment_id: id(environment),
            route_generation: generation,
            environment_generation: generation,
            app_server_instance_id: id(format!("app-{environment}")),
            app_server_process_generation: generation,
            plan_fingerprint: Digest::of_text("plan"),
            driver_compatibility: compatibility(),
            session: session(environment),
        }
    }

    fn lifecycle_job(action: HubLifecycleAction) -> HubLifecycleJob {
        let mut job = HubLifecycleJob {
            job_id: id("lifecycle-job-1"),
            controller_contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            project_id: id("p1"),
            provider_thread_id: id("provider-thread-1"),
            content_digest: Digest::of_text("restart"),
            action,
            runtime_id: id("local-runtime"),
            environment_id: id("environment-p1"),
            profile_id: id("profile-p1-environment-p1"),
            profile_generation: 1,
            expected_environment_generation: 1,
            expected_app_server_process_generation: 1,
            controller_capability_running: true,
            controller_capability_revision: Digest::of_text("pending-capability"),
            controller_cycles: 0,
            controller_outcome_unknown: false,
            result: None,
            delivery_attempts: 0,
            delivery_unknown: false,
            provider_message_id: None,
        };
        job.controller_capability_revision = lifecycle_capability_revision(&job).unwrap();
        job
    }

    fn controller_receipt(
        job: &HubLifecycleJob,
        outcome: RuntimeControllerOutcome,
        environment_generation: u64,
        app_server_process_generation: u64,
    ) -> RuntimeControllerReceipt {
        let request = job.mutation_request().unwrap();
        RuntimeControllerReceipt {
            contract_version: request.contract_version,
            idempotency_key: request.idempotency_key,
            outcome,
            runtime_id: request.runtime_id,
            project_id: request.project_id,
            environment_id: request.environment_id,
            environment_generation: Some(environment_generation),
            app_server_process_generation: Some(app_server_process_generation),
            running: Some(outcome != RuntimeControllerOutcome::StoppedRetained),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(Digest::of_text("owned-environment")),
            error_code: None,
            retryable: None,
        }
    }

    fn controller_failure_receipt(
        job: &HubLifecycleJob,
        outcome: RuntimeControllerOutcome,
        retryable: bool,
    ) -> RuntimeControllerReceipt {
        assert!(matches!(
            outcome,
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
        ));
        let request = job.mutation_request().unwrap();
        RuntimeControllerReceipt {
            contract_version: request.contract_version,
            idempotency_key: request.idempotency_key,
            outcome,
            runtime_id: request.runtime_id,
            project_id: request.project_id,
            environment_id: request.environment_id,
            environment_generation: request.expected_environment_generation,
            app_server_process_generation: None,
            running: None,
            retained_workspace: None,
            retained_codex_home: None,
            ownership_fingerprint: None,
            error_code: Some(if outcome == RuntimeControllerOutcome::Uncertain {
                spacesuit_core::runtime_control::RuntimeControllerErrorCode::Uncertain
            } else {
                spacesuit_core::runtime_control::RuntimeControllerErrorCode::Runtime
            }),
            retryable: Some(retryable),
        }
    }

    fn lifecycle_state() -> HubState {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        state.register_project(project("p1")).unwrap();
        state
            .bind_environment(None, environment("p1", "environment-p1", 1))
            .unwrap();
        state
            .set_default_environment(&id("p1"), &id("environment-p1"))
            .unwrap();
        state
    }

    #[test]
    fn delete_preserves_its_original_result_through_cleanup_and_delivery_recovery() {
        for delivery_succeeds in [false, true] {
            let mut state = populated();
            let job = lifecycle_job(HubLifecycleAction::Delete);
            let request = job.mutation_request().unwrap();
            let route = state.environment(&job.environment_id).unwrap().clone();
            let other_environment = state.environment(&id("environment-p2")).unwrap().clone();
            let original_project = state.project(&job.project_id).unwrap().clone();
            let credential = &route.session.credential_ref;
            state.accept_lifecycle_job(job.clone()).unwrap();
            state.fence_lifecycle_environment(&job.job_id).unwrap();
            assert!(
                state
                    .begin_environment_cleanup(&job.project_id, &job.environment_id, 1, credential)
                    .is_err()
            );
            state
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap();
            let pending = RuntimeControllerReceipt {
                contract_version: request.contract_version.clone(),
                idempotency_key: request.idempotency_key.clone(),
                outcome: RuntimeControllerOutcome::Pending,
                runtime_id: request.runtime_id.clone(),
                project_id: request.project_id.clone(),
                environment_id: request.environment_id.clone(),
                environment_generation: request.expected_environment_generation,
                app_server_process_generation: None,
                running: None,
                retained_workspace: None,
                retained_codex_home: None,
                ownership_fingerprint: None,
                error_code: None,
                retryable: None,
            };
            state
                .apply_lifecycle_receipt(&job.job_id, pending.clone())
                .unwrap();
            let before = state.bytes().unwrap();
            assert!(
                state
                    .record_lifecycle_delivery_attempt(&job.job_id, true)
                    .is_err()
            );
            assert!(
                state
                    .mark_environment_unavailable(&id("other-project"), &job.environment_id, 1)
                    .is_err()
            );
            assert!(
                state
                    .begin_environment_cleanup(&job.project_id, &job.environment_id, 2, credential)
                    .is_err()
            );
            assert_eq!(state.bytes().unwrap(), before);
            let mut competing = job.clone();
            competing.job_id = id("another-delete");
            assert!(state.accept_lifecycle_job(competing).is_err());
            assert!(
                !state
                    .mark_environment_unavailable(&job.project_id, &job.environment_id, 1)
                    .unwrap()
            );
            let deleted = RuntimeControllerReceipt {
                outcome: RuntimeControllerOutcome::Deleted,
                running: Some(false),
                retained_workspace: Some(false),
                retained_codex_home: Some(false),
                ..pending.clone()
            };
            assert!(
                state
                    .apply_lifecycle_receipt(&job.job_id, deleted.clone())
                    .is_err()
            );
            state
                .begin_environment_cleanup(&job.project_id, &job.environment_id, 1, credential)
                .unwrap();
            state = HubState::restore(&state.bytes().unwrap()).unwrap();
            assert!(
                !state
                    .begin_environment_cleanup(&job.project_id, &job.environment_id, 1, credential)
                    .unwrap()
            );
            assert_eq!(
                state
                    .unregister_environment(
                        &job.project_id,
                        &job.environment_id,
                        Some(1),
                        credential
                    )
                    .unwrap()
                    .as_ref(),
                Some(credential)
            );
            state = HubState::restore(&state.bytes().unwrap()).unwrap();
            assert!(state.environment(&job.environment_id).is_none());

            assert!(
                state
                    .thread_routes()
                    .all(|thread| thread.environment_id != job.environment_id)
            );
            assert!(
                state
                    .provider_attachments()
                    .all(|attachment| attachment.environment_id != job.environment_id)
            );
            assert_eq!(
                state.environment(&other_environment.environment_id),
                Some(&other_environment)
            );
            let mut expected_project = original_project;
            expected_project.default_environment_id = None;
            assert_eq!(state.project(&job.project_id), Some(&expected_project));
            state
                .complete_lifecycle_controller(
                    &job.job_id,
                    HubLifecycleResult::ClientFailure {
                        failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                    },
                )
                .unwrap();
            assert!(state.lifecycle_job(&job.job_id).unwrap().recovery_pending());
            state = HubState::restore(&state.bytes().unwrap()).unwrap();
            state.apply_lifecycle_receipt(&job.job_id, pending).unwrap();
            assert_eq!(
                state
                    .lifecycle_job(&job.job_id)
                    .unwrap()
                    .mutation_request()
                    .unwrap(),
                request
            );
            state
                .apply_lifecycle_receipt(&job.job_id, deleted.clone())
                .unwrap();
            state = HubState::restore(&state.bytes().unwrap()).unwrap();
            assert_eq!(
                state
                    .unregister_environment(&job.project_id, &job.environment_id, None, credential)
                    .unwrap(),
                None
            );
            assert!(
                state
                    .lifecycle_job(&job.job_id)
                    .unwrap()
                    .presentation_pending()
            );
            state.apply_lifecycle_receipt(&job.job_id, deleted).unwrap();
            state
                .record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            state = HubState::restore(&state.bytes().unwrap()).unwrap();
            if delivery_succeeds {
                state
                    .complete_lifecycle_delivery(&job.job_id, id("delete-result-message"))
                    .unwrap();
            } else {
                state.fail_lifecycle_delivery(&job.job_id).unwrap();
            }
            assert!(state.lifecycle_job(&job.job_id).is_none());
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        }
    }

    // TC-ACC-RADIO-003 / FR-RADIO-009-CONCURRENT-AGENTS.
    #[test]
    fn retained_controller_jobs_preserve_original_request_and_receipt_versions() {
        let mut state = lifecycle_state();
        let mut job = lifecycle_job(HubLifecycleAction::Stop);
        job.controller_contract_version = "1.0.0".to_owned();
        state.accept_lifecycle_job(job.clone()).unwrap();
        state.fence_lifecycle_environment(&job.job_id).unwrap();
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let original_request = job.mutation_request().unwrap();
        let original_digest = original_request.digest().unwrap();
        let without_version = |state: &HubState| {
            let mut value = serde_json::to_value(state).unwrap();
            value["lifecycleJobs"][0]
                .as_object_mut()
                .unwrap()
                .remove("controllerContractVersion");
            serde_json::to_vec(&value).unwrap()
        };
        let mut restored = HubState::restore(&without_version(&state)).unwrap();
        let restored_job = restored.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(restored_job.mutation_request().unwrap(), original_request);
        assert_eq!(
            restored_job.mutation_request().unwrap().digest().unwrap(),
            original_digest
        );
        assert_eq!(restored_job.controller_cycles, 1);
        let receipt = controller_receipt(&job, RuntimeControllerOutcome::StoppedRetained, 1, 1);
        restored
            .apply_lifecycle_receipt(&job.job_id, receipt.clone())
            .unwrap();
        let settled = HubState::restore(&without_version(&restored)).unwrap();
        assert!(matches!(
            &settled.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller { receipt: stored, .. }) if **stored == receipt
        ));
        assert_eq!(
            settled
                .lifecycle_job(&job.job_id)
                .unwrap()
                .mutation_request()
                .unwrap(),
            original_request
        );
    }

    fn reservation(name: &str, project: &str, environment: &str) -> HubProviderAttachment {
        HubProviderAttachment {
            input_after: None,
            provider_attachment_id: id(name),
            project_id: id(project),
            environment_id: id(environment),
            provider_registration_id: id("provider-1"),
            conversation_id: id(format!("channel-{project}")),
            provider_thread_id: id(format!("provider-thread-{name}")),
            principal_id: id("owner"),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: 1,
            },
        }
    }

    fn populated() -> HubState {
        let mut state = HubState::new();
        state.register_provider(provider()).unwrap();
        for project_id in ["p1", "p2"] {
            state.register_project(project(project_id)).unwrap();
            let environment_id = format!("environment-{project_id}");
            state
                .bind_environment(None, environment(project_id, &environment_id, 1))
                .unwrap();
            state
                .set_default_environment(&id(project_id), &id(&environment_id))
                .unwrap();
            for number in 1..=3 {
                state
                    .bind_thread(
                        id(project_id),
                        id(&environment_id),
                        id(format!("thread-{project_id}-{number}")),
                        id(format!("driver-{project_id}-{number}")),
                        None,
                        1,
                        1,
                        RadioFence::new(1).unwrap(),
                    )
                    .unwrap();
            }
        }
        for (name, project_id) in [("a1", "p1"), ("a2", "p2")] {
            state
                .reserve_provider_attachment(reservation(
                    name,
                    project_id,
                    &format!("environment-{project_id}"),
                ))
                .unwrap();
            state
                .finalize_provider_attachment(&id(name), &id(format!("thread-{project_id}-1")), 1)
                .unwrap();
        }
        state
    }

    #[test]
    fn two_projects_and_six_threads_never_cross_routes() {
        let mut state = populated();
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p1"), &id("owner"))
                .unwrap()
                .project_id,
            id("p1")
        );
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p2"), &id("owner"))
                .unwrap()
                .project_id,
            id("p2")
        );
        assert_eq!(
            state
                .project_for_channel(&id("provider-1"), &id("channel-p1"), &id("intruder"))
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut crossing = reservation("bad", "p2", "environment-p2");
        crossing.conversation_id = id("channel-p1");
        assert_eq!(
            state
                .reserve_provider_attachment(crossing)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut duplicate = reservation("other", "p1", "environment-p1");
        duplicate.provider_thread_id = id("provider-thread-a1");
        assert_eq!(
            state
                .reserve_provider_attachment(duplicate)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
    }

    #[test]
    fn inventory_migration_preserves_original_work_and_rejects_corrupt_legacy_facts() {
        for phase in ["queued", "dispatched", "uncertain", "terminal", "delete"] {
            let mut state = lifecycle_state();
            let job = lifecycle_job(if phase == "delete" {
                HubLifecycleAction::Delete
            } else {
                HubLifecycleAction::Stop
            });
            state.accept_lifecycle_job(job.clone()).unwrap();
            if phase != "queued" {
                state.fence_lifecycle_environment(&job.job_id).unwrap();
                state
                    .record_lifecycle_controller_cycle(&job.job_id)
                    .unwrap();
            }
            if phase == "uncertain" {
                state
                    .complete_lifecycle_controller(
                        &job.job_id,
                        HubLifecycleResult::ClientFailure {
                            failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                        },
                    )
                    .unwrap();
            } else if phase == "terminal" {
                let receipt = controller_receipt(
                    state.lifecycle_job(&job.job_id).unwrap(),
                    RuntimeControllerOutcome::StoppedRetained,
                    1,
                    1,
                );
                state
                    .complete_lifecycle_controller(
                        &job.job_id,
                        HubLifecycleResult::Controller {
                            receipt: Box::new(receipt),
                            recovery_complete: false,
                        },
                    )
                    .unwrap();
            }
            let original_request = state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .mutation_request()
                .unwrap();
            let mut historical = serde_json::to_value(&state).unwrap();
            historical["version"] = serde_json::json!("3.0.0");
            historical["lifecycleProfiles"] = serde_json::json!({"environment-p1": {
                "projectId": "p1", "runtimeId": "local-runtime", "profileId": "profile-p1-environment-p1",
                "profileGeneration": 27, "environmentId": "environment-p1",
                "planFingerprint": Digest::of_text("plan"),
                "resourceSetFingerprint": Digest::of_text("retained-resources"),
                "environmentCredentialRef": "credential-environment-p1"
            }});
            let restored = HubState::restore(&serde_json::to_vec(&historical).unwrap()).unwrap();
            assert_eq!(restored, state, "{phase}");
            assert_eq!(
                restored
                    .lifecycle_job(&job.job_id)
                    .unwrap()
                    .mutation_request()
                    .unwrap(),
                original_request
            );
            let path = std::env::temp_dir().join(format!(
                "spacesuit-hub-inventory-{phase}-{}-{}",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            let store = HubStateStore::open(&path).unwrap();
            store.write(&restored).unwrap();
            assert_eq!(store.read().unwrap().unwrap(), state);
            fs::remove_dir_all(path).unwrap();
            for corruption in [
                "generation",
                "project",
                "unknown",
                "duplicate-credential",
                "map-key",
            ] {
                let mut corrupt = historical.clone();
                match corruption {
                    "generation" => {
                        corrupt["lifecycleProfiles"]["environment-p1"]["profileGeneration"] =
                            serde_json::json!(0)
                    }
                    "project" => {
                        corrupt["lifecycleProfiles"]["environment-p1"]["projectId"] =
                            serde_json::json!("missing-project")
                    }
                    "unknown" => {
                        corrupt["lifecycleProfiles"]["environment-p1"]["unexpected"] =
                            serde_json::json!(true)
                    }
                    "duplicate-credential" | "map-key" => {
                        let mut other = corrupt["lifecycleProfiles"]["environment-p1"].clone();
                        if corruption == "duplicate-credential" {
                            other["environmentId"] = serde_json::json!("other");
                        }
                        corrupt["lifecycleProfiles"]["other"] = other;
                    }
                    _ => unreachable!(),
                }
                assert!(
                    HubState::restore(&serde_json::to_vec(&corrupt).unwrap()).is_err(),
                    "{phase}: {corruption}"
                );
            }
        }
    }

    #[test]
    fn lifecycle_redelivery_and_controller_cycles_are_durable_and_bounded() {
        let mut state = lifecycle_state();
        let ingress = lifecycle_job(HubLifecycleAction::Restart);
        assert!(state.accept_lifecycle_job(ingress.clone()).unwrap());
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            1
        );
        assert!(!state.accept_lifecycle_job(ingress.clone()).unwrap());
        assert_eq!(
            state
                .lifecycle_job(&ingress.job_id)
                .unwrap()
                .controller_cycles,
            1
        );
        let request = state
            .lifecycle_job(&ingress.job_id)
            .unwrap()
            .mutation_request()
            .unwrap();
        assert_eq!(request.expected_environment_generation, Some(1));
        assert_eq!(
            request.operation,
            RuntimeControllerOperation::RestartEnvironment
        );
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            2
        );
        assert_eq!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .unwrap(),
            3
        );
        assert!(
            state
                .record_lifecycle_controller_cycle(&ingress.job_id)
                .is_err()
        );
        state
            .complete_lifecycle_controller(
                &ingress.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            )
            .unwrap();
        assert!(!state.accept_lifecycle_job(ingress).unwrap());
        assert_eq!(
            state
                .lifecycle_job(&id("lifecycle-job-1"))
                .unwrap()
                .controller_cycles,
            3
        );
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn lifecycle_quiescence_fence_precedes_the_controller_cycle() {
        let mut state = lifecycle_state();
        assert!(
            state
                .accept_lifecycle_job(lifecycle_job(HubLifecycleAction::Stop))
                .unwrap()
        );
        assert!(state.environment_ready(&id("environment-p1")));
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

        state
            .fence_lifecycle_environment(&id("lifecycle-job-1"))
            .unwrap();
        let fenced = state.lifecycle_job(&id("lifecycle-job-1")).unwrap();
        assert_eq!(fenced.controller_cycles, 0);
        assert!(!fenced.controller_outcome_unknown);
        assert!(!state.environment_ready(&id("environment-p1")));
        assert!(HubState::restore(&state.bytes().unwrap()).is_ok());

        state
            .record_lifecycle_controller_cycle(&id("lifecycle-job-1"))
            .unwrap();
        let dispatched = state.lifecycle_job(&id("lifecycle-job-1")).unwrap();
        assert_eq!(dispatched.controller_cycles, 1);
        assert!(dispatched.controller_outcome_unknown);
        assert!(!state.environment_ready(&id("environment-p1")));

        let mut crossed: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        crossed["lifecycleJobs"][0]["runtimeId"] = serde_json::json!("other-runtime");
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&crossed).unwrap())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn lifecycle_acceptance_authenticates_the_exact_controller_capability_revision() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        assert_eq!(
            job.controller_capability_revision,
            lifecycle_capability_revision(&job).unwrap()
        );

        let mut crossed_profile = job.clone();
        crossed_profile.job_id = id("crossed-profile-job");
        crossed_profile.profile_id = id("other-profile");
        assert_eq!(
            state
                .accept_lifecycle_job(crossed_profile)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );

        let mut crossed_revision = job.clone();
        crossed_revision.job_id = id("crossed-revision-job");
        crossed_revision.controller_capability_revision = Digest::of_text("crossed-capability");
        assert_eq!(
            state
                .accept_lifecycle_job(crossed_revision)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );

        state.accept_lifecycle_job(job).unwrap();
        let mut crossed_durable: serde_json::Value =
            serde_json::from_slice(&state.bytes().unwrap()).unwrap();
        crossed_durable["lifecycleJobs"][0]["expectedAppServerProcessGeneration"] =
            serde_json::json!(2);
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&crossed_durable).unwrap())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn proven_no_mutation_reopens_a_pending_job_without_losing_its_cycle() {
        let mut not_sent = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        not_sent.accept_lifecycle_job(job.clone()).unwrap();
        assert_eq!(
            not_sent
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap(),
            1
        );
        assert!(!not_sent.environment_ready(&job.environment_id));
        not_sent
            .reopen_lifecycle_for_retry(
                &job.job_id,
                HubLifecycleRetryProof::ClientNotSent(
                    RuntimeControllerClientErrorCode::Unavailable,
                ),
            )
            .unwrap();
        let pending = not_sent.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(pending.controller_cycles, 1);
        assert!(!pending.controller_outcome_unknown);
        assert!(pending.result.is_none());
        assert!(not_sent.environment_ready(&job.environment_id));
        assert_eq!(
            HubState::restore(&not_sent.bytes().unwrap()).unwrap(),
            not_sent
        );
        assert_eq!(
            not_sent
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap(),
            2
        );

        let mut failed = lifecycle_state();
        failed.accept_lifecycle_job(job.clone()).unwrap();
        failed
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_failure_receipt(
            failed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Failed,
            true,
        );
        failed
            .reopen_lifecycle_for_retry(
                &job.job_id,
                HubLifecycleRetryProof::ControllerFailed(&receipt),
            )
            .unwrap();
        assert!(failed.environment_ready(&job.environment_id));
        assert_eq!(
            failed.lifecycle_job(&job.job_id).unwrap().controller_cycles,
            1
        );
        assert!(failed.lifecycle_job(&job.job_id).unwrap().result.is_none());
    }

    #[test]
    fn stop_retry_proofs_keep_the_route_fenced_through_the_final_cycle() {
        for controller_failed in [false, true] {
            let mut state = lifecycle_state();
            let job = lifecycle_job(HubLifecycleAction::Stop);
            state.accept_lifecycle_job(job.clone()).unwrap();
            state.fence_lifecycle_environment(&job.job_id).unwrap();

            for cycle in 1..=MAX_HUB_LIFECYCLE_CYCLES {
                assert_eq!(
                    state
                        .record_lifecycle_controller_cycle(&job.job_id)
                        .unwrap(),
                    cycle
                );
                let receipt = controller_failure_receipt(
                    state.lifecycle_job(&job.job_id).unwrap(),
                    RuntimeControllerOutcome::Failed,
                    true,
                );
                let proof = if controller_failed {
                    HubLifecycleRetryProof::ControllerFailed(&receipt)
                } else {
                    HubLifecycleRetryProof::ClientNotSent(
                        RuntimeControllerClientErrorCode::Unavailable,
                    )
                };
                state
                    .reopen_lifecycle_for_retry(&job.job_id, proof)
                    .unwrap();

                let stored = state.lifecycle_job(&job.job_id).unwrap();
                assert_eq!(stored.controller_cycles, cycle);
                assert!(!stored.controller_outcome_unknown);
                assert!(!state.environment_ready(&job.environment_id));
                if cycle < MAX_HUB_LIFECYCLE_CYCLES {
                    assert!(stored.result.is_none());
                } else if controller_failed {
                    assert_eq!(
                        stored.result,
                        Some(HubLifecycleResult::Controller {
                            receipt: Box::new(receipt.clone()),
                            recovery_complete: false,
                        })
                    );
                } else {
                    assert_eq!(
                        stored.result,
                        Some(HubLifecycleResult::ClientFailure {
                            failure: RuntimeControllerClientErrorCode::Unavailable,
                        })
                    );
                }
                let once = state.bytes().unwrap();
                state
                    .reopen_lifecycle_for_retry(&job.job_id, proof)
                    .unwrap();
                assert_eq!(state.bytes().unwrap(), once);
                assert_eq!(HubState::restore(&once).unwrap(), state);
            }
            let exhausted = state.bytes().unwrap();
            assert_eq!(
                state
                    .record_lifecycle_controller_cycle(&job.job_id)
                    .unwrap(),
                MAX_HUB_LIFECYCLE_CYCLES
            );
            assert_eq!(state.bytes().unwrap(), exhausted);
        }
    }

    #[test]
    fn unknown_client_or_controller_outcome_remains_durably_fenced() {
        let mut client_unknown = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        client_unknown.accept_lifecycle_job(job.clone()).unwrap();
        client_unknown
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let before = client_unknown.bytes().unwrap();
        assert_eq!(
            client_unknown
                .reopen_lifecycle_for_retry(
                    &job.job_id,
                    HubLifecycleRetryProof::ClientNotSent(
                        RuntimeControllerClientErrorCode::OutcomeUnknown,
                    ),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(client_unknown.bytes().unwrap(), before);
        client_unknown
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        assert!(!client_unknown.environment_ready(&job.environment_id));
        assert!(
            client_unknown
                .lifecycle_job(&job.job_id)
                .unwrap()
                .controller_outcome_unknown
        );

        let mut controller_uncertain = lifecycle_state();
        controller_uncertain
            .accept_lifecycle_job(job.clone())
            .unwrap();
        controller_uncertain
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_failure_receipt(
            controller_uncertain.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Uncertain,
            true,
        );
        controller_uncertain
            .apply_lifecycle_receipt(&job.job_id, receipt)
            .unwrap();
        assert!(!controller_uncertain.environment_ready(&job.environment_id));
        assert!(
            controller_uncertain
                .lifecycle_job(&job.job_id)
                .unwrap()
                .controller_outcome_unknown
        );
        assert_eq!(
            HubState::restore(&controller_uncertain.bytes().unwrap()).unwrap(),
            controller_uncertain
        );
    }

    #[test]
    fn forward_local_registration_supersedes_only_a_delivered_unknown_outcome() {
        let job = lifecycle_job(HubLifecycleAction::Restart);
        let mut recovered = lifecycle_state();
        recovered.accept_lifecycle_job(job.clone()).unwrap();
        recovered
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        recovered
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        recovered
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        recovered
            .complete_lifecycle_delivery(&job.job_id, id("provider-message-1"))
            .unwrap();
        let retained_job = recovered.lifecycle_job(&job.job_id).unwrap().clone();

        recovered
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(recovered.environment_ready(&job.environment_id));
        assert_eq!(recovered.lifecycle_job(&job.job_id), Some(&retained_job));
        assert_eq!(
            HubState::restore(&recovered.bytes().unwrap()).unwrap(),
            recovered
        );

        let mut same_generation = lifecycle_state();
        same_generation.accept_lifecycle_job(job.clone()).unwrap();
        same_generation
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        same_generation
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        same_generation
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        same_generation
            .complete_lifecycle_delivery(&job.job_id, id("provider-message-1"))
            .unwrap();
        let same_generation_bytes = same_generation.bytes().unwrap();
        let mut changed_plan_only = environment("p1", "environment-p1", 2);
        changed_plan_only.environment_generation = 1;
        changed_plan_only.app_server_process_generation = 1;
        changed_plan_only.plan_fingerprint = Digest::of_text("changed-plan");
        assert_eq!(
            same_generation
                .bind_environment(Some(1), changed_plan_only)
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
        assert_eq!(same_generation.bytes().unwrap(), same_generation_bytes);
        assert!(!same_generation.environment_ready(&job.environment_id));

        let mut undelivered = lifecycle_state();
        undelivered.accept_lifecycle_job(job.clone()).unwrap();
        undelivered
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        undelivered
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        assert_eq!(
            undelivered
                .bind_environment(Some(1), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert!(!undelivered.environment_ready(&job.environment_id));
    }

    #[test]
    fn lifecycle_admission_serializes_mutation_and_recovery_per_environment() {
        let mut state = lifecycle_state();
        let first = lifecycle_job(HubLifecycleAction::Restart);
        let mut second = lifecycle_job(HubLifecycleAction::Restart);
        second.job_id = id("lifecycle-job-2");
        second.provider_thread_id = id("provider-thread-2");
        second.content_digest = Digest::of_text("restart-again");

        state.accept_lifecycle_job(first.clone()).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .record_lifecycle_controller_cycle(&first.job_id)
            .unwrap();
        let durable = state.lifecycle_job(&first.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &first.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::Restarted, 2, 2),
            )
            .unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );

        state.complete_lifecycle_recovery(&first.job_id).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .record_lifecycle_delivery_attempt(&first.job_id, true)
            .unwrap();
        state
            .complete_lifecycle_delivery(&first.job_id, id("lifecycle-message-1"))
            .unwrap();
        assert_eq!(
            state.accept_lifecycle_job(second.clone()).unwrap_err().code,
            RadioErrorCode::Authority
        );
        second.expected_environment_generation = 2;
        second.expected_app_server_process_generation = 2;
        second.controller_capability_revision = lifecycle_capability_revision(&second).unwrap();
        assert!(state.accept_lifecycle_job(second).unwrap());
    }

    #[test]
    fn delivered_stop_allows_a_restart_from_the_stopped_capability() {
        let mut state = lifecycle_state();
        let stop = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(stop.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&stop.job_id)
            .unwrap();
        let durable = state.lifecycle_job(&stop.job_id).unwrap().clone();
        state
            .apply_lifecycle_receipt(
                &stop.job_id,
                controller_receipt(&durable, RuntimeControllerOutcome::StoppedRetained, 1, 1),
            )
            .unwrap();
        state
            .record_lifecycle_delivery_attempt(&stop.job_id, true)
            .unwrap();
        state
            .complete_lifecycle_delivery(&stop.job_id, id("lifecycle-stop-message"))
            .unwrap();

        let mut restart = lifecycle_job(HubLifecycleAction::Restart);
        restart.job_id = id("lifecycle-job-restart-after-stop");
        restart.provider_thread_id = id("provider-thread-restart-after-stop");
        restart.content_digest = Digest::of_text("restart-after-stop");
        restart.controller_capability_running = false;
        restart.controller_capability_revision = lifecycle_capability_revision(&restart).unwrap();

        assert!(state.accept_lifecycle_job(restart).unwrap());
    }

    #[test]
    fn precompute_stop_rejection_preserves_its_fence_and_is_idempotent() {
        let mut state = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state.fence_lifecycle_environment(&job.job_id).unwrap();
        let result = HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        };

        state
            .complete_lifecycle_controller(&job.job_id, result.clone())
            .unwrap();

        assert!(!state.environment_ready(&job.environment_id));
        let stored = state.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(stored.controller_cycles, 0);
        assert!(!stored.controller_outcome_unknown);
        assert_eq!(stored.result, Some(result.clone()));
        let once = state.bytes().unwrap();
        state
            .complete_lifecycle_controller(&job.job_id, result)
            .unwrap();
        assert_eq!(state.bytes().unwrap(), once);
        assert_eq!(HubState::restore(&once).unwrap(), state);
    }

    #[test]
    fn known_stop_and_delete_failures_allow_a_new_owner_attempt_after_delivery() {
        for (action, controller_failed) in [
            (HubLifecycleAction::Stop, false),
            (HubLifecycleAction::Stop, true),
            (HubLifecycleAction::Delete, false),
            (HubLifecycleAction::Delete, true),
        ] {
            let mut state = lifecycle_state();
            let job = lifecycle_job(action);
            state.accept_lifecycle_job(job.clone()).unwrap();
            state
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap();
            if controller_failed {
                let receipt = controller_failure_receipt(
                    state.lifecycle_job(&job.job_id).unwrap(),
                    RuntimeControllerOutcome::Failed,
                    false,
                );
                state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
            } else {
                state
                    .complete_lifecycle_controller(
                        &job.job_id,
                        HubLifecycleResult::ClientFailure {
                            failure: RuntimeControllerClientErrorCode::Rejected,
                        },
                    )
                    .unwrap();
            }
            assert!(!state.environment_ready(&job.environment_id));
            assert!(
                !state
                    .lifecycle_job(&job.job_id)
                    .unwrap()
                    .controller_outcome_unknown
            );
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

            let mut fresh = lifecycle_job(action);
            fresh.job_id = id("fresh-stop-job");
            fresh.provider_thread_id = id("fresh-stop-provider-thread");
            fresh.content_digest = Digest::of_text("fresh-stop");
            assert_eq!(
                state.accept_lifecycle_job(fresh.clone()).unwrap_err().code,
                RadioErrorCode::Conflict
            );
            state
                .record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            state
                .complete_lifecycle_delivery(&job.job_id, id("failed-stop-message"))
                .unwrap();

            let mut crossed = fresh.clone();
            crossed.controller_capability_revision = Digest::of_text("crossed-capability");
            assert_eq!(
                state.accept_lifecycle_job(crossed).unwrap_err().code,
                RadioErrorCode::Authority
            );
            assert!(state.accept_lifecycle_job(fresh).unwrap());
            assert!(!state.environment_ready(&job.environment_id));
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        }
    }

    #[test]
    fn unavailable_route_without_a_known_failed_stop_does_not_grant_stop_admission() {
        let mut generic = lifecycle_state();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        generic
            .mark_environment_unavailable(&job.project_id, &job.environment_id, 1)
            .unwrap();
        assert_eq!(
            generic.accept_lifecycle_job(job.clone()).unwrap_err().code,
            RadioErrorCode::Authority
        );

        let mut unknown = lifecycle_state();
        unknown.accept_lifecycle_job(job.clone()).unwrap();
        unknown
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        unknown
            .complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )
            .unwrap();
        unknown
            .record_lifecycle_delivery_attempt(&job.job_id, true)
            .unwrap();
        unknown
            .complete_lifecycle_delivery(&job.job_id, id("unknown-stop-message"))
            .unwrap();
        let mut fresh = job;
        fresh.job_id = id("fresh-stop-after-unknown");
        fresh.provider_thread_id = id("fresh-stop-provider-thread");
        fresh.content_digest = Digest::of_text("fresh-stop");
        let before = unknown.bytes().unwrap();
        assert_eq!(
            unknown.accept_lifecycle_job(fresh).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert_eq!(unknown.bytes().unwrap(), before);
    }

    #[test]
    fn lifecycle_restart_atomically_rebases_routes_then_opens_after_recovery() {
        let mut state = populated();
        state
            .reserve_provider_attachment(reservation("reserved", "p1", "environment-p1"))
            .unwrap();
        let before_thread = state.thread(&id("thread-p1-1")).unwrap().clone();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let durable_job = state.lifecycle_job(&job.job_id).unwrap().clone();
        let receipt = controller_receipt(&durable_job, RuntimeControllerOutcome::Restarted, 2, 2);

        state
            .apply_lifecycle_receipt(&job.job_id, receipt.clone())
            .unwrap();

        let environment = state.environment(&id("environment-p1")).unwrap();
        assert_eq!(environment.route_generation, 2);
        assert_eq!(environment.environment_generation, 2);
        assert_eq!(environment.app_server_process_generation, 2);
        assert!(!state.environment_ready(&id("environment-p1")));
        let thread = state.thread(&id("thread-p1-1")).unwrap();
        assert_eq!(thread.codex_thread_id, before_thread.codex_thread_id);
        assert_eq!(thread.environment_route_generation, 2);
        assert_eq!(thread.route_generation, 2);
        assert_eq!(thread.thread_generation, before_thread.thread_generation);
        assert_eq!(thread.radio_fence, before_thread.radio_fence);
        assert!(matches!(
            state.provider_attachment(&id("reserved")).unwrap().target,
            HubAttachmentTarget::Reserved {
                environment_route_generation: 2
            }
        ));
        assert!(matches!(
            &state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                receipt: stored,
                recovery_complete: false,
            }) if stored.as_ref() == &receipt && stored.outcome == RuntimeControllerOutcome::Restarted
        ));
        assert!(state.lifecycle_job(&job.job_id).unwrap().recovery_pending());
        assert!(
            !state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(
            !state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_terminal()
        );

        state.complete_lifecycle_recovery(&job.job_id).unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
        assert!(!state.lifecycle_job(&job.job_id).unwrap().recovery_pending());
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(matches!(
            &state.lifecycle_job(&job.job_id).unwrap().result,
            Some(HubLifecycleResult::Controller {
                recovery_complete: true,
                ..
            })
        ));
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn stale_and_crossed_lifecycle_receipts_leave_state_bytes_unchanged() {
        let mut crossed = populated();
        let job = lifecycle_job(HubLifecycleAction::Restart);
        crossed.accept_lifecycle_job(job.clone()).unwrap();
        crossed
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let mut wrong_identity = controller_receipt(
            crossed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Restarted,
            2,
            2,
        );
        wrong_identity.idempotency_key = HostControlId::new("crossed-receipt").unwrap();
        let before_crossed = crossed.bytes().unwrap();
        assert_eq!(
            crossed
                .apply_lifecycle_receipt(&job.job_id, wrong_identity)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(crossed.bytes().unwrap(), before_crossed);

        let valid_but_stale = controller_receipt(
            crossed.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::Restarted,
            2,
            1,
        );
        let before_stale = crossed.bytes().unwrap();
        assert_eq!(
            crossed
                .apply_lifecycle_receipt(&job.job_id, valid_but_stale)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(crossed.bytes().unwrap(), before_stale);
    }

    #[test]
    fn forward_environment_bind_uses_the_same_dependent_route_cascade() {
        let mut state = populated();
        state
            .reserve_provider_attachment(reservation("reserved", "p1", "environment-p1"))
            .unwrap();

        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();

        assert_eq!(
            state
                .thread(&id("thread-p1-1"))
                .unwrap()
                .environment_route_generation,
            2
        );
        assert_eq!(
            state.thread(&id("thread-p1-1")).unwrap().route_generation,
            2
        );
        assert!(matches!(
            state.provider_attachment(&id("reserved")).unwrap().target,
            HubAttachmentTarget::Reserved {
                environment_route_generation: 2
            }
        ));
    }

    #[test]
    fn permanent_lifecycle_presentation_failure_is_terminal_and_collectable() {
        let mut state = lifecycle_state();
        let ingress = lifecycle_job(HubLifecycleAction::Restart);
        state.accept_lifecycle_job(ingress.clone()).unwrap();
        state
            .complete_lifecycle_controller(
                &ingress.job_id,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            )
            .unwrap();
        state
            .record_lifecycle_delivery_attempt(&ingress.job_id, true)
            .unwrap();
        state.fail_lifecycle_delivery(&ingress.job_id).unwrap();
        assert!(
            state
                .lifecycle_job(&ingress.job_id)
                .unwrap()
                .presentation_terminal()
        );
        assert!(!state.accept_lifecycle_job(ingress).unwrap());
        state
            .projects
            .get_mut(&id("p1"))
            .unwrap()
            .default_environment_id = None;
        state.environments.remove(&id("environment-p1"));
        state.unavailable_environments.remove(&id("environment-p1"));
        state.detach_project(&id("p1")).unwrap();
        assert!(state.lifecycle_job(&id("lifecycle-job-1")).is_none());
    }

    #[test]
    fn forward_local_registration_reopens_an_unavailable_environment() {
        let mut state = lifecycle_state();
        state
            .set_environment_ready(&id("p1"), &id("environment-p1"), false)
            .unwrap();
        assert!(!state.environment_ready(&id("environment-p1")));
        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
    }

    #[test]
    fn exact_local_registration_revalidates_without_advancing_route_fences() {
        let mut state = populated();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        let threads = state.threads.clone();
        let attachments = state.attachments.clone();

        state.bind_environment(Some(1), route.clone()).unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
        assert_eq!(state.environment(&id("environment-p1")), Some(&route));
        assert_eq!(state.threads, threads);
        assert_eq!(state.attachments, attachments);

        let unchanged = state.clone();
        state.bind_environment(Some(1), route).unwrap();
        assert_eq!(state, unchanged);
    }

    // TC-CON-HOST-CONTROL-002: verified runtime observations replace stale caches.
    #[test]
    fn local_registration_refreshes_independent_runtime_observations() {
        for (environment_generation, process_generation) in [(3, 5), (2, 5), (4, 10)] {
            let mut state = populated();
            let mut cached = environment("p1", "environment-p1", 2);
            cached.environment_generation = 3;
            cached.app_server_process_generation = 9;
            state.bind_environment(Some(1), cached.clone()).unwrap();
            state
                .mark_environment_unavailable(&cached.project_id, &cached.environment_id, 2)
                .unwrap();
            let before = state.clone();
            let mut observed = cached;
            observed.route_generation = 3;
            observed.environment_generation = environment_generation;
            observed.app_server_process_generation = process_generation;

            assert_eq!(
                state
                    .bind_environment(Some(1), observed.clone())
                    .unwrap_err()
                    .code,
                RadioErrorCode::Conflict
            );
            let mut crossed = observed.clone();
            crossed.project_id = id("p2");
            assert_eq!(
                state.bind_environment(Some(2), crossed).unwrap_err().code,
                RadioErrorCode::Conflict
            );
            assert_eq!(state, before);

            state.bind_environment(Some(2), observed.clone()).unwrap();
            assert_eq!(state.environment(&id("environment-p1")), Some(&observed));
            assert!(state.environment_ready(&id("environment-p1")));
            assert_eq!(state.attachments, before.attachments);
            for (thread_id, old) in &before.threads {
                let current = state.thread(thread_id).unwrap();
                if old.environment_id == observed.environment_id {
                    assert_eq!(current.codex_thread_id, old.codex_thread_id);
                    assert_eq!(current.environment_route_generation, 3);
                    assert_eq!(current.thread_generation, old.thread_generation);
                    assert_eq!(current.radio_fence, old.radio_fence);
                } else {
                    assert_eq!(current, old);
                }
            }
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

            let refreshed = state.clone();
            state.bind_environment(Some(3), observed).unwrap();
            assert_eq!(state, refreshed);
        }
    }

    #[test]
    fn cleanup_pending_environment_cannot_be_rebound() {
        let mut state = lifecycle_state();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        let fenced = state.clone();

        assert_eq!(
            state.bind_environment(Some(1), route).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(
            state
                .bind_environment(Some(1), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        let mut job = lifecycle_job(HubLifecycleAction::Restart);
        job.controller_capability_running = false;
        job.controller_capability_revision = lifecycle_capability_revision(&job).unwrap();
        assert_eq!(
            state.accept_lifecycle_job(job).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert_eq!(state, fenced);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    fn completed_stop_does_not_wait_for_slack_before_local_revalidation() {
        let mut state = lifecycle_state();
        let route = state.environment(&id("environment-p1")).unwrap().clone();
        let job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(job.clone()).unwrap();
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let receipt = controller_receipt(
            state.lifecycle_job(&job.job_id).unwrap(),
            RuntimeControllerOutcome::StoppedRetained,
            1,
            1,
        );
        state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert!(!state.environment_ready(&route.environment_id));

        state
            .bind_environment(Some(route.route_generation), route.clone())
            .unwrap();

        assert!(state.environment_ready(&route.environment_id));
        assert!(
            state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .presentation_pending()
        );
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
    }

    #[test]
    // TC-ACC-HOST-CONTROL-001; TC-CON-HOST-CONTROL-001
    fn every_terminal_controller_result_permits_later_owned_environment_cleanup() {
        let cases = [
            (
                HubLifecycleAction::Stop,
                RuntimeControllerOutcome::StoppedRetained,
            ),
            (
                HubLifecycleAction::Restart,
                RuntimeControllerOutcome::Restarted,
            ),
            (HubLifecycleAction::Stop, RuntimeControllerOutcome::Failed),
            (
                HubLifecycleAction::Restart,
                RuntimeControllerOutcome::Uncertain,
            ),
        ];

        for (index, (action, outcome)) in cases.into_iter().enumerate() {
            let mut state = lifecycle_state();
            let mut job = lifecycle_job(action);
            job.job_id = id(format!("lifecycle-job-{index}"));
            state.accept_lifecycle_job(job.clone()).unwrap();
            state
                .record_lifecycle_controller_cycle(&job.job_id)
                .unwrap();
            let durable = state.lifecycle_job(&job.job_id).unwrap().clone();
            let receipt = match outcome {
                RuntimeControllerOutcome::StoppedRetained => {
                    controller_receipt(&durable, outcome, 1, 1)
                }
                RuntimeControllerOutcome::Restarted => controller_receipt(&durable, outcome, 2, 2),
                RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {
                    controller_failure_receipt(&durable, outcome, false)
                }
                RuntimeControllerOutcome::Observed
                | RuntimeControllerOutcome::Pending
                | RuntimeControllerOutcome::Deleted => {
                    unreachable!("this case covers retained lifecycle")
                }
            };
            state.apply_lifecycle_receipt(&job.job_id, receipt).unwrap();
            if outcome == RuntimeControllerOutcome::Restarted {
                state.complete_lifecycle_recovery(&job.job_id).unwrap();
            }
            state
                .record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            state
                .complete_lifecycle_delivery(&job.job_id, id(format!("lifecycle-result-{index}")))
                .unwrap();
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

            let route_generation = state
                .environment(&job.environment_id)
                .unwrap()
                .route_generation;
            let was_ready = state.environment_ready(&job.environment_id);
            assert_eq!(
                state
                    .mark_environment_unavailable(
                        &job.project_id,
                        &job.environment_id,
                        route_generation,
                    )
                    .unwrap(),
                was_ready
            );
            assert!(
                state
                    .begin_environment_cleanup(
                        &job.project_id,
                        &job.environment_id,
                        route_generation,
                        &id("credential-environment-p1"),
                    )
                    .unwrap()
            );
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
            assert_eq!(
                state
                    .unregister_environment(
                        &job.project_id,
                        &job.environment_id,
                        Some(route_generation),
                        &id("credential-environment-p1"),
                    )
                    .unwrap(),
                Some(id("credential-environment-p1"))
            );
            assert!(state.environment(&job.environment_id).is_none());
            assert!(state.lifecycle_job(&job.job_id).is_none());
            assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);
        }
    }

    #[test]
    fn environment_unavailable_transition_is_idempotent_generation_fenced_and_isolated() {
        let mut state = populated();
        let before = state.clone();
        assert_eq!(
            state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 2)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);
        assert_eq!(
            state
                .mark_environment_unavailable(&id("p2"), &id("environment-p1"), 1)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);

        assert!(
            state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
                .unwrap()
        );
        assert!(
            !state
                .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
                .unwrap()
        );
        assert!(!state.environment_ready(&id("environment-p1")));
        assert!(state.environment_ready(&id("environment-p2")));

        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        assert!(state.environment_ready(&id("environment-p1")));
    }

    #[test]
    fn environment_unregister_cascades_only_environment_owned_state() {
        let mut state = populated();

        let p1_job = lifecycle_job(HubLifecycleAction::Stop);
        state.accept_lifecycle_job(p1_job.clone()).unwrap();
        let mut p2_job = p1_job.clone();
        p2_job.job_id = id("lifecycle-job-2");
        p2_job.project_id = id("p2");
        p2_job.provider_thread_id = id("provider-thread-a2");
        p2_job.content_digest = Digest::of_text("stop-p2");
        p2_job.environment_id = id("environment-p2");
        p2_job.profile_id = id("profile-p2-environment-p2");
        p2_job.controller_capability_revision = lifecycle_capability_revision(&p2_job).unwrap();
        state.accept_lifecycle_job(p2_job.clone()).unwrap();

        for (presentation_id, attachment_id) in [("out-p1", "a1"), ("out-p2", "a2")] {
            state
                .queue_outbound(HubOutboxMetadata {
                    presentation_id: id(presentation_id),
                    provider_attachment_id: id(attachment_id),
                    environment_route_generation: 1,
                    thread_route_generation: 1,
                    delivery_attempts: 0,
                    delivery_unknown: false,
                })
                .unwrap();
        }
        for project_id in ["p1", "p2"] {
            state
                .remember_event(
                    &id("provider-1"),
                    &id(format!("channel-{project_id}")),
                    id(format!("event-{project_id}")),
                    Digest::of_text(project_id),
                )
                .unwrap();
        }

        let provider = state.provider(&id("provider-1")).unwrap().clone();
        let p2_project = state.project(&id("p2")).unwrap().clone();
        let p2_environment = state.environment(&id("environment-p2")).unwrap().clone();

        let event_dedup = state.event_dedup.clone();
        let before_stale = state.clone();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p2"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before_stale);
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(2),
                    &id("credential-environment-p1"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before_stale);

        state.fence_lifecycle_environment(&p1_job.job_id).unwrap();
        state
            .record_lifecycle_controller_cycle(&p1_job.job_id)
            .unwrap();
        let receipt = controller_receipt(
            state.lifecycle_job(&p1_job.job_id).unwrap(),
            RuntimeControllerOutcome::StoppedRetained,
            1,
            1,
        );
        state
            .apply_lifecycle_receipt(&p1_job.job_id, receipt)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap(),
            Some(id("credential-environment-p1"))
        );
        assert_eq!(state.provider(&id("provider-1")), Some(&provider));
        assert!(state.project(&id("p1")).is_some());
        assert_eq!(
            state.project(&id("p1")).unwrap().default_environment_id,
            None
        );
        assert_eq!(state.project(&id("p2")), Some(&p2_project));
        assert!(state.environment(&id("environment-p1")).is_none());
        assert_eq!(
            state.environment(&id("environment-p2")),
            Some(&p2_environment)
        );

        assert!(
            state
                .thread_routes()
                .all(|thread| thread.environment_id == id("environment-p2"))
        );
        assert!(state.provider_attachment(&id("a1")).is_none());
        assert!(state.provider_attachment(&id("a2")).is_some());
        assert!(!state.outbox.contains_key(&id("out-p1")));
        assert!(state.outbox.contains_key(&id("out-p2")));
        assert!(state.lifecycle_job(&id("lifecycle-job-1")).is_none());
        assert_eq!(state.lifecycle_job(&id("lifecycle-job-2")), Some(&p2_job));
        assert_eq!(state.event_dedup, event_dedup);
        assert_eq!(HubState::restore(&state.bytes().unwrap()).unwrap(), state);

        let removed = state.clone();
        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-p1"),
                    Some(1),
                    &id("credential-environment-p1"),
                )
                .unwrap(),
            None
        );
        assert_eq!(state, removed);
    }

    #[test]
    fn absent_environment_cannot_remove_another_environments_credential() {
        let mut state = populated();
        state
            .mark_environment_unavailable(&id("p1"), &id("environment-p1"), 1)
            .unwrap();
        state
            .begin_environment_cleanup(
                &id("p1"),
                &id("environment-p1"),
                1,
                &id("credential-environment-p1"),
            )
            .unwrap();
        state
            .unregister_environment(
                &id("p1"),
                &id("environment-p1"),
                Some(1),
                &id("credential-environment-p1"),
            )
            .unwrap();
        let before = state.clone();

        assert_eq!(
            state
                .unregister_environment(
                    &id("p1"),
                    &id("environment-missing"),
                    None,
                    &id("credential-environment-p2"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state, before);
    }

    #[test]
    fn root_reservation_finalizes_once_to_the_exact_thread() {
        let mut state = populated();
        state
            .reserve_provider_attachment(reservation("new", "p1", "environment-p1"))
            .unwrap();
        state
            .finalize_provider_attachment(&id("new"), &id("thread-p1-2"), 1)
            .unwrap();
        assert_eq!(
            state
                .finalize_provider_attachment(&id("new"), &id("thread-p1-2"), 1)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        state.local_panic();
        assert!(!state.mode().enabled() && state.mode().panic_locked());
        state.local_disable();
        assert!(state.mode().panic_locked());
        state.local_enable();
        assert!(state.mode().enabled() && !state.mode().panic_locked());
    }

    #[test]
    fn existing_thread_attachment_is_single_root_scoped_and_generation_fenced() {
        let mut state = populated();
        let reserved = reservation("resume", "p1", "environment-p1");
        state.reserve_provider_attachment(reserved.clone()).unwrap();
        let route = state
            .attach_existing_provider_root(reserved.clone(), id("thread-p1-2"), 1)
            .unwrap();
        assert_eq!(route.driver_route_id, id("resume"));
        assert_eq!(route.route_generation, 2);
        assert_eq!(route.radio_fence.generation(), 2);
        assert!(matches!(
            state.provider_attachment(&id("resume")).unwrap().target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &id("thread-p1-2")
        ));
        let after_first_attach = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(reserved, id("thread-p1-2"), 1)
                .unwrap(),
            route
        );
        assert_eq!(state.bytes().unwrap(), after_first_attach);

        let before_duplicate = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-other", "p1", "environment-p1"),
                    id("thread-p1-2"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), before_duplicate);

        let before_crossed = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-crossed", "p2", "environment-p2"),
                    id("thread-p1-3"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        assert_eq!(state.bytes().unwrap(), before_crossed);

        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("thread-p1-3"),
                id("driver-p1-3"),
                Some(1),
                2,
                2,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        let before_stale = state.bytes().unwrap();
        assert_eq!(
            state
                .attach_existing_provider_root(
                    reservation("resume-stale", "p1", "environment-p1"),
                    id("thread-p1-3"),
                    1,
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(state.bytes().unwrap(), before_stale);
    }

    #[test]
    fn fork_projection_adds_a_distinct_root_without_moving_the_source() {
        let mut state = populated();
        let source_route = state.thread(&id("thread-p1-1")).unwrap().clone();
        let source_attachment = state.provider_attachment(&id("a1")).unwrap().clone();

        let fork_route = state
            .attach_existing_provider_root(
                reservation("fork-root", "p1", "environment-p1"),
                id("thread-p1-fork"),
                1,
            )
            .unwrap();
        assert_eq!(state.thread(&id("thread-p1-1")), Some(&source_route));
        assert_eq!(
            state.provider_attachment(&id("a1")),
            Some(&source_attachment)
        );
        assert_ne!(fork_route.driver_route_id, source_route.driver_route_id);
        assert_eq!(fork_route.project_id, source_route.project_id);
        assert_eq!(fork_route.environment_id, source_route.environment_id);
        assert!(matches!(
            state.provider_attachment(&id("fork-root")).unwrap().target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &id("thread-p1-fork")
        ));

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        assert_eq!(restored.thread(&id("thread-p1-1")), Some(&source_route));
        assert_eq!(restored.thread(&id("thread-p1-fork")), Some(&fork_route));
    }

    #[test]
    fn thread_tombstones_are_durable_monotonic_and_generation_fenced() {
        let mut state = populated();
        let thread_id = id("thread-p1-1");
        let driver_id = id("driver-p1-1");

        assert!(
            state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    1,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Deleted,
                )
                .unwrap()
        );
        assert_eq!(
            state.thread(&thread_id).unwrap().lifecycle,
            ThreadLifecycle::Archived
        );
        assert!(
            state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    2,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Deleted,
                )
                .unwrap()
        );
        assert!(
            !state
                .tombstone_thread(
                    &thread_id,
                    &driver_id,
                    1,
                    3,
                    RadioFence::new(1).unwrap(),
                    ThreadLifecycle::Archived,
                )
                .unwrap()
        );

        let restored = HubState::restore(&state.bytes().unwrap()).unwrap();
        let route = restored.thread(&thread_id).unwrap();
        assert_eq!(route.lifecycle, ThreadLifecycle::Deleted);
        assert_eq!(route.thread_generation, 2);
        assert_eq!(route.route_generation, 3);
    }

    #[test]
    fn restart_roundtrip_is_atomic_strict_and_canonical() {
        let root = std::env::temp_dir().join(format!("spacesuit-hub-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = HubStateStore::open(&root).unwrap();
        let mut expected = populated();
        let previous_revision = expected.notification_control_revision();
        expected
            .set_notification_policy(&id("p1"), ProjectNotificationPolicy::Off)
            .unwrap();
        assert_eq!(
            expected.notification_control_revision(),
            previous_revision + 1
        );
        store.write(&expected).unwrap();
        assert_eq!(store.read().unwrap(), Some(expected));
        let path = root.join(STATE_FILE);
        let previous = root.join("hub-state.json.previous");
        let stage = root.join("hub-state.json.new");
        fs::rename(&path, &previous).unwrap();
        fs::write(&stage, b"partial").unwrap();
        assert!(store.read().unwrap().is_some());
        assert!(!stage.exists() && !previous.exists());
        let bytes = fs::read(path).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(bytes, canonical_json_bytes(&value).unwrap());
        let mut incomplete = value.clone();
        incomplete.as_object_mut().unwrap().remove("environments");
        assert!(HubState::restore(&serde_json::to_vec(&incomplete).unwrap()).is_err());
        assert_eq!(
            HubStateStore::open("relative").unwrap_err().code,
            RadioErrorCode::Storage
        );
        let owner = store.acquire_owner_lease().unwrap();
        assert_eq!(
            store.acquire_owner_lease().unwrap_err().code,
            RadioErrorCode::Lease
        );
        drop(owner);
        drop(store.acquire_owner_lease().unwrap());
        let mut invalid = value;
        invalid["unknown"] = serde_json::json!(true);
        assert!(HubState::restore(&serde_json::to_vec(&invalid).unwrap()).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn dedup_digest_and_outbox_bounds_fail_closed() {
        let mut state = populated();
        let digest = Digest::of_text("same");
        assert!(
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id("message"),
                    digest.clone(),
                )
                .unwrap()
        );
        assert!(
            !state
                .remember_event(&id("provider-1"), &id("channel-p1"), id("message"), digest,)
                .unwrap()
        );
        assert_eq!(
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id("message"),
                    Digest::of_text("changed"),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        for number in 0..=MAX_HUB_EVENT_DEDUP {
            state
                .remember_event(
                    &id("provider-1"),
                    &id("channel-p1"),
                    id(format!("message-{number}")),
                    Digest::of_text(&format!("digest-{number}")),
                )
                .unwrap();
        }
        assert_eq!(state.event_dedup.len(), MAX_HUB_EVENT_DEDUP);
        for number in 0..MAX_HUB_OUTBOX_METADATA {
            state
                .queue_outbound(HubOutboxMetadata {
                    presentation_id: id(format!("out-{number}")),
                    provider_attachment_id: id("a1"),
                    environment_route_generation: 1,
                    thread_route_generation: 1,
                    delivery_attempts: 0,
                    delivery_unknown: false,
                })
                .unwrap();
        }
        let mut overflow = state.outbox.get(&id("out-0")).unwrap().clone();
        overflow.presentation_id = id("overflow");
        assert_eq!(
            state.queue_outbound(overflow).unwrap_err().code,
            RadioErrorCode::QueueFull
        );
        state.record_delivery_attempt(&id("out-0"), true).unwrap();
        assert_eq!(state.outbox.get(&id("out-0")).unwrap().delivery_attempts, 1);
        state.complete_outbound(&id("out-0")).unwrap();
    }

    #[test]
    fn stale_environment_thread_and_radio_generations_are_fenced() {
        let mut state = populated();
        assert_eq!(
            state
                .bind_environment(Some(9), environment("p1", "environment-p1", 2))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(RadioFence::new(0).unwrap_err().code, RadioErrorCode::Lease);
        state
            .bind_environment(Some(1), environment("p1", "environment-p1", 2))
            .unwrap();
        let stale = HubOutboxMetadata {
            presentation_id: id("stale"),
            provider_attachment_id: id("a1"),
            environment_route_generation: 2,
            thread_route_generation: 1,
            delivery_attempts: 0,
            delivery_unknown: false,
        };
        assert_eq!(
            state.queue_outbound(stale).unwrap_err().code,
            RadioErrorCode::Conflict
        );
        state
            .bind_thread(
                id("p1"),
                id("environment-p1"),
                id("thread-p1-1"),
                id("driver-p1-new"),
                Some(2),
                3,
                1,
                RadioFence::new(2).unwrap(),
            )
            .unwrap();
        assert_eq!(
            state
                .thread(&id("thread-p1-1"))
                .unwrap()
                .environment_route_generation,
            2
        );
    }
    #[test]
    fn historical_creation_metadata_preserves_admission_and_controller_version() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/hub-v1.json")).unwrap();
        let restored = HubState::restore(&serde_json::to_vec(&original).unwrap()).unwrap();
        let current: serde_json::Value =
            serde_json::from_slice(&restored.bytes().unwrap()).unwrap();
        assert_eq!(current["version"], HUB_STATE_VERSION);
        let mut expected = original.clone();
        expected["version"] = serde_json::json!(HUB_STATE_VERSION);
        expected
            .as_object_mut()
            .unwrap()
            .remove("lifecycleProfiles");
        for job in expected["creationJobs"].as_array_mut().unwrap() {
            let kind = job["provider"]
                .as_object_mut()
                .unwrap()
                .remove("provider")
                .unwrap();
            job["provider"]["providerKind"] = kind;
        }
        assert_eq!(current, expected);
        assert_eq!(
            HubState::restore(&serde_json::to_vec(&current).unwrap()).unwrap(),
            restored
        );
        let mut mixed = original;
        mixed["creationJobs"][0]["provider"]["providerKind"] = serde_json::json!("slack");
        assert!(HubState::restore(&serde_json::to_vec(&mixed).unwrap()).is_err());
    }
}
