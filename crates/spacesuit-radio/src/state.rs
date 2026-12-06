use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{
    ActionKind, DeliveryState, InboundAction, MAX_QUEUED_JOBS, OpaqueRef, ProviderAttachmentIntent,
    ProviderIdentity, ProviderInboundEnvelope, ProviderWatermark, RadioError, RadioErrorCode,
    RadioFence, RadioId, RadioTimestamp, TurnTarget,
};

const STATE_VERSION: &str = "spacesuit.radio-state/v2";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThreadLifecycle {
    #[default]
    Active,
    Archived,
    Deleted,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThreadForkTransition {
    source_thread_ref: OpaqueRef,
    fork_thread_ref: OpaqueRef,
    fork_thread_generation: u64,
}

impl ThreadLifecycle {
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        !matches!(self, Self::Active)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LocalBindingTarget {
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub stable_app_server_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_key: Digest,
}

impl LocalBindingTarget {
    /// Whether two runtime targets name the same logical app-server. Resolved
    /// plan and driver-compatibility digests describe the current realization
    /// and may change when that app-server is re-registered.
    #[must_use]
    pub fn same_stable_target(&self, other: &Self) -> bool {
        self.project_id == other.project_id
            && self.environment_id == other.environment_id
            && self.stable_app_server_id == other.stable_app_server_id
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioBinding {
    pub binding_id: RadioId,
    pub provider: ProviderIdentity,
    pub owner_user_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
    pub target: LocalBindingTarget,
    pub codex_thread_ref: Option<OpaqueRef>,
    pub radio_fence: RadioFence,
}

impl RadioBinding {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        binding_id: RadioId,
        provider: ProviderIdentity,
        owner_user_id: RadioId,
        conversation_id: RadioId,
        provider_thread_id: RadioId,
        target: LocalBindingTarget,
        codex_thread_ref: Option<OpaqueRef>,
        radio_fence: RadioFence,
    ) -> Result<Self, RadioError> {
        let binding = Self {
            binding_id,
            provider,
            owner_user_id,
            conversation_id,
            provider_thread_id,
            target,
            codex_thread_ref,
            radio_fence,
        };
        binding.validate()?;
        Ok(binding)
    }

    #[must_use]
    pub fn provider_route(&self) -> crate::ProviderRoute {
        crate::ProviderRoute {
            binding_id: self.binding_id.clone(),
            provider: self.provider.clone(),
            owner_user_id: self.owner_user_id.clone(),
            conversation_id: self.conversation_id.clone(),
            provider_thread_id: self.provider_thread_id.clone(),
        }
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.target.environment_generation == 0 || self.target.app_server_process_generation == 0
        {
            return Err(binding_error("binding generations must be positive"));
        }
        Ok(())
    }

    /// Exact provider/thread ownership must survive a compute replacement;
    /// only the current runtime realization may change.
    #[must_use]
    pub fn same_route_across_runtime_replacement(&self, other: &Self) -> bool {
        self.binding_id == other.binding_id
            && self.provider == other.provider
            && self.owner_user_id == other.owner_user_id
            && self.conversation_id == other.conversation_id
            && self.provider_thread_id == other.provider_thread_id
            && self.codex_thread_ref == other.codex_thread_ref
            && self.radio_fence == other.radio_fence
            && self.target.same_stable_target(&other.target)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ActiveTurn {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_job_id: Option<RadioId>,
    pub turn_ref: OpaqueRef,
    pub turn_generation: u64,
    pub app_server_process_generation: u64,
    pub radio_fence: RadioFence,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetedControl {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radio_job_id: Option<RadioId>,
    pub turn_ref: OpaqueRef,
    pub turn_generation: u64,
    pub app_server_process_generation: u64,
    pub radio_fence: RadioFence,
}

impl TargetedControl {
    pub(crate) fn same_turn(&self, other: &Self) -> bool {
        self.radio_job_id == other.radio_job_id
            && self.turn_ref == other.turn_ref
            && self.turn_generation == other.turn_generation
            && self.radio_fence == other.radio_fence
    }
}

impl From<&ActiveTurn> for TargetedControl {
    fn from(turn: &ActiveTurn) -> Self {
        Self {
            radio_job_id: turn.radio_job_id.clone(),
            turn_ref: turn.turn_ref.clone(),
            turn_generation: turn.turn_generation,
            app_server_process_generation: turn.app_server_process_generation,
            radio_fence: turn.radio_fence,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthorizedAction {
    Message,
    QueueMessage,
    ForkThread,
    Status,
    ArchiveThread,
    DeleteThread,
    ListModels,
    SetModel,
    SetEffort,
    Steer(TargetedControl),
    Interrupt(TargetedControl),
    CancelQueued {
        target_job_id: RadioId,
    },
    CancelActive(TargetedControl),
    InnerApprovalResponse {
        request_ref: OpaqueRef,
        target: TargetedControl,
    },
    RequestUserInputResponse {
        request_ref: OpaqueRef,
        target: TargetedControl,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum JobState {
    Received,
    IngressPersisted,
    AttachmentPending,
    Normalized,
    Authorized,
    Queued,
    Dispatched,
    Running,
    CancelRequested,
    Succeeded,
    Failed,
    Interrupted,
    Cancelled,
    Expired,
}

impl JobState {
    pub(crate) const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Interrupted | Self::Cancelled | Self::Expired
        )
    }

    const fn permits(self, next: Self) -> bool {
        use JobState::{
            AttachmentPending, Authorized, CancelRequested, Cancelled, Dispatched, Expired, Failed,
            IngressPersisted, Interrupted, Normalized, Queued, Received, Running, Succeeded,
        };
        matches!(
            (self, next),
            (Received, IngressPersisted)
                | (
                    IngressPersisted,
                    AttachmentPending | Normalized | Failed | Expired
                )
                | (AttachmentPending, Normalized | Failed | Cancelled | Expired)
                | (Normalized, Authorized | Failed | Expired)
                | (
                    Authorized,
                    Queued | Dispatched | Succeeded | Failed | Cancelled | Expired
                )
                | (Queued, Dispatched | Cancelled | Expired)
                | (Dispatched, Running | Succeeded | Failed | Interrupted)
                | (Running, CancelRequested | Succeeded | Failed | Interrupted)
                | (
                    CancelRequested,
                    Cancelled | Succeeded | Failed | Interrupted
                )
        )
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RadioJob {
    pub job_id: RadioId,
    pub message_id: RadioId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correlation_id: Option<RadioId>,
    pub provider_timestamp: crate::RadioTimestamp,
    pub action_kind: ActionKind,
    pub state: JobState,
    pub command_id: Option<RadioId>,
    pub driver_sequence: Option<u64>,
    pub control_target: Option<TargetedControl>,
    pub interaction_request_ref: Option<OpaqueRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_refs: Vec<OpaqueRef>,
}

impl RadioJob {
    pub(crate) fn starts_turn(&self) -> bool {
        matches!(
            self.action_kind,
            ActionKind::Message | ActionKind::FollowUp | ActionKind::NewThread
        ) && self.control_target.is_none()
    }

    pub fn transition(&mut self, next: JobState) -> Result<(), RadioError> {
        if !self.state.permits(next) {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "Radio job transition is not permitted",
            ));
        }
        self.state = next;
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IngestDisposition {
    Accepted {
        job_id: RadioId,
        action: AuthorizedAction,
    },
    Rejected {
        job_id: RadioId,
        error: RadioError,
    },
    Duplicate {
        job_id: RadioId,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AttachmentIntentDisposition {
    Pending { job_id: RadioId },
    Rejected { job_id: RadioId, error: RadioError },
    Duplicate { job_id: RadioId },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum AttachmentIntentStatus {
    New,
    Duplicate { job_id: RadioId },
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LogicalMessageKey {
    installation_id: RadioId,
    conversation_id: RadioId,
    message_id: RadioId,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LogicalMessage {
    content_digest: Digest,
    job_id: RadioId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum PendingInteractionKind {
    Steer,
    Interrupt,
    InnerApproval,
    RequestUserInput,
}

#[cfg(any(unix, test))]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct PendingOwnerRequests {
    pub questions: usize,
    pub approvals: usize,
}

#[cfg(any(unix, test))]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum PendingOwnerRequestKind {
    Question,
    Approval,
}

#[cfg(any(unix, test))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PendingOwnerRequest {
    pub correlation: OpaqueRef,
    pub request_ref: OpaqueRef,
    pub target: TargetedControl,
    pub kind: PendingOwnerRequestKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum QuestionToken {
    Locator,
    Submission,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PendingInteraction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    question_token: Option<QuestionToken>,
    kind: PendingInteractionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    driver_request_ref: Option<OpaqueRef>,
    target: TargetedControl,
    plan_fingerprint: Digest,
    radio_fence: RadioFence,
    expires_at: RadioTimestamp,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PendingNativeSettings {
    pub job_id: RadioId,
    pub consumed_revision: u64,
    pub native_token: RadioId,
    pub authority_digest: Digest,
}

impl PendingNativeSettings {
    fn validate(&self) -> Result<(), RadioError> {
        if self.native_token.as_str().len() > 150
            || serde_json::to_vec(self)
                .map_err(|_| state_integrity("Settings admission could not be serialized"))?
                .len()
                > 1024
        {
            return Err(state_integrity(
                "Settings admission exceeds its fixed bound",
            ));
        }
        crate::mission_control_correlation::mission_control_correlation_expiry(&self.native_token)?;
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LogicalMessageRecord {
    key: LogicalMessageKey,
    value: LogicalMessage,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PendingInteractionRecord {
    correlation: OpaqueRef,
    value: PendingInteraction,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PendingOutbound {
    pub presentation_id: RadioId,
    pub job_id: RadioId,
    pub command_id: Option<RadioId>,
    pub delivery_state: DeliveryState,
    pub delivery_attempts: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AsyncQuestionCard {
    pub request_ref: OpaqueRef,
    pub correlation: OpaqueRef,
    pub target: TurnTarget,
    pub message_id: Option<RadioId>,
    pub closed: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RadioCoreSnapshot {
    version: String,
    binding: RadioBinding,
    current_plan_fingerprint: Digest,
    enabled: bool,
    enforcement_healthy: bool,
    history_watermark: Option<ProviderWatermark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    history_until: Option<RadioTimestamp>,
    reconciliation_gap: bool,
    last_reconciled_at: Option<RadioTimestamp>,
    logical_messages: Vec<LogicalMessageRecord>,
    jobs: Vec<RadioJob>,
    queue: Vec<RadioId>,
    active_turn: Option<ActiveTurn>,
    thread_generation: u64,
    thread_lifecycle: ThreadLifecycle,
    last_thread_fork: Option<ThreadForkTransition>,
    next_driver_sequence: u64,
    pending_interactions: Vec<PendingInteractionRecord>,
    pending_outbound: Vec<PendingOutbound>,
    native_settings_revision: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending_native_settings: Option<PendingNativeSettings>,
    #[serde(default, skip_serializing_if = "is_zero_sequence")]
    pub(crate) confirmed_sequence: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    conversation_messages: BTreeMap<RadioId, (Digest, u64)>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    has_completed_inputs: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    async_question_cards: BTreeMap<RadioId, AsyncQuestionCard>,
}

/// Settled provider input kept in the route's metadata index. Its body is never retained.
pub(crate) struct CompletedInput {
    pub message: RadioId,
    pub job: RadioId,
    pub command: Option<RadioId>,
    pub digest: Digest,
    pub kind: ActionKind,
    pub outcome: JobState,
}

/// The provider-neutral, single-binding Radio authority core.
///
/// Durable storage and provider/app-server adapters sit outside this type. All
/// remote input must pass through `ingest`; controller-only methods never
/// accept provider-selected target generations or paths.
#[derive(Clone)]
pub struct RadioCore {
    binding: RadioBinding,
    current_plan_fingerprint: Digest,
    enabled: bool,
    enforcement_healthy: bool,
    history_watermark: Option<ProviderWatermark>,
    pub(crate) history_until: Option<RadioTimestamp>,
    reconciliation_gap: bool,
    last_reconciled_at: Option<RadioTimestamp>,
    logical_messages: BTreeMap<LogicalMessageKey, LogicalMessage>,
    jobs: BTreeMap<RadioId, RadioJob>,
    queue: VecDeque<RadioId>,
    active_turn: Option<ActiveTurn>,
    thread_generation: u64,
    thread_lifecycle: ThreadLifecycle,
    last_thread_fork: Option<ThreadForkTransition>,
    next_driver_sequence: u64,
    pending_interactions: BTreeMap<OpaqueRef, PendingInteraction>,
    pending_outbound: BTreeMap<RadioId, PendingOutbound>,
    native_settings_revision: u64,
    pending_native_settings: Option<PendingNativeSettings>,
    has_completed_inputs: bool,
    pub(crate) confirmed_sequence: u64,
    conversation_messages: BTreeMap<RadioId, (Digest, u64)>,
    pub(crate) async_question_cards: BTreeMap<RadioId, AsyncQuestionCard>,
}

fn is_zero_sequence(value: &u64) -> bool {
    *value == 0
}

impl RadioCore {
    #[must_use]
    pub fn new(binding: RadioBinding) -> Self {
        let thread_generation = u64::from(binding.codex_thread_ref.is_some());
        Self {
            current_plan_fingerprint: binding.target.plan_fingerprint.clone(),
            binding,
            enabled: true,
            enforcement_healthy: true,
            history_watermark: None,
            history_until: None,
            reconciliation_gap: false,
            last_reconciled_at: None,
            logical_messages: BTreeMap::new(),
            jobs: BTreeMap::new(),
            queue: VecDeque::new(),
            active_turn: None,
            thread_generation,
            thread_lifecycle: ThreadLifecycle::Active,
            last_thread_fork: None,
            next_driver_sequence: 0,
            pending_interactions: BTreeMap::new(),
            pending_outbound: BTreeMap::new(),
            native_settings_revision: 0,
            pending_native_settings: None,
            has_completed_inputs: false,
            confirmed_sequence: 0,
            conversation_messages: BTreeMap::new(),
            async_question_cards: BTreeMap::new(),
        }
    }

    pub fn ingest(
        &mut self,
        envelope: ProviderInboundEnvelope,
    ) -> Result<IngestDisposition, RadioError> {
        self.ingest_with_settings(envelope, None)
    }

    pub(crate) fn ingest_with_settings(
        &mut self,
        envelope: ProviderInboundEnvelope,
        settings: Option<PendingNativeSettings>,
    ) -> Result<IngestDisposition, RadioError> {
        self.validate_identity(&envelope)?;
        let key = LogicalMessageKey {
            installation_id: envelope.principal.provider.installation_id.clone(),
            conversation_id: envelope.conversation.conversation_id.clone(),
            message_id: envelope.message_id.clone(),
        };
        if let Some(existing) = self.logical_messages.get(&key) {
            if existing.content_digest == envelope.content_digest {
                return Ok(IngestDisposition::Duplicate {
                    job_id: existing.job_id.clone(),
                });
            }
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "logical provider message was reused with different content",
            ));
        }
        if self.jobs.contains_key(&envelope.job_id) {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio job identity was reused for another logical message",
            ));
        }

        let is_settings = matches!(
            envelope.action.kind(),
            ActionKind::SetModel | ActionKind::SetEffort
        );
        let native = envelope.action_source == crate::ActionSource::HubAuthoredInteraction;
        if let Some(stamp) = &settings {
            stamp.validate()?;
            if !is_settings
                || !native
                || stamp.job_id != envelope.job_id
                || stamp.consumed_revision != self.native_settings_revision
                || self.native_settings_revision == u64::MAX
                || self.has_unsettled_settings()
            {
                return Err(settings_authority_error());
            }
        } else if is_settings && native {
            return Err(settings_authority_error());
        }

        let mut job = RadioJob {
            job_id: envelope.job_id.clone(),
            message_id: envelope.message_id.clone(),
            correlation_id: Some(envelope.correlation_id.clone()),
            provider_timestamp: envelope.provider_timestamp.clone(),
            action_kind: envelope.action.kind(),
            state: JobState::Normalized,
            command_id: None,
            driver_sequence: None,
            control_target: None,
            interaction_request_ref: None,
            attachment_refs: envelope
                .action
                .attachments()
                .iter()
                .map(|attachment| attachment.owned_ref.clone())
                .collect(),
        };
        let action = match self.authorize(&envelope) {
            Ok(action) => action,
            Err(error) => {
                job.transition(JobState::Failed)?;
                self.logical_messages.insert(
                    key,
                    LogicalMessage {
                        content_digest: envelope.content_digest,
                        job_id: job.job_id.clone(),
                    },
                );
                let job_id = job.job_id.clone();
                self.jobs.insert(job_id.clone(), job);
                return Ok(IngestDisposition::Rejected { job_id, error });
            }
        };

        if matches!(action, AuthorizedAction::Message)
            && self.waiting_work_count() >= MAX_QUEUED_JOBS
        {
            let error = RadioError::new(
                RadioErrorCode::QueueFull,
                false,
                "Radio queue reached its fixed bound",
            );
            job.transition(JobState::Failed)?;
            self.logical_messages.insert(
                key,
                LogicalMessage {
                    content_digest: envelope.content_digest,
                    job_id: job.job_id.clone(),
                },
            );
            let job_id = job.job_id.clone();
            self.jobs.insert(job_id.clone(), job);
            return Ok(IngestDisposition::Rejected { job_id, error });
        }

        if action == AuthorizedAction::QueueMessage {
            job.action_kind = ActionKind::QueueMessage;
        } else if envelope.action_source == crate::ActionSource::OrdinaryMessage
            && envelope.action.attachments().is_empty()
        {
            job.action_kind = ActionKind::FollowUp;
        }
        let control_target = match &action {
            AuthorizedAction::Steer(target)
            | AuthorizedAction::Interrupt(target)
            | AuthorizedAction::CancelActive(target)
            | AuthorizedAction::InnerApprovalResponse { target, .. }
            | AuthorizedAction::RequestUserInputResponse { target, .. } => Some(target.clone()),
            AuthorizedAction::Message
            | AuthorizedAction::QueueMessage
            | AuthorizedAction::ForkThread
            | AuthorizedAction::Status
            | AuthorizedAction::ArchiveThread
            | AuthorizedAction::DeleteThread
            | AuthorizedAction::ListModels
            | AuthorizedAction::SetModel
            | AuthorizedAction::SetEffort
            | AuthorizedAction::CancelQueued { .. } => None,
        };
        let interaction_request_ref = match &action {
            AuthorizedAction::InnerApprovalResponse { request_ref, .. }
            | AuthorizedAction::RequestUserInputResponse { request_ref, .. } => {
                Some(request_ref.clone())
            }
            _ => None,
        };
        job.control_target = control_target;
        job.interaction_request_ref = interaction_request_ref;
        job.transition(JobState::Authorized)?;
        match &action {
            AuthorizedAction::Message => {
                job.transition(JobState::Queued)?;
                self.insert_fifo(&job);
            }
            AuthorizedAction::Status => {}
            AuthorizedAction::CancelQueued { .. } => {
                job.transition(JobState::Succeeded)?;
            }
            _ => {}
        }

        self.logical_messages.insert(
            key,
            LogicalMessage {
                content_digest: envelope.content_digest,
                job_id: job.job_id.clone(),
            },
        );
        let job_id = job.job_id.clone();
        self.jobs.insert(job_id.clone(), job);
        if let Some(stamp) = settings {
            self.native_settings_revision += 1;
            self.pending_native_settings = Some(stamp);
        }
        Ok(IngestDisposition::Accepted { job_id, action })
    }

    pub(crate) const fn native_settings_revision(&self) -> u64 {
        self.native_settings_revision
    }

    pub(crate) fn has_unsettled_settings(&self) -> bool {
        self.jobs.values().any(|job| {
            matches!(
                job.action_kind,
                ActionKind::SetModel | ActionKind::SetEffort
            ) && !job.state.is_terminal()
        })
    }

    pub(crate) fn pending_native_settings(&self) -> Option<&PendingNativeSettings> {
        self.pending_native_settings.as_ref()
    }

    #[cfg(any(unix, test))]
    pub(crate) fn native_settings_duplicate(
        &self,
        provider: &ProviderIdentity,
        owner_user_id: &RadioId,
        job_id: &RadioId,
        message_id: &RadioId,
        content_digest: &Digest,
    ) -> Result<bool, RadioError> {
        if provider != &self.binding.provider || owner_user_id != &self.binding.owner_user_id {
            return Err(settings_authority_error());
        }
        let key = LogicalMessageKey {
            installation_id: provider.installation_id.clone(),
            conversation_id: self.binding.conversation_id.clone(),
            message_id: message_id.clone(),
        };
        let Some(existing) = self.logical_messages.get(&key) else {
            if self.jobs.contains_key(job_id) {
                return Err(settings_authority_error());
            }
            return Ok(false);
        };
        if existing.job_id != *job_id
            || existing.content_digest != *content_digest
            || self.jobs.get(job_id).is_none_or(|job| {
                !matches!(
                    job.action_kind,
                    ActionKind::SetModel | ActionKind::SetEffort
                )
            })
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "logical Settings interaction was reused with different content",
            ));
        }
        Ok(true)
    }

    pub(crate) fn classify_attachment_intent(
        &self,
        intent: &ProviderAttachmentIntent,
    ) -> Result<AttachmentIntentStatus, RadioError> {
        self.validate_attachment_identity(intent)?;
        let key = LogicalMessageKey {
            installation_id: intent.principal.provider.installation_id.clone(),
            conversation_id: intent.conversation.conversation_id.clone(),
            message_id: intent.message_id.clone(),
        };
        if let Some(existing) = self.logical_messages.get(&key) {
            if existing.content_digest == intent.content_digest && existing.job_id == intent.job_id
            {
                return Ok(AttachmentIntentStatus::Duplicate {
                    job_id: existing.job_id.clone(),
                });
            }
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "logical provider message was reused with different attachment intent",
            ));
        }
        if self.jobs.contains_key(&intent.job_id) {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "attachment intent reused an existing Radio job identity",
            ));
        }
        Ok(AttachmentIntentStatus::New)
    }

    pub(crate) fn register_attachment_intent(
        &mut self,
        intent: &ProviderAttachmentIntent,
    ) -> Result<AttachmentIntentDisposition, RadioError> {
        if let AttachmentIntentStatus::Duplicate { job_id } =
            self.classify_attachment_intent(intent)?
        {
            return Ok(AttachmentIntentDisposition::Duplicate { job_id });
        }
        let key = LogicalMessageKey {
            installation_id: intent.principal.provider.installation_id.clone(),
            conversation_id: intent.conversation.conversation_id.clone(),
            message_id: intent.message_id.clone(),
        };
        let mut job = RadioJob {
            job_id: intent.job_id.clone(),
            message_id: intent.message_id.clone(),
            correlation_id: Some(intent.correlation_id.clone()),
            provider_timestamp: intent.provider_timestamp.clone(),
            action_kind: ActionKind::Message,
            state: JobState::Received,
            command_id: None,
            driver_sequence: None,
            control_target: None,
            interaction_request_ref: None,
            attachment_refs: Vec::new(),
        };
        job.transition(JobState::IngressPersisted)?;
        let rejection = self.authorize_workload_admission().err().or_else(|| {
            (self.waiting_work_count() >= MAX_QUEUED_JOBS).then(|| {
                RadioError::new(
                    RadioErrorCode::QueueFull,
                    false,
                    "Radio queue reached its fixed bound",
                )
            })
        });
        if let Some(error) = rejection {
            job.transition(JobState::Failed)?;
            let job_id = job.job_id.clone();
            self.logical_messages.insert(
                key,
                LogicalMessage {
                    content_digest: intent.content_digest.clone(),
                    job_id: job_id.clone(),
                },
            );
            self.jobs.insert(job_id.clone(), job);
            return Ok(AttachmentIntentDisposition::Rejected { job_id, error });
        }
        job.transition(JobState::AttachmentPending)?;
        let job_id = job.job_id.clone();
        self.logical_messages.insert(
            key,
            LogicalMessage {
                content_digest: intent.content_digest.clone(),
                job_id: job_id.clone(),
            },
        );
        self.jobs.insert(job_id.clone(), job);
        Ok(AttachmentIntentDisposition::Pending { job_id })
    }

    pub(crate) fn complete_attachment_ingest(
        &mut self,
        envelope: &ProviderInboundEnvelope,
    ) -> Result<IngestDisposition, RadioError> {
        self.validate_identity(envelope)?;
        if envelope.action.kind() != ActionKind::Message || envelope.action.attachments().is_empty()
        {
            return Err(RadioError::new(
                RadioErrorCode::Malformed,
                false,
                "completed attachment ingress is not an attachment message",
            ));
        }
        let key = LogicalMessageKey {
            installation_id: envelope.principal.provider.installation_id.clone(),
            conversation_id: envelope.conversation.conversation_id.clone(),
            message_id: envelope.message_id.clone(),
        };
        let logical = self.logical_messages.get(&key).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "completed attachment ingress has no durable intent",
            )
        })?;
        if logical.job_id != envelope.job_id || logical.content_digest != envelope.content_digest {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "completed attachment ingress changed its durable intent",
            ));
        }
        let state = self
            .jobs
            .get(&envelope.job_id)
            .map(|job| job.state)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::UnknownJob,
                    false,
                    "completed attachment ingress has no Radio job",
                )
            })?;
        if state != JobState::AttachmentPending {
            return Ok(IngestDisposition::Duplicate {
                job_id: envelope.job_id.clone(),
            });
        }
        let job = self
            .jobs
            .get_mut(&envelope.job_id)
            .expect("checked attachment job exists");
        job.correlation_id = Some(envelope.correlation_id.clone());
        job.attachment_refs = envelope
            .action
            .attachments()
            .iter()
            .map(|attachment| attachment.owned_ref.clone())
            .collect();
        job.transition(JobState::Normalized)?;
        let action = match self.authorize(envelope) {
            Ok(action) => action,
            Err(error) => {
                self.jobs
                    .get_mut(&envelope.job_id)
                    .expect("checked attachment job exists")
                    .transition(JobState::Failed)?;
                return Ok(IngestDisposition::Rejected {
                    job_id: envelope.job_id.clone(),
                    error,
                });
            }
        };
        let queued = {
            let job = self
                .jobs
                .get_mut(&envelope.job_id)
                .expect("checked attachment job exists");
            job.transition(JobState::Authorized)?;
            job.transition(JobState::Queued)?;
            job.clone()
        };
        self.insert_fifo(&queued);
        Ok(IngestDisposition::Accepted {
            job_id: envelope.job_id.clone(),
            action,
        })
    }

    pub(crate) fn fail_attachment_ingest(&mut self, job_id: &RadioId) -> Result<(), RadioError> {
        let job = self.jobs.get_mut(job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "failed attachment acquisition has no Radio job",
            )
        })?;
        if job.state == JobState::AttachmentPending {
            job.transition(JobState::Failed)?;
        }
        Ok(())
    }

    pub fn validate_inbound_identity(
        &self,
        envelope: &ProviderInboundEnvelope,
    ) -> Result<(), RadioError> {
        self.validate_identity(envelope)
    }

    fn validate_identity(&self, envelope: &ProviderInboundEnvelope) -> Result<(), RadioError> {
        envelope.validate()?;
        self.validate_identity_parts(&envelope.principal, &envelope.conversation)
    }

    fn validate_attachment_identity(
        &self,
        intent: &ProviderAttachmentIntent,
    ) -> Result<(), RadioError> {
        self.validate_identity_parts(&intent.principal, &intent.conversation)
    }

    fn validate_identity_parts(
        &self,
        principal: &crate::RemotePrincipal,
        conversation: &crate::ProviderConversation,
    ) -> Result<(), RadioError> {
        if !self.enabled {
            return Err(RadioError::new(
                RadioErrorCode::Disabled,
                false,
                "Radio is locally disabled",
            ));
        }
        if principal.provider != self.binding.provider
            || conversation.provider != self.binding.provider
            || principal.user_id != self.binding.owner_user_id
            || conversation.conversation_id != self.binding.conversation_id
            || conversation.thread_id != self.binding.provider_thread_id
            || conversation.is_external_shared()
        {
            return Err(RadioError::new(
                RadioErrorCode::Identity,
                false,
                "provider identity does not match the local Radio binding",
            ));
        }
        Ok(())
    }

    fn authorize(
        &mut self,
        envelope: &ProviderInboundEnvelope,
    ) -> Result<AuthorizedAction, RadioError> {
        let action = &envelope.action;
        let observed_at = &envelope.received_at;
        if matches!(
            action,
            InboundAction::SetModel { .. } | InboundAction::SetEffort { .. }
        ) && self.pending_native_settings.is_some()
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "Another model or reasoning-effort change is pending. Wait for it to finish, then reopen Settings or retry the command.",
            ));
        }
        if !matches!(action, InboundAction::Status) {
            self.authorize_workload_admission()?;
        }
        match action {
            InboundAction::Message { .. } => {
                if self.binding.codex_thread_ref.is_some() && self.thread_lifecycle.is_terminal() {
                    Err(RadioError::new(
                        RadioErrorCode::InvalidState,
                        false,
                        "ordinary continuation is closed for an archived or deleted Codex thread",
                    ))
                } else if envelope.action_source == crate::ActionSource::TextCommand {
                    self.authorize_bound_thread_action(AuthorizedAction::QueueMessage)
                } else if action.attachments().is_empty() && self.active_turn.is_some() {
                    self.exact_active_turn().map(AuthorizedAction::Steer)
                } else {
                    Ok(AuthorizedAction::Message)
                }
            }
            InboundAction::NewThread { .. } => {
                if self.binding.codex_thread_ref.is_some() {
                    Err(RadioError::new(
                        RadioErrorCode::DriverConflict,
                        false,
                        "new requires an unattached Slack root",
                    ))
                } else {
                    Ok(AuthorizedAction::Message)
                }
            }
            InboundAction::ForkThread => {
                if self.thread_lifecycle != ThreadLifecycle::Active
                    || self.active_turn.is_some()
                    || !self.queue.is_empty()
                    || !self.pending_outbound.is_empty()
                {
                    return Err(RadioError::new(
                        RadioErrorCode::InvalidState,
                        false,
                        "fork requires an active, idle Codex thread with no queued work",
                    ));
                }
                self.authorize_bound_thread_action(AuthorizedAction::ForkThread)
            }
            InboundAction::Status => Ok(AuthorizedAction::Status),
            InboundAction::ArchiveThread => {
                self.authorize_bound_thread_action(AuthorizedAction::ArchiveThread)
            }
            InboundAction::DeleteThread => {
                self.authorize_bound_thread_action(AuthorizedAction::DeleteThread)
            }
            InboundAction::ListModels => Ok(AuthorizedAction::ListModels),
            InboundAction::SetModel { .. } => {
                self.authorize_bound_thread_action(AuthorizedAction::SetModel)
            }
            InboundAction::SetEffort { .. } => {
                self.authorize_bound_thread_action(AuthorizedAction::SetEffort)
            }
            InboundAction::Steer {
                interaction_correlation_ref: Some(correlation),
                ..
            } => self.consume_interaction(correlation, PendingInteractionKind::Steer, observed_at),
            InboundAction::Steer { .. } => self.exact_active_turn().map(AuthorizedAction::Steer),
            InboundAction::Interrupt {
                interaction_correlation_ref: Some(correlation),
            } => self.consume_interaction(
                correlation,
                PendingInteractionKind::Interrupt,
                observed_at,
            ),
            InboundAction::Interrupt { .. } => {
                self.exact_active_turn().map(AuthorizedAction::Interrupt)
            }
            InboundAction::Cancel { job_id } => self.authorize_cancel(job_id),
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref,
                ..
            } => self.consume_interaction(
                interaction_correlation_ref,
                PendingInteractionKind::InnerApproval,
                observed_at,
            ),
            InboundAction::RequestUserInputResponse {
                interaction_correlation_ref,
                ..
            } => self.consume_interaction(
                interaction_correlation_ref,
                PendingInteractionKind::RequestUserInput,
                observed_at,
            ),
        }
    }

    fn authorize_bound_thread_action(
        &self,
        action: AuthorizedAction,
    ) -> Result<AuthorizedAction, RadioError> {
        if matches!(
            action,
            AuthorizedAction::ForkThread
                | AuthorizedAction::ArchiveThread
                | AuthorizedAction::DeleteThread
        ) && (self.active_turn.is_some() || self.terminal_thread_operation_pending())
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "thread fork, archive, or delete requires an idle Codex thread",
            ));
        }
        self.binding.codex_thread_ref.as_ref().map_or_else(
            || {
                Err(RadioError::new(
                    RadioErrorCode::DriverConflict,
                    false,
                    "Radio action requires a Codex thread on the current attachment",
                ))
            },
            |_| Ok(action),
        )
    }

    fn authorize_workload_admission(&self) -> Result<(), RadioError> {
        if !self.enforcement_healthy {
            return Err(RadioError::new(
                RadioErrorCode::Authority,
                false,
                "Radio workload admission is closed while enforcement is unhealthy",
            ));
        }
        if self.reconciliation_gap {
            return Err(RadioError::new(
                RadioErrorCode::ProviderGap,
                false,
                "Radio workload admission is closed by an unresolved provider history gap",
            ));
        }
        Ok(())
    }

    pub(crate) fn waiting_work_count(&self) -> usize {
        self.queue.len()
            + self
                .jobs
                .values()
                .filter(|job| job.state == JobState::AttachmentPending)
                .count()
    }

    fn authorize_cancel(
        &mut self,
        target_job_id: &RadioId,
    ) -> Result<AuthorizedAction, RadioError> {
        let state = self
            .jobs
            .get(target_job_id)
            .map(|job| job.state)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::UnknownJob,
                    false,
                    "cancel target is not a Radio job in this binding",
                )
            })?;
        if matches!(state, JobState::Queued | JobState::AttachmentPending) {
            self.jobs
                .get_mut(target_job_id)
                .expect("checked Radio job exists")
                .transition(JobState::Cancelled)?;
            self.queue.retain(|job_id| job_id != target_job_id);
            return Ok(AuthorizedAction::CancelQueued {
                target_job_id: target_job_id.clone(),
            });
        }
        if matches!(state, JobState::Dispatched | JobState::Running) {
            let target = self.exact_active_turn()?;
            if target.radio_job_id.as_ref() != Some(target_job_id) {
                return Err(RadioError::new(
                    RadioErrorCode::StaleTurn,
                    false,
                    "cancel target is not the exact active Radio job",
                ));
            }
            return Ok(AuthorizedAction::CancelActive(target));
        }
        Err(RadioError::new(
            RadioErrorCode::InvalidState,
            false,
            "Radio job cannot be cancelled from its current state",
        ))
    }

    fn exact_active_turn(&self) -> Result<TargetedControl, RadioError> {
        let turn = self.active_turn.as_ref().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "no exact active Codex turn exists",
            )
        })?;
        if turn.radio_fence != self.binding.radio_fence {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "active Codex turn belongs to another Radio writer",
            ));
        }
        Ok(turn.into())
    }

    fn consume_interaction(
        &mut self,
        correlation: &OpaqueRef,
        expected_kind: PendingInteractionKind,
        observed_at: &RadioTimestamp,
    ) -> Result<AuthorizedAction, RadioError> {
        let (pending, target) =
            self.validate_pending_interaction(correlation, expected_kind, observed_at)?;
        if expected_kind == PendingInteractionKind::RequestUserInput {
            self.pending_interactions.retain(|_, other| {
                other.kind != expected_kind
                    || other.driver_request_ref != pending.driver_request_ref
            });
        } else {
            self.pending_interactions.remove(correlation);
        }
        match expected_kind {
            PendingInteractionKind::Steer => Ok(AuthorizedAction::Steer(target)),
            PendingInteractionKind::Interrupt => Ok(AuthorizedAction::Interrupt(target)),
            PendingInteractionKind::InnerApproval => Ok(AuthorizedAction::InnerApprovalResponse {
                request_ref: pending.driver_request_ref.ok_or_else(|| {
                    state_integrity("inner approval correlation has no driver request")
                })?,
                target,
            }),
            PendingInteractionKind::RequestUserInput => {
                Ok(AuthorizedAction::RequestUserInputResponse {
                    request_ref: pending.driver_request_ref.ok_or_else(|| {
                        state_integrity("question correlation has no driver request")
                    })?,
                    target,
                })
            }
        }
    }

    fn validate_pending_interaction(
        &self,
        correlation: &OpaqueRef,
        expected_kind: PendingInteractionKind,
        observed_at: &RadioTimestamp,
    ) -> Result<(PendingInteraction, TargetedControl), RadioError> {
        let pending = self
            .pending_interactions
            .get(correlation)
            .cloned()
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::Authority,
                    false,
                    "interactive response is unknown stale or already consumed",
                )
            })?;
        if pending.question_token == Some(QuestionToken::Locator) {
            return Err(RadioError::new(
                RadioErrorCode::Authority,
                false,
                "open the question to obtain a submission token",
            ));
        }
        if observed_at.instant() >= pending.expires_at.instant() {
            return Err(RadioError::new(
                RadioErrorCode::Expired,
                false,
                "interactive response correlation expired",
            ));
        }
        if pending.kind != expected_kind || pending.radio_fence != self.binding.radio_fence {
            return Err(RadioError::new(
                RadioErrorCode::Authority,
                false,
                "interactive response does not match current controller authority",
            ));
        }
        let target = self.exact_active_turn()?;
        if !target.same_turn(&pending.target) {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "interactive response does not target the exact active Radio turn",
            ));
        }
        Ok((pending, target))
    }

    /// Descriptive pending state is independent of an interaction's expiry.
    /// Expiring a Slack control does not resolve the upstream server request.
    #[cfg(any(unix, test))]
    pub(crate) fn pending_owner_requests(&self) -> PendingOwnerRequests {
        let mut requests = PendingOwnerRequests::default();
        if !self.enabled || !self.enforcement_healthy || self.reconciliation_gap {
            return requests;
        }
        let Ok(target) = self.exact_active_turn() else {
            return requests;
        };
        let mut seen = BTreeSet::new();
        for pending in self.pending_interactions.values().filter(|pending| {
            pending.target.same_turn(&target) && pending.radio_fence == self.binding.radio_fence
        }) {
            let Some(request_ref) = pending.driver_request_ref.as_ref() else {
                continue;
            };
            match pending.kind {
                PendingInteractionKind::RequestUserInput
                    if seen.insert((PendingOwnerRequestKind::Question, request_ref)) =>
                {
                    requests.questions += 1;
                }
                PendingInteractionKind::InnerApproval
                    if seen.insert((PendingOwnerRequestKind::Approval, request_ref)) =>
                {
                    requests.approvals += 1;
                }
                _ => {}
            }
        }
        requests
    }

    /// Query current request authority without consuming or renewing a correlation.
    #[cfg(any(unix, test))]
    pub(crate) fn pending_owner_interactions<'a>(
        &'a self,
        observed_at: &'a RadioTimestamp,
    ) -> impl Iterator<Item = PendingOwnerRequest> + 'a {
        let mut seen = BTreeSet::new();
        self.pending_interactions
            .iter()
            .filter_map(move |(correlation, pending)| {
                let kind = match pending.kind {
                    PendingInteractionKind::RequestUserInput => PendingOwnerRequestKind::Question,
                    PendingInteractionKind::InnerApproval => PendingOwnerRequestKind::Approval,
                    PendingInteractionKind::Steer | PendingInteractionKind::Interrupt => {
                        return None;
                    }
                };
                let request = self.owner_request_launcher(correlation, kind, observed_at)?;
                // Supported replay can issue another token for the same request.
                // Choose an already-current token only after exact validation.
                seen.insert((kind, pending.driver_request_ref.as_ref()?))
                    .then_some(request)
            })
    }

    #[cfg(any(unix, test))]
    pub(crate) fn owner_request_launcher(
        &self,
        correlation: &OpaqueRef,
        kind: PendingOwnerRequestKind,
        observed_at: &RadioTimestamp,
    ) -> Option<PendingOwnerRequest> {
        if kind != PendingOwnerRequestKind::Question {
            return self.authorized_pending_owner_interaction(correlation, kind, observed_at);
        }
        let pending = self.pending_interactions.get(correlation)?;
        let target = self.exact_active_turn().ok()?;
        if !self.workload_admission_open()
            || pending.kind != PendingInteractionKind::RequestUserInput
            || pending.question_token == Some(QuestionToken::Submission)
            || pending.radio_fence != self.binding.radio_fence
            || !pending.target.same_turn(&target)
        {
            return None;
        }
        Some(PendingOwnerRequest {
            correlation: correlation.clone(),
            kind,
            target,
            request_ref: pending.driver_request_ref.clone()?,
        })
    }

    #[cfg(any(unix, test))]
    pub(crate) fn authorized_pending_owner_interaction(
        &self,
        correlation: &OpaqueRef,
        kind: PendingOwnerRequestKind,
        observed_at: &RadioTimestamp,
    ) -> Option<PendingOwnerRequest> {
        if !self.workload_admission_open() {
            return None;
        }
        let expected_kind = match kind {
            PendingOwnerRequestKind::Question => PendingInteractionKind::RequestUserInput,
            PendingOwnerRequestKind::Approval => PendingInteractionKind::InnerApproval,
        };
        let (pending, target) = self
            .validate_pending_interaction(correlation, expected_kind, observed_at)
            .ok()?;
        Some(PendingOwnerRequest {
            correlation: correlation.clone(),
            request_ref: pending.driver_request_ref?,
            target,
            kind,
        })
    }

    #[cfg(any(unix, test))]
    fn unique_valid_pending_interaction(
        &self,
        expected_kind: PendingInteractionKind,
        observed_at: &RadioTimestamp,
    ) -> Option<OpaqueRef> {
        let mut correlations = self
            .pending_interactions
            .iter()
            .filter(|(correlation, pending)| {
                pending.kind == expected_kind
                    && self
                        .validate_pending_interaction(correlation, expected_kind, observed_at)
                        .is_ok()
            })
            .map(|(correlation, _)| correlation.clone());
        let correlation = correlations.next()?;
        correlations.next().is_none().then_some(correlation)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn pending_steer_interaction_correlation(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Option<OpaqueRef> {
        self.unique_valid_pending_interaction(PendingInteractionKind::Steer, observed_at)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn pending_interrupt_interaction_correlation(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Option<OpaqueRef> {
        self.unique_valid_pending_interaction(PendingInteractionKind::Interrupt, observed_at)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn authorizes_pending_steer_interaction(
        &self,
        correlation: &OpaqueRef,
        observed_at: &RadioTimestamp,
    ) -> bool {
        self.validate_pending_interaction(correlation, PendingInteractionKind::Steer, observed_at)
            .is_ok()
    }

    #[cfg(any(unix, test))]
    pub(crate) fn authorizes_pending_interrupt_interaction(
        &self,
        correlation: &OpaqueRef,
        observed_at: &RadioTimestamp,
    ) -> bool {
        self.validate_pending_interaction(
            correlation,
            PendingInteractionKind::Interrupt,
            observed_at,
        )
        .is_ok()
    }

    fn insert_fifo(&mut self, job: &RadioJob) {
        let position = self.queue.iter().position(|queued_id| {
            let queued = self
                .jobs
                .get(queued_id)
                .expect("queued Radio job remains in the job map");
            (job.provider_timestamp.instant(), &job.message_id)
                < (queued.provider_timestamp.instant(), &queued.message_id)
        });
        self.queue
            .insert(position.unwrap_or(self.queue.len()), job.job_id.clone());
    }

    /// A native turn can start between admission and the first dispatch. Freeze
    /// that target before the command crosses the driver boundary.
    pub(crate) fn prepare_dispatch(&mut self, job_id: &RadioId) -> Result<RadioJob, RadioError> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| state_integrity("dispatch job disappeared"))?;
        if job.state == JobState::Queued && job.action_kind == ActionKind::FollowUp {
            job.control_target = self.active_turn.as_ref().map(TargetedControl::from);
        }
        Ok(job.clone())
    }

    pub fn take_next_queued(&mut self) -> Option<RadioId> {
        let job_id = self.queue.pop_front()?;
        self.jobs
            .get_mut(&job_id)
            .expect("queued Radio job remains in the job map")
            .transition(JobState::Dispatched)
            .expect("queued to dispatched is a valid transition");
        Some(job_id)
    }

    /// The controller supplies the expired spool observation. Work that has
    /// crossed the driver boundary must instead reconcile its actual outcome.
    pub(crate) fn expire_undispatched_job(
        &mut self,
        job_id: &RadioId,
    ) -> Result<RadioJob, RadioError> {
        let job = self
            .jobs
            .get_mut(job_id)
            .ok_or_else(|| state_integrity("expired ingress has no durable Radio job"))?;
        if !matches!(
            job.state,
            JobState::AttachmentPending | JobState::Authorized | JobState::Queued
        ) || job.command_id.is_some()
            || job.driver_sequence.is_some()
        {
            return Err(state_integrity(
                "dispatched work cannot expire as unused ingress",
            ));
        }
        job.transition(JobState::Expired)?;
        let expired = job.clone();
        self.queue.retain(|queued| queued != job_id);
        if self
            .pending_native_settings
            .as_ref()
            .is_some_and(|stamp| &stamp.job_id == job_id)
        {
            self.pending_native_settings = None;
        }
        Ok(expired)
    }

    pub(crate) fn terminal_thread_operation_pending(&self) -> bool {
        self.jobs.values().any(|job| {
            matches!(
                job.action_kind,
                ActionKind::ForkThread | ActionKind::ArchiveThread | ActionKind::DeleteThread
            ) && matches!(job.state, JobState::Authorized | JobState::Dispatched)
        })
    }

    pub(crate) fn stranded_fork_job_ids(&self) -> impl Iterator<Item = &RadioId> {
        self.jobs.values().filter_map(|job| {
            (job.action_kind == ActionKind::ForkThread && job.state == JobState::Dispatched)
                .then_some(&job.job_id)
        })
    }

    pub(crate) fn cancel_tombstoned_continuation(
        &mut self,
        job_id: &RadioId,
    ) -> Result<(), RadioError> {
        let job = self.jobs.get_mut(job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "tombstoned continuation has no Radio job",
            )
        })?;
        if !matches!(job.action_kind, ActionKind::Message | ActionKind::FollowUp)
            || job.state != JobState::Queued
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "only a queued ordinary continuation can be closed by a thread tombstone",
            ));
        }
        job.transition(JobState::Cancelled)?;
        self.queue.retain(|queued| queued != job_id);
        Ok(())
    }

    pub fn assign_driver_command(
        &mut self,
        job_id: &RadioId,
        command_id: RadioId,
    ) -> Result<u64, RadioError> {
        let job = self.jobs.get_mut(job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "driver command does not belong to a known Radio job",
            )
        })?;
        if let (Some(existing_id), Some(sequence)) = (&job.command_id, job.driver_sequence) {
            return if existing_id == &command_id {
                Ok(sequence)
            } else {
                Err(RadioError::new(
                    RadioErrorCode::Conflict,
                    false,
                    "Radio job was assigned a different driver command",
                ))
            };
        }
        if job.command_id.is_some()
            || job.driver_sequence.is_some()
            || !matches!(job.state, JobState::Authorized | JobState::Dispatched)
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "Radio job cannot receive a driver command in its current state",
            ));
        }
        if job.state == JobState::Authorized {
            job.transition(JobState::Dispatched)?;
        }
        let sequence = self.next_driver_sequence;
        self.next_driver_sequence = self.next_driver_sequence.checked_add(1).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio driver command sequence overflowed",
            )
        })?;
        job.command_id = Some(command_id);
        job.driver_sequence = Some(sequence);
        Ok(sequence)
    }

    pub fn reserve_controller_driver_sequence(&mut self) -> Result<u64, RadioError> {
        let sequence = self.next_driver_sequence;
        self.next_driver_sequence = self.next_driver_sequence.checked_add(1).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio driver command sequence overflowed",
            )
        })?;
        Ok(sequence)
    }

    pub fn complete_driver_command(
        &mut self,
        job_id: &RadioId,
        succeeded: bool,
    ) -> Result<(), RadioError> {
        let job = self.jobs.get_mut(job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "driver result does not belong to a known Radio job",
            )
        })?;
        if job.command_id.is_none() || job.driver_sequence.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "driver result has no assigned Radio command",
            ));
        }
        job.transition(if succeeded {
            JobState::Succeeded
        } else {
            JobState::Failed
        })?;
        if self
            .pending_native_settings
            .as_ref()
            .is_some_and(|stamp| &stamp.job_id == job_id)
        {
            self.pending_native_settings = None;
        }
        Ok(())
    }

    pub(crate) fn apply_thread_tombstone(
        &mut self,
        lifecycle: ThreadLifecycle,
        thread_generation: u64,
    ) -> Result<bool, RadioError> {
        if !lifecycle.is_terminal()
            || self.binding.codex_thread_ref.is_none()
            || self.active_turn.is_some()
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "thread tombstone requires a bound Codex thread and terminal lifecycle",
            ));
        }
        if thread_generation < self.thread_generation {
            return Ok(false);
        }
        if thread_generation > self.thread_generation {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "thread tombstone is ahead of the current Codex thread generation",
            ));
        }
        if lifecycle <= self.thread_lifecycle {
            return Ok(false);
        }
        self.thread_lifecycle = lifecycle;
        Ok(true)
    }

    pub(crate) fn apply_thread_fork(
        &mut self,
        fork_thread_ref: OpaqueRef,
        fork_thread_generation: u64,
    ) -> Result<(), RadioError> {
        let source_thread_ref = self.binding.codex_thread_ref.clone().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "thread fork requires a bound Codex thread",
            )
        })?;
        if self.thread_lifecycle != ThreadLifecycle::Active
            || self.active_turn.is_some()
            || fork_thread_generation != 1
            || fork_thread_ref == source_thread_ref
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver returned an invalid Codex fork identity",
            ));
        }
        self.last_thread_fork = Some(ThreadForkTransition {
            source_thread_ref,
            fork_thread_ref,
            fork_thread_generation,
        });
        Ok(())
    }

    #[cfg(any(unix, test))]
    pub(crate) fn acknowledge_thread_fork_projection(
        &mut self,
        source_thread_ref: &OpaqueRef,
        fork_thread_ref: &OpaqueRef,
        fork_thread_generation: u64,
    ) -> Result<bool, RadioError> {
        let Some(transition) = self.last_thread_fork.as_ref() else {
            return Ok(false);
        };
        if &transition.source_thread_ref != source_thread_ref
            || &transition.fork_thread_ref != fork_thread_ref
            || transition.fork_thread_generation != fork_thread_generation
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "fork projection acknowledgement does not match the pending transition",
            ));
        }
        self.last_thread_fork = None;
        Ok(true)
    }

    #[cfg(unix)]
    pub(crate) fn initialize_thread_tombstone(
        &mut self,
        lifecycle: ThreadLifecycle,
        thread_generation: u64,
    ) -> Result<(), RadioError> {
        if !lifecycle.is_terminal()
            || self.binding.codex_thread_ref.is_none()
            || thread_generation == 0
            || self.active_turn.is_some()
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "persisted thread tombstone is inconsistent with the Radio binding",
            ));
        }
        self.thread_generation = thread_generation;
        self.thread_lifecycle = lifecycle;
        Ok(())
    }

    pub fn register_driver_turn(
        &mut self,
        thread_ref: OpaqueRef,
        mut turn: ActiveTurn,
    ) -> Result<(), RadioError> {
        if turn.radio_job_id.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "a Radio-accepted turn must identify its Radio job",
            ));
        }
        let observed_target = self
            .active_turn
            .as_ref()
            .filter(|active| {
                active.radio_job_id.is_none()
                    && active.turn_ref == turn.turn_ref
                    && active.turn_generation == turn.turn_generation
                    && active.radio_fence == turn.radio_fence
                    && self.binding.codex_thread_ref.as_ref() == Some(&thread_ref)
            })
            .map(TargetedControl::from);
        if let Some(observed_target) = observed_target {
            turn.turn_generation = self.thread_generation;
            self.active_turn = None;
            self.register_active_turn(turn)?;
            let adopted_target = self.exact_active_turn()?;
            for pending in self.pending_interactions.values_mut() {
                if pending.target.same_turn(&observed_target) {
                    pending.target = adopted_target.clone();
                }
            }
            return Ok(());
        }
        let expected_generation = self.thread_generation.checked_add(1).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio thread generation overflowed",
            )
        })?;
        if turn.turn_generation != expected_generation
            || self
                .binding
                .codex_thread_ref
                .as_ref()
                .is_some_and(|current| current != &thread_ref)
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver accepted a stale or different Codex thread generation",
            ));
        }
        self.register_active_turn(turn)?;
        self.binding.codex_thread_ref = Some(thread_ref);
        self.thread_generation = expected_generation;
        Ok(())
    }

    pub fn register_observed_turn(
        &mut self,
        thread_ref: OpaqueRef,
        turn: ActiveTurn,
    ) -> Result<bool, RadioError> {
        if turn.radio_job_id.is_some()
            || turn.radio_fence != self.binding.radio_fence
            || turn.turn_generation == 0
            || self
                .binding
                .codex_thread_ref
                .as_ref()
                .is_some_and(|current| current != &thread_ref)
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "observed Codex turn does not match the current Radio route",
            ));
        }
        if let Some(active) = self.active_turn.as_ref() {
            if active.turn_ref == turn.turn_ref
                && active.turn_generation == turn.turn_generation
                && active.radio_fence == turn.radio_fence
            {
                return Ok(false);
            }
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "observed Codex turn conflicts with the current active turn",
            ));
        }
        let expected_generation = self.thread_generation.checked_add(1).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "Radio thread generation overflowed",
            )
        })?;
        if turn.turn_generation != expected_generation {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "observed Codex turn has a stale generation",
            ));
        }
        self.binding.codex_thread_ref = Some(thread_ref);
        self.thread_generation = turn.turn_generation;
        self.active_turn = Some(turn);
        Ok(true)
    }

    fn register_active_turn(&mut self, turn: ActiveTurn) -> Result<(), RadioError> {
        if turn.radio_fence != self.binding.radio_fence
            || turn.turn_generation == 0
            || self.active_turn.is_some()
        {
            return Err(RadioError::new(
                RadioErrorCode::Lease,
                false,
                "active turn does not match the current Radio controller lease",
            ));
        }
        let job_id = turn.radio_job_id.as_ref().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "Radio active turn omitted its Radio job",
            )
        })?;
        let job = self.jobs.get_mut(job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "active turn does not belong to a known Radio job",
            )
        })?;
        if job.command_id.is_none() || job.driver_sequence.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "active turn has no durably assigned driver command",
            ));
        }
        job.transition(JobState::Running)?;
        self.active_turn = Some(turn);
        Ok(())
    }

    pub fn finish_active_turn(
        &mut self,
        terminal: JobState,
    ) -> Result<Option<RadioId>, RadioError> {
        if !matches!(
            terminal,
            JobState::Succeeded | JobState::Failed | JobState::Interrupted | JobState::Cancelled
        ) {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "active turn terminal state is invalid",
            ));
        }
        let turn = self.active_turn.take().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "no active Radio turn exists",
            )
        })?;
        if let Some(job_id) = turn.radio_job_id.as_ref() {
            self.jobs
                .get_mut(job_id)
                .expect("active Radio turn belongs to a known job")
                .transition(terminal)?;
        }
        self.pending_interactions.clear();
        Ok(turn.radio_job_id)
    }

    pub fn mark_active_cancel_requested(
        &mut self,
        target_job_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self
            .active_turn
            .as_ref()
            .is_none_or(|turn| turn.radio_job_id.as_ref() != Some(target_job_id))
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "cancel does not target the exact active Radio job",
            ));
        }
        self.jobs
            .get_mut(target_job_id)
            .expect("active Radio turn belongs to a known job")
            .transition(JobState::CancelRequested)
    }

    pub fn register_pending_inner_approval(
        &mut self,
        correlation: OpaqueRef,
        driver_request_ref: OpaqueRef,
        expires_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        self.register_pending_interaction(
            correlation,
            Some(driver_request_ref),
            PendingInteractionKind::InnerApproval,
            expires_at,
        )
    }

    pub fn register_pending_request_user_input(
        &mut self,
        correlation: OpaqueRef,
        driver_request_ref: OpaqueRef,
        capability_qualified: bool,
        expires_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if !capability_qualified {
            return Err(RadioError::new(
                RadioErrorCode::Unsupported,
                false,
                "requestUserInput is not qualified for this app-server tuple",
            ));
        }
        self.register_pending_interaction(
            correlation,
            Some(driver_request_ref),
            PendingInteractionKind::RequestUserInput,
            expires_at,
        )
    }

    pub(crate) fn register_question_launcher(
        &mut self,
        correlation: OpaqueRef,
        request: OpaqueRef,
        qualified: bool,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        self.register_pending_request_user_input(
            correlation.clone(),
            request,
            qualified,
            observed_at,
        )?;
        self.pending_interactions
            .get_mut(&correlation)
            .expect("registered question")
            .question_token = Some(QuestionToken::Locator);
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn register_question_submission(
        &mut self,
        correlation: OpaqueRef,
        request: OpaqueRef,
        expires_at: RadioTimestamp,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        self.pending_interactions.retain(|_, other| {
            other.question_token != Some(QuestionToken::Submission)
                || other.expires_at.instant() > observed_at.instant()
        });
        self.register_pending_request_user_input(correlation.clone(), request, true, expires_at)?;
        self.pending_interactions
            .get_mut(&correlation)
            .expect("registered question")
            .question_token = Some(QuestionToken::Submission);
        Ok(())
    }

    pub fn register_pending_active_turn_controls(
        &mut self,
        steer_correlation: OpaqueRef,
        interrupt_correlation: OpaqueRef,
        expires_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if steer_correlation == interrupt_correlation {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "active-turn interaction correlation is already pending",
            ));
        }
        let target = self.exact_active_turn()?;
        let correlation_collides = |correlation: &OpaqueRef| {
            self.pending_interactions
                .get(correlation)
                .is_some_and(|pending| {
                    pending.target != target
                        || !matches!(
                            pending.kind,
                            PendingInteractionKind::Steer | PendingInteractionKind::Interrupt
                        )
                })
        };
        if correlation_collides(&steer_correlation) || correlation_collides(&interrupt_correlation)
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "active-turn interaction correlation is already pending",
            ));
        }
        self.pending_interactions.retain(|_, pending| {
            pending.target != target
                || !matches!(
                    pending.kind,
                    PendingInteractionKind::Steer | PendingInteractionKind::Interrupt
                )
        });
        let plan_fingerprint = self.current_plan_fingerprint.clone();
        let radio_fence = self.binding.radio_fence;
        self.pending_interactions.insert(
            steer_correlation,
            PendingInteraction {
                question_token: None,
                kind: PendingInteractionKind::Steer,
                driver_request_ref: None,
                target: target.clone(),
                plan_fingerprint: plan_fingerprint.clone(),
                radio_fence,
                expires_at: expires_at.clone(),
            },
        );
        self.pending_interactions.insert(
            interrupt_correlation,
            PendingInteraction {
                question_token: None,
                kind: PendingInteractionKind::Interrupt,
                driver_request_ref: None,
                target,
                plan_fingerprint,
                radio_fence,
                expires_at,
            },
        );
        Ok(())
    }

    pub(crate) fn has_question_interaction(&self, correlation: &OpaqueRef) -> bool {
        self.pending_interactions.contains_key(correlation)
    }

    pub(crate) fn has_question_submission(&self, request: &OpaqueRef) -> bool {
        self.jobs
            .values()
            .any(|job| job.interaction_request_ref.as_ref() == Some(request))
    }

    pub fn invalidate_resolved_server_request(&mut self, request_ref: &OpaqueRef) -> usize {
        for card in self
            .async_question_cards
            .values_mut()
            .filter(|c| &c.request_ref == request_ref)
        {
            card.closed = true;
        }
        let before = self.pending_interactions.len();
        self.pending_interactions
            .retain(|_, pending| pending.driver_request_ref.as_ref() != Some(request_ref));
        before - self.pending_interactions.len()
    }

    pub fn clear_observed_turn(&mut self, target: &TurnTarget) -> Result<bool, RadioError> {
        let Some(active) = self.active_turn.as_ref() else {
            return Ok(false);
        };
        if active.turn_ref != target.turn_ref || active.turn_generation != target.turn_generation {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "terminal observation targets a stale Codex turn",
            ));
        }
        if active.radio_job_id.is_some() {
            return Ok(false);
        }
        self.active_turn = None;
        self.pending_interactions.clear();
        Ok(true)
    }

    fn register_pending_interaction(
        &mut self,
        correlation: OpaqueRef,
        driver_request_ref: Option<OpaqueRef>,
        kind: PendingInteractionKind,
        expires_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if self.active_turn.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::Lease,
                false,
                "pending interaction requires an active Radio-controlled turn",
            ));
        }
        if self.pending_interactions.contains_key(&correlation) {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "interactive correlation is already pending",
            ));
        }
        let target = self.exact_active_turn()?;
        self.pending_interactions.insert(
            correlation,
            PendingInteraction {
                question_token: None,
                kind,
                driver_request_ref,
                target,
                plan_fingerprint: self.current_plan_fingerprint.clone(),
                radio_fence: self.binding.radio_fence,
                expires_at,
            },
        );
        Ok(())
    }

    pub fn register_pending_outbound(
        &mut self,
        presentation_id: RadioId,
        job_id: RadioId,
        command_id: Option<RadioId>,
    ) -> Result<(), RadioError> {
        let job = self.jobs.get(&job_id).ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::UnknownJob,
                false,
                "outbound presentation does not belong to a known Radio job",
            )
        })?;
        if command_id.is_some() && command_id != job.command_id {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "outbound presentation command does not match its Radio job",
            ));
        }
        self.register_pending_outbound_record(presentation_id, job_id, command_id)
    }

    pub fn register_pending_observed_outbound(
        &mut self,
        presentation_id: RadioId,
        observation_id: RadioId,
    ) -> Result<(), RadioError> {
        let command_id = Some(observation_id.clone());
        if self.jobs.contains_key(&observation_id)
            || !is_observed_outbound_identity(&observation_id, &command_id)
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "outbound observation identity is not an unowned observed-turn stream",
            ));
        }
        self.register_pending_outbound_record(presentation_id, observation_id, command_id)
    }

    fn register_pending_outbound_record(
        &mut self,
        presentation_id: RadioId,
        job_id: RadioId,
        command_id: Option<RadioId>,
    ) -> Result<(), RadioError> {
        let pending = PendingOutbound {
            presentation_id: presentation_id.clone(),
            job_id,
            command_id,
            delivery_state: DeliveryState::DeliveryPending,
            delivery_attempts: 0,
        };
        match self.pending_outbound.get(&presentation_id) {
            Some(existing) if existing == &pending => Ok(()),
            Some(_) => Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "outbound presentation identity was reused",
            )),
            None => {
                self.pending_outbound.insert(presentation_id, pending);
                Ok(())
            }
        }
    }

    pub fn record_outbound_delivery(
        &mut self,
        presentation_id: &RadioId,
        state: DeliveryState,
    ) -> Result<bool, RadioError> {
        let pending = self
            .pending_outbound
            .get_mut(presentation_id)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::UnknownJob,
                    false,
                    "delivery receipt does not match pending Radio output",
                )
            })?;
        match state {
            DeliveryState::DeliveryPending => Ok(false),
            DeliveryState::DeliveryFailed => {
                pending.delivery_state = state;
                pending.delivery_attempts =
                    pending.delivery_attempts.checked_add(1).ok_or_else(|| {
                        RadioError::new(
                            RadioErrorCode::Conflict,
                            false,
                            "outbound delivery attempt count overflowed",
                        )
                    })?;
                Ok(false)
            }
            DeliveryState::Delivered => {
                pending.delivery_state = state;
                Ok(true)
            }
        }
    }

    pub fn forget_delivered_outbound(
        &mut self,
        presentation_id: &RadioId,
    ) -> Result<(), RadioError> {
        if self
            .pending_outbound
            .get(presentation_id)
            .is_none_or(|pending| pending.delivery_state != DeliveryState::Delivered)
        {
            return Err(RadioError::new(
                RadioErrorCode::InvalidState,
                false,
                "only a durably delivered presentation can leave the outbox",
            ));
        }
        self.pending_outbound.remove(presentation_id);
        Ok(())
    }

    pub fn set_current_plan_fingerprint(&mut self, fingerprint: Digest) {
        self.current_plan_fingerprint = fingerprint;
    }

    pub fn set_enforcement_healthy(&mut self, healthy: bool) {
        self.enforcement_healthy = healthy;
    }

    pub fn advance_history_watermark(
        &mut self,
        watermark: ProviderWatermark,
    ) -> Result<(), RadioError> {
        if self.history_watermark.as_ref().is_some_and(|current| {
            (
                watermark.provider_timestamp.instant(),
                &watermark.message_id,
            ) < (current.provider_timestamp.instant(), &current.message_id)
        }) {
            // Live delivery may be reordered. This message is already
            // durable, so retain the high-water mark without misclassifying
            // normal provider ordering as a history gap.
            return Ok(());
        }
        self.history_watermark = Some(watermark);
        Ok(())
    }

    pub fn complete_history_reconciliation(
        &mut self,
        watermark: Option<ProviderWatermark>,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if let Some(watermark) = watermark {
            self.advance_history_watermark(watermark)?;
        }
        self.reconciliation_gap = false;
        self.last_reconciled_at = Some(observed_at);
        Ok(())
    }

    pub fn record_history_gap(&mut self, observed_at: RadioTimestamp) {
        self.reconciliation_gap = true;
        self.last_reconciled_at = Some(observed_at);
    }

    /// Whether the environment may be replaced without making an admitted
    /// driver operation uncertain. Queued work and pending provider output are
    /// durable and deliberately do not prevent a generation-only replacement.
    #[must_use]
    pub fn is_quiescent_for_environment_restart(&self) -> bool {
        self.active_turn.is_none()
            && self.pending_interactions.is_empty()
            && !self.jobs.values().any(|job| {
                matches!(
                    job.state,
                    JobState::Dispatched | JobState::Running | JobState::CancelRequested
                )
            })
    }

    /// A creation-owned reservation can be retired only before any ordinary
    /// ingress, upstream thread, driver command or provider output exists.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn is_unused_reservation(&self) -> bool {
        self.binding.codex_thread_ref.is_none()
            && self.thread_generation == 0
            && !self.has_completed_inputs
            && self.logical_messages.is_empty()
            && self.jobs.is_empty()
            && self.queue.is_empty()
            && self.active_turn.is_none()
            && self.pending_interactions.is_empty()
            && self.pending_outbound.is_empty()
            && self.next_driver_sequence == 0
    }

    /// Refresh observations of the authenticated runtime without changing
    /// command authority or replaying work. An exact retry is idempotent.
    pub fn rebase_runtime_target(
        &mut self,
        target: LocalBindingTarget,
    ) -> Result<bool, RadioError> {
        self.rebase_runtime_target_after_reconnect(target, None, None)
    }

    pub(crate) fn rebase_runtime_target_after_reconnect(
        &mut self,
        target: LocalBindingTarget,
        confirmed_turn: Option<&TurnTarget>,
        confirmed_command_id: Option<&RadioId>,
    ) -> Result<bool, RadioError> {
        let current = &self.binding.target;
        if !current.same_stable_target(&target) {
            return Err(RadioError::new(
                RadioErrorCode::PlanDrift,
                false,
                "replacement runtime does not match the stable Radio target",
            ));
        }
        if current == &target {
            return Ok(false);
        }
        let retained_active = confirmed_turn.is_some_and(|confirmed| {
            self.active_turn.as_ref().is_some_and(|active| {
                active.turn_ref == confirmed.turn_ref
                    && active.turn_generation == confirmed.turn_generation
            })
        });
        let recovered_job = confirmed_command_id.and_then(|command_id| {
            self.job_by_command_id(command_id)
                .filter(|job| {
                    self.active_turn.is_none()
                        && job.state == JobState::Dispatched
                        && job.starts_turn()
                        && confirmed_turn.is_some_and(|turn| {
                            Some(turn.turn_generation) == self.thread_generation.checked_add(1)
                        })
                })
                .map(|job| &job.job_id)
        });
        if confirmed_command_id.is_some() && recovered_job.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::DriverConflict,
                false,
                "recovered command does not match dispatched work",
            ));
        }
        if confirmed_turn.is_some() && !retained_active && recovered_job.is_none() {
            return Err(RadioError::new(
                RadioErrorCode::DriverConflict,
                false,
                "confirmed turn does not match retained or recovered work",
            ));
        }
        let plan_changed = current.plan_fingerprint != target.plan_fingerprint;
        if plan_changed {
            self.current_plan_fingerprint = target.plan_fingerprint.clone();
        }
        if retained_active {
            self.active_turn
                .as_mut()
                .expect("confirmed active turn")
                .app_server_process_generation = target.app_server_process_generation;
            self.pending_interactions.clear();
        }
        self.binding.target = target;
        Ok(true)
    }

    pub fn advance_app_server_process_generation(
        &mut self,
        generation: u64,
    ) -> Result<(), RadioError> {
        let mut target = self.binding.target.clone();
        target.app_server_process_generation = generation;
        self.rebase_runtime_target(target).map(|_| ())
    }

    /// Terminalize driver work whose outcome cannot be known after an
    /// unexpected app-server replacement. This operation is idempotent: once
    /// the jobs are interrupted a retry returns no jobs and performs no replay.
    pub(crate) fn interrupt_uncertain_work_after_app_server_restart(
        &mut self,
    ) -> Result<Vec<RadioId>, RadioError> {
        let uncertain = self.uncertain_driver_job_ids().cloned().collect::<Vec<_>>();
        for job_id in &uncertain {
            self.jobs
                .get_mut(job_id)
                .expect("uncertain Radio job remains in the job map")
                .transition(JobState::Interrupted)?;
        }
        if self
            .pending_native_settings
            .as_ref()
            .is_some_and(|stamp| uncertain.contains(&stamp.job_id))
        {
            self.pending_native_settings = None;
        }
        if !uncertain.is_empty() {
            self.active_turn = None;
            self.pending_interactions.clear();
        }
        Ok(uncertain)
    }

    /// Forget only Radio's local observation of work owned by another client.
    /// The upstream turn is not interrupted; reconnect will read the exact
    /// thread and register any still-active turn against the current runtime.
    pub(crate) fn forget_observed_turn_for_reconnect(&mut self) -> bool {
        if self
            .active_turn
            .as_ref()
            .is_some_and(|turn| turn.radio_job_id.is_none())
        {
            self.active_turn = None;
            self.pending_interactions.clear();
            true
        } else {
            false
        }
    }

    pub(crate) fn uncertain_driver_job_ids(&self) -> impl Iterator<Item = &RadioId> {
        self.jobs
            .values()
            .filter(|job| {
                matches!(
                    job.state,
                    JobState::Dispatched | JobState::Running | JobState::CancelRequested
                )
            })
            .map(|job| &job.job_id)
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }

    pub fn finalize_applied_panic_interrupt(&mut self) -> Result<bool, RadioError> {
        if self.enabled || self.active_turn.is_none() {
            return Ok(false);
        }
        if let Some(job_id) = self
            .active_turn
            .as_ref()
            .and_then(|turn| turn.radio_job_id.as_ref())
            && self
                .jobs
                .get(job_id)
                .is_none_or(|job| job.state != JobState::CancelRequested)
        {
            return Ok(false);
        }
        self.pending_interactions.clear();
        self.finish_active_turn(JobState::Interrupted)?;
        Ok(true)
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }

    pub(crate) fn snapshot_bytes(&self) -> Result<Vec<u8>, RadioError> {
        let snapshot = RadioCoreSnapshot {
            version: STATE_VERSION.to_owned(),
            binding: self.binding.clone(),
            current_plan_fingerprint: self.current_plan_fingerprint.clone(),
            enabled: self.enabled,
            enforcement_healthy: self.enforcement_healthy,
            history_watermark: self.history_watermark.clone(),
            history_until: self.history_until.clone(),
            reconciliation_gap: self.reconciliation_gap,
            last_reconciled_at: self.last_reconciled_at.clone(),
            logical_messages: self
                .logical_messages
                .iter()
                .map(|(key, value)| LogicalMessageRecord {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect(),
            jobs: self.jobs.values().cloned().collect(),
            queue: self.queue.iter().cloned().collect(),
            active_turn: self.active_turn.clone(),
            thread_generation: self.thread_generation,
            thread_lifecycle: self.thread_lifecycle,
            last_thread_fork: self.last_thread_fork.clone(),
            next_driver_sequence: self.next_driver_sequence,
            pending_interactions: self
                .pending_interactions
                .iter()
                .map(|(correlation, value)| PendingInteractionRecord {
                    correlation: correlation.clone(),
                    value: value.clone(),
                })
                .collect(),
            pending_outbound: self.pending_outbound.values().cloned().collect(),
            native_settings_revision: self.native_settings_revision,
            pending_native_settings: self.pending_native_settings.clone(),
            has_completed_inputs: self.has_completed_inputs,
            confirmed_sequence: self.confirmed_sequence,
            conversation_messages: self.conversation_messages.clone(),
            async_question_cards: self.async_question_cards.clone(),
        };
        serde_json::to_vec(&snapshot)
            .map_err(|_| state_integrity("Radio state could not be serialized"))
    }

    pub(crate) fn restore(bytes: &[u8]) -> Result<Self, RadioError> {
        let snapshot: RadioCoreSnapshot = spacesuit_agent_session::decode_strict_json(bytes)
            .map_err(|_| state_integrity("Radio state is corrupt or unsupported"))?;
        if snapshot.version != STATE_VERSION {
            return Err(state_integrity("Radio state version is unsupported"));
        }
        if snapshot.reconciliation_gap && snapshot.last_reconciled_at.is_none() {
            return Err(state_integrity(
                "Radio reconciliation gap has no observation timestamp",
            ));
        }
        snapshot.binding.validate()?;

        let mut jobs = BTreeMap::new();
        for job in snapshot.jobs {
            if jobs.insert(job.job_id.clone(), job).is_some() {
                return Err(state_integrity("Radio state contains a duplicate job"));
            }
        }
        let queue_set: BTreeSet<_> = snapshot.queue.iter().cloned().collect();
        if snapshot.queue.len() > MAX_QUEUED_JOBS || queue_set.len() != snapshot.queue.len() {
            return Err(state_integrity("Radio state queue is invalid"));
        }
        for job_id in &snapshot.queue {
            if jobs
                .get(job_id)
                .is_none_or(|job| job.state != JobState::Queued)
            {
                return Err(state_integrity(
                    "Radio state queue references an invalid job",
                ));
            }
        }
        if jobs
            .values()
            .any(|job| job.state == JobState::Queued && !queue_set.contains(&job.job_id))
        {
            return Err(state_integrity("Radio state omits a queued job"));
        }

        let mut logical_messages = BTreeMap::new();
        for record in snapshot.logical_messages {
            if jobs
                .get(&record.value.job_id)
                .is_none_or(|job| job.message_id != record.key.message_id)
                || logical_messages.insert(record.key, record.value).is_some()
            {
                return Err(state_integrity(
                    "Radio logical-message index is inconsistent",
                ));
            }
        }

        if let Some(turn) = &snapshot.active_turn {
            if turn.turn_generation == 0
                || turn.radio_fence != snapshot.binding.radio_fence
                || turn.radio_job_id.as_ref().is_some_and(|job_id| {
                    jobs.get(job_id).is_none_or(|job| {
                        !matches!(job.state, JobState::Running | JobState::CancelRequested)
                    })
                })
            {
                return Err(state_integrity("Radio active-turn state is inconsistent"));
            }
        } else if jobs
            .values()
            .any(|job| matches!(job.state, JobState::Running | JobState::CancelRequested))
        {
            return Err(state_integrity("Radio state omits its active turn"));
        }

        if (snapshot.binding.codex_thread_ref.is_none() && snapshot.thread_generation != 0)
            || (snapshot.binding.codex_thread_ref.is_some() && snapshot.thread_generation == 0)
            || snapshot
                .active_turn
                .as_ref()
                .is_some_and(|turn| turn.turn_generation != snapshot.thread_generation)
        {
            return Err(state_integrity(
                "Radio Codex thread generation is inconsistent",
            ));
        }
        if snapshot.thread_lifecycle.is_terminal()
            && (snapshot.binding.codex_thread_ref.is_none() || snapshot.active_turn.is_some())
        {
            return Err(state_integrity(
                "Radio thread lifecycle is inconsistent with its binding",
            ));
        }
        if snapshot.last_thread_fork.as_ref().is_some_and(|fork| {
            fork.source_thread_ref == fork.fork_thread_ref
                || fork.fork_thread_generation != 1
                || snapshot.binding.codex_thread_ref.as_ref() != Some(&fork.source_thread_ref)
        }) {
            return Err(state_integrity(
                "Radio thread fork transition is inconsistent with its binding",
            ));
        }
        let assigned_sequences: BTreeSet<_> = jobs
            .values()
            .filter_map(|job| job.driver_sequence)
            .collect();
        if assigned_sequences.len()
            != jobs
                .values()
                .filter(|job| job.driver_sequence.is_some())
                .count()
            || u64::try_from(assigned_sequences.len())
                .ok()
                .is_none_or(|count| count > snapshot.next_driver_sequence)
            || jobs.values().any(|job| {
                job.command_id.is_some() != job.driver_sequence.is_some()
                    || job
                        .driver_sequence
                        .is_some_and(|sequence| sequence >= snapshot.next_driver_sequence)
            })
        {
            return Err(state_integrity(
                "Radio driver command sequence is inconsistent",
            ));
        }

        let active_interaction_target = snapshot.active_turn.as_ref().map(TargetedControl::from);
        let mut pending_interactions = BTreeMap::new();
        for record in snapshot.pending_interactions {
            if record.value.radio_fence != snapshot.binding.radio_fence
                || active_interaction_target
                    .as_ref()
                    .is_none_or(|active| !active.same_turn(&record.value.target))
                || (record.value.question_token.is_some()
                    && record.value.kind != PendingInteractionKind::RequestUserInput)
                || matches!(
                    record.value.kind,
                    PendingInteractionKind::InnerApproval
                        | PendingInteractionKind::RequestUserInput
                ) != record.value.driver_request_ref.is_some()
                || pending_interactions
                    .insert(record.correlation, record.value)
                    .is_some()
            {
                return Err(state_integrity(
                    "Radio pending-interaction state is inconsistent",
                ));
            }
        }
        if !pending_interactions.is_empty() && snapshot.active_turn.is_none() {
            return Err(state_integrity(
                "Radio pending interaction has no active turn",
            ));
        }

        let mut pending_outbound = BTreeMap::new();
        for pending in snapshot.pending_outbound {
            let identity_is_consistent = jobs.get(&pending.job_id).map_or_else(
                || is_observed_outbound_identity(&pending.job_id, &pending.command_id),
                |job| pending.command_id.is_none() || pending.command_id == job.command_id,
            );
            if !identity_is_consistent
                || pending_outbound
                    .insert(pending.presentation_id.clone(), pending)
                    .is_some()
            {
                return Err(state_integrity(
                    "Radio pending-outbound state is inconsistent",
                ));
            }
        }

        if let Some(stamp) = &snapshot.pending_native_settings {
            stamp.validate()?;
            if stamp.consumed_revision.checked_add(1) != Some(snapshot.native_settings_revision)
                || jobs.get(&stamp.job_id).is_none_or(|job| {
                    !matches!(
                        job.action_kind,
                        ActionKind::SetModel | ActionKind::SetEffort
                    ) || !matches!(job.state, JobState::Authorized | JobState::Dispatched)
                })
            {
                return Err(state_integrity(
                    "Settings admission is inconsistent with its job",
                ));
            }
        }

        let conversation_sequences: BTreeSet<_> = snapshot
            .conversation_messages
            .values()
            .map(|(_, sequence)| *sequence)
            .collect();
        if conversation_sequences.contains(&0)
            || conversation_sequences.len() != snapshot.conversation_messages.len()
        {
            return Err(state_integrity(
                "conversation delivery sequences are invalid",
            ));
        }
        Ok(Self {
            binding: snapshot.binding,
            current_plan_fingerprint: snapshot.current_plan_fingerprint,
            enabled: snapshot.enabled,
            enforcement_healthy: snapshot.enforcement_healthy,
            history_watermark: snapshot.history_watermark,
            history_until: snapshot.history_until,
            reconciliation_gap: snapshot.reconciliation_gap,
            last_reconciled_at: snapshot.last_reconciled_at,
            logical_messages,
            jobs,
            queue: snapshot.queue.into(),
            active_turn: snapshot.active_turn,
            thread_generation: snapshot.thread_generation,
            thread_lifecycle: snapshot.thread_lifecycle,
            last_thread_fork: snapshot.last_thread_fork,
            next_driver_sequence: snapshot.next_driver_sequence,
            pending_interactions,
            pending_outbound,
            native_settings_revision: snapshot.native_settings_revision,
            pending_native_settings: snapshot.pending_native_settings,
            has_completed_inputs: snapshot.has_completed_inputs,
            confirmed_sequence: snapshot.confirmed_sequence,
            conversation_messages: snapshot.conversation_messages,
            async_question_cards: snapshot.async_question_cards,
        })
    }

    #[must_use]
    pub(crate) fn conversation_message(&self, id: &RadioId) -> Option<&(Digest, u64)> {
        self.conversation_messages.get(id)
    }

    pub(crate) fn sparse_native_sequences(&self) -> impl Iterator<Item = u64> + '_ {
        self.conversation_messages.values().map(|(_, seq)| *seq)
    }

    pub(crate) fn next_conversation_sequence(&self) -> Result<u64, RadioError> {
        self.conversation_messages
            .values()
            .map(|(_, sequence)| *sequence)
            .max()
            .unwrap_or(0)
            .max(self.confirmed_sequence)
            .checked_add(1)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::Conflict,
                    false,
                    "conversation sequence exhausted",
                )
            })
    }

    pub(crate) fn record_conversation_message(
        &mut self,
        id: RadioId,
        digest: Digest,
        sequence: u64,
    ) -> Result<(), RadioError> {
        if sequence <= self.confirmed_sequence
            || self
                .conversation_messages
                .get(&id)
                .is_some_and(|prior| prior != &(digest.clone(), sequence))
            || self
                .conversation_messages
                .iter()
                .any(|(key, (_, saved))| key != &id && *saved == sequence)
        {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "native message identity or sequence changed",
            ));
        }
        self.conversation_messages.insert(id, (digest, sequence));
        Ok(())
    }

    pub(crate) fn confirm_range(
        &mut self,
        entries: &[(RadioId, Digest)],
    ) -> Result<(), RadioError> {
        for (id, digest) in entries {
            let (saved, sequence) = self
                .conversation_messages
                .remove(id)
                .ok_or_else(|| state_integrity("confirmed native part is missing"))?;
            if saved != *digest {
                return Err(state_integrity("confirmed native part changed"));
            }
            self.confirmed_sequence = self.confirmed_sequence.max(sequence);
        }
        Ok(())
    }

    pub(crate) fn has_completed_inputs(&self) -> bool {
        self.has_completed_inputs
    }

    pub(crate) fn input_compaction_due(&self) -> bool {
        self.logical_messages.len() >= 128
    }

    pub(crate) fn take_completed_inputs(
        &mut self,
        protected: &BTreeSet<RadioId>,
    ) -> Vec<CompletedInput> {
        let mut receipts = Vec::new();
        self.logical_messages.retain(|_, record| {
            let Some(job) = self.jobs.get(&record.job_id) else {
                return true;
            };
            if !job.state.is_terminal()
                || protected.contains(&job.job_id)
                || self
                    .active_turn
                    .as_ref()
                    .and_then(|t| t.radio_job_id.as_ref())
                    == Some(&job.job_id)
                || self
                    .pending_outbound
                    .values()
                    .any(|pending| pending.job_id == job.job_id)
                || self
                    .pending_native_settings
                    .as_ref()
                    .is_some_and(|s| s.job_id == job.job_id)
                || job.control_target.as_ref().is_some_and(|target| {
                    self.active_turn
                        .as_ref()
                        .is_some_and(|active| target.turn_ref == active.turn_ref)
                })
            {
                return true;
            }
            let job = self
                .jobs
                .remove(&record.job_id)
                .expect("selected settled job");
            receipts.push(CompletedInput {
                job: job.job_id,
                message: job.message_id,
                command: job.command_id,
                kind: job.action_kind,
                outcome: job.state,
                digest: record.content_digest.clone(),
            });
            false
        });
        self.has_completed_inputs |= !receipts.is_empty();
        receipts
    }

    #[cfg(test)]
    pub(crate) fn jobs_for_test(&self) -> impl Iterator<Item = &RadioJob> {
        self.jobs.values()
    }

    pub fn job(&self, job_id: &RadioId) -> Option<&RadioJob> {
        self.jobs.get(job_id)
    }

    pub fn job_by_command_id(&self, command_id: &RadioId) -> Option<&RadioJob> {
        self.jobs
            .values()
            .find(|job| job.command_id.as_ref() == Some(command_id))
    }

    pub fn queued_job_ids(&self) -> impl Iterator<Item = &RadioId> {
        self.queue.iter()
    }

    pub(crate) fn undispatched_jobs(&self) -> impl Iterator<Item = &RadioJob> {
        self.jobs.values().filter(|job| {
            matches!(
                job.state,
                JobState::AttachmentPending | JobState::Authorized | JobState::Queued
            )
        })
    }

    pub fn next_authorized_driver_job_id(&self) -> Option<&RadioId> {
        self.next_authorized_driver_job(|_| true)
    }

    pub fn next_authorized_status_job_id(&self) -> Option<&RadioId> {
        self.next_authorized_driver_job(|job| job.action_kind == ActionKind::Status)
    }

    pub(crate) fn next_authorized_driver_job(
        &self,
        eligible: impl Fn(&RadioJob) -> bool,
    ) -> Option<&RadioId> {
        self.jobs
            .values()
            .filter(|job| job.state == JobState::Authorized && eligible(job))
            .min_by(|left, right| {
                (left.provider_timestamp.instant(), &left.message_id)
                    .cmp(&(right.provider_timestamp.instant(), &right.message_id))
            })
            .map(|job| &job.job_id)
    }

    #[must_use]
    pub const fn binding(&self) -> &RadioBinding {
        &self.binding
    }

    #[must_use]
    pub const fn active_turn(&self) -> Option<&ActiveTurn> {
        self.active_turn.as_ref()
    }

    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.enabled
    }

    #[must_use]
    pub const fn enforcement_healthy(&self) -> bool {
        self.enforcement_healthy
    }

    #[must_use]
    pub const fn history_watermark(&self) -> Option<&ProviderWatermark> {
        self.history_watermark.as_ref()
    }

    #[must_use]
    pub const fn reconciliation_gap(&self) -> bool {
        self.reconciliation_gap
    }

    #[must_use]
    pub const fn last_reconciled_at(&self) -> Option<&RadioTimestamp> {
        self.last_reconciled_at.as_ref()
    }

    #[must_use]
    pub fn workload_admission_open(&self) -> bool {
        self.enabled && self.enforcement_healthy && !self.reconciliation_gap
    }

    #[must_use]
    pub const fn thread_generation(&self) -> u64 {
        self.thread_generation
    }

    #[must_use]
    pub const fn thread_lifecycle(&self) -> ThreadLifecycle {
        self.thread_lifecycle
    }

    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn last_thread_fork(&self) -> Option<(&OpaqueRef, &OpaqueRef)> {
        self.last_thread_fork
            .as_ref()
            .map(|fork| (&fork.source_thread_ref, &fork.fork_thread_ref))
    }

    #[cfg(any(unix, test))]
    pub(crate) fn last_thread_fork_generation(&self) -> Option<u64> {
        self.last_thread_fork
            .as_ref()
            .map(|fork| fork.fork_thread_generation)
    }

    pub fn pending_outbound(&self) -> impl Iterator<Item = &PendingOutbound> {
        self.pending_outbound.values()
    }

    pub fn pending_outbound_by_id(&self, presentation_id: &RadioId) -> Option<&PendingOutbound> {
        self.pending_outbound.get(presentation_id)
    }
}

fn binding_error(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Binding, false, message)
}

fn state_integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

fn settings_authority_error() -> RadioError {
    RadioError::new(
        RadioErrorCode::Authority,
        false,
        "Settings interaction is stale unauthorized or another selection is pending",
    )
}

fn is_observed_outbound_identity(job_id: &RadioId, command_id: &Option<RadioId>) -> bool {
    command_id.as_ref().is_some_and(|command_id| {
        command_id == job_id && job_id.as_str().starts_with("observation:")
    })
}

#[cfg(test)]
mod tests {
    use spacesuit_core::configuration::Digest;

    use super::{
        ActiveTurn, AuthorizedAction, IngestDisposition, JobState, LocalBindingTarget,
        RadioBinding, RadioCore, ThreadLifecycle,
    };
    use crate::{
        ActionSource, ApprovalDecision, BoundedText, InboundAction, OpaqueRef,
        ProviderAttachmentIntent, ProviderAttachmentMetadata, ProviderConversation,
        ProviderIdentity, ProviderInboundEnvelope, RadioErrorCode, RadioFence, RadioId,
        RadioTimestamp, RemotePrincipal, TurnTarget,
    };

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn provider() -> ProviderIdentity {
        ProviderIdentity::slack(id("install-1"), id("team-1"), id("app-1"))
    }

    #[test]
    fn unused_reservation_cannot_discard_even_queued_first_input() {
        let mut core = RadioCore::new(binding());
        assert!(core.is_unused_reservation());
        core.ingest(envelope(
            "first-job",
            "first-message",
            "2026-08-23T18:00:00Z",
            message("first input"),
        ))
        .unwrap();
        assert!(!core.is_unused_reservation());
        assert!(core.is_quiescent_for_environment_restart());
        let restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert!(!restored.is_unused_reservation());
        let mut attached = binding();
        attached.codex_thread_ref = Some(OpaqueRef::new("existing-thread-0001").unwrap());
        assert!(!RadioCore::new(attached).is_unused_reservation());
    }

    fn binding() -> RadioBinding {
        RadioBinding::new(
            id("binding-1"),
            provider(),
            id("owner-1"),
            id("channel-1"),
            id("root-1"),
            LocalBindingTarget {
                project_id: id("project-1"),
                environment_id: id("environment-1"),
                environment_generation: 1,
                stable_app_server_id: id("app-server-1"),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan-1"),
                driver_compatibility_key: Digest::of_text("driver-1"),
            },
            None,
            RadioFence::new(1).unwrap(),
        )
        .unwrap()
    }

    fn envelope(
        job: &str,
        message: &str,
        timestamp: &str,
        action: InboundAction,
    ) -> ProviderInboundEnvelope {
        let provider = provider();
        let source = match &action {
            InboundAction::Message { .. } => ActionSource::OrdinaryMessage,
            InboundAction::Steer {
                interaction_correlation_ref: Some(_),
                ..
            }
            | InboundAction::Interrupt {
                interaction_correlation_ref: Some(_),
            }
            | InboundAction::InnerApprovalResponse { .. }
            | InboundAction::RequestUserInputResponse { .. } => {
                ActionSource::HubAuthoredInteraction
            }
            _ => ActionSource::TextCommand,
        };
        ProviderInboundEnvelope::new(
            id(job),
            id(&format!("delivery-{message}")),
            id(message),
            id(&format!("correlation-{message}")),
            RadioTimestamp::new(timestamp).unwrap(),
            RadioTimestamp::new(timestamp).unwrap(),
            RemotePrincipal::owner(provider.clone(), id("owner-1")),
            ProviderConversation::private(provider, id("channel-1"), id("root-1")),
            source,
            action,
            Digest::of_text(message),
        )
        .unwrap()
    }

    fn message(text: &str) -> InboundAction {
        InboundAction::message(Some(BoundedText::new(text).unwrap()), vec![]).unwrap()
    }

    fn native_settings_input(
        suffix: &str,
        revision: u64,
    ) -> (ProviderInboundEnvelope, super::PendingNativeSettings) {
        let mut input = envelope(
            suffix,
            suffix,
            "2026-08-23T18:00:00Z",
            InboundAction::SetModel {
                model_id: id("model-1"),
            },
        );
        input.action_source = ActionSource::HubAuthoredInteraction;
        let token =
            crate::mission_control_correlation::MissionControlCorrelationKey::from_bytes([9; 32])
                .issue(
                    crate::mission_control_correlation::MissionControlCorrelationPurpose::Settings,
                    crate::mission_control_correlation::MissionControlStaticAction::SetModel,
                    b"test-settings-authority",
                    &input.received_at,
                )
                .unwrap();
        let stamp = super::PendingNativeSettings {
            job_id: input.job_id.clone(),
            consumed_revision: revision,
            native_token: token,
            authority_digest: Digest::of_text("test-settings-authority"),
        };
        input.interaction_correlation_ref =
            Some(OpaqueRef::new(stamp.native_token.as_str()).unwrap());
        (input, stamp)
    }

    // TC-ACC-RADIO-003 / TC-SEC-RADIO-004: exact native event consumption survives restart.
    #[test]
    fn native_settings_consumption_serializes_mutations_and_preserves_duplicates() {
        let mut attached = binding();
        attached.codex_thread_ref = Some(OpaqueRef::new("codex-thread-reference-0001").unwrap());
        let mut core = RadioCore::new(attached);
        let (input, stamp) = native_settings_input("settings-one", 0);
        assert_eq!(
            core.ingest(input.clone()).unwrap_err().code,
            RadioErrorCode::Authority
        );
        assert!(core.jobs.is_empty());
        assert!(matches!(
            core.ingest_with_settings(input.clone(), Some(stamp.clone()))
                .unwrap(),
            IngestDisposition::Accepted { .. }
        ));
        assert_eq!(core.native_settings_revision(), 1);
        assert!(core.has_unsettled_settings());
        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert!(
            restored
                .native_settings_duplicate(
                    &provider(),
                    &id("owner-1"),
                    &input.job_id,
                    &input.message_id,
                    &input.content_digest
                )
                .unwrap()
        );
        assert!(matches!(
            restored
                .ingest_with_settings(input.clone(), Some(stamp))
                .unwrap(),
            IngestDisposition::Duplicate { .. }
        ));
        let (second, second_stamp) = native_settings_input("settings-two", 1);
        assert!(
            restored
                .ingest_with_settings(second.clone(), Some(second_stamp.clone()))
                .is_err()
        );
        let text = envelope(
            "typed-setting",
            "typed-setting",
            "2026-08-23T18:00:01Z",
            InboundAction::SetEffort { effort: id("high") },
        );
        assert!(matches!(
            restored.ingest(text).unwrap(),
            IngestDisposition::Rejected { .. }
        ));
        restored
            .assign_driver_command(&input.job_id, id("settings-command"))
            .unwrap();
        restored
            .complete_driver_command(&input.job_id, true)
            .unwrap();
        assert!(restored.pending_native_settings().is_none());
        assert!(!restored.has_unsettled_settings());
        assert_eq!(restored.native_settings_revision(), 1);
        assert!(
            restored
                .native_settings_duplicate(
                    &provider(),
                    &id("owner-1"),
                    &input.job_id,
                    &input.message_id,
                    &input.content_digest
                )
                .unwrap()
        );
        assert_eq!(
            restored
                .native_settings_duplicate(
                    &provider(),
                    &id("owner-1"),
                    &input.job_id,
                    &input.message_id,
                    &Digest::of_text("changed")
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert!(
            restored
                .native_settings_duplicate(
                    &provider(),
                    &id("other-owner"),
                    &input.job_id,
                    &input.message_id,
                    &input.content_digest
                )
                .is_err()
        );
        restored
            .ingest(envelope(
                "typed-after",
                "typed-after",
                "2026-08-23T18:00:02Z",
                InboundAction::SetEffort { effort: id("high") },
            ))
            .unwrap();
        assert!(
            restored
                .ingest_with_settings(second, Some(second_stamp))
                .is_err()
        );
    }

    #[test]
    fn native_settings_restart_preserves_consumption() {
        let mut attached = binding();
        attached.codex_thread_ref = Some(OpaqueRef::new("codex-thread-reference-0001").unwrap());
        let core = RadioCore::new(attached);
        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(restored.native_settings_revision(), 0);
        let (input, stamp) = native_settings_input("settings-one", 0);
        restored
            .ingest_with_settings(input.clone(), Some(stamp))
            .unwrap();
        let mut inconsistent: serde_json::Value =
            serde_json::from_slice(&restored.snapshot_bytes().unwrap()).unwrap();
        inconsistent["nativeSettingsRevision"] = serde_json::json!(9);
        assert!(RadioCore::restore(&serde_json::to_vec(&inconsistent).unwrap()).is_err());
        restored
            .assign_driver_command(&input.job_id, id("settings-command"))
            .unwrap();
        assert_eq!(
            restored
                .interrupt_uncertain_work_after_app_server_restart()
                .unwrap(),
            [input.job_id]
        );
        assert!(restored.pending_native_settings().is_none());
        assert_eq!(
            RadioCore::restore(&restored.snapshot_bytes().unwrap())
                .unwrap()
                .native_settings_revision(),
            1
        );
        restored.native_settings_revision = u64::MAX;
        let (input, stamp) = native_settings_input("settings-overflow", u64::MAX);
        assert!(restored.ingest_with_settings(input, Some(stamp)).is_err());
        assert_eq!(restored.native_settings_revision(), u64::MAX);
    }

    fn attachment_intent() -> ProviderAttachmentIntent {
        let provider = provider();
        ProviderAttachmentIntent::new(
            id("job-attachment"),
            id("delivery-attachment"),
            id("message-attachment"),
            id("correlation-attachment"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            RemotePrincipal::owner(provider.clone(), id("owner-1")),
            ProviderConversation::private(provider, id("channel-1"), id("root-1")),
            ActionSource::OrdinaryMessage,
            Some(BoundedText::new("inspect the attachment").unwrap()),
            vec![
                ProviderAttachmentMetadata::new(id("provider-file-1"), 1, "attachment-1").unwrap(),
            ],
            Digest::of_text("attachment-intent"),
            b"private-provider-reference".to_vec(),
        )
        .unwrap()
    }

    #[test]
    fn ordinary_messages_need_no_codex_thread_and_queue_in_provider_order() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-2",
            "message-2",
            "2026-08-23T18:00:02Z",
            message("second"),
        ))
        .unwrap();
        core.ingest(envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:01Z",
            message("first"),
        ))
        .unwrap();
        assert_eq!(
            core.queued_job_ids()
                .map(RadioId::as_str)
                .collect::<Vec<_>>(),
            ["job-1", "job-2"]
        );
    }

    #[test]
    fn duplicate_delivery_is_idempotent_but_changed_content_conflicts() {
        let mut core = RadioCore::new(binding());
        let first = envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("same"),
        );
        let duplicate = first.clone();
        assert!(matches!(
            core.ingest(first).unwrap(),
            IngestDisposition::Accepted { .. }
        ));
        assert_eq!(
            core.ingest(duplicate).unwrap(),
            IngestDisposition::Duplicate {
                job_id: id("job-1")
            }
        );

        let mut conflict = envelope(
            "job-2",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("different"),
        );
        conflict.content_digest = Digest::of_text("different-content");
        assert_eq!(
            core.ingest(conflict).unwrap_err().code,
            RadioErrorCode::Conflict
        );

        let reused_job = envelope(
            "job-1",
            "message-2",
            "2026-08-23T18:00:01Z",
            message("another"),
        );
        assert_eq!(
            core.ingest(reused_job).unwrap_err().code,
            RadioErrorCode::Conflict
        );
    }

    #[test]
    fn controls_resolve_only_the_controller_owned_active_turn() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("run"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-1")));
        assert_eq!(
            core.assign_driver_command(&id("job-1"), id("command-1"))
                .unwrap(),
            0
        );
        core.register_driver_turn(
            OpaqueRef::new("thread-reference-0001").unwrap(),
            ActiveTurn {
                radio_job_id: Some(id("job-1")),
                turn_ref: OpaqueRef::new("turn-reference-0001").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let steer_correlation = OpaqueRef::new("steer-correlation-0001").unwrap();
        let interrupt_correlation = OpaqueRef::new("interrupt-correlation-0001").unwrap();
        core.register_pending_active_turn_controls(
            steer_correlation.clone(),
            interrupt_correlation.clone(),
            RadioTimestamp::new("2026-08-23T18:00:10Z").unwrap(),
        )
        .unwrap();
        let before_validation = core.snapshot_bytes().unwrap();
        assert_eq!(
            core.pending_steer_interaction_correlation(
                &RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap()
            ),
            Some(steer_correlation.clone())
        );
        assert_eq!(
            core.pending_interrupt_interaction_correlation(
                &RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap()
            ),
            Some(interrupt_correlation.clone())
        );
        assert!(!core.authorizes_pending_interrupt_interaction(
            &steer_correlation,
            &RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
        ));
        assert_eq!(core.snapshot_bytes().unwrap(), before_validation);
        let interactive = core
            .ingest(envelope(
                "job-interactive",
                "message-interactive",
                "2026-08-23T18:00:01Z",
                InboundAction::interactive_interrupt(interrupt_correlation.clone()),
            ))
            .unwrap();
        assert!(matches!(
            interactive,
            IngestDisposition::Accepted {
                action: AuthorizedAction::Interrupt(_),
                ..
            }
        ));
        assert!(
            core.pending_interrupt_interaction_correlation(
                &RadioTimestamp::new("2026-08-23T18:00:02Z").unwrap()
            )
            .is_none()
        );
        assert!(matches!(
            core.ingest(envelope(
                "job-replay",
                "message-replay",
                "2026-08-23T18:00:02Z",
                InboundAction::interactive_interrupt(interrupt_correlation),
            ))
            .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::Authority
        ));

        let expired_steer = OpaqueRef::new("expired-steer-correlation-0001").unwrap();
        core.register_pending_active_turn_controls(
            expired_steer.clone(),
            OpaqueRef::new("expired-interrupt-correlation-0001").unwrap(),
            RadioTimestamp::new("2026-08-23T18:00:03Z").unwrap(),
        )
        .unwrap();
        assert!(!core.authorizes_pending_steer_interaction(
            &expired_steer,
            &RadioTimestamp::new("2026-08-23T18:00:03Z").unwrap(),
        ));
        assert!(matches!(
            core.ingest(envelope(
                "job-expired",
                "message-expired",
                "2026-08-23T18:00:03Z",
                InboundAction::interactive_steer(
                    BoundedText::new("new direction").unwrap(),
                    expired_steer.clone(),
                ),
            ))
            .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::Expired
        ));
        assert!(core.pending_interactions.contains_key(&expired_steer));

        let disposition = core
            .ingest(envelope(
                "job-control",
                "message-control",
                "2026-08-23T18:00:01Z",
                InboundAction::interrupt(),
            ))
            .unwrap();
        assert!(matches!(
            disposition,
            IngestDisposition::Accepted {
                action: AuthorizedAction::Interrupt(_),
                ..
            }
        ));
        core.finish_active_turn(JobState::Interrupted).unwrap();
    }

    #[test]
    fn observed_turn_authorizes_exact_client_neutral_steer_and_interrupt() {
        let mut core = RadioCore::new(binding());
        let thread_ref = OpaqueRef::new("thread-reference-observed-0001").unwrap();
        let observed = ActiveTurn {
            radio_job_id: None,
            turn_ref: OpaqueRef::new("turn-reference-observed-0001").unwrap(),
            turn_generation: 1,
            app_server_process_generation: 1,
            radio_fence: RadioFence::new(1).unwrap(),
        };

        assert!(
            core.register_observed_turn(thread_ref, observed.clone())
                .unwrap()
        );
        assert_eq!(core.active_turn(), Some(&observed));

        let steer = core
            .ingest(envelope(
                "job-observed-steer",
                "message-observed-steer",
                "2026-08-23T18:00:01Z",
                InboundAction::steer(BoundedText::new("change direction").unwrap()),
            ))
            .unwrap();
        let interrupt = core
            .ingest(envelope(
                "job-observed-interrupt",
                "message-observed-interrupt",
                "2026-08-23T18:00:02Z",
                InboundAction::interrupt(),
            ))
            .unwrap();

        for disposition in [steer, interrupt] {
            let target = match disposition {
                IngestDisposition::Accepted {
                    action: AuthorizedAction::Steer(target) | AuthorizedAction::Interrupt(target),
                    ..
                } => target,
                other => panic!("expected an exact active-turn control, got {other:?}"),
            };
            assert_eq!(target.radio_job_id, None);
            assert_eq!(target.turn_ref, observed.turn_ref);
            assert_eq!(target.turn_generation, observed.turn_generation);
            assert_eq!(
                target.app_server_process_generation,
                observed.app_server_process_generation
            );
            assert_eq!(target.radio_fence, observed.radio_fence);
        }
    }

    #[test]
    fn cancel_remains_scoped_to_radio_jobs_during_an_observed_turn() {
        let mut core = RadioCore::new(binding());
        let observed = ActiveTurn {
            radio_job_id: None,
            turn_ref: OpaqueRef::new("turn-reference-observed-cancel-0001").unwrap(),
            turn_generation: 1,
            app_server_process_generation: 1,
            radio_fence: RadioFence::new(1).unwrap(),
        };
        core.register_observed_turn(
            OpaqueRef::new("thread-reference-observed-cancel-0001").unwrap(),
            observed.clone(),
        )
        .unwrap();

        assert!(matches!(
            core.ingest(envelope(
                "job-cancel-observed",
                "message-cancel-observed",
                "2026-08-23T18:00:01Z",
                InboundAction::cancel(id("not-a-radio-job")),
            ))
            .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::UnknownJob
        ));
        assert_eq!(core.active_turn(), Some(&observed));
    }

    #[test]
    fn adopting_an_observed_turn_does_not_advance_thread_generation_twice() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-adopt-observed",
            "message-adopt-observed",
            "2026-08-23T18:00:00Z",
            message("continue the observed turn"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-adopt-observed")));
        core.assign_driver_command(&id("job-adopt-observed"), id("command-adopt-observed"))
            .unwrap();

        let thread_ref = OpaqueRef::new("thread-reference-adopt-observed-0001").unwrap();
        let turn_ref = OpaqueRef::new("turn-reference-adopt-observed-0001").unwrap();
        core.register_observed_turn(
            thread_ref.clone(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: turn_ref.clone(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        assert_eq!(core.thread_generation(), 1);

        core.register_driver_turn(
            thread_ref,
            ActiveTurn {
                radio_job_id: Some(id("job-adopt-observed")),
                turn_ref,
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();

        assert_eq!(core.thread_generation(), 1);
        assert_eq!(
            core.active_turn()
                .and_then(|turn| turn.radio_job_id.as_ref()),
            Some(&id("job-adopt-observed"))
        );
        assert_eq!(
            core.job(&id("job-adopt-observed")).unwrap().state,
            JobState::Running
        );
    }

    #[test]
    fn adopting_an_observed_turn_retargets_pending_interactions_and_restores() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-adopt-pending",
            "message-adopt-pending",
            "2026-08-23T18:00:00Z",
            message("continue the observed turn"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-adopt-pending")));
        core.assign_driver_command(&id("job-adopt-pending"), id("command-adopt-pending"))
            .unwrap();
        let thread_ref = OpaqueRef::new("thread-reference-adopt-pending-0001").unwrap();
        let turn_ref = OpaqueRef::new("turn-reference-adopt-pending-0001").unwrap();
        core.register_observed_turn(
            thread_ref.clone(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: turn_ref.clone(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let correlation = OpaqueRef::new("approval-correlation-adopt-pending").unwrap();
        let request_ref = OpaqueRef::new("approval-request-adopt-pending").unwrap();
        core.register_pending_inner_approval(
            correlation.clone(),
            request_ref.clone(),
            RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
        )
        .unwrap();

        core.register_driver_turn(
            thread_ref,
            ActiveTurn {
                radio_job_id: Some(id("job-adopt-pending")),
                turn_ref,
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        let disposition = restored
            .ingest(envelope(
                "job-adopted-approval-response",
                "message-adopted-approval-response",
                "2026-08-23T18:00:01Z",
                InboundAction::InnerApprovalResponse {
                    interaction_correlation_ref: correlation,
                    decision: ApprovalDecision::ApproveWithinFrozenPlan,
                },
            ))
            .unwrap();
        assert!(matches!(
            disposition,
            IngestDisposition::Accepted {
                action: AuthorizedAction::InnerApprovalResponse { target, request_ref: observed },
                ..
            } if target.radio_job_id == Some(id("job-adopt-pending"))
                && observed == request_ref
        ));
    }

    fn home_pending_core() -> (RadioCore, OpaqueRef, OpaqueRef, RadioTimestamp) {
        let mut core = RadioCore::new(binding());
        core.register_observed_turn(
            OpaqueRef::new("home-authority-thread").unwrap(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: OpaqueRef::new("home-authority-turn").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let approval = OpaqueRef::new("home-authority-approval").unwrap();
        let request = OpaqueRef::new("home-authority-request").unwrap();
        core.register_pending_inner_approval(
            approval.clone(),
            request.clone(),
            RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
        )
        .unwrap();
        (
            core,
            approval,
            request,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
    }

    /// TC-ACC-RADIO-003: Home queries do not consume, renew, or choose another request.
    #[test]
    fn home_pending_authority_queries_preserve_exact_requests_and_existing_consumption() {
        use super::PendingOwnerRequestKind::{Approval, Question};
        let (mut core, approval, request, observed_at) = home_pending_core();
        let question = OpaqueRef::new("home-authority-question").unwrap();
        let question_request = OpaqueRef::new("home-authority-question-request").unwrap();
        core.register_pending_request_user_input(
            question.clone(),
            question_request.clone(),
            true,
            RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
        )
        .unwrap();
        core.register_pending_active_turn_controls(
            OpaqueRef::new("home-authority-steer").unwrap(),
            OpaqueRef::new("home-authority-interrupt").unwrap(),
            RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
        )
        .unwrap();
        let before = core.snapshot_bytes().unwrap();
        for _ in 0..2 {
            let requests = core
                .pending_owner_interactions(&observed_at)
                .collect::<Vec<_>>();
            assert_eq!(requests.len(), 2);
            assert!(
                requests
                    .iter()
                    .any(|pending| pending.correlation == approval
                        && pending.request_ref == request
                        && pending.kind == Approval)
            );
            assert!(
                requests
                    .iter()
                    .any(|pending| pending.correlation == question
                        && pending.request_ref == question_request
                        && pending.kind == Question)
            );
            assert!(
                core.authorized_pending_owner_interaction(&approval, Question, &observed_at)
                    .is_none()
            );
            assert!(
                core.authorized_pending_owner_interaction(
                    &OpaqueRef::new("home-unknown-correlation").unwrap(),
                    Approval,
                    &observed_at
                )
                .is_none()
            );
        }
        assert_eq!(core.snapshot_bytes().unwrap(), before);
        let action = core
            .ingest(envelope(
                "home-answer-job",
                "home-answer-message",
                "2026-08-23T18:00:00Z",
                InboundAction::InnerApprovalResponse {
                    interaction_correlation_ref: approval.clone(),
                    decision: ApprovalDecision::Deny,
                },
            ))
            .unwrap();
        assert!(matches!(action, IngestDisposition::Accepted {
            action: AuthorizedAction::InnerApprovalResponse { request_ref, .. }, ..
        } if request_ref == request));
        assert!(
            core.authorized_pending_owner_interaction(&approval, Approval, &observed_at)
                .is_none()
        );
        assert!(
            core.authorized_pending_owner_interaction(&question, Question, &observed_at)
                .is_some()
        );
    }

    /// TC-ACC-RADIO-003: every existing current-authority fence applies at read time.
    #[test]
    fn home_pending_authority_rejects_unhealthy_expired_and_cross_target_controls() {
        use super::PendingOwnerRequestKind::Approval;
        let (core, approval, _, observed_at) = home_pending_core();
        let original = core.snapshot_bytes().unwrap();
        let mutations: &[fn(&mut RadioCore)] = &[
            |core| core.enabled = false,
            |core| core.enforcement_healthy = false,
            |core| core.reconciliation_gap = true,
            |core| core.binding.radio_fence = RadioFence::new(2).unwrap(),
            |core| core.active_turn = None,
            |core| core.active_turn.as_mut().unwrap().turn_generation = 2,
            |core| {
                core.active_turn.as_mut().unwrap().turn_ref =
                    OpaqueRef::new("another-home-turn").unwrap()
            },
            |core| {
                core.pending_interactions
                    .values_mut()
                    .next()
                    .unwrap()
                    .driver_request_ref = None
            },
            |core| {
                core.pending_interactions
                    .values_mut()
                    .next()
                    .unwrap()
                    .radio_fence = RadioFence::new(2).unwrap()
            },
            |core| {
                core.pending_interactions
                    .values_mut()
                    .next()
                    .unwrap()
                    .target
                    .turn_generation = 2
            },
            |core| {
                core.pending_interactions
                    .values_mut()
                    .next()
                    .unwrap()
                    .expires_at = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap()
            },
        ];
        for (index, mutate) in mutations.iter().enumerate() {
            let mut changed = RadioCore::restore(&original).unwrap();
            mutate(&mut changed);
            assert!(
                changed
                    .authorized_pending_owner_interaction(&approval, Approval, &observed_at)
                    .is_none(),
                "mutation {index}"
            );
            assert_eq!(
                changed.pending_owner_interactions(&observed_at).count(),
                0,
                "mutation {index}"
            );
            assert_eq!(changed.pending_interactions.len(), 1);
        }
    }

    #[test]
    fn pending_approval_survives_different_cached_runtime_and_plan_observations() {
        for process in [1, 5] {
            let (mut core, approval, _, at) = home_pending_core();
            core.binding.target.environment_generation = process;
            core.binding.target.app_server_process_generation = process;
            core.current_plan_fingerprint = Digest::of_text("current-plan");
            core.binding.target.plan_fingerprint = Digest::of_text("cached-plan");
            let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
            assert!(
                restored
                    .authorized_pending_owner_interaction(
                        &approval,
                        super::PendingOwnerRequestKind::Approval,
                        &at,
                    )
                    .is_some()
            );
            assert!(matches!(
                restored
                    .ingest(envelope(
                        "answer",
                        "answer-message",
                        at.as_str(),
                        InboundAction::InnerApprovalResponse {
                            interaction_correlation_ref: approval,
                            decision: ApprovalDecision::Deny,
                        },
                    ))
                    .unwrap(),
                IngestDisposition::Accepted { .. }
            ));
        }
    }

    #[cfg(unix)]
    #[test]
    fn expired_question_forms_reopen_and_first_slack_submission_consumes_only_its_question() {
        use super::PendingInteractionKind::RequestUserInput;
        use super::PendingOwnerRequestKind::Question;
        let (mut core, _, _, before) = home_pending_core();
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        let later = RadioTimestamp::new("2026-08-25T18:00:00Z").unwrap();
        let token = |label: &str| OpaqueRef::new(format!("question-token-{label}")).unwrap();
        let locator = token("launcher");
        let request = token("request");
        let sibling = token("other-launcher");
        core.register_question_launcher(locator.clone(), request.clone(), true, before.clone())
            .unwrap();
        core.register_question_launcher(
            sibling.clone(),
            token("other-request"),
            true,
            before.clone(),
        )
        .unwrap();
        let old = token("expired-form");
        core.register_question_submission(old.clone(), request.clone(), expired.clone(), &before)
            .unwrap();
        assert!(
            core.consume_interaction(&old, RequestUserInput, &expired)
                .is_err()
        );
        assert!(
            core.consume_interaction(&locator, RequestUserInput, &before)
                .is_err()
        );
        let mut core = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(
            core.owner_request_launcher(&locator, Question, &expired)
                .unwrap()
                .request_ref,
            request
        );
        let first = token("fresh-form-one");
        let second = token("fresh-form-two");
        for permit in [&first, &second] {
            core.register_question_submission(
                permit.clone(),
                request.clone(),
                later.clone(),
                &expired,
            )
            .unwrap();
        }
        core.consume_interaction(&first, RequestUserInput, &expired)
            .unwrap();
        assert!(
            core.consume_interaction(&second, RequestUserInput, &expired)
                .is_err()
        );
        assert!(
            core.owner_request_launcher(&locator, Question, &expired)
                .is_none()
        );
        assert!(
            core.owner_request_launcher(&sibling, Question, &expired)
                .is_some()
        );
    }

    /// TC-ACC-RADIO-003: correlation expiry and baseline replay retain distinct lifetimes.
    #[test]
    fn home_pending_authority_expiry_resolution_and_supported_fresh_correlation_remain_distinct() {
        use super::PendingOwnerRequestKind::{Approval, Question};
        let (mut core, expired, request, _) = home_pending_core();
        let observed_at = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        assert!(
            core.authorized_pending_owner_interaction(&expired, Approval, &observed_at)
                .is_none()
        );
        assert_eq!(core.pending_owner_requests().approvals, 1);
        let fresh = OpaqueRef::new("home-replayed-current-correlation").unwrap();
        core.register_pending_inner_approval(
            fresh.clone(),
            request.clone(),
            RadioTimestamp::new("2026-08-25T18:00:00Z").unwrap(),
        )
        .unwrap();
        let both_current = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap();
        let before = core.snapshot_bytes().unwrap();
        for at in [&both_current, &observed_at] {
            assert_eq!(core.pending_owner_requests().approvals, 1);
            let projected = core.pending_owner_interactions(at).collect::<Vec<_>>();
            assert_eq!(projected.len(), 1);
            assert_eq!(projected[0].request_ref, request);
            assert!(
                core.authorized_pending_owner_interaction(&projected[0].correlation, Approval, at)
                    .is_some()
            );
        }
        assert!(
            core.authorized_pending_owner_interaction(&expired, Approval, &both_current)
                .is_some()
        );
        assert!(
            core.authorized_pending_owner_interaction(&fresh, Approval, &both_current)
                .is_some()
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before);
        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert!(
            restored
                .authorized_pending_owner_interaction(&fresh, Approval, &observed_at)
                .is_some()
        );
        assert!(
            restored
                .authorized_pending_owner_interaction(&expired, Approval, &observed_at)
                .is_none()
        );
        assert_eq!(restored.pending_owner_interactions(&observed_at).count(), 1);
        assert_eq!(restored.pending_owner_requests().approvals, 1);
        assert_eq!(
            restored
                .pending_owner_interactions(&observed_at)
                .next()
                .unwrap()
                .correlation,
            fresh
        );
        assert_eq!(restored.invalidate_resolved_server_request(&request), 2);
        assert_eq!(restored.pending_owner_interactions(&observed_at).count(), 0);
        assert_eq!(restored.pending_owner_requests().approvals, 0);
        let unqualified = OpaqueRef::new("home-unqualified-question").unwrap();
        assert!(
            restored
                .register_pending_request_user_input(
                    unqualified.clone(),
                    request,
                    false,
                    RadioTimestamp::new("2026-08-25T18:00:00Z").unwrap()
                )
                .is_err()
        );
        assert!(
            restored
                .authorized_pending_owner_interaction(&unqualified, Question, &observed_at)
                .is_none()
        );
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: attention follows unresolved requests.
    #[test]
    fn pending_attention_survives_observation_changes_but_clears_on_resolution() {
        let mut core = RadioCore::new(binding());
        core.register_observed_turn(
            OpaqueRef::new("attention-thread").unwrap(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: OpaqueRef::new("attention-turn-reference").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let expired = RadioTimestamp::new("2026-08-23T17:00:00Z").unwrap();
        core.register_pending_active_turn_controls(
            OpaqueRef::new("attention-steer-control").unwrap(),
            OpaqueRef::new("attention-interrupt").unwrap(),
            expired.clone(),
        )
        .unwrap();
        assert_eq!(
            core.pending_owner_requests(),
            super::PendingOwnerRequests::default()
        );
        let question = OpaqueRef::new("attention-question-request").unwrap();
        core.register_pending_request_user_input(
            OpaqueRef::new("attention-question-control").unwrap(),
            question.clone(),
            true,
            expired.clone(),
        )
        .unwrap();
        core.register_pending_inner_approval(
            OpaqueRef::new("attention-approval-control").unwrap(),
            OpaqueRef::new("attention-approval-request").unwrap(),
            expired,
        )
        .unwrap();
        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(
            restored.pending_owner_requests(),
            super::PendingOwnerRequests {
                questions: 1,
                approvals: 1,
            }
        );
        assert_eq!(restored.invalidate_resolved_server_request(&question), 1);
        assert_eq!(
            restored.pending_owner_requests(),
            super::PendingOwnerRequests {
                questions: 0,
                approvals: 1,
            }
        );
        restored.current_plan_fingerprint = Digest::of_text("changed-plan");
        assert_eq!(restored.pending_owner_requests().approvals, 1);
        core.reconciliation_gap = true;
        assert_eq!(
            core.pending_owner_requests(),
            super::PendingOwnerRequests::default()
        );
    }

    #[test]
    fn repeated_active_status_replaces_the_prior_control_pair() {
        let mut core = RadioCore::new(binding());
        core.register_observed_turn(
            OpaqueRef::new("thread-reference-repeated-controls-0001").unwrap(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: OpaqueRef::new("turn-reference-repeated-controls-0001").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let first_steer = OpaqueRef::new("first-steer-correlation").unwrap();
        let first_interrupt = OpaqueRef::new("first-interrupt-correlation").unwrap();
        let second_steer = OpaqueRef::new("second-steer-correlation").unwrap();
        let second_interrupt = OpaqueRef::new("second-interrupt-correlation").unwrap();
        let expiry = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        core.register_pending_active_turn_controls(
            first_steer.clone(),
            first_interrupt.clone(),
            expiry.clone(),
        )
        .unwrap();
        core.register_pending_active_turn_controls(
            second_steer.clone(),
            second_interrupt.clone(),
            expiry,
        )
        .unwrap();

        assert_eq!(core.pending_interactions.len(), 2);
        assert!(!core.pending_interactions.contains_key(&first_steer));
        assert!(!core.pending_interactions.contains_key(&first_interrupt));
        assert!(core.pending_interactions.contains_key(&second_steer));
        assert!(core.pending_interactions.contains_key(&second_interrupt));
        assert!(matches!(
            core.ingest(envelope(
                "job-first-control-stale",
                "message-first-control-stale",
                "2026-08-23T18:00:01Z",
                InboundAction::interactive_steer(
                    BoundedText::new("stale steer").unwrap(),
                    first_steer,
                ),
            ))
            .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::Authority
        ));
    }

    #[test]
    fn current_permissions_apply_independently_of_cached_plan_observations() {
        let mut core = RadioCore::new(binding());
        core.set_current_plan_fingerprint(Digest::of_text("changed"));
        assert!(matches!(
            core.ingest(envelope(
                "job-1",
                "message-1",
                "2026-08-23T18:00:00Z",
                message("blocked"),
            ))
            .unwrap(),
            IngestDisposition::Accepted { .. }
        ));
        assert!(
            core.ingest(envelope(
                "job-status",
                "message-status",
                "2026-08-23T18:00:01Z",
                InboundAction::Status,
            ))
            .is_ok()
        );

        let mut core = RadioCore::new(binding());
        core.set_enforcement_healthy(false);
        assert!(matches!(
            core.ingest(envelope(
                "job-1",
                "message-1",
                "2026-08-23T18:00:00Z",
                message("blocked"),
            ))
            .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::Authority
        ));
        assert!(
            core.ingest(envelope(
                "job-status",
                "message-status",
                "2026-08-23T18:00:01Z",
                InboundAction::Status,
            ))
            .is_ok()
        );
    }

    #[test]
    fn request_user_input_fails_visibly_until_the_tuple_is_qualified() {
        let mut core = RadioCore::new(binding());
        assert_eq!(
            core.register_pending_request_user_input(
                OpaqueRef::new("question-correlation-1").unwrap(),
                OpaqueRef::new("driver-request-ref-1").unwrap(),
                false,
                RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Unsupported
        );
    }

    #[test]
    fn runtime_observations_refresh_in_either_direction_without_replaying_work() {
        let mut core = RadioCore::new(binding());
        let original = core.binding().target.clone();
        let mut restarted = original.clone();
        restarted.environment_generation = 2;
        restarted.app_server_process_generation = 2;
        assert!(original.same_stable_target(&restarted));
        assert_ne!(original, restarted);

        assert!(core.rebase_runtime_target(restarted.clone()).unwrap());
        assert!(!core.rebase_runtime_target(restarted.clone()).unwrap());
        assert_eq!(core.binding().target.environment_generation, 2);
        assert_eq!(core.binding().target.app_server_process_generation, 2);

        let mut refreshed = restarted.clone();
        refreshed.plan_fingerprint = Digest::of_text("plan-2");
        refreshed.driver_compatibility_key = Digest::of_text("driver-2");
        assert!(restarted.same_stable_target(&refreshed));
        assert!(core.rebase_runtime_target(refreshed.clone()).unwrap());
        assert_eq!(core.binding().target, refreshed);
        assert!(core.workload_admission_open());

        let mut stale = refreshed.clone();
        stale.environment_generation = 1;
        assert!(core.rebase_runtime_target(stale).unwrap());
        assert_eq!(core.binding().target.environment_generation, 1);

        let mut wrong_target = refreshed.clone();
        wrong_target.stable_app_server_id = id("other-app-server");
        assert_eq!(
            core.rebase_runtime_target(wrong_target).unwrap_err().code,
            RadioErrorCode::PlanDrift
        );

        core.ingest(envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("run"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-1")));
        let mut next = refreshed;
        next.environment_generation = 3;
        next.app_server_process_generation = 3;
        assert!(core.rebase_runtime_target(next).unwrap());
        assert_eq!(core.binding().target.app_server_process_generation, 3);
        assert_eq!(core.job(&id("job-1")).unwrap().state, JobState::Dispatched);
        assert!(core.job(&id("job-1")).unwrap().command_id.is_none());
        assert!(core.take_next_queued().is_none());
    }

    #[test]
    fn reconnect_preserves_proven_work_and_queued_input_across_changed_observations() {
        // TC-INT-RADIO-001: exact active proof preserves work and retires old controls.
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("run"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-1")));
        core.assign_driver_command(&id("job-1"), id("command-1"))
            .unwrap();
        let confirmed = TurnTarget::new(OpaqueRef::new("turn-reference-0001").unwrap(), 1).unwrap();
        core.register_driver_turn(
            OpaqueRef::new("thread-reference-0001").unwrap(),
            ActiveTurn {
                radio_job_id: Some(id("job-1")),
                turn_ref: confirmed.turn_ref.clone(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        core.register_pending_inner_approval(
            OpaqueRef::new("approval-correlation-1").unwrap(),
            OpaqueRef::new("approval-request-1").unwrap(),
            RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
        )
        .unwrap();
        let before = core.snapshot_bytes().unwrap();
        let mut replacement = core.binding().target.clone();
        replacement.environment_generation = 2;
        replacement.app_server_process_generation = 2;
        let crossed = TurnTarget::new(OpaqueRef::new("turn-reference-other").unwrap(), 1).unwrap();
        assert_eq!(
            core.rebase_runtime_target_after_reconnect(replacement.clone(), Some(&crossed), None)
                .unwrap_err()
                .code,
            RadioErrorCode::DriverConflict
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before);
        replacement.plan_fingerprint = Digest::of_text("refreshed-plan");
        replacement.driver_compatibility_key = Digest::of_text("refreshed-driver");
        let mut waiting = RadioCore::restore(&before).unwrap();
        waiting
            .ingest(envelope(
                "job-waiting",
                "message-waiting",
                "2026-08-23T18:00:00Z",
                InboundAction::message(None, vec![crate::InboundAttachment::text_fixture()])
                    .unwrap(),
            ))
            .unwrap();
        assert!(
            waiting
                .rebase_runtime_target_after_reconnect(replacement.clone(), Some(&confirmed), None,)
                .unwrap()
        );
        assert_eq!(
            waiting.job(&id("job-waiting")).unwrap().state,
            JobState::Queued
        );
        assert_eq!(waiting.active_turn().unwrap().turn_ref, confirmed.turn_ref);
        waiting.finish_active_turn(JobState::Succeeded).unwrap();
        assert_eq!(waiting.take_next_queued(), Some(id("job-waiting")));
        assert!(
            core.rebase_runtime_target_after_reconnect(replacement, Some(&confirmed), None)
                .unwrap()
        );
        assert_eq!(core.job(&id("job-1")).unwrap().state, JobState::Running);
        assert_eq!(core.active_turn().unwrap().turn_ref, confirmed.turn_ref);
        assert_eq!(core.active_turn().unwrap().app_server_process_generation, 2);
        assert!(core.pending_interactions.is_empty());
        let restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(restored.active_turn(), core.active_turn());
    }

    #[test]
    fn observation_refresh_preserves_queued_and_attachment_pending_work() {
        let mut refreshed = binding().target;
        refreshed.plan_fingerprint = Digest::of_text("plan-2");
        refreshed.driver_compatibility_key = Digest::of_text("driver-2");

        let mut queued = RadioCore::new(binding());
        queued
            .ingest(envelope(
                "job-queued",
                "message-queued",
                "2026-08-23T18:00:00Z",
                message("run under the admitted plan"),
            ))
            .unwrap();
        assert!(queued.rebase_runtime_target(refreshed.clone()).unwrap());
        assert_eq!(queued.take_next_queued(), Some(id("job-queued")));

        let mut attachment_pending = RadioCore::new(binding());
        assert!(matches!(
            attachment_pending
                .register_attachment_intent(&attachment_intent())
                .unwrap(),
            super::AttachmentIntentDisposition::Pending { .. }
        ));
        assert!(attachment_pending.rebase_runtime_target(refreshed).unwrap());
        assert_eq!(
            attachment_pending
                .job(&attachment_intent().job_id)
                .unwrap()
                .state,
            JobState::AttachmentPending
        );
        assert!(
            RadioCore::restore(&attachment_pending.snapshot_bytes().unwrap())
                .unwrap()
                .workload_admission_open()
        );
    }

    #[test]
    fn changed_cached_plan_does_not_gate_queued_work_after_runtime_refresh() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-queued",
            "message-queued",
            "2026-08-23T18:00:00Z",
            message("continue after observations change"),
        ))
        .unwrap();
        let drifted_plan = Digest::of_text("plan-2");
        core.set_current_plan_fingerprint(drifted_plan.clone());

        let mut restarted = core.binding().target.clone();
        restarted.environment_generation = 2;
        restarted.app_server_process_generation = 2;
        assert!(core.rebase_runtime_target(restarted).unwrap());

        assert_eq!(core.current_plan_fingerprint, drifted_plan);
        assert!(core.workload_admission_open());
        assert_eq!(core.take_next_queued(), Some(id("job-queued")));
    }

    #[test]
    fn unexpected_restart_interrupts_uncertain_work_once_and_retains_queue() {
        let mut core = RadioCore::new(binding());
        for (job, message_id, at) in [
            ("job-1", "message-1", "2026-08-23T18:00:00Z"),
            ("job-2", "message-2", "2026-08-23T18:00:01Z"),
        ] {
            core.ingest(envelope(job, message_id, at, message("run")))
                .unwrap();
        }
        assert_eq!(core.take_next_queued(), Some(id("job-1")));
        core.assign_driver_command(&id("job-1"), id("command-1"))
            .unwrap();
        core.register_driver_turn(
            OpaqueRef::new("thread-reference-0001").unwrap(),
            ActiveTurn {
                radio_job_id: Some(id("job-1")),
                turn_ref: OpaqueRef::new("turn-reference-0001").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();

        assert!(!core.is_quiescent_for_environment_restart());
        assert_eq!(
            core.interrupt_uncertain_work_after_app_server_restart()
                .unwrap(),
            vec![id("job-1")]
        );
        assert_eq!(core.job(&id("job-1")).unwrap().state, JobState::Interrupted);
        assert_eq!(
            core.queued_job_ids().cloned().collect::<Vec<_>>(),
            vec![id("job-2")]
        );
        assert!(core.active_turn().is_none());
        assert!(core.is_quiescent_for_environment_restart());
        assert!(
            core.interrupt_uncertain_work_after_app_server_restart()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn command_and_thread_generations_survive_restart_without_replay() {
        let mut core = RadioCore::new(binding());
        core.ingest(envelope(
            "job-1",
            "message-1",
            "2026-08-23T18:00:00Z",
            message("first"),
        ))
        .unwrap();
        assert_eq!(core.take_next_queued(), Some(id("job-1")));
        assert_eq!(
            core.assign_driver_command(&id("job-1"), id("command-1"))
                .unwrap(),
            0
        );
        assert_eq!(
            core.assign_driver_command(&id("job-1"), id("command-1"))
                .unwrap(),
            0
        );
        assert_eq!(
            core.assign_driver_command(&id("job-1"), id("command-other"))
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        let thread = OpaqueRef::new("thread-reference-0001").unwrap();
        core.register_driver_turn(
            thread.clone(),
            ActiveTurn {
                radio_job_id: Some(id("job-1")),
                turn_ref: OpaqueRef::new("turn-reference-0001").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        core.finish_active_turn(JobState::Succeeded).unwrap();

        let restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(restored.thread_generation(), 1);
        assert_eq!(restored.binding().codex_thread_ref.as_ref(), Some(&thread));
        assert_eq!(restored.job(&id("job-1")).unwrap().driver_sequence, Some(0));
    }

    #[test]
    fn thread_tombstone_is_monotonic_durable_and_blocks_only_continuation() {
        let mut bound = binding();
        bound.codex_thread_ref = Some(OpaqueRef::new("thread-reference-0001").unwrap());
        let mut core = RadioCore::new(bound);

        assert!(
            core.apply_thread_tombstone(ThreadLifecycle::Archived, 1)
                .unwrap()
        );
        assert!(
            !core
                .apply_thread_tombstone(ThreadLifecycle::Archived, 1)
                .unwrap()
        );
        assert!(
            core.apply_thread_tombstone(ThreadLifecycle::Deleted, 1)
                .unwrap()
        );
        assert!(
            !core
                .apply_thread_tombstone(ThreadLifecycle::Archived, 1)
                .unwrap()
        );

        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(restored.thread_lifecycle(), ThreadLifecycle::Deleted);
        assert!(matches!(
            restored
                .ingest(envelope(
                    "job-continuation",
                    "message-continuation",
                    "2026-08-23T18:00:01Z",
                    message("must not continue"),
                ))
                .unwrap(),
            IngestDisposition::Rejected { error, .. }
                if error.code == RadioErrorCode::InvalidState
        ));
        assert!(matches!(
            restored
                .ingest(envelope(
                    "job-status",
                    "message-status",
                    "2026-08-23T18:00:02Z",
                    InboundAction::Status,
                ))
                .unwrap(),
            IngestDisposition::Accepted { .. }
        ));
    }

    #[test]
    fn applied_thread_fork_preserves_the_source_binding_and_survives_restart() {
        let source = OpaqueRef::new("thread-reference-source").unwrap();
        let fork = OpaqueRef::new("thread-reference-fork").unwrap();
        let mut bound = binding();
        bound.codex_thread_ref = Some(source.clone());
        let mut core = RadioCore::new(bound);

        core.apply_thread_fork(fork.clone(), 1).unwrap();
        assert_eq!(core.binding().codex_thread_ref.as_ref(), Some(&source));
        assert_eq!(core.thread_generation(), 1);
        assert_eq!(core.last_thread_fork(), Some((&source, &fork)));
        assert_eq!(core.last_thread_fork_generation(), Some(1));

        let mut restored = RadioCore::restore(&core.snapshot_bytes().unwrap()).unwrap();
        assert_eq!(restored.binding().codex_thread_ref.as_ref(), Some(&source));
        assert_eq!(restored.last_thread_fork(), Some((&source, &fork)));
        assert_eq!(restored.last_thread_fork_generation(), Some(1));
        assert!(
            restored
                .acknowledge_thread_fork_projection(&source, &fork, 1)
                .unwrap()
        );
        assert!(restored.last_thread_fork().is_none());
        assert!(
            !restored
                .acknowledge_thread_fork_projection(&source, &fork, 1)
                .unwrap()
        );
        assert!(
            RadioCore::restore(&restored.snapshot_bytes().unwrap())
                .unwrap()
                .last_thread_fork()
                .is_none()
        );
    }
}
