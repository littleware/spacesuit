use std::path::{Path, PathBuf};

use jiff::SignedDuration;
use serde_json::Value;
use spacesuit_core::configuration::Digest;

use crate::attachment::{AttachmentStaging, PendingAttachmentRecord};
use crate::contract::MAX_TEXT_CHARACTERS;
use crate::mission_control_correlation::mission_control_correlation_expiry;
use crate::state::{AttachmentIntentDisposition, AttachmentIntentStatus, PendingNativeSettings};
use crate::{
    AcknowledgementDisposition, AcquiredAttachment, ActiveTurn, AttachmentAcquisition, BoundedText,
    DeliveryState, DriverAttachmentInput, DriverBinding, DriverCommand, DriverCommandEnvelope,
    DriverControlState, DriverEvent, DriverEventEnvelope, DriverModelOption, DriverOperationState,
    DriverPreflightRejection, DriverQuestionAnswer, DriverRouteBinding, DriverSelectionKind,
    DriverServerRequestState, DriverTerminalOutcome, DriverThreadOperation,
    ExistingDriverThreadBinding, InboundAction, InboundAttachment, IngestDisposition,
    InteractiveQuestion, JOB_ADMISSION_TTL_SECONDS, JobState, MAX_INGRESS_RETENTION_SECONDS,
    MAX_PENDING_OUTBOUND_RETENTION_SECONDS, MAX_STAGING_RETENTION_SECONDS, NativeCodexDriver,
    NewDriverThreadBinding, NotificationHint, OutboundAttachment, OutboundPresentation,
    ProviderAcknowledgement, ProviderAttachmentIntent, ProviderDeliveryReceipt,
    ProviderInboundEnvelope, ProviderInteractiveQuestion, ProviderModelOption,
    ProviderModelServiceTier, ProviderOutboundEnvelope, ProviderQuestionResponseMode,
    ProviderWatermark, QuestionResponseMode, RadioBinding, RadioCore, RadioError, RadioErrorCode,
    RadioId, RadioStateStore, RadioTimestamp, ResultArtifactSource, SpoolRecordIdentity,
    SpoolScope, ThreadLifecycle, TurnTarget,
};

pub(crate) fn provider_questions(
    questions: &[InteractiveQuestion],
) -> Result<Vec<ProviderInteractiveQuestion>, RadioError> {
    questions
        .iter()
        .map(|question| {
            let (mode, options) = match question.response_mode {
                QuestionResponseMode::SingleChoice => (
                    ProviderQuestionResponseMode::SingleChoice,
                    Some(question.options.clone()),
                ),
                QuestionResponseMode::MultipleChoice => (
                    ProviderQuestionResponseMode::MultipleChoice,
                    Some(question.options.clone()),
                ),
                QuestionResponseMode::FreeText => (ProviderQuestionResponseMode::FreeText, None),
            };
            ProviderInteractiveQuestion::new(
                question.question_id.clone(),
                question.text.clone(),
                mode,
                options,
            )?
            .with_choice_details(question.choice_details.clone())
        })
        .collect()
}

#[path = "controller_conversation.rs"]
pub(crate) mod conversation;
#[path = "controller_questions.rs"]
mod questions;

pub trait CodexDriverPort {
    fn request_user_input_qualified(&self) -> bool;

    fn conversation_delivery(&self) -> bool {
        false
    }

    /// Drain completed native items in order. All consecutive parts of an
    /// item are returned together, including the last part of a final answer.
    fn take_conversation_messages(&mut self) -> Vec<crate::DriverConversationMessage> {
        Vec::new()
    }

    /// Closed turns observed in authoritative history or terminal notifications.
    /// A missing proof requests an exact read of the closed turn's ordered parts.
    fn take_closed_conversation_turns(
        &mut self,
    ) -> std::collections::BTreeMap<crate::OpaqueRef, Option<Vec<(RadioId, Digest)>>> {
        Default::default()
    }

    fn read_closed_conversation_parts(
        &mut self,
        _thread: &crate::OpaqueRef,
        _turn: &crate::OpaqueRef,
    ) -> Result<Vec<(RadioId, Digest)>, RadioError> {
        Err(integrity("native ordered history is unavailable"))
    }

    fn route_binding(&self) -> &DriverRouteBinding;

    fn dispatch(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection>;

    fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError>;

    /// Native input classification only; ordinary driver event records stay unchanged.
    fn peer_only_turn(&self, _thread: &crate::OpaqueRef, _target: &TurnTarget) -> bool {
        false
    }

    fn restore_after_app_server_restart(
        &mut self,
        _thread_ref: Option<&crate::OpaqueRef>,
        _thread_generation: u64,
        _recovery_command_id: Option<&RadioId>,
        _retained_active: Option<&TurnTarget>,
    ) -> Result<bool, RadioError> {
        Err(RadioError::new(
            RadioErrorCode::Unsupported,
            false,
            "Codex driver does not support app-server restart recovery",
        ))
    }

    fn stage_attachment(
        &mut self,
        _source: &Path,
        _descriptor: &DriverAttachmentInput,
    ) -> Result<(), RadioError> {
        Err(RadioError::new(
            RadioErrorCode::Unsupported,
            false,
            "Codex driver does not support attachment staging",
        ))
    }

    fn remove_staged_attachment(
        &mut self,
        _owned_ref: &crate::OpaqueRef,
    ) -> Result<(), RadioError> {
        Ok(())
    }

    fn prepare_result_drop(
        &mut self,
        _command_id: &RadioId,
        _job_id: &RadioId,
        _binding_id: &RadioId,
        _plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        Ok(())
    }

    fn collect_result_artifacts(
        &mut self,
        _command_id: &RadioId,
        _job_id: &RadioId,
    ) -> Result<Vec<OutboundAttachment>, RadioError> {
        Ok(Vec::new())
    }

    fn restore_result_drop(
        &mut self,
        _command_id: &RadioId,
        _job_id: &RadioId,
        _binding_id: &RadioId,
        _plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        Ok(())
    }

    fn discard_result_drop(&mut self, _command_id: &RadioId) -> Result<(), RadioError> {
        Ok(())
    }

    fn result_artifact_sources(
        &self,
        descriptors: &[OutboundAttachment],
    ) -> Result<Vec<ResultArtifactSource>, RadioError> {
        if descriptors.is_empty() {
            Ok(Vec::new())
        } else {
            Err(RadioError::new(
                RadioErrorCode::Unsupported,
                false,
                "Codex driver does not support result publication",
            ))
        }
    }

    fn cleanup_result_artifacts(
        &mut self,
        descriptors: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        if descriptors.is_empty() {
            Ok(())
        } else {
            Err(RadioError::new(
                RadioErrorCode::Unsupported,
                false,
                "Codex driver does not support result cleanup",
            ))
        }
    }

    fn reconcile_result_artifacts(
        &mut self,
        retained: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        if retained.is_empty() {
            Ok(())
        } else {
            Err(RadioError::new(
                RadioErrorCode::Unsupported,
                false,
                "Codex driver does not support result reconciliation",
            ))
        }
    }
}

impl CodexDriverPort for NativeCodexDriver {
    fn peer_only_turn(&self, thread: &crate::OpaqueRef, target: &TurnTarget) -> bool {
        Self::peer_only_turn(self, thread, target)
    }
    fn restore_result_drop(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
        binding_id: &RadioId,
        plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        Self::restore_result_drop(self, command_id, job_id, binding_id, plan_fingerprint)
    }

    fn conversation_delivery(&self) -> bool {
        true
    }

    fn take_conversation_messages(&mut self) -> Vec<crate::DriverConversationMessage> {
        Self::take_conversation_messages(self)
    }

    fn take_closed_conversation_turns(
        &mut self,
    ) -> std::collections::BTreeMap<crate::OpaqueRef, Option<Vec<(RadioId, Digest)>>> {
        self.take_closed_turns()
    }

    fn read_closed_conversation_parts(
        &mut self,
        thread: &crate::OpaqueRef,
        turn: &crate::OpaqueRef,
    ) -> Result<Vec<(RadioId, Digest)>, RadioError> {
        self.closed_turn_parts(thread, turn)
    }

    fn request_user_input_qualified(&self) -> bool {
        Self::request_user_input_qualified(self)
    }

    fn route_binding(&self) -> &DriverRouteBinding {
        Self::route_binding(self)
    }

    fn dispatch(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
        Self::dispatch(self, envelope)
    }

    fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
        Self::poll_event(self)
    }

    fn restore_after_app_server_restart(
        &mut self,
        thread_ref: Option<&crate::OpaqueRef>,
        thread_generation: u64,
        recovery_command_id: Option<&RadioId>,
        retained_active: Option<&TurnTarget>,
    ) -> Result<bool, RadioError> {
        Self::restore_after_app_server_restart(
            self,
            thread_ref,
            thread_generation,
            recovery_command_id,
            retained_active,
        )
    }

    fn stage_attachment(
        &mut self,
        source: &Path,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(), RadioError> {
        Self::stage_attachment(self, source, descriptor)
    }

    fn remove_staged_attachment(&mut self, owned_ref: &crate::OpaqueRef) -> Result<(), RadioError> {
        Self::remove_staged_attachment(self, owned_ref)
    }

    fn prepare_result_drop(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
        binding_id: &RadioId,
        plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        Self::prepare_result_drop(self, command_id, job_id, binding_id, plan_fingerprint)
    }

    fn collect_result_artifacts(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
    ) -> Result<Vec<OutboundAttachment>, RadioError> {
        Self::collect_result_artifacts(self, command_id, job_id)
    }

    fn discard_result_drop(&mut self, command_id: &RadioId) -> Result<(), RadioError> {
        Self::discard_result_drop(self, command_id)
    }

    fn result_artifact_sources(
        &self,
        descriptors: &[OutboundAttachment],
    ) -> Result<Vec<ResultArtifactSource>, RadioError> {
        Self::result_artifact_sources(self, descriptors)
    }

    fn cleanup_result_artifacts(
        &mut self,
        descriptors: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        Self::cleanup_result_artifacts(self, descriptors)
    }

    fn reconcile_result_artifacts(
        &mut self,
        retained: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        Self::reconcile_result_artifacts(self, retained)
    }
}

pub struct RadioController<D> {
    closed_conversation_turns:
        std::collections::BTreeMap<crate::OpaqueRef, Option<Vec<(RadioId, Digest)>>>,

    core: RadioCore,
    state_store: RadioStateStore,
    spool: crate::EncryptedSpool,
    attachment_staging: AttachmentStaging,
    driver: D,
    statusline: Option<BoundedText>,
    show_slack_progress: bool,
    provider_capabilities: Option<crate::AcceptedProviderCapabilities>,
}

impl<D: CodexDriverPort> RadioController<D> {
    pub(crate) fn accept_provider_capabilities(
        &mut self,
        capabilities: crate::AcceptedProviderCapabilities,
    ) -> Result<(), RadioError> {
        let capabilities = crate::AcceptedProviderCapabilities::from_json(
            &serde_json::to_value(capabilities).map_err(|_| settings_authority_error())?,
        )?;
        if capabilities.provider != self.core.binding().provider {
            return Err(settings_authority_error());
        }
        self.provider_capabilities = Some(capabilities);
        Ok(())
    }

    pub fn create(
        core: RadioCore,
        state_store: RadioStateStore,
        spool: crate::EncryptedSpool,
        attachment_staging_root: impl Into<PathBuf>,
        driver: D,
    ) -> Result<Self, RadioError> {
        validate_controller_route(&core, driver.route_binding())?;
        state_store.write(&core)?;
        Ok(Self {
            core,
            state_store,
            spool,
            attachment_staging: AttachmentStaging::open(attachment_staging_root)?,
            driver,
            statusline: None,
            show_slack_progress: true,
            closed_conversation_turns: Default::default(),
            provider_capabilities: None,
        })
    }

    #[cfg(unix)]
    pub(crate) const fn driver(&self) -> &D {
        &self.driver
    }

    #[cfg(any(unix, test))]
    pub(crate) fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }

    pub fn restore(
        state_store: RadioStateStore,
        spool: crate::EncryptedSpool,
        attachment_staging_root: impl Into<PathBuf>,
        driver: D,
    ) -> Result<Self, RadioError> {
        let core = state_store.read()?.ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Storage,
                false,
                "Radio state has not been initialized",
            )
        })?;
        validate_controller_route(&core, driver.route_binding())?;
        Ok(Self {
            core,
            state_store,
            spool,
            attachment_staging: AttachmentStaging::open(attachment_staging_root)?,
            driver,
            statusline: None,
            show_slack_progress: true,
            closed_conversation_turns: Default::default(),
            provider_capabilities: None,
        })
    }

    /// Restore a retained Radio attachment through a new authenticated driver
    /// connection. Retain a turn or deliver its result when authoritative
    /// thread reads prove its identity. Radio-owned work with an uncertain
    /// outcome is terminalized once; work started by another client is observed
    /// without replay or interruption. Recovery never starts a turn.
    pub fn restore_after_app_server_restart(
        state_store: RadioStateStore,
        spool: crate::EncryptedSpool,
        attachment_staging_root: impl Into<PathBuf>,
        driver: D,
        expected_binding: &RadioBinding,
        observed_at: &RadioTimestamp,
    ) -> Result<(Self, Vec<ProviderOutboundEnvelope>), RadioError> {
        Self::restore_after_restart_with_progress(
            state_store,
            spool,
            attachment_staging_root,
            driver,
            expected_binding,
            observed_at,
            true,
        )
    }

    pub(crate) fn restore_after_restart_with_progress(
        state_store: RadioStateStore,
        spool: crate::EncryptedSpool,
        attachment_staging_root: impl Into<PathBuf>,
        driver: D,
        expected_binding: &RadioBinding,
        observed_at: &RadioTimestamp,
        show_slack_progress: bool,
    ) -> Result<(Self, Vec<ProviderOutboundEnvelope>), RadioError> {
        let core = state_store.read()?.ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::Storage,
                false,
                "Radio state has not been initialized",
            )
        })?;
        if !core
            .binding()
            .same_route_across_runtime_replacement(expected_binding)
        {
            return Err(RadioError::new(
                RadioErrorCode::PlanDrift,
                false,
                "replacement controller does not match the persisted Radio route",
            ));
        }
        let route = driver.route_binding().clone();
        let replacement = crate::LocalBindingTarget {
            project_id: route.project_id.clone(),
            environment_id: route.environment_id.clone(),
            environment_generation: route.environment_generation,
            stable_app_server_id: route.app_server_instance_id.clone(),
            app_server_process_generation: route.app_server_process_generation,
            plan_fingerprint: route.plan_fingerprint.clone(),
            driver_compatibility_key: route.driver_compatibility_digest.clone(),
        };
        let current = core.binding().target.clone();
        if !current.same_stable_target(&replacement) {
            return Err(RadioError::new(
                RadioErrorCode::PlanDrift,
                false,
                "replacement driver does not match the stable Radio target",
            ));
        }
        let mut controller = Self {
            core,
            state_store,
            spool,
            attachment_staging: AttachmentStaging::open(attachment_staging_root)?,
            driver,
            statusline: None,
            show_slack_progress,
            closed_conversation_turns: Default::default(),
            provider_capabilities: None,
        };
        // Expiry commits with its own recoverable presentation, without driver
        // work. Cached runtime observations do not revoke still-current input.
        let mut attention = controller.expire_pending_ingress(observed_at)?;
        let core = &mut controller.core;
        let persisted_active = core.active_turn().cloned();
        let owned_active = persisted_active
            .as_ref()
            .filter(|turn| turn.radio_job_id.is_some());
        let uncertain_before = core.uncertain_driver_job_ids().cloned().collect::<Vec<_>>();
        let native_settings_job_id = core
            .pending_native_settings()
            .map(|stamp| stamp.job_id.clone());
        let recovery_command_id = if let Some(active) = owned_active {
            active
                .radio_job_id
                .as_ref()
                .and_then(|job_id| core.job(job_id))
                .and_then(|job| job.command_id.clone())
        } else if persisted_active.is_none() {
            uncertain_before
                .first()
                .and_then(|job_id| core.job(job_id))
                .filter(|job| job.starts_turn())
                .and_then(|job| job.command_id.clone())
        } else {
            None
        };
        let retained_target = persisted_active.as_ref().map(|turn| {
            TurnTarget::new(turn.turn_ref.clone(), turn.turn_generation)
                .expect("durable active turn has a positive generation")
        });

        if core.thread_lifecycle().is_terminal() {
            core.rebase_runtime_target(replacement)?;
            validate_controller_route(core, &route)?;
            controller.state_store.write(&controller.core)?;
            return Ok((controller, attention));
        }

        let thread_ref = core.binding().codex_thread_ref.clone();
        let retained = controller.driver.restore_after_app_server_restart(
            thread_ref.as_ref(),
            core.thread_generation(),
            recovery_command_id.as_ref(),
            retained_target.as_ref(),
        )?;
        let recovered_event = if retained && retained_target.is_none() {
            controller.driver.poll_event()?
        } else {
            None
        };
        let recovered_target = match recovered_event.as_ref() {
            Some(
                event @ DriverEventEnvelope {
                    event: DriverEvent::Accepted { turn },
                    ..
                },
            ) => {
                if Some(&event.command_id) != recovery_command_id.as_ref()
                    || event.thread_ref.as_ref() != thread_ref.as_ref()
                {
                    return Err(integrity(
                        "recovered acceptance does not match the uncertain command",
                    ));
                }
                if event.thread_generation != Some(turn.turn_generation) {
                    return Err(integrity(
                        "recovered acceptance has a contradictory generation",
                    ));
                }
                Some(turn)
            }
            _ => None,
        };
        if retained
            && let Some(command_id) = &recovery_command_id
            && let Some(job) = core.job_by_command_id(command_id)
            && job.starts_turn()
        {
            controller.driver.restore_result_drop(
                command_id,
                &job.job_id,
                &core.binding().binding_id,
                &core.binding().target.plan_fingerprint,
            )?;
        }
        let mut interrupted = Vec::new();
        if !retained {
            core.forget_observed_turn_for_reconnect();
            if !core.is_quiescent_for_environment_restart() {
                interrupted = core.interrupt_uncertain_work_after_app_server_restart()?;
            }
        }
        core.rebase_runtime_target_after_reconnect(
            replacement,
            retained
                .then_some(retained_target.as_ref().or(recovered_target))
                .flatten(),
            recovered_target.and(recovery_command_id.as_ref()),
        )?;
        validate_controller_route(core, &route)?;

        attention.reserve(interrupted.len());
        // Publishing any recovery output writes the entire core. Publish the
        // native selection's required failure before another job can persist
        // its cleared admission stamp.
        interrupted.sort_by_key(|job_id| Some(job_id) != native_settings_job_id.as_ref());
        for job_id in interrupted {
            let job = controller
                .core
                .job(&job_id)
                .cloned()
                .ok_or_else(|| integrity("interrupted restart job disappeared"))?;
            let command_id = job
                .command_id
                .clone()
                .ok_or_else(|| integrity("interrupted restart job has no driver command"))?;
            attention.push(controller.stage_job_presentation(
                &job,
                Some(command_id),
                OutboundPresentation::Failure {
                    text: bounded(if matches!(job.action_kind, crate::ActionKind::SetModel | crate::ActionKind::SetEffort) {
                        "The Settings change outcome is uncertain after reconnect. It was not replayed. Reopen Settings to inspect the current values."
                    } else {
                        "Radio reconnected before it could confirm this Codex turn. Its outcome is uncertain, so Spacesuit marked the work interrupted and did not replay it."
                    })?,
                },
                NotificationHint::Attention,
                observed_at,
                "app-server-restart-outcome-uncertain-v1",
            )?);
        }
        if let Some(event) = recovered_event {
            attention.extend(controller.process_event(event, observed_at)?);
        }
        while let Some(event) = controller.driver.poll_event()? {
            attention.extend(controller.process_event(event, observed_at)?);
        }
        if let Some(job) = controller
            .core
            .pending_native_settings()
            .and_then(|stamp| controller.core.job(&stamp.job_id))
            .filter(|job| job.state == JobState::Dispatched)
            .cloned()
        {
            // A retained active turn does not prove another command's outcome.
            // Preserve that turn and settle only this unconfirmed selection.
            controller
                .core
                .complete_driver_command(&job.job_id, false)?;
            attention.push(controller.stage_job_presentation(
                &job, job.command_id.clone(), OutboundPresentation::Failure {
                    text: bounded("The Settings change outcome is uncertain after reconnect. It was not replayed. Reopen Settings to inspect the current values.")?,
                }, NotificationHint::Attention, observed_at, "settings-outcome-uncertain",
            )?);
            controller.release_ingress(&job.job_id)?;
        }
        // Expiry output was saved before rebasing. Persist the recovered target
        // even when no later presentation happened to write that new binding.
        controller.state_store.write(&controller.core)?;
        Ok((controller, attention))
    }

    #[must_use]
    pub const fn core(&self) -> &RadioCore {
        &self.core
    }

    #[cfg(any(unix, test))]
    pub(crate) fn acknowledge_thread_fork_projection(
        &mut self,
        source_thread_ref: &crate::OpaqueRef,
        fork_thread_ref: &crate::OpaqueRef,
        fork_thread_generation: u64,
    ) -> Result<bool, RadioError> {
        let changed = self.core.acknowledge_thread_fork_projection(
            source_thread_ref,
            fork_thread_ref,
            fork_thread_generation,
        )?;
        if !changed {
            return Ok(false);
        }
        if let Err(error) = self.state_store.write(&self.core) {
            self.core
                .apply_thread_fork(fork_thread_ref.clone(), fork_thread_generation)?;
            return Err(error);
        }
        Ok(true)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn set_show_slack_progress(&mut self, show: bool) {
        self.show_slack_progress = show;
    }

    pub fn set_statusline(&mut self, statusline: Option<BoundedText>) {
        self.statusline = statusline;
    }

    pub fn result_artifact_sources(
        &self,
        envelope: &ProviderOutboundEnvelope,
    ) -> Result<Vec<ResultArtifactSource>, RadioError> {
        self.driver
            .result_artifact_sources(result_descriptors(envelope))
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), RadioError> {
        if enabled {
            self.core.enable();
        } else {
            self.core.disable();
        }
        self.state_store.write(&self.core)
    }

    #[cfg(unix)]
    pub(crate) fn reconcile_persisted_thread_tombstone(
        &mut self,
        lifecycle: ThreadLifecycle,
        thread_generation: u64,
    ) -> Result<(), RadioError> {
        if !lifecycle.is_terminal()
            || thread_generation < self.core.thread_generation()
            || (thread_generation == self.core.thread_generation()
                && lifecycle <= self.core.thread_lifecycle())
        {
            return Ok(());
        }
        if thread_generation == self.core.thread_generation() {
            self.core
                .apply_thread_tombstone(lifecycle, thread_generation)?;
        } else {
            self.core
                .initialize_thread_tombstone(lifecycle, thread_generation)?;
        }
        self.state_store.write(&self.core)
    }

    pub fn advance_history_watermark(
        &mut self,
        watermark: ProviderWatermark,
    ) -> Result<(), RadioError> {
        let mut next = self.core.clone();
        next.advance_history_watermark(watermark)?;
        self.state_store.write(&next)?;
        self.core = next;
        Ok(())
    }

    pub fn complete_history_reconciliation(
        &mut self,
        watermark: Option<ProviderWatermark>,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        let mut next = self.core.clone();
        next.complete_history_reconciliation(watermark, observed_at)?;
        self.state_store.write(&next)?;
        self.core = next;
        Ok(())
    }

    pub(crate) fn start_history_interval(
        &mut self,
        until: RadioTimestamp,
    ) -> Result<(), RadioError> {
        if self.core.history_until.is_none() {
            let mut next = self.core.clone();
            next.history_until = Some(until);
            self.state_store.write(&next)?;
            self.core = next;
        }
        Ok(())
    }

    pub(crate) fn finish_history_interval(
        &mut self,
        watermark: Option<ProviderWatermark>,
        observed_at: RadioTimestamp,
        next_until: Option<RadioTimestamp>,
    ) -> Result<(), RadioError> {
        let mut next = self.core.clone();
        next.complete_history_reconciliation(watermark, observed_at)?;
        next.history_until = next_until;
        self.state_store.write(&next)?;
        self.core = next;
        Ok(())
    }

    pub fn record_history_gap(&mut self, observed_at: RadioTimestamp) -> Result<(), RadioError> {
        let mut next = self.core.clone();
        next.record_history_gap(observed_at);
        self.state_store.write(&next)?;
        self.core = next;
        Ok(())
    }

    /// Close workload admission first, then best-effort interrupt the exact
    /// Radio-owned active turn. No provider input participates in this local
    /// containment path.
    pub fn panic(&mut self) -> Result<bool, RadioError> {
        self.core.disable();
        let Some(active) = self.core.active_turn().cloned() else {
            self.state_store.write(&self.core)?;
            return Ok(false);
        };
        let target = TurnTarget::new(active.turn_ref.clone(), active.turn_generation)?;
        let fence = active.radio_fence.to_string();
        let active_job_id = active.radio_job_id.as_ref();
        let active_identity = active_job_id.map_or("observed", RadioId::as_str);
        let command_id = stable_id(
            "panic-command",
            &[active_identity, active.turn_ref.as_str(), &fence],
        )?;
        let idempotency_key = stable_id(
            "panic-idempotency",
            &[active_identity, active.turn_ref.as_str(), &fence],
        )?;
        let sequence = self.core.reserve_controller_driver_sequence()?;
        let command = DriverCommand::InterruptTurn {
            target: target.clone(),
        };
        let envelope = DriverCommandEnvelope::new(
            command_id,
            idempotency_key,
            sequence,
            self.driver_binding(&command)?,
            command,
        )?;
        self.state_store.write(&self.core)?;
        let applied = self
            .driver
            .dispatch(envelope)
            .ok()
            .into_iter()
            .flatten()
            .any(|event| {
                matches!(
                    event.event,
                    DriverEvent::ControlResult {
                        target: event_target,
                        state: DriverControlState::Applied,
                    } if event_target == target
                )
            });
        let attachment_refs = if applied && let Some(job_id) = active_job_id {
            self.core.mark_active_cancel_requested(job_id)?;
            self.core.finalize_applied_panic_interrupt()?;
            self.core
                .job(job_id)
                .map(|job| job.attachment_refs.clone())
                .unwrap_or_default()
        } else if applied {
            self.core.finalize_applied_panic_interrupt()?;
            Vec::new()
        } else {
            Vec::new()
        };
        self.state_store.write(&self.core)?;
        if applied {
            self.cleanup_attachment_refs(&attachment_refs)?;
            if let Some(job_id) = active_job_id {
                self.release_ingress(job_id)?;
            }
        }
        Ok(applied)
    }

    /// Persist normalized ingress before returning the provider acknowledgement.
    pub(crate) fn compact_input_receipts(&mut self) -> Result<(), RadioError> {
        if !self.core.input_compaction_due() {
            return Ok(());
        }
        let mut protected = std::collections::BTreeSet::new();
        for scope in [SpoolScope::Ingress, SpoolScope::Inbox] {
            protected.extend(
                self.spool
                    .identities(scope)?
                    .into_iter()
                    .map(|id| id.record_id),
            );
        }
        self.state_store.compact_inputs(&mut self.core, &protected)
    }

    pub(crate) fn knows_input(
        &self,
        message: &RadioId,
        job: &RadioId,
        digest: &Digest,
    ) -> Result<bool, RadioError> {
        Ok(self.core.job(job).is_some() || self.completed_input(message, job, digest)?.is_some())
    }

    fn completed_input(
        &self,
        message: &RadioId,
        job: &RadioId,
        digest: &Digest,
    ) -> Result<Option<crate::ActionKind>, RadioError> {
        if !self.core.has_completed_inputs() {
            return Ok(None);
        }
        self.state_store.completed_input(message, job, digest)
    }

    fn command_action(&self, command: &RadioId) -> Result<Option<crate::ActionKind>, RadioError> {
        if let Some(job) = self.core.job_by_command_id(command) {
            return Ok(Some(job.action_kind));
        }
        if !self.core.has_completed_inputs() {
            return Ok(None);
        }
        self.state_store.completed_command(command)
    }

    pub fn ingest(
        &mut self,
        envelope: ProviderInboundEnvelope,
        acknowledged_at: RadioTimestamp,
    ) -> Result<(ProviderAcknowledgement, Vec<ProviderOutboundEnvelope>), RadioError> {
        self.ingest_with_settings(envelope, None, acknowledged_at)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn native_settings_revision(&self) -> u64 {
        self.core.native_settings_revision()
    }

    #[cfg(any(unix, test))]
    pub(crate) fn has_unsettled_settings(&self) -> bool {
        self.core.has_unsettled_settings()
    }

    pub(crate) fn settings_authority_digest(
        &self,
        action: &InboundAction,
        consumed_revision: u64,
    ) -> Result<Digest, RadioError> {
        validate_controller_route(&self.core, self.driver.route_binding())?;
        if !self.core.workload_admission_open()
            || self.core.binding().codex_thread_ref.is_none()
            || self.core.thread_lifecycle().is_terminal()
            || !matches!(
                action,
                InboundAction::SetModel { .. } | InboundAction::SetEffort { .. }
            )
        {
            return Err(settings_authority_error());
        }
        let binding = self.core.binding();
        let destination = serde_json::json!({
            "bindingId": binding.binding_id,
            "provider": binding.provider,
            "owner": binding.owner_user_id,
            "conversation": binding.conversation_id,
            "providerThread": binding.provider_thread_id,
            "project": binding.target.project_id,
            "environment": binding.target.environment_id,
            "appServer": binding.target.stable_app_server_id,
            "thread": binding.codex_thread_ref,
            "writer": binding.radio_fence,
        });
        let bytes = serde_json::to_vec(&(
            "spacesuit.native-settings/v2",
            destination,
            self.provider_capabilities
                .as_ref()
                .ok_or_else(settings_authority_error)?,
            consumed_revision,
            action,
        ))
        .map_err(|_| integrity("Settings authority could not be serialized"))?;
        Ok(Digest::of_bytes(&bytes))
    }

    #[cfg(any(unix, test))]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn native_settings_duplicate_ack(
        &self,
        provider: &crate::ProviderIdentity,
        owner_user_id: &RadioId,
        job_id: &RadioId,
        delivery_id: &RadioId,
        message_id: &RadioId,
        content_digest: &Digest,
        acknowledged_at: RadioTimestamp,
    ) -> Result<Option<ProviderAcknowledgement>, RadioError> {
        if !self.core.native_settings_duplicate(
            provider,
            owner_user_id,
            job_id,
            message_id,
            content_digest,
        )? {
            let Some(completed) = self.completed_input(message_id, job_id, content_digest)? else {
                return Ok(None);
            };
            if !matches!(
                completed,
                crate::ActionKind::SetModel | crate::ActionKind::SetEffort
            ) {
                return Err(settings_authority_error());
            }
        }
        Ok(Some(ProviderAcknowledgement::new(
            job_id.clone(),
            delivery_id.clone(),
            message_id.clone(),
            content_digest.clone(),
            stable_id("ingress", &[job_id.as_str(), message_id.as_str()])?,
            acknowledged_at,
            AcknowledgementDisposition::Duplicate,
        )))
    }

    /// The shared Hub has authenticated this exact native choice and owner.
    /// A persistence error requires the Hub to discard this service and reload
    /// durable state before any later operation, including the generic pump.
    #[cfg(any(unix, test))]
    pub(crate) fn ingest_native_settings(
        &mut self,
        envelope: ProviderInboundEnvelope,
        native_token: RadioId,
        authority_digest: Digest,
        consumed_revision: u64,
        acknowledged_at: RadioTimestamp,
    ) -> Result<(ProviderAcknowledgement, Vec<ProviderOutboundEnvelope>), RadioError> {
        if let Some(ack) = self.native_settings_duplicate_ack(
            &envelope.principal.provider,
            &envelope.principal.user_id,
            &envelope.job_id,
            &envelope.delivery_id,
            &envelope.message_id,
            &envelope.content_digest,
            acknowledged_at.clone(),
        )? {
            return Ok((ack, Vec::new()));
        }
        if self.settings_authority_digest(&envelope.action, consumed_revision)? != authority_digest
            || !settings_token_current(&native_token, &acknowledged_at)?
        {
            return Err(settings_authority_error());
        }
        let stamp = PendingNativeSettings {
            job_id: envelope.job_id.clone(),
            consumed_revision,
            native_token,
            authority_digest,
        };
        self.ingest_with_settings(envelope, Some(stamp), acknowledged_at)
    }

    fn ingest_with_settings(
        &mut self,
        envelope: ProviderInboundEnvelope,
        settings: Option<PendingNativeSettings>,
        acknowledged_at: RadioTimestamp,
    ) -> Result<(ProviderAcknowledgement, Vec<ProviderOutboundEnvelope>), RadioError> {
        self.core.validate_inbound_identity(&envelope)?;
        if self
            .completed_input(
                &envelope.message_id,
                &envelope.job_id,
                &envelope.content_digest,
            )?
            .is_some()
        {
            let durable_id = stable_id(
                "ingress",
                &[envelope.job_id.as_str(), envelope.message_id.as_str()],
            )?;
            return Ok((
                ProviderAcknowledgement::new(
                    envelope.job_id,
                    envelope.delivery_id,
                    envelope.message_id,
                    envelope.content_digest,
                    durable_id,
                    acknowledged_at,
                    AcknowledgementDisposition::Duplicate,
                ),
                Vec::new(),
            ));
        }
        let mut candidate = self.core.clone();
        let (durable_ingress_id, disposition) = if let Some(stamp) = settings {
            let disposition = candidate.ingest_with_settings(envelope.clone(), Some(stamp))?;
            (
                self.persist_ingress(&envelope, &acknowledged_at)?,
                disposition,
            )
        } else {
            let durable_ingress_id = self.persist_ingress(&envelope, &acknowledged_at)?;
            (durable_ingress_id, candidate.ingest(envelope.clone())?)
        };
        self.state_store.write(&candidate)?;
        self.core = candidate;

        let acknowledgement = ProviderAcknowledgement::new(
            envelope.job_id.clone(),
            envelope.delivery_id.clone(),
            envelope.message_id.clone(),
            envelope.content_digest.clone(),
            durable_ingress_id,
            acknowledged_at.clone(),
            match disposition {
                IngestDisposition::Accepted { .. } => AcknowledgementDisposition::Persisted,
                IngestDisposition::Rejected { .. } => {
                    AcknowledgementDisposition::PermanentlyRejected
                }
                IngestDisposition::Duplicate { .. } => AcknowledgementDisposition::Duplicate,
            },
        );
        let mut outbound = Vec::new();
        match disposition {
            IngestDisposition::Accepted { action, .. } => {
                let cancelled_job_id = match &action {
                    crate::AuthorizedAction::CancelQueued { target_job_id } => {
                        Some(target_job_id.clone())
                    }
                    _ => None,
                };
                match action {
                    crate::AuthorizedAction::Status => {}
                    crate::AuthorizedAction::CancelQueued { target_job_id } => {
                        outbound.push(self.stage_presentation(
                            &envelope,
                            None,
                            OutboundPresentation::Receipt {
                                text: BoundedText::new(format!(
                                    "Cancelled queued Radio job {target_job_id}."
                                ))?,
                            },
                            NotificationHint::Normal,
                            &acknowledged_at,
                            "cancelled",
                        )?)
                    }
                    _ => {}
                }
                if let Some(cancelled_job_id) = cancelled_job_id {
                    let attachment_refs = self
                        .core
                        .job(&cancelled_job_id)
                        .map(|job| job.attachment_refs.clone())
                        .ok_or_else(|| unknown_job("cancelled Radio job disappeared"))?;
                    self.cleanup_attachment_refs(&attachment_refs)?;
                    self.release_ingress(&cancelled_job_id)?;
                }
            }
            IngestDisposition::Rejected { error, .. } => {
                outbound.push(self.stage_presentation(
                    &envelope,
                    None,
                    OutboundPresentation::Rejection {
                        text: BoundedText::new(error.to_string())?,
                    },
                    NotificationHint::Attention,
                    &acknowledged_at,
                    "ingress-rejection",
                )?);
            }
            IngestDisposition::Duplicate { .. } => {}
        }
        Ok((acknowledgement, outbound))
    }

    /// Release authenticated ingress only when its job no longer needs the
    /// action or presentation context. Queued, dispatched, running, and
    /// interactive jobs retain their encrypted envelope until completion.
    pub fn release_ingress(&self, job_id: &RadioId) -> Result<(), RadioError> {
        if self
            .core
            .job(job_id)
            .is_some_and(|job| ingress_can_be_released(job.state))
        {
            self.spool
                .delete(SpoolScope::Ingress, &self.ingress_identity(job_id))?;
        }
        Ok(())
    }

    /// Remove completed ingress after cleaning any staged attachment, while
    /// preserving records still required to dispatch or finish a driver job.
    /// A pre-ack crash record with no matching job remains for redelivery; an
    /// expired orphan is no longer admissible and is removed.
    pub fn reconcile_ingress(&mut self, observed_at: &RadioTimestamp) -> Result<(), RadioError> {
        self.expire_pending_ingress(observed_at)?;
        let installation_id = self.core.binding().provider.installation_id.clone();
        let binding_id = self.core.binding().binding_id.clone();
        for identity in self.spool.identities(SpoolScope::Ingress)? {
            if identity.installation_id != installation_id || identity.binding_id != binding_id {
                return Err(integrity(
                    "Radio ingress belongs to a different local binding",
                ));
            }
            if let Some(job) = self
                .core
                .job(&identity.record_id)
                .filter(|job| ingress_can_be_released(job.state))
                .cloned()
            {
                if terminal_job_state(job.state) {
                    self.cleanup_attachment_refs(&job.attachment_refs)?;
                } else {
                    self.cleanup_host_attachment_refs(&job.attachment_refs)?;
                }
                self.spool.delete(SpoolScope::Ingress, &identity)?;
                continue;
            }
            match self.spool.read(SpoolScope::Ingress, &identity, observed_at) {
                Ok(_) => {}
                Err(error) if error.code == RadioErrorCode::Expired => {
                    self.spool.delete(SpoolScope::Ingress, &identity)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn expire_pending_ingress(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let jobs = self.core.undispatched_jobs().cloned().collect::<Vec<_>>();
        let mut output = Vec::new();
        for job in jobs {
            let (scope, identity) = if job.state == JobState::AttachmentPending {
                (SpoolScope::Inbox, self.inbox_identity(&job.job_id))
            } else {
                (SpoolScope::Ingress, self.ingress_identity(&job.job_id))
            };
            match self.spool.read(scope, &identity, observed_at) {
                Ok(_) => continue,
                Err(error) if error.code == RadioErrorCode::Expired => {}
                Err(error) => return Err(error),
            }
            if let Some(stamp) = self.core.pending_native_settings()
                && stamp.job_id == job.job_id
                && !settings_token_current(&stamp.native_token, observed_at)?
            {
                // Native Settings owns a more specific expiry outcome. Its
                // expired-token branch cannot call the driver or read input.
                output.extend(self.dispatch_job(job.job_id, observed_at)?);
                continue;
            }
            let previous = self.core.clone();
            let result = (|| {
                let expired = self.core.expire_undispatched_job(&job.job_id)?;
                self.stage_job_presentation(
                    &expired,
                    None,
                    OutboundPresentation::Rejection {
                        text: bounded("This input expired before it could be sent to the agent. Please submit it again.")?,
                    },
                    NotificationHint::Attention,
                    observed_at,
                    "ingress-expired-before-dispatch-v1",
                )
            })();
            let presentation = match result {
                Ok(presentation) => presentation,
                Err(error) => {
                    self.core = previous;
                    return Err(error);
                }
            };
            self.cleanup_host_attachment_refs(&job.attachment_refs)?;
            self.spool.delete(scope, &identity)?;
            output.push(presentation);
        }
        Ok(output)
    }

    /// Persist authenticated attachment intent and controller-selected random
    /// storage identities before the provider acknowledgement. File bytes are
    /// deliberately not acquired in this method.
    pub fn persist_attachment_intent(
        &mut self,
        intent: ProviderAttachmentIntent,
        acknowledged_at: RadioTimestamp,
    ) -> Result<(ProviderAcknowledgement, Vec<ProviderOutboundEnvelope>, bool), RadioError> {
        let job_id = intent.job_id.clone();
        let delivery_id = intent.delivery_id.clone();
        let message_id = intent.message_id.clone();
        let content_digest = intent.content_digest.clone();
        let durable_ingress_id = stable_id(
            "attachment-intent",
            &[intent.job_id.as_str(), intent.message_id.as_str()],
        )?;
        let status = self.core.classify_attachment_intent(&intent)?;
        if matches!(status, AttachmentIntentStatus::Duplicate { .. })
            || self
                .completed_input(&message_id, &job_id, &content_digest)?
                .is_some()
        {
            let acquire = self
                .core
                .job(&job_id)
                .is_some_and(|job| job.state == JobState::AttachmentPending);
            return Ok((
                ProviderAcknowledgement::new(
                    job_id,
                    delivery_id,
                    message_id,
                    content_digest,
                    durable_ingress_id,
                    acknowledged_at,
                    AcknowledgementDisposition::Duplicate,
                ),
                Vec::new(),
                acquire,
            ));
        }

        let identity = self.inbox_identity(&intent.job_id);
        let record = if self
            .spool
            .identities(SpoolScope::Inbox)?
            .contains(&identity)
        {
            let existing = PendingAttachmentRecord::from_bytes(&self.spool.read(
                SpoolScope::Inbox,
                &identity,
                &acknowledged_at,
            )?)?;
            if !existing.intent.same_logical_intent(&intent) {
                return Err(integrity(
                    "attachment inbox identity was reused for other logical content",
                ));
            }
            existing
        } else {
            let record = PendingAttachmentRecord::new(intent)?;
            self.put_idempotent(
                SpoolScope::Inbox,
                &identity,
                expires_at(&acknowledged_at, MAX_STAGING_RETENTION_SECONDS)?,
                &record.to_bytes()?,
                &acknowledged_at,
            )?;
            record
        };
        let disposition = self.core.register_attachment_intent(&record.intent)?;
        self.state_store.write(&self.core)?;
        let acknowledgement = ProviderAcknowledgement::new(
            job_id,
            delivery_id,
            message_id,
            content_digest,
            durable_ingress_id,
            acknowledged_at.clone(),
            match disposition {
                AttachmentIntentDisposition::Pending { .. } => {
                    AcknowledgementDisposition::Persisted
                }
                AttachmentIntentDisposition::Rejected { .. } => {
                    AcknowledgementDisposition::PermanentlyRejected
                }
                AttachmentIntentDisposition::Duplicate { .. } => {
                    AcknowledgementDisposition::Duplicate
                }
            },
        );
        match disposition {
            AttachmentIntentDisposition::Pending { .. } => Ok((acknowledgement, Vec::new(), true)),
            AttachmentIntentDisposition::Rejected { job_id, error } => {
                let presentation = self.stage_presentation_context(
                    &job_id,
                    &record.intent.correlation_id,
                    &record.intent.conversation,
                    None,
                    OutboundPresentation::Rejection {
                        text: BoundedText::new(error.to_string())?,
                    },
                    NotificationHint::Attention,
                    &acknowledged_at,
                    "attachment-rejection",
                )?;
                self.spool.delete(SpoolScope::Inbox, &identity)?;
                Ok((acknowledgement, vec![presentation], false))
            }
            AttachmentIntentDisposition::Duplicate { .. } => {
                self.spool.delete(SpoolScope::Inbox, &identity)?;
                Ok((acknowledgement, Vec::new(), false))
            }
        }
    }

    pub fn attachment_acquisition(
        &mut self,
        job_id: &RadioId,
        observed_at: &RadioTimestamp,
    ) -> Result<Option<AttachmentAcquisition>, RadioError> {
        let identity = self.inbox_identity(job_id);
        let bytes = self.spool.read(SpoolScope::Inbox, &identity, observed_at)?;
        let record = PendingAttachmentRecord::from_bytes(&bytes)?;
        if record.intent.job_id != *job_id {
            return Err(integrity(
                "attachment inbox identity contradicts its durable job",
            ));
        }
        match self.core.classify_attachment_intent(&record.intent)? {
            AttachmentIntentStatus::New => {
                let disposition = self.core.register_attachment_intent(&record.intent)?;
                self.state_store.write(&self.core)?;
                if !matches!(disposition, AttachmentIntentDisposition::Pending { .. }) {
                    self.spool.delete(SpoolScope::Inbox, &identity)?;
                    return Ok(None);
                }
            }
            AttachmentIntentStatus::Duplicate { job_id: existing } => {
                if self
                    .core
                    .job(&existing)
                    .is_none_or(|job| job.state != JobState::AttachmentPending)
                {
                    self.spool.delete(SpoolScope::Inbox, &identity)?;
                    return Ok(None);
                }
            }
        }
        let destinations = self.attachment_staging.destinations(&record)?;
        Ok(Some(AttachmentAcquisition {
            record,
            destinations,
        }))
    }

    pub fn recover_attachment_acquisitions(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<AttachmentAcquisition>, RadioError> {
        let binding = self.core.binding();
        let installation_id = binding.provider.installation_id.clone();
        let binding_id = binding.binding_id.clone();
        let mut pending = Vec::new();
        for identity in self.spool.identities(SpoolScope::Inbox)? {
            if identity.installation_id != installation_id || identity.binding_id != binding_id {
                continue;
            }
            let bytes = self.spool.read(SpoolScope::Inbox, &identity, observed_at)?;
            let record = PendingAttachmentRecord::from_bytes(&bytes)?;
            if self.inbox_identity(&record.intent.job_id) != identity {
                return Err(integrity(
                    "attachment inbox record has a contradictory identity",
                ));
            }
            if let Some(acquisition) =
                self.attachment_acquisition(&record.intent.job_id, observed_at)?
            {
                pending.push(acquisition);
            }
        }
        Ok(pending)
    }

    pub fn complete_attachment_acquisition(
        &mut self,
        acquisition: AttachmentAcquisition,
        acquired: Vec<AcquiredAttachment>,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        if acquisition.destinations.len() != acquired.len()
            || acquisition.record.targets.len() != acquired.len()
        {
            return Err(RadioError::new(
                RadioErrorCode::ProviderAttachment,
                false,
                "provider returned an incomplete attachment acquisition",
            ));
        }
        let mut inbound = Vec::with_capacity(acquired.len());
        for (((metadata, target), destination), acquired) in acquisition
            .record
            .intent
            .attachments
            .iter()
            .zip(&acquisition.record.targets)
            .zip(&acquisition.destinations)
            .zip(&acquired)
        {
            if metadata.attachment_id != acquired.attachment_id
                || metadata.declared_byte_length != acquired.byte_length
            {
                return Err(RadioError::new(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "provider attachment bytes contradict durable metadata",
                ));
            }
            self.attachment_staging
                .verify_acquired(destination, acquired)?;
            let descriptor = DriverAttachmentInput {
                attachment_id: metadata.attachment_id.clone(),
                owned_ref: target.owned_ref.clone(),
                content_digest: acquired.content_digest.clone(),
                byte_length: acquired.byte_length,
                media_class: acquired.media_class,
                display_name: metadata.display_label.clone(),
                display_name_untrusted: true,
            };
            self.driver
                .stage_attachment(&acquired.host_path, &descriptor)?;
            inbound.push(InboundAttachment {
                attachment_id: descriptor.attachment_id,
                owned_ref: descriptor.owned_ref,
                content_digest: descriptor.content_digest,
                byte_length: descriptor.byte_length,
                media_class: descriptor.media_class,
                display_name: descriptor.display_name,
                display_name_untrusted: true,
            });
        }
        let intent = &acquisition.record.intent;
        let envelope = ProviderInboundEnvelope::new(
            intent.job_id.clone(),
            intent.delivery_id.clone(),
            intent.message_id.clone(),
            intent.correlation_id.clone(),
            intent.received_at.clone(),
            intent.provider_timestamp.clone(),
            intent.principal.clone(),
            intent.conversation.clone(),
            intent.action_source,
            InboundAction::message(intent.text.clone(), inbound)?,
            intent.content_digest.clone(),
        )?;
        self.persist_ingress(&envelope, observed_at)?;
        let disposition = self.core.complete_attachment_ingest(&envelope)?;
        self.state_store.write(&self.core)?;
        self.spool
            .delete(SpoolScope::Inbox, &self.inbox_identity(&envelope.job_id))?;
        let outbound = match disposition {
            IngestDisposition::Accepted { .. } => Vec::new(),
            IngestDisposition::Rejected { job_id, error } => {
                self.cleanup_attachments(&envelope.action)?;
                vec![self.stage_presentation(
                    &envelope,
                    None,
                    OutboundPresentation::Rejection {
                        text: BoundedText::new(error.to_string())?,
                    },
                    NotificationHint::Attention,
                    observed_at,
                    &format!("attachment-rejected:{job_id}"),
                )?]
            }
            IngestDisposition::Duplicate { .. } => Vec::new(),
        };
        self.release_ingress(&envelope.job_id)?;
        Ok(outbound)
    }

    pub fn reject_attachment_acquisition(
        &mut self,
        acquisition: AttachmentAcquisition,
        error: &RadioError,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let intent = &acquisition.record.intent;
        self.core.fail_attachment_ingest(&intent.job_id)?;
        self.state_store.write(&self.core)?;
        let presentation = self.stage_presentation_context(
            &intent.job_id,
            &intent.correlation_id,
            &intent.conversation,
            None,
            OutboundPresentation::Rejection {
                text: BoundedText::new(error.to_string())?,
            },
            NotificationHint::Attention,
            observed_at,
            "attachment-acquisition-failed",
        )?;
        for target in &acquisition.record.targets {
            self.driver.remove_staged_attachment(&target.owned_ref)?;
        }
        self.attachment_staging.cleanup_refs(
            acquisition
                .record
                .targets
                .iter()
                .map(|target| &target.owned_ref),
        )?;
        self.spool
            .delete(SpoolScope::Inbox, &self.inbox_identity(&intent.job_id))?;
        Ok(vec![presentation])
    }

    /// Dispatch all pending controls, start at most one queued turn, and drain
    /// currently available app-server events.
    pub fn pump(
        &mut self,
        observed_at: RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        self.pump_until(observed_at, false)
    }

    pub(crate) fn pump_confirmed(
        &mut self,
        observed_at: RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        self.pump_until(observed_at, true)
    }

    fn pump_until(
        &mut self,
        observed_at: RadioTimestamp,
        catching_up: bool,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        // Slack history orders ordinary work. Interactive answers and controls
        // address an already-active turn and never appear in conversations.replies.
        let confirmed = |core: &RadioCore, job: &crate::RadioJob| {
            !catching_up
                || matches!(
                    job.action_kind,
                    crate::ActionKind::RequestUserInputResponse
                        | crate::ActionKind::InnerApprovalResponse
                        | crate::ActionKind::Status
                        | crate::ActionKind::Steer
                        | crate::ActionKind::Interrupt
                )
                || core.history_watermark().is_some_and(|mark| {
                    job.provider_timestamp.instant() <= mark.provider_timestamp.instant()
                })
        };
        let mut outbound = self.expire_pending_ingress(&observed_at)?;
        while let Some(event) = self.driver.poll_event()? {
            outbound.extend(self.process_event(event, &observed_at)?);
        }
        while let Some(job_id) = if self.core.workload_admission_open() {
            // A reply received at idle enters the FIFO. A reply received after
            // native turn observation already has a steer target. Dispatch
            // these ordinary replies in the same Slack order across both states.
            let queued = self
                .core
                .queued_job_ids()
                .next()
                .and_then(|id| self.core.job(id));
            self.core
                .next_authorized_driver_job(|job| {
                    confirmed(&self.core, job)
                        && !(job.action_kind == crate::ActionKind::FollowUp
                            && queued.is_some_and(|earlier| {
                                earlier.action_kind == crate::ActionKind::FollowUp
                                    && earlier.provider_order() < job.provider_order()
                            }))
                })
                .cloned()
        } else {
            self.core.next_authorized_status_job_id().cloned()
        } {
            outbound.extend(self.dispatch_job(job_id, &observed_at)?);
        }
        if self.core.workload_admission_open() {
            let next_queued = self.core.queued_job_ids().next().cloned();
            if !self.core.terminal_thread_operation_pending()
                && let Some(job_id) = next_queued
                && self.core.job(&job_id).is_some_and(|job| {
                    confirmed(&self.core, job)
                        && (self.core.active_turn().is_none()
                            || job.action_kind == crate::ActionKind::FollowUp)
                })
            {
                outbound.extend(self.dispatch_job(job_id, &observed_at)?);
            }
        }
        while let Some(event) = self.driver.poll_event()? {
            outbound.extend(self.process_event(event, &observed_at)?);
        }
        outbound.extend(self.stage_conversation_messages(&observed_at)?);
        outbound.extend(self.close_async_question_cards(&observed_at)?);
        Ok(outbound)
    }

    /// Drain an unavailable environment without admitting or dispatching work.
    #[cfg(any(unix, test))]
    pub(crate) fn pump_for_environment_drain(
        &mut self,
        observed_at: RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let mut outbound = Vec::new();
        while let Some(event) = self.driver.poll_event()? {
            outbound.extend(self.process_event(event, &observed_at)?);
        }
        outbound.extend(self.stage_conversation_messages(&observed_at)?);
        Ok(outbound)
    }

    /// Return durable, undelivered presentations after a provider reconnect.
    pub fn recover_pending_outbound(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let binding = self.core.binding();
        let installation_id = binding.provider.installation_id.clone();
        let binding_id = binding.binding_id.clone();
        let identities = self.spool.identities(SpoolScope::Outbox)?;
        let mut outbound = Vec::new();
        let mut retained_results = Vec::new();
        for identity in identities {
            if identity.installation_id != installation_id || identity.binding_id != binding_id {
                continue;
            }
            let bytes = self
                .spool
                .read(SpoolScope::Outbox, &identity, observed_at)?;
            let value: Value = spacesuit_agent_session::decode_strict_json(&bytes)
                .map_err(|_| integrity("Radio outbox record is not JSON"))?;
            let envelope = ProviderOutboundEnvelope::from_json(&value)?;
            self.validate_outbound_binding(&envelope)?;
            match self.core.pending_outbound_by_id(&envelope.presentation_id) {
                Some(pending) if pending.delivery_state == DeliveryState::Delivered => {
                    self.driver
                        .cleanup_result_artifacts(result_descriptors(&envelope))?;
                    self.spool.delete(SpoolScope::Outbox, &identity)?;
                    self.core
                        .forget_delivered_outbound(&envelope.presentation_id)?;
                    self.state_store.write(&self.core)?;
                }
                Some(_) => {
                    retained_results.extend_from_slice(result_descriptors(&envelope));
                    outbound.push(envelope);
                }
                None => {
                    self.register_pending_presentation(&envelope)?;
                    self.state_store.write(&self.core)?;
                    retained_results.extend_from_slice(result_descriptors(&envelope));
                    outbound.push(envelope);
                }
            }
        }
        self.driver.reconcile_result_artifacts(&retained_results)?;
        outbound.sort_by_key(|envelope| match &envelope.presentation {
            OutboundPresentation::ConversationMessage { sequence, .. } => *sequence,
            _ => 0,
        });
        Ok(outbound)
    }

    /// A fork may have reached the app-server before a crash even when its
    /// result was not persisted. Never replay that non-idempotent operation:
    /// keep the attachment on its source thread and make the uncertain outcome
    /// visible before admitting later work.
    pub fn recover_uncertain_forks(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let job_ids = self
            .core
            .stranded_fork_job_ids()
            .cloned()
            .collect::<Vec<_>>();
        for job_id in job_ids {
            let ingress = self.read_ingress(&job_id, observed_at)?;
            let command_id = self
                .core
                .job(&job_id)
                .and_then(|job| job.command_id.clone())
                .ok_or_else(|| integrity("dispatched fork has no driver command"))?;
            self.core.complete_driver_command(&job_id, false)?;
            self.stage_presentation(
                &ingress,
                Some(command_id),
                OutboundPresentation::Failure {
                    text: bounded(
                        "Fork outcome is uncertain after interruption. This Slack thread remains attached to the source Codex thread, and the fork was not replayed.",
                    )?,
                },
                NotificationHint::Attention,
                observed_at,
                "fork-outcome-uncertain",
            )?;
            self.release_ingress(&job_id)?;
        }
        Ok(())
    }

    pub fn record_delivery(&mut self, receipt: &ProviderDeliveryReceipt) -> Result<(), RadioError> {
        let pending = self
            .core
            .pending_outbound_by_id(&receipt.presentation_id)
            .ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::UnknownJob,
                    false,
                    "provider receipt does not match pending Radio output",
                )
            })?;
        if pending.job_id != receipt.job_id || pending.command_id != receipt.command_id {
            return Err(RadioError::new(
                RadioErrorCode::Conflict,
                false,
                "provider receipt identity contradicts pending Radio output",
            ));
        }
        if receipt.state == DeliveryState::Delivered
            && let Some(card) = self
                .core
                .async_question_cards
                .get_mut(&receipt.presentation_id)
        {
            let id = receipt
                .provider_message_id
                .as_ref()
                .ok_or_else(|| integrity("question card delivery omitted its provider message"))?;
            if card
                .message_id
                .as_ref()
                .is_some_and(|previous| previous != id)
            {
                return Err(integrity(
                    "question card delivery changed its provider message",
                ));
            }
            card.message_id = Some(id.clone());
        }
        let delivered = self
            .core
            .record_outbound_delivery(&receipt.presentation_id, receipt.state)?;
        self.state_store.write(&self.core)?;
        if delivered {
            let identity = self.outbox_identity(&receipt.presentation_id);
            let bytes = self
                .spool
                .read(SpoolScope::Outbox, &identity, &receipt.observed_at)?;
            let value: Value = spacesuit_agent_session::decode_strict_json(&bytes)
                .map_err(|_| integrity("Radio outbox record is not JSON"))?;
            let envelope = ProviderOutboundEnvelope::from_json(&value)?;
            self.driver
                .cleanup_result_artifacts(result_descriptors(&envelope))?;
            self.spool.delete(SpoolScope::Outbox, &identity)?;
            self.core
                .forget_delivered_outbound(&receipt.presentation_id)?;
            self.state_store.write(&self.core)?;
        }
        Ok(())
    }

    fn dispatch_job(
        &mut self,
        job_id: RadioId,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        if let Some(stamp) = self.core.pending_native_settings()
            && stamp.job_id == job_id
            && !settings_token_current(&stamp.native_token, observed_at)?
        {
            let command_id = stable_id("command", &[job_id.as_str()])?;
            self.core
                .assign_driver_command(&job_id, command_id.clone())?;
            self.state_store.write(&self.core)?;
            self.core.complete_driver_command(&job_id, false)?;
            let job = self
                .core
                .job(&job_id)
                .cloned()
                .ok_or_else(|| unknown_job("Settings job disappeared"))?;
            let presentation = self.stage_job_presentation(
                &job, Some(command_id), OutboundPresentation::Failure {
                    text: bounded("Settings authorization expired before the change could be applied. Reopen Settings and try again.")?,
                }, NotificationHint::Attention, observed_at, "settings-expired",
            )?;
            self.release_ingress(&job_id)?;
            return Ok(vec![presentation]);
        }
        let envelope = self.read_ingress(&job_id, observed_at)?;
        if let Err(error) = self.ensure_attachments(&envelope.action) {
            if error.retryable {
                return Err(error);
            }
            return self.fail_attachment_dispatch(&job_id, &envelope, observed_at);
        }
        let job = self.core.prepare_dispatch(&job_id)?;
        if job.state == JobState::Queued
            && matches!(
                job.action_kind,
                crate::ActionKind::Message | crate::ActionKind::FollowUp
            )
            && self.core.thread_lifecycle().is_terminal()
        {
            self.core.cancel_tombstoned_continuation(&job_id)?;
            self.state_store.write(&self.core)?;
            let presentation = self.stage_presentation(
                &envelope,
                None,
                OutboundPresentation::Rejection {
                    text: bounded(
                        "ordinary continuation is closed for an archived or deleted Codex thread",
                    )?,
                },
                NotificationHint::Attention,
                observed_at,
                "thread-tombstoned",
            )?;
            self.cleanup_attachments(&envelope.action)?;
            self.release_ingress(&job_id)?;
            return Ok(vec![presentation]);
        }
        let command = self.build_command(&job, &envelope.action)?;
        if job.state == JobState::Queued {
            let taken = self
                .core
                .take_next_queued()
                .expect("selected queued Radio job remains queued");
            if taken != job_id {
                return Err(integrity("Radio FIFO changed during dispatch"));
            }
        }
        let command_id = stable_id("command", &[job_id.as_str()])?;
        let sequence = self
            .core
            .assign_driver_command(&job_id, command_id.clone())?;
        let binding = self.driver_binding(&command)?;
        let driver_envelope = DriverCommandEnvelope::new(
            command_id.clone(),
            stable_id("idempotency", &[job_id.as_str()])?,
            sequence,
            binding,
            command,
        )?;
        let has_result_drop = matches!(
            &driver_envelope.command,
            DriverCommand::StartTurn { .. } | DriverCommand::ResumeTurn { .. }
        );
        if has_result_drop {
            let binding = self.core.binding();
            self.driver.prepare_result_drop(
                &command_id,
                &job_id,
                &binding.binding_id,
                &binding.target.plan_fingerprint,
            )?;
        }
        if let Err(error) = self.state_store.write(&self.core) {
            if has_result_drop {
                let _ = self.driver.discard_result_drop(&command_id);
            }
            return Err(error);
        }

        let dispatched = match self
            .ensure_dispatch_control_target(&job)
            .and_then(|()| self.ensure_dispatch_settings(&job, &envelope, observed_at))
        {
            Ok(()) => self.driver.dispatch(driver_envelope),
            Err(error) => Err(DriverPreflightRejection::new(
                command_id.clone(),
                crate::DriverPreflightErrorCode::StaleTurn,
                bounded(error.message())?,
                observed_at.clone(),
            )?),
        };
        match dispatched {
            Ok(events) => {
                let mut outbound = Vec::new();
                for event in events {
                    outbound.extend(self.process_event(event, observed_at)?);
                }
                Ok(outbound)
            }
            Err(rejection) => {
                if has_result_drop {
                    self.driver.discard_result_drop(&command_id)?;
                }
                let native_settings = self
                    .core
                    .pending_native_settings()
                    .is_some_and(|stamp| stamp.job_id == job_id);
                self.core.complete_driver_command(&job_id, false)?;
                if !native_settings {
                    self.state_store.write(&self.core)?;
                }
                let outbound = vec![self.stage_presentation(
                    &envelope,
                    Some(command_id),
                    OutboundPresentation::Failure {
                        text: rejection.text,
                    },
                    NotificationHint::Attention,
                    observed_at,
                    "driver-rejection",
                )?];
                self.cleanup_attachments(&envelope.action)?;
                self.release_ingress(&job_id)?;
                Ok(outbound)
            }
        }
    }

    fn fail_attachment_dispatch(
        &mut self,
        job_id: &RadioId,
        envelope: &ProviderInboundEnvelope,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let previous = self.core.clone();
        let outcome = (|| {
            if self.core.queued_job_ids().next() != Some(job_id)
                || self.core.take_next_queued().as_ref() != Some(job_id)
            {
                return Err(integrity(
                    "failed attachment job is not the next queued turn",
                ));
            }
            let command_id = stable_id("command", &[job_id.as_str()])?;
            self.core
                .assign_driver_command(job_id, command_id.clone())?;
            self.core.complete_driver_command(job_id, false)?;
            // Persist the terminal state with its recoverable outbox entry;
            // never leave a failed job without a durable visible outcome.
            self.stage_presentation(
                envelope,
                Some(command_id),
                OutboundPresentation::Failure {
                    text: bounded("The attachment could not be verified safely. This message was not sent to the agent. Attach the file again to retry.")?,
                },
                NotificationHint::Attention,
                observed_at,
                "attachment-staging-failed",
            )
        })();
        let presentation = match outcome {
            Ok(presentation) => presentation,
            Err(error) => {
                self.core = previous;
                return Err(error);
            }
        };
        // The rejected environment entry is untrusted. Retire only the Hub's
        // own retained bytes, leaving that entry untouched for inspection.
        self.cleanup_host_attachment_refs(
            &envelope
                .action
                .attachments()
                .iter()
                .map(|file| file.owned_ref.clone())
                .collect::<Vec<_>>(),
        )?;
        self.release_ingress(job_id)?;
        Ok(vec![presentation])
    }

    fn process_event(
        &mut self,
        event: DriverEventEnvelope,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        if matches!(event.event, DriverEvent::Accepted { .. }) {
            let mut output = self.process_control_event(event, observed_at)?;
            output.extend(self.stage_conversation_messages(observed_at)?);
            return Ok(output);
        }
        let mut output = self.stage_conversation_messages(observed_at)?;
        output.extend(self.process_control_event(event, observed_at)?);
        Ok(output)
    }

    fn process_control_event(
        &mut self,
        event: DriverEventEnvelope,
        observed_at: &RadioTimestamp,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        if self.core.job_by_command_id(&event.command_id).is_none()
            && self.core.has_completed_inputs()
            && self
                .state_store
                .completed_command(&event.command_id)?
                .is_some()
        {
            return Ok(Vec::new());
        }
        let command_job = self.core.job_by_command_id(&event.command_id).cloned();
        let event_target = match &event.event {
            DriverEvent::Accepted { turn } | DriverEvent::ActiveTurnObserved { turn } => Some(turn),
            DriverEvent::Progress { target, .. }
            | DriverEvent::GoalBlocked { target, .. }
            | DriverEvent::InnerApprovalRequest { target, .. }
            | DriverEvent::RequestUserInput { target, .. }
            | DriverEvent::AsyncQuestion { target, .. }
            | DriverEvent::ControlResult { target, .. }
            | DriverEvent::ServerRequestResult { target, .. }
            | DriverEvent::ServerRequestResolved { target, .. }
            | DriverEvent::Terminal { target, .. } => Some(target),
            _ => None,
        };
        let observed_stream = self.core.active_turn().is_some_and(|active| {
            active.radio_job_id.is_none()
                && event_target.is_some_and(|target| {
                    active.turn_ref == target.turn_ref
                        && active.turn_generation == target.turn_generation
                })
        });
        if matches!(&event.event, DriverEvent::ActiveTurnObserved { .. })
            || (observed_stream
                && !matches!(
                    &event.event,
                    DriverEvent::Accepted { .. }
                        | DriverEvent::Status { .. }
                        | DriverEvent::ControlResult { .. }
                        | DriverEvent::ServerRequestResult { .. }
                ))
        {
            return self.process_observed_event(event, observed_at, command_job.as_ref());
        }
        let command_job =
            command_job.ok_or_else(|| unknown_job("driver event command is not a Radio job"))?;
        let mut output = None;
        let mut accepted = false;
        let mut command_complete = false;
        let mut terminal = false;
        let mut result_publication_failed = false;
        let mut output_stable_seed = None;
        match &event.event {
            DriverEvent::Accepted { turn } => {
                accepted = true;
                if event.thread_generation != Some(turn.turn_generation) {
                    return Err(integrity(
                        "driver accepted event has contradictory generation",
                    ));
                }
                let thread_ref = event.thread_ref.clone().ok_or_else(|| {
                    integrity("driver accepted event omitted its thread identity")
                })?;
                self.core.register_driver_turn(
                    thread_ref,
                    ActiveTurn {
                        radio_job_id: Some(command_job.job_id.clone()),
                        turn_ref: turn.turn_ref.clone(),
                        turn_generation: turn.turn_generation,
                        app_server_process_generation: self
                            .core
                            .binding()
                            .target
                            .app_server_process_generation,
                        radio_fence: self.core.binding().radio_fence,
                    },
                )?;
                let steer_source = crate::OpaqueRef::new(format!(
                    "radio-steer-control:{}",
                    event.command_id.as_str()
                ))?;
                let interrupt_source = crate::OpaqueRef::new(format!(
                    "radio-interrupt-control:{}",
                    event.command_id.as_str()
                ))?;
                let steer_correlation = self.spool.seal_interaction_correlation(&steer_source)?;
                let interrupt_correlation =
                    self.spool.seal_interaction_correlation(&interrupt_source)?;
                self.core.register_pending_active_turn_controls(
                    steer_correlation.clone(),
                    interrupt_correlation.clone(),
                    expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                )?;
                output = Some((
                    OutboundPresentation::ActiveTurn {
                        text: self.text_with_statusline("Working...".to_owned())?,
                        steer_interaction_correlation_ref: steer_correlation,
                        interrupt_interaction_correlation_ref: interrupt_correlation,
                    },
                    NotificationHint::None,
                    "active-turn",
                ));
            }
            DriverEvent::Progress { target, .. } => {
                // The driver projects bounded progress into Mission Control.
                // Repeated conversation replies can notify thread subscribers.
                self.ensure_active_target(target)?;
            }
            DriverEvent::GoalBlocked {
                target,
                goal_updated_at,
            } => {
                self.ensure_active_target(target)?;
                output_stable_seed = Some(format!("goal-blocked-v1:{}", goal_updated_at.as_str()));
                output = Some((
                    OutboundPresentation::Status {
                        text: bounded("Codex reported that the goal is blocked.")?,
                    },
                    NotificationHint::Attention,
                    "goal-blocked",
                ));
            }
            DriverEvent::InnerApprovalRequest {
                target,
                request_ref,
                text,
            } => {
                self.ensure_active_target(target)?;
                let correlation = self.spool.seal_interaction_correlation(request_ref)?;
                self.core.register_pending_inner_approval(
                    correlation.clone(),
                    request_ref.clone(),
                    expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                )?;
                output = Some((
                    OutboundPresentation::InnerApproval {
                        interaction_correlation_ref: correlation,
                        text: text.clone(),
                    },
                    NotificationHint::Attention,
                    "inner-approval",
                ));
            }
            DriverEvent::AsyncQuestion {
                target,
                request_ref,
                questions,
            } => {
                return self.stage_async_question(target, request_ref, questions, observed_at);
            }
            DriverEvent::RequestUserInput {
                target,
                request_ref,
                questions,
            } => {
                self.ensure_active_target(target)?;
                let correlation = self.spool.seal_interaction_correlation(request_ref)?;
                self.core.register_question_launcher(
                    correlation.clone(),
                    request_ref.clone(),
                    self.driver.request_user_input_qualified(),
                    expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                )?;
                let questions = provider_questions(questions)?;
                output = Some((
                    OutboundPresentation::RequestUserInput {
                        interaction_correlation_ref: correlation,
                        questions,
                    },
                    NotificationHint::Attention,
                    "request-user-input",
                ));
            }
            DriverEvent::ThreadList {
                threads, complete, ..
            } => {
                command_complete = true;
                self.core
                    .complete_driver_command(&command_job.job_id, *complete)?;
                output = Some((
                    OutboundPresentation::Status {
                        text: BoundedText::new(format!(
                            "Codex returned {} thread{}{}.",
                            threads.len(),
                            if threads.len() == 1 { "" } else { "s" },
                            if *complete { "" } else { " (more available)" }
                        ))?,
                    },
                    NotificationHint::None,
                    "thread-list",
                ));
            }
            DriverEvent::ThreadResult {
                operation,
                state,
                thread_ref,
                thread_generation,
            } => {
                command_complete = true;
                let applied = *state == DriverOperationState::Applied;
                let lifecycle = match operation {
                    DriverThreadOperation::Fork => {
                        if command_job.action_kind != crate::ActionKind::ForkThread {
                            return Err(integrity(
                                "driver fork result does not match its Radio command",
                            ));
                        }
                        if applied {
                            self.core
                                .apply_thread_fork(thread_ref.clone(), *thread_generation)?;
                        }
                        None
                    }
                    DriverThreadOperation::Archive => {
                        if command_job.action_kind != crate::ActionKind::ArchiveThread {
                            return Err(integrity(
                                "driver archive result does not match its Radio command",
                            ));
                        }
                        Some(ThreadLifecycle::Archived)
                    }
                    DriverThreadOperation::Delete => {
                        if command_job.action_kind != crate::ActionKind::DeleteThread {
                            return Err(integrity(
                                "driver delete result does not match its Radio command",
                            ));
                        }
                        Some(ThreadLifecycle::Deleted)
                    }
                    _ => None,
                };
                if applied && let Some(lifecycle) = lifecycle {
                    self.core
                        .apply_thread_tombstone(lifecycle, *thread_generation)?;
                }
                self.core
                    .complete_driver_command(&command_job.job_id, applied)?;
                output = Some((
                    if applied {
                        OutboundPresentation::Status {
                            text: BoundedText::new(format!(
                                "Codex {} the thread.",
                                thread_operation_verb(*operation)
                            ))?,
                        }
                    } else {
                        OutboundPresentation::Failure {
                            text: bounded("Codex refused the thread operation.")?,
                        }
                    },
                    if applied {
                        NotificationHint::None
                    } else {
                        NotificationHint::Attention
                    },
                    "thread-operation",
                ));
            }
            DriverEvent::Status {
                text,
                active_target,
                ..
            } => {
                command_complete = true;
                self.core
                    .complete_driver_command(&command_job.job_id, true)?;
                if let Some(target) = active_target {
                    let thread_ref = event.thread_ref.clone().ok_or_else(|| {
                        integrity("active status omitted its Codex thread identity")
                    })?;
                    self.core.register_observed_turn(
                        thread_ref,
                        ActiveTurn {
                            radio_job_id: None,
                            turn_ref: target.turn_ref.clone(),
                            turn_generation: target.turn_generation,
                            app_server_process_generation: self
                                .core
                                .binding()
                                .target
                                .app_server_process_generation,
                            radio_fence: self.core.binding().radio_fence,
                        },
                    )?;
                    let steer_source = crate::OpaqueRef::new(format!(
                        "radio-steer-control:{}",
                        event.command_id.as_str()
                    ))?;
                    let interrupt_source = crate::OpaqueRef::new(format!(
                        "radio-interrupt-control:{}",
                        event.command_id.as_str()
                    ))?;
                    let steer_correlation =
                        self.spool.seal_interaction_correlation(&steer_source)?;
                    let interrupt_correlation =
                        self.spool.seal_interaction_correlation(&interrupt_source)?;
                    self.core.register_pending_active_turn_controls(
                        steer_correlation.clone(),
                        interrupt_correlation.clone(),
                        expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                    )?;
                    output = Some((
                        OutboundPresentation::ActiveTurn {
                            text: self.text_with_statusline(text.as_str().to_owned())?,
                            steer_interaction_correlation_ref: steer_correlation,
                            interrupt_interaction_correlation_ref: interrupt_correlation,
                        },
                        NotificationHint::None,
                        "codex-status-active",
                    ));
                } else {
                    if let Some(observed) = self
                        .core
                        .active_turn()
                        .filter(|turn| turn.radio_job_id.is_none())
                        .cloned()
                    {
                        let target = TurnTarget::new(observed.turn_ref, observed.turn_generation)?;
                        self.core.clear_observed_turn(&target)?;
                    }
                    output = Some((
                        OutboundPresentation::Status {
                            text: self.text_with_statusline(text.as_str().to_owned())?,
                        },
                        NotificationHint::None,
                        "codex-status",
                    ));
                }
            }
            DriverEvent::ModelCatalog {
                models,
                selected_model_id,
            } => {
                command_complete = true;
                self.core
                    .complete_driver_command(&command_job.job_id, true)?;
                output = Some((
                    OutboundPresentation::ModelCatalog {
                        text: model_catalog_text(models)?,
                        models: models
                            .iter()
                            .map(|model| ProviderModelOption {
                                model_id: model.model_id.clone(),
                                display_name: model.display_name.clone(),
                                efforts: model.efforts.clone(),
                                default_effort: model.default_effort.clone(),
                                service_tiers: model
                                    .service_tiers
                                    .iter()
                                    .map(|tier| ProviderModelServiceTier {
                                        tier_id: tier.tier_id.clone(),
                                        name: tier.name.clone(),
                                        description: tier.description.clone(),
                                    })
                                    .collect(),
                                default_service_tier: model.default_service_tier.clone(),
                                is_default: model.is_default,
                            })
                            .collect(),
                        selected_model_id: selected_model_id.clone(),
                    },
                    NotificationHint::None,
                    "model-catalog",
                ));
            }
            DriverEvent::SelectionResult {
                selection,
                selected_value,
                state,
            } => {
                command_complete = true;
                let applied = *state == DriverOperationState::Applied;
                let native_settings = self
                    .core
                    .pending_native_settings()
                    .is_some_and(|stamp| stamp.job_id == command_job.job_id);
                self.core
                    .complete_driver_command(&command_job.job_id, applied)?;
                if !native_settings || !applied {
                    output = Some((
                        if applied {
                            OutboundPresentation::Status {
                                text: BoundedText::new(format!(
                                    "Codex {} is now {}.",
                                    selection_label(*selection),
                                    selected_value
                                ))?,
                            }
                        } else {
                            OutboundPresentation::Failure {
                                text: bounded("Codex refused the selection change.")?,
                            }
                        },
                        if applied {
                            NotificationHint::None
                        } else {
                            NotificationHint::Attention
                        },
                        "selection-result",
                    ));
                }
                terminal = native_settings && !applied;
            }
            DriverEvent::QueueAccepted => {
                if command_job.action_kind != crate::ActionKind::QueueMessage {
                    return Err(integrity(
                        "native queue receipt did not match a queue submission",
                    ));
                }
                self.core
                    .complete_driver_command(&command_job.job_id, true)?;
                command_complete = true;
            }
            DriverEvent::ControlResult { target, state } => {
                command_complete = true;
                self.ensure_control_target(&command_job, target)?;
                self.core.complete_driver_command(
                    &command_job.job_id,
                    *state == DriverControlState::Applied,
                )?;
                if *state != DriverControlState::Applied {
                    output = Some((
                        OutboundPresentation::Failure {
                            text: bounded(
                                if command_job.action_kind == crate::ActionKind::FollowUp {
                                    "Codex could not confirm delivery of your message to the active turn. Check the chat before resending."
                                } else {
                                    "Codex refused the Radio control request."
                                },
                            )?,
                        },
                        NotificationHint::Attention,
                        "control-refused",
                    ));
                }
            }
            DriverEvent::ServerRequestResult { target, state, .. } => {
                command_complete = true;
                self.ensure_control_target(&command_job, target)?;
                self.core.complete_driver_command(
                    &command_job.job_id,
                    *state == DriverServerRequestState::Applied,
                )?;
                if *state != DriverServerRequestState::Applied {
                    output = Some((
                        OutboundPresentation::Failure {
                            text: bounded("Codex did not accept the interactive response.")?,
                        },
                        NotificationHint::Attention,
                        "interaction-refused",
                    ));
                }
            }
            DriverEvent::ServerRequestResolved { request_ref, .. } => {
                self.core.invalidate_resolved_server_request(request_ref);
            }
            DriverEvent::ActiveTurnObserved { .. } => {
                return Err(integrity(
                    "observed turn entered the Radio-command event path",
                ));
            }
            DriverEvent::Terminal {
                target,
                outcome,
                text,
                ..
            } => {
                terminal = true;
                self.ensure_active_target(target)?;
                let attachments = if *outcome == DriverTerminalOutcome::Succeeded {
                    match self
                        .driver
                        .collect_result_artifacts(&event.command_id, &command_job.job_id)
                    {
                        Ok(attachments) if attachments.is_empty() => None,
                        Ok(attachments) => Some(attachments),
                        Err(_) => {
                            result_publication_failed = true;
                            None
                        }
                    }
                } else {
                    self.driver.discard_result_drop(&event.command_id)?;
                    None
                };
                let terminal = match outcome {
                    DriverTerminalOutcome::Succeeded => JobState::Succeeded,
                    DriverTerminalOutcome::Failed => JobState::Failed,
                    DriverTerminalOutcome::Interrupted
                        if command_job.state == JobState::CancelRequested =>
                    {
                        JobState::Cancelled
                    }
                    DriverTerminalOutcome::Interrupted => JobState::Interrupted,
                };
                self.core.finish_active_turn(terminal)?;
                if self.driver.conversation_delivery()
                    && *outcome == DriverTerminalOutcome::Succeeded
                    && attachments.is_none()
                {
                    self.state_store.write(&self.core)?;
                } else {
                    output = Some((
                        if *outcome == DriverTerminalOutcome::Succeeded {
                            OutboundPresentation::Final {
                                text: if self.driver.conversation_delivery() {
                                    bounded("Files from Codex.")?
                                } else {
                                    text.clone()
                                },
                                attachments,
                            }
                        } else {
                            OutboundPresentation::Failure { text: text.clone() }
                        },
                        if *outcome == DriverTerminalOutcome::Succeeded {
                            NotificationHint::Normal
                        } else {
                            NotificationHint::Attention
                        },
                        "terminal",
                    ));
                }
            }
        }
        // A terminal core must not become durable before its required output.
        // stage_job_presentation writes the outbox and then the updated core.
        if !terminal {
            self.state_store.write(&self.core)?;
        }
        if accepted {
            self.cleanup_host_attachment_refs(&command_job.attachment_refs)?;
            self.release_ingress(&command_job.job_id)?;
        }
        let mut outbound = match output {
            Some((presentation, notification, kind)) => {
                let stable_seed = output_stable_seed
                    .unwrap_or_else(|| format!("{kind}:{}", event.content_digest.as_str()));
                Ok(vec![self.stage_job_presentation(
                    &command_job,
                    Some(event.command_id.clone()),
                    presentation,
                    notification,
                    observed_at,
                    &stable_seed,
                )?])
            }
            None => Ok(Vec::new()),
        }?;
        if result_publication_failed {
            outbound.push(self.stage_job_presentation(
                &command_job,
                Some(event.command_id.clone()),
                OutboundPresentation::Failure {
                    text: bounded(
                        "The Codex turn completed, but Radio rejected its result files because they did not satisfy the bounded result-drop policy.",
                    )?,
                },
                NotificationHint::Attention,
                observed_at,
                &format!("result-rejected:{}", event.content_digest.as_str()),
            )?);
        }
        if terminal {
            self.cleanup_attachment_refs(&command_job.attachment_refs)?;
        }
        if terminal || command_complete {
            self.release_ingress(&command_job.job_id)?;
        }
        Ok(outbound)
    }

    fn process_observed_event(
        &mut self,
        event: DriverEventEnvelope,
        observed_at: &RadioTimestamp,
        context_job: Option<&crate::RadioJob>,
    ) -> Result<Vec<ProviderOutboundEnvelope>, RadioError> {
        let mut output = None;
        match &event.event {
            DriverEvent::ActiveTurnObserved { turn } => {
                let thread_ref = event
                    .thread_ref
                    .clone()
                    .ok_or_else(|| integrity("observed turn omitted its Codex thread identity"))?;
                let newly_observed = self.core.register_observed_turn(
                    thread_ref,
                    ActiveTurn {
                        radio_job_id: None,
                        turn_ref: turn.turn_ref.clone(),
                        turn_generation: turn.turn_generation,
                        app_server_process_generation: self
                            .core
                            .binding()
                            .target
                            .app_server_process_generation,
                        radio_fence: self.core.binding().radio_fence,
                    },
                )?;
                if newly_observed {
                    let steer_source = crate::OpaqueRef::new(format!(
                        "radio-steer-control:{}",
                        event.command_id.as_str()
                    ))?;
                    let interrupt_source = crate::OpaqueRef::new(format!(
                        "radio-interrupt-control:{}",
                        event.command_id.as_str()
                    ))?;
                    let steer_correlation =
                        self.spool.seal_interaction_correlation(&steer_source)?;
                    let interrupt_correlation =
                        self.spool.seal_interaction_correlation(&interrupt_source)?;
                    self.core.register_pending_active_turn_controls(
                        steer_correlation.clone(),
                        interrupt_correlation.clone(),
                        expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                    )?;
                    output = Some((
                        OutboundPresentation::ActiveTurn {
                            text: bounded("Codex is active in this thread.")?,
                            steer_interaction_correlation_ref: steer_correlation,
                            interrupt_interaction_correlation_ref: interrupt_correlation,
                        },
                        NotificationHint::None,
                        "observed-active-turn",
                    ));
                }
            }
            DriverEvent::Progress { target, .. } | DriverEvent::GoalBlocked { target, .. } => {
                self.ensure_active_target(target)?;
            }
            DriverEvent::InnerApprovalRequest {
                target,
                request_ref,
                text,
            } => {
                self.ensure_active_target(target)?;
                let correlation = self.spool.seal_interaction_correlation(request_ref)?;
                self.core.register_pending_inner_approval(
                    correlation.clone(),
                    request_ref.clone(),
                    expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                )?;
                output = Some((
                    OutboundPresentation::InnerApproval {
                        interaction_correlation_ref: correlation,
                        text: text.clone(),
                    },
                    NotificationHint::Attention,
                    "observed-inner-approval",
                ));
            }
            DriverEvent::AsyncQuestion {
                target,
                request_ref,
                questions,
            } => {
                return self.stage_async_question(target, request_ref, questions, observed_at);
            }
            DriverEvent::RequestUserInput {
                target,
                request_ref,
                questions,
            } => {
                self.ensure_active_target(target)?;
                let correlation = self.spool.seal_interaction_correlation(request_ref)?;
                self.core.register_question_launcher(
                    correlation.clone(),
                    request_ref.clone(),
                    self.driver.request_user_input_qualified(),
                    expires_at(observed_at, JOB_ADMISSION_TTL_SECONDS)?,
                )?;
                let questions = provider_questions(questions)?;
                output = Some((
                    OutboundPresentation::RequestUserInput {
                        interaction_correlation_ref: correlation,
                        questions,
                    },
                    NotificationHint::Attention,
                    "observed-request-user-input",
                ));
            }
            DriverEvent::ServerRequestResolved { request_ref, .. } => {
                self.core.invalidate_resolved_server_request(request_ref);
            }
            DriverEvent::Terminal {
                target,
                outcome,
                text,
                ..
            } => {
                self.ensure_active_target(target)?;
                self.core.clear_observed_turn(target)?;
                if event
                    .thread_ref
                    .as_ref()
                    .is_some_and(|thread| self.driver.peer_only_turn(thread, target))
                {
                    self.state_store.write(&self.core)?;
                    return Ok(Vec::new());
                }
                if self.driver.conversation_delivery()
                    && *outcome == DriverTerminalOutcome::Succeeded
                {
                    self.state_store.write(&self.core)?;
                    return Ok(Vec::new());
                }
                output = Some((
                    if *outcome == DriverTerminalOutcome::Succeeded {
                        OutboundPresentation::Final {
                            text: text.clone(),
                            attachments: None,
                        }
                    } else {
                        OutboundPresentation::Failure { text: text.clone() }
                    },
                    if *outcome == DriverTerminalOutcome::Succeeded {
                        NotificationHint::Normal
                    } else {
                        NotificationHint::Attention
                    },
                    "observed-terminal",
                ));
            }
            _ => {
                return Err(integrity(
                    "Radio-command result entered the observed-turn event path",
                ));
            }
        }
        // Observed turns have the same terminal outbox boundary as owned turns.
        if !matches!(&event.event, DriverEvent::Terminal { .. }) {
            self.state_store.write(&self.core)?;
        }
        output.map_or_else(
            || Ok(Vec::new()),
            |(presentation, notification, kind)| {
                let stable_seed = format!("{kind}:{}", event.content_digest.as_str());
                let envelope = match context_job {
                    Some(job) => self.stage_job_presentation(
                        job,
                        Some(event.command_id.clone()),
                        presentation,
                        notification,
                        observed_at,
                        &stable_seed,
                    )?,
                    None => self.stage_observed_presentation(
                        &event.command_id,
                        presentation,
                        notification,
                        observed_at,
                        &stable_seed,
                    )?,
                };
                Ok(vec![envelope])
            },
        )
    }

    fn build_command(
        &self,
        job: &crate::RadioJob,
        action: &InboundAction,
    ) -> Result<DriverCommand, RadioError> {
        let target = || -> Result<TurnTarget, RadioError> {
            let target = job.control_target.as_ref().ok_or_else(|| {
                RadioError::new(
                    RadioErrorCode::StaleTurn,
                    false,
                    "Radio control job has no frozen target",
                )
            })?;
            TurnTarget::new(target.turn_ref.clone(), target.turn_generation)
        };
        match action {
            InboundAction::Message {
                text: Some(text), ..
            } if job.action_kind == crate::ActionKind::QueueMessage => {
                Ok(DriverCommand::QueueMessage { text: text.clone() })
            }
            InboundAction::Message {
                text: Some(text), ..
            } if job.control_target.is_some() => Ok(DriverCommand::SteerTurn {
                target: target()?,
                text: text.clone(),
            }),
            InboundAction::Message { .. } => {
                let attachments = action
                    .attachments()
                    .iter()
                    .map(|attachment| DriverAttachmentInput {
                        attachment_id: attachment.attachment_id.clone(),
                        owned_ref: attachment.owned_ref.clone(),
                        content_digest: attachment.content_digest.clone(),
                        byte_length: attachment.byte_length,
                        media_class: attachment.media_class,
                        display_name: attachment.display_name.clone(),
                        display_name_untrusted: attachment.display_name_untrusted,
                    })
                    .collect();
                if self.core.binding().codex_thread_ref.is_some() {
                    DriverCommand::resume(action.text().cloned(), attachments)
                } else {
                    DriverCommand::start(action.text().cloned(), attachments)
                }
            }
            InboundAction::NewThread { text } => {
                if self.core.binding().codex_thread_ref.is_some() {
                    return Err(RadioError::new(
                        RadioErrorCode::DriverConflict,
                        false,
                        "new requires an unattached Slack root",
                    ));
                }
                DriverCommand::start(Some(text.clone()), Vec::new())
            }
            InboundAction::Steer { text, .. } => Ok(DriverCommand::SteerTurn {
                target: target()?,
                text: text.clone(),
            }),
            InboundAction::Interrupt { .. } | InboundAction::Cancel { .. } => {
                Ok(DriverCommand::InterruptTurn { target: target()? })
            }
            InboundAction::InnerApprovalResponse { decision, .. } => {
                Ok(DriverCommand::ResolveInnerApproval {
                    target: target()?,
                    request_ref: job.interaction_request_ref.clone().ok_or_else(|| {
                        RadioError::new(
                            RadioErrorCode::Authority,
                            false,
                            "approved Radio interaction has no driver request mapping",
                        )
                    })?,
                    decision: *decision,
                })
            }
            InboundAction::RequestUserInputResponse { answers, .. } => {
                Ok(DriverCommand::ResolveRequestUserInput {
                    target: target()?,
                    request_ref: job.interaction_request_ref.clone().ok_or_else(|| {
                        RadioError::new(
                            RadioErrorCode::Authority,
                            false,
                            "answered Radio interaction has no driver request mapping",
                        )
                    })?,
                    answers: answers
                        .iter()
                        .map(|answer| DriverQuestionAnswer {
                            question_id: answer.question_id.clone(),
                            values: answer.values.clone(),
                        })
                        .collect(),
                })
            }
            InboundAction::Status => Ok(DriverCommand::Status),
            InboundAction::ForkThread => Ok(DriverCommand::ForkThread),
            InboundAction::ArchiveThread => Ok(DriverCommand::ArchiveThread),
            InboundAction::DeleteThread => Ok(DriverCommand::DeleteThread),
            InboundAction::ListModels => Ok(DriverCommand::ListModels),
            InboundAction::SetModel { model_id } => Ok(DriverCommand::SetModel {
                model_id: model_id.clone(),
            }),
            InboundAction::SetEffort { effort } => Ok(DriverCommand::SetEffort {
                effort: effort.clone(),
            }),
        }
    }

    fn ensure_attachments(&mut self, action: &InboundAction) -> Result<(), RadioError> {
        for attachment in action.attachments() {
            let source = self.attachment_staging.path_for(&attachment.owned_ref)?;
            let descriptor = DriverAttachmentInput {
                attachment_id: attachment.attachment_id.clone(),
                owned_ref: attachment.owned_ref.clone(),
                content_digest: attachment.content_digest.clone(),
                byte_length: attachment.byte_length,
                media_class: attachment.media_class,
                display_name: attachment.display_name.clone(),
                display_name_untrusted: attachment.display_name_untrusted,
            };
            self.driver.stage_attachment(&source, &descriptor)?;
        }
        Ok(())
    }

    fn cleanup_attachments(&mut self, action: &InboundAction) -> Result<(), RadioError> {
        let refs = action
            .attachments()
            .iter()
            .map(|attachment| attachment.owned_ref.clone())
            .collect::<Vec<_>>();
        self.cleanup_attachment_refs(&refs)
    }

    fn cleanup_attachment_refs(&mut self, refs: &[crate::OpaqueRef]) -> Result<(), RadioError> {
        for reference in refs {
            self.driver.remove_staged_attachment(reference)?;
        }
        self.cleanup_host_attachment_refs(refs)
    }

    fn cleanup_host_attachment_refs(&self, refs: &[crate::OpaqueRef]) -> Result<(), RadioError> {
        self.attachment_staging.cleanup_refs(refs.iter())
    }

    fn driver_binding(&self, command: &DriverCommand) -> Result<DriverBinding, RadioError> {
        if matches!(
            command,
            DriverCommand::ListThreads | DriverCommand::ListModels
        ) {
            return Ok(DriverBinding::Route(self.driver.route_binding().clone()));
        }
        let binding = self.core.binding();
        let new =
            NewDriverThreadBinding::new(self.driver.route_binding().clone(), binding.radio_fence)?;
        match (&binding.codex_thread_ref, command) {
            (_, DriverCommand::StartTurn { .. }) => Ok(DriverBinding::New(new)),
            (Some(thread_ref), _) => Ok(DriverBinding::Existing(
                ExistingDriverThreadBinding::from_new(
                    new,
                    thread_ref.clone(),
                    self.core.thread_generation(),
                )?,
            )),
            (None, _) => Err(RadioError::new(
                RadioErrorCode::DriverConflict,
                false,
                "driver command requires a Codex thread on the current attachment",
            )),
        }
    }

    fn persist_ingress(
        &self,
        envelope: &ProviderInboundEnvelope,
        observed_at: &RadioTimestamp,
    ) -> Result<RadioId, RadioError> {
        let durable_id = stable_id(
            "ingress",
            &[envelope.job_id.as_str(), envelope.message_id.as_str()],
        )?;
        let identity = self.ingress_identity(&envelope.job_id);
        let bytes = serde_json::to_vec(envelope)
            .map_err(|_| storage("Radio ingress could not be serialized"))?;
        match self.spool.put(
            SpoolScope::Ingress,
            &identity,
            expires_at(observed_at, MAX_INGRESS_RETENTION_SECONDS)?,
            &bytes,
        ) {
            Ok(()) => {}
            Err(error) if error.code == RadioErrorCode::Conflict => {
                let existing = self.read_ingress(&envelope.job_id, observed_at)?;
                if !same_logical_ingress(&existing, envelope) {
                    return Err(integrity(
                        "Radio ingress identity was reused for other logical content",
                    ));
                }
            }
            Err(error) => return Err(error),
        }
        Ok(durable_id)
    }

    fn read_ingress(
        &self,
        job_id: &RadioId,
        observed_at: &RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        let bytes = self.spool.read(
            SpoolScope::Ingress,
            &self.ingress_identity(job_id),
            observed_at,
        )?;
        let value: Value = spacesuit_agent_session::decode_strict_json(&bytes)
            .map_err(|_| integrity("Radio ingress record is not JSON"))?;
        ProviderInboundEnvelope::from_stored_json(&value)
    }

    #[allow(clippy::too_many_arguments)]
    fn stage_presentation(
        &mut self,
        ingress: &ProviderInboundEnvelope,
        command_id: Option<RadioId>,
        presentation: OutboundPresentation,
        notification_hint: NotificationHint,
        observed_at: &RadioTimestamp,
        stable_seed: &str,
    ) -> Result<ProviderOutboundEnvelope, RadioError> {
        self.stage_presentation_context(
            &ingress.job_id,
            &ingress.correlation_id,
            &ingress.conversation,
            command_id,
            presentation,
            notification_hint,
            observed_at,
            stable_seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn stage_job_presentation(
        &mut self,
        job: &crate::RadioJob,
        command_id: Option<RadioId>,
        presentation: OutboundPresentation,
        notification_hint: NotificationHint,
        observed_at: &RadioTimestamp,
        stable_seed: &str,
    ) -> Result<ProviderOutboundEnvelope, RadioError> {
        let correlation_id = job
            .correlation_id
            .as_ref()
            .ok_or_else(|| integrity("Radio job has no durable provider correlation"))?;
        let binding = self.core.binding();
        let conversation = crate::ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        );
        self.stage_presentation_context(
            &job.job_id,
            correlation_id,
            &conversation,
            command_id,
            presentation,
            notification_hint,
            observed_at,
            stable_seed,
        )
    }

    fn stage_observed_presentation(
        &mut self,
        observation_id: &RadioId,
        presentation: OutboundPresentation,
        notification_hint: NotificationHint,
        observed_at: &RadioTimestamp,
        stable_seed: &str,
    ) -> Result<ProviderOutboundEnvelope, RadioError> {
        let binding = self.core.binding();
        let conversation = crate::ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        );
        let correlation_id = stable_id("correlation", &[observation_id.as_str()])?;
        self.stage_presentation_context(
            observation_id,
            &correlation_id,
            &conversation,
            Some(observation_id.clone()),
            presentation,
            notification_hint,
            observed_at,
            stable_seed,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn stage_presentation_context(
        &mut self,
        job_id: &RadioId,
        correlation_id: &RadioId,
        conversation: &crate::ProviderConversation,
        command_id: Option<RadioId>,
        presentation: OutboundPresentation,
        notification_hint: NotificationHint,
        observed_at: &RadioTimestamp,
        stable_seed: &str,
    ) -> Result<ProviderOutboundEnvelope, RadioError> {
        let presentation_id = stable_id("presentation", &[job_id.as_str(), stable_seed])?;
        let envelope = ProviderOutboundEnvelope::new(
            presentation_id.clone(),
            job_id.clone(),
            command_id.clone(),
            correlation_id.clone(),
            conversation.clone(),
            presentation,
            notification_hint,
        )?;
        self.validate_outbound_binding(&envelope)?;
        let bytes = serde_json::to_vec(&envelope)
            .map_err(|_| storage("Radio output could not be serialized"))?;
        self.put_idempotent(
            SpoolScope::Outbox,
            &self.outbox_identity(&presentation_id),
            expires_at(observed_at, MAX_PENDING_OUTBOUND_RETENTION_SECONDS)?,
            &bytes,
            observed_at,
        )?;
        self.register_pending_presentation(&envelope)?;
        self.state_store.write(&self.core)?;
        Ok(envelope)
    }

    fn register_pending_presentation(
        &mut self,
        envelope: &ProviderOutboundEnvelope,
    ) -> Result<(), RadioError> {
        self.register_conversation_checkpoint(&envelope.presentation)?;
        if self.core.job(&envelope.job_id).is_some() {
            return self.core.register_pending_outbound(
                envelope.presentation_id.clone(),
                envelope.job_id.clone(),
                envelope.command_id.clone(),
            );
        }
        let observation_id = envelope.command_id.as_ref().ok_or_else(|| {
            integrity("outbound presentation does not belong to a Radio job or observed turn")
        })?;
        if observation_id != &envelope.job_id
            || !observation_id.as_str().starts_with("observation:")
        {
            return Err(integrity(
                "outbound presentation has an invalid observed-turn identity",
            ));
        }
        self.core.register_pending_observed_outbound(
            envelope.presentation_id.clone(),
            observation_id.clone(),
        )
    }

    fn put_idempotent(
        &self,
        scope: SpoolScope,
        identity: &SpoolRecordIdentity,
        expires_at: RadioTimestamp,
        bytes: &[u8],
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        match self.spool.put(scope, identity, expires_at, bytes) {
            Ok(()) => Ok(()),
            Err(error) if error.code == RadioErrorCode::Conflict => {
                let existing = self.spool.read(scope, identity, observed_at)?;
                if existing == bytes {
                    Ok(())
                } else {
                    Err(integrity(
                        "Radio spool identity was reused with other content",
                    ))
                }
            }
            Err(error) => Err(error),
        }
    }

    fn text_with_statusline(&self, mut text: String) -> Result<BoundedText, RadioError> {
        if let Some(statusline) = &self.statusline {
            text.push('\n');
            text.push_str(statusline.as_str());
        }
        BoundedText::new(text)
    }

    fn ensure_active_target(&self, target: &TurnTarget) -> Result<(), RadioError> {
        let active = self.core.active_turn().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver event has no active Radio turn",
            )
        })?;
        if active.turn_ref != target.turn_ref || active.turn_generation != target.turn_generation {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver event targets a stale Radio turn",
            ));
        }
        Ok(())
    }

    fn ensure_control_target(
        &self,
        job: &crate::RadioJob,
        target: &TurnTarget,
    ) -> Result<(), RadioError> {
        let expected = job.control_target.as_ref().ok_or_else(|| {
            RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver control result has no frozen Radio target",
            )
        })?;
        if expected.turn_ref != target.turn_ref
            || expected.turn_generation != target.turn_generation
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "driver control result targets another turn",
            ));
        }
        Ok(())
    }

    fn ensure_dispatch_control_target(&self, job: &crate::RadioJob) -> Result<(), RadioError> {
        let Some(expected) = job.control_target.as_ref() else {
            return Ok(());
        };
        validate_controller_route(&self.core, self.driver.route_binding())?;
        if self
            .core
            .active_turn()
            .is_none_or(|active| !crate::TargetedControl::from(active).same_turn(expected))
            || expected.radio_fence != self.core.binding().radio_fence
            || expected.turn_generation != self.core.thread_generation()
            || self.core.binding().codex_thread_ref.is_none()
        {
            return Err(RadioError::new(
                RadioErrorCode::StaleTurn,
                false,
                "held Radio control no longer matches the exact active target",
            ));
        }
        Ok(())
    }

    fn ensure_dispatch_settings(
        &self,
        job: &crate::RadioJob,
        envelope: &ProviderInboundEnvelope,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        if !matches!(
            job.action_kind,
            crate::ActionKind::SetModel | crate::ActionKind::SetEffort
        ) || envelope.action_source != crate::ActionSource::HubAuthoredInteraction
        {
            return Ok(());
        }
        let stamp = self
            .core
            .pending_native_settings()
            .ok_or_else(settings_authority_error)?;
        if stamp.job_id != job.job_id
            || stamp.consumed_revision.checked_add(1) != Some(self.core.native_settings_revision())
            || self.settings_authority_digest(&envelope.action, stamp.consumed_revision)?
                != stamp.authority_digest
            || !settings_token_current(&stamp.native_token, observed_at)?
        {
            return Err(settings_authority_error());
        }
        Ok(())
    }

    fn validate_outbound_binding(
        &self,
        envelope: &ProviderOutboundEnvelope,
    ) -> Result<(), RadioError> {
        let binding = self.core.binding();
        if envelope.conversation.provider != binding.provider
            || envelope.conversation.conversation_id != binding.conversation_id
            || envelope.conversation.thread_id != binding.provider_thread_id
            || envelope.conversation.is_external_shared()
        {
            return Err(RadioError::new(
                RadioErrorCode::Identity,
                false,
                "Radio output does not match the local provider binding",
            ));
        }
        Ok(())
    }

    fn ingress_identity(&self, job_id: &RadioId) -> SpoolRecordIdentity {
        SpoolRecordIdentity {
            installation_id: self.core.binding().provider.installation_id.clone(),
            binding_id: self.core.binding().binding_id.clone(),
            record_id: job_id.clone(),
        }
    }

    fn inbox_identity(&self, job_id: &RadioId) -> SpoolRecordIdentity {
        SpoolRecordIdentity {
            installation_id: self.core.binding().provider.installation_id.clone(),
            binding_id: self.core.binding().binding_id.clone(),
            record_id: job_id.clone(),
        }
    }

    fn outbox_identity(&self, presentation_id: &RadioId) -> SpoolRecordIdentity {
        SpoolRecordIdentity {
            installation_id: self.core.binding().provider.installation_id.clone(),
            binding_id: self.core.binding().binding_id.clone(),
            record_id: presentation_id.clone(),
        }
    }
}

fn result_descriptors(envelope: &ProviderOutboundEnvelope) -> &[OutboundAttachment] {
    match &envelope.presentation {
        OutboundPresentation::Final {
            attachments: Some(attachments),
            ..
        } => attachments,
        _ => &[],
    }
}

const fn ingress_can_be_released(state: JobState) -> bool {
    matches!(
        state,
        JobState::Running
            | JobState::CancelRequested
            | JobState::Succeeded
            | JobState::Failed
            | JobState::Interrupted
            | JobState::Cancelled
            | JobState::Expired
    )
}

const fn terminal_job_state(state: JobState) -> bool {
    matches!(
        state,
        JobState::Succeeded
            | JobState::Failed
            | JobState::Interrupted
            | JobState::Cancelled
            | JobState::Expired
    )
}

fn stable_id(namespace: &str, components: &[&str]) -> Result<RadioId, RadioError> {
    let mut bytes = namespace.as_bytes().to_vec();
    for component in components {
        bytes.push(0);
        bytes.extend_from_slice(component.as_bytes());
    }
    let digest = Digest::of_bytes(&bytes);
    RadioId::new(format!("{namespace}:{}", &digest.as_str()[7..]))
}

fn same_logical_ingress(
    existing: &ProviderInboundEnvelope,
    incoming: &ProviderInboundEnvelope,
) -> bool {
    existing.job_id == incoming.job_id
        && existing.message_id == incoming.message_id
        && existing.correlation_id == incoming.correlation_id
        && existing.provider_timestamp == incoming.provider_timestamp
        && existing.principal == incoming.principal
        && existing.conversation == incoming.conversation
        && existing.action_source == incoming.action_source
        && existing.interaction_correlation_ref == incoming.interaction_correlation_ref
        && existing.action == incoming.action
        && existing.content_digest == incoming.content_digest
}

fn expires_at(observed_at: &RadioTimestamp, seconds: u64) -> Result<RadioTimestamp, RadioError> {
    let seconds = i64::try_from(seconds)
        .map_err(|_| storage("Radio retention interval is outside its bound"))?;
    RadioTimestamp::new((observed_at.instant() + SignedDuration::from_secs(seconds)).to_string())
}

fn bounded(value: &'static str) -> Result<BoundedText, RadioError> {
    BoundedText::new(value)
}

pub(crate) fn validate_controller_route(
    core: &RadioCore,
    route: &DriverRouteBinding,
) -> Result<(), RadioError> {
    let target = &core.binding().target;
    if route.project_id != target.project_id
        || route.environment_id != target.environment_id
        || route.app_server_instance_id != target.stable_app_server_id
    {
        Err(RadioError::new(
            RadioErrorCode::PlanDrift,
            false,
            "Radio state does not match the authenticated driver route",
        ))
    } else {
        Ok(())
    }
}

const fn thread_operation_verb(operation: DriverThreadOperation) -> &'static str {
    match operation {
        DriverThreadOperation::Fork => "forked",
        DriverThreadOperation::Read => "read",
        DriverThreadOperation::Reconcile => "reconciled",
        DriverThreadOperation::Archive => "archived",
        DriverThreadOperation::Delete => "deleted",
    }
}

const fn selection_label(selection: DriverSelectionKind) -> &'static str {
    match selection {
        DriverSelectionKind::Model => "model",
        DriverSelectionKind::Effort => "reasoning effort",
    }
}

fn model_catalog_text(models: &[DriverModelOption]) -> Result<BoundedText, RadioError> {
    const TRUNCATION_NOTICE: &str = "\n… catalog truncated to the Radio output limit.";

    let mut text = format!("Available Codex models ({}):", models.len());
    let full_body_limit = MAX_TEXT_CHARACTERS - TRUNCATION_NOTICE.chars().count();
    for model in models {
        let default_model = if model.is_default { " (default)" } else { "" };
        let efforts = model
            .efforts
            .iter()
            .map(|effort| {
                if model.default_effort.as_ref() == Some(effort) {
                    format!("{effort} (default)")
                } else {
                    effort.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let service_tiers = if model.service_tiers.is_empty() {
            "none".to_owned()
        } else {
            model
                .service_tiers
                .iter()
                .map(|tier| {
                    let default = if model.default_service_tier.as_ref() == Some(&tier.tier_id) {
                        " (default)"
                    } else {
                        ""
                    };
                    format!(
                        "{} [{}]{default}: {}",
                        tier.name.as_str(),
                        tier.tier_id,
                        tier.description.as_str()
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let line = format!(
            "\n- {} — {}{default_model} | efforts: {efforts} | service tiers: {service_tiers}",
            model.model_id,
            model.display_name.as_str()
        );
        let remaining = full_body_limit.saturating_sub(text.chars().count());
        if line.chars().count() <= remaining {
            text.push_str(&line);
            continue;
        }
        text.extend(line.chars().take(remaining));
        text.push_str(TRUNCATION_NOTICE);
        break;
    }
    BoundedText::new(text)
}

fn storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

fn settings_authority_error() -> RadioError {
    RadioError::new(
        RadioErrorCode::Authority,
        false,
        "Settings interaction is stale unauthorized or another selection is pending",
    )
}

fn settings_token_current(
    token: &RadioId,
    observed_at: &RadioTimestamp,
) -> Result<bool, RadioError> {
    let observed =
        u64::try_from(observed_at.instant().as_second()).map_err(|_| settings_authority_error())?;
    Ok(observed <= mission_control_correlation_expiry(token)?)
}

fn integrity(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Integrity, false, message)
}

fn unknown_job(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::UnknownJob, false, message)
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        fs,
        path::{Path, PathBuf},
        sync::{Arc, Mutex},
    };

    use spacesuit_core::configuration::Digest;

    use super::{CodexDriverPort, RadioController, model_catalog_text};
    use crate::{
        AcknowledgementDisposition, ActionKind, ActionSource, ApprovalDecision, BoundedText,
        ContentKeyStore, DeliveryState, DriverBinding, DriverCommand, DriverCommandEnvelope,
        DriverControlState, DriverEvent, DriverEventEnvelope, DriverModelOption,
        DriverModelServiceTier, DriverOperationState, DriverPreflightRejection, DriverRouteBinding,
        DriverServerRequestState, DriverTerminalOutcome, DriverThreadOperation, EncryptedSpool,
        InboundAction, JobState, LocalBindingTarget, NotificationHint, OpaqueRef,
        OutboundAttachment, OutboundPresentation, ProviderConversation, ProviderDeliveryReceipt,
        ProviderIdentity, ProviderInboundEnvelope, ProviderOutboundEnvelope, RadioBinding,
        RadioError, RadioErrorCode, RadioFence, RadioId, RadioJob, RadioStateStore, RadioTimestamp,
        RemotePrincipal, ResultArtifactSource, SpoolScope, ThreadLifecycle, TurnTarget,
    };

    #[test]
    fn model_catalog_lists_model_names_ids_and_efforts() {
        let text = model_catalog_text(&[DriverModelOption {
            model_id: RadioId::new("gpt-5.6-sol").unwrap(),
            display_name: BoundedText::new("GPT-5.6 Sol").unwrap(),
            efforts: vec![
                RadioId::new("medium").unwrap(),
                RadioId::new("high").unwrap(),
            ],
            default_effort: Some(RadioId::new("medium").unwrap()),
            service_tiers: vec![DriverModelServiceTier {
                tier_id: RadioId::new("priority").unwrap(),
                name: BoundedText::new("Fast").unwrap(),
                description: BoundedText::new("Fastest inference").unwrap(),
            }],
            default_service_tier: Some(RadioId::new("priority").unwrap()),
            is_default: true,
        }])
        .unwrap();

        assert_eq!(
            text.as_str(),
            "Available Codex models (1):\n- gpt-5.6-sol — GPT-5.6 Sol (default) | efforts: medium (default), high | service tiers: Fast [priority] (default): Fastest inference"
        );
    }

    #[test]
    fn model_catalog_truncates_visibly_at_the_radio_text_bound() {
        let text = model_catalog_text(&[DriverModelOption {
            model_id: RadioId::new("model-1").unwrap(),
            display_name: BoundedText::new("x".repeat(super::MAX_TEXT_CHARACTERS)).unwrap(),
            efforts: vec![RadioId::new("medium").unwrap()],
            default_effort: Some(RadioId::new("medium").unwrap()),
            service_tiers: Vec::new(),
            default_service_tier: None,
            is_default: false,
        }])
        .unwrap();

        assert_eq!(text.as_str().chars().count(), super::MAX_TEXT_CHARACTERS);
        assert!(
            text.as_str()
                .ends_with("\n… catalog truncated to the Radio output limit.")
        );
    }

    struct MemoryKeyStore(Mutex<Option<Vec<u8>>>);

    impl MemoryKeyStore {
        fn new() -> Self {
            Self(Mutex::new(None))
        }
    }

    impl ContentKeyStore for MemoryKeyStore {
        fn load(&self) -> Result<Option<Vec<u8>>, RadioError> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn store(&self, key: &[u8]) -> Result<(), RadioError> {
            *self.0.lock().unwrap() = Some(key.to_vec());
            Ok(())
        }

        fn delete(&self) -> Result<(), RadioError> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    struct FakeDriver {
        route: DriverRouteBinding,
        pending: VecDeque<DriverEventEnvelope>,
        dispatched: Vec<DriverCommandEnvelope>,
        complete_immediately: bool,
        thread_operation_state: DriverOperationState,
        staging_error: Option<RadioError>,
        staged_attachments: usize,
        removed_attachments: usize,
        peer_only: bool,
    }

    impl FakeDriver {
        fn new() -> Self {
            Self {
                route: driver_route(),
                pending: VecDeque::new(),
                dispatched: Vec::new(),
                complete_immediately: true,
                thread_operation_state: DriverOperationState::Applied,
                staging_error: None,
                staged_attachments: 0,
                removed_attachments: 0,
                peer_only: false,
            }
        }

        fn active() -> Self {
            Self {
                route: driver_route(),
                pending: VecDeque::new(),
                dispatched: Vec::new(),
                complete_immediately: false,
                thread_operation_state: DriverOperationState::Applied,
                staging_error: None,
                staged_attachments: 0,
                removed_attachments: 0,
                peer_only: false,
            }
        }

        fn thread_operation(state: DriverOperationState) -> Self {
            Self {
                route: driver_route(),
                pending: VecDeque::new(),
                dispatched: Vec::new(),
                complete_immediately: true,
                thread_operation_state: state,
                staging_error: None,
                staged_attachments: 0,
                removed_attachments: 0,
                peer_only: false,
            }
        }

        fn pending_thread_operation(state: DriverOperationState) -> Self {
            Self {
                route: driver_route(),
                pending: VecDeque::new(),
                dispatched: Vec::new(),
                complete_immediately: false,
                thread_operation_state: state,
                staging_error: None,
                staged_attachments: 0,
                removed_attachments: 0,
                peer_only: false,
            }
        }
    }

    impl CodexDriverPort for FakeDriver {
        fn peer_only_turn(&self, _thread: &crate::OpaqueRef, _target: &TurnTarget) -> bool {
            self.peer_only
        }
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            self.dispatched.push(envelope.clone());
            if matches!(envelope.command, DriverCommand::Status) {
                let thread_ref = envelope
                    .binding
                    .thread_ref()
                    .expect("status is thread bound")
                    .clone();
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        &self.route,
                        thread_ref,
                        envelope.expected_thread_generation,
                        DriverEvent::Status {
                            text: BoundedText::new(
                                "Codex 0.150.1\nThread: exact-thread\nState: idle\nModel: gpt-test\nEffort: high",
                            )
                            .unwrap(),
                            active_turn: false,
                            active_target: None,
                            model_id: Some(id("gpt-test")),
                            effort: Some(id("high")),
                        },
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            let operation = match envelope.command {
                DriverCommand::ForkThread => Some(DriverThreadOperation::Fork),
                DriverCommand::ArchiveThread => Some(DriverThreadOperation::Archive),
                DriverCommand::DeleteThread => Some(DriverThreadOperation::Delete),
                _ => None,
            };
            let selection = match &envelope.command {
                DriverCommand::SetModel { model_id } => {
                    Some((crate::DriverSelectionKind::Model, model_id.clone()))
                }
                DriverCommand::SetEffort { effort } => {
                    Some((crate::DriverSelectionKind::Effort, effort.clone()))
                }
                _ => None,
            };
            if let Some((selection, selected_value)) = selection {
                let event = DriverEventEnvelope::new_thread(
                    envelope.command_id,
                    0,
                    &self.route,
                    envelope.binding.thread_ref().unwrap().clone(),
                    envelope.expected_thread_generation,
                    DriverEvent::SelectionResult {
                        selection,
                        selected_value,
                        state: self.thread_operation_state,
                    },
                    timestamp(),
                )
                .unwrap();
                if self.complete_immediately {
                    return Ok(vec![event]);
                }
                self.pending.push_back(event);
                return Ok(Vec::new());
            }
            if let Some(operation) = operation {
                let source_thread_ref = envelope
                    .binding
                    .thread_ref()
                    .expect("thread operation is thread bound")
                    .clone();
                let (thread_ref, thread_generation) = if operation == DriverThreadOperation::Fork {
                    (opaque("codex-fork-thread-reference-0001"), 1)
                } else {
                    (source_thread_ref, envelope.expected_thread_generation)
                };
                let event = DriverEventEnvelope::new_thread(
                    envelope.command_id,
                    0,
                    &self.route,
                    thread_ref.clone(),
                    thread_generation,
                    DriverEvent::ThreadResult {
                        operation,
                        state: self.thread_operation_state,
                        thread_ref,
                        thread_generation,
                    },
                    timestamp(),
                )
                .unwrap();
                if self.complete_immediately {
                    return Ok(vec![event]);
                }
                self.pending.push_back(event);
                return Ok(Vec::new());
            }
            if let DriverCommand::QueueMessage { .. } = &envelope.command {
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        &self.route,
                        envelope.binding.thread_ref().unwrap().clone(),
                        envelope.expected_thread_generation,
                        DriverEvent::QueueAccepted,
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            if let DriverCommand::InterruptTurn { target }
            | DriverCommand::SteerTurn { target, .. } = &envelope.command
            {
                let thread_ref = envelope
                    .binding
                    .thread_ref()
                    .expect("interrupt is thread bound")
                    .clone();
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        &self.route,
                        thread_ref,
                        target.turn_generation,
                        DriverEvent::ControlResult {
                            target: target.clone(),
                            state: DriverControlState::Applied,
                        },
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            let thread_ref = envelope
                .binding
                .thread_ref()
                .cloned()
                .unwrap_or_else(|| opaque("codex-thread-reference-0001"));
            let turn_generation = envelope.expected_thread_generation + 1;
            let turn =
                TurnTarget::new(opaque("codex-turn-reference-00001"), turn_generation).unwrap();
            let accepted = DriverEventEnvelope::new_thread(
                envelope.command_id.clone(),
                0,
                &self.route,
                thread_ref.clone(),
                turn_generation,
                DriverEvent::Accepted { turn: turn.clone() },
                timestamp(),
            )
            .unwrap();
            if self.complete_immediately {
                self.pending.push_back(
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        turn_generation,
                        &self.route,
                        thread_ref,
                        1,
                        DriverEvent::Terminal {
                            target: turn,
                            outcome: DriverTerminalOutcome::Succeeded,
                            text: BoundedText::new("agent completed").unwrap(),
                            error_code: None,
                        },
                        timestamp(),
                    )
                    .unwrap(),
                );
            }
            Ok(vec![accepted])
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(self.pending.pop_front())
        }

        fn stage_attachment(
            &mut self,
            source: &Path,
            descriptor: &crate::DriverAttachmentInput,
        ) -> Result<(), RadioError> {
            self.staged_attachments += 1;
            assert_eq!(
                Digest::of_bytes(&fs::read(source).unwrap()),
                descriptor.content_digest
            );
            self.staging_error.clone().map_or(Ok(()), Err)
        }

        fn remove_staged_attachment(&mut self, _: &OpaqueRef) -> Result<(), RadioError> {
            self.removed_attachments += 1;
            Ok(())
        }
    }

    struct ResolutionOrderDriver {
        inner: FakeDriver,
        resolution_polled: bool,
        approval_dispatch_saw_resolution: Option<bool>,
    }

    impl ResolutionOrderDriver {
        fn active() -> Self {
            Self {
                inner: FakeDriver::active(),
                resolution_polled: false,
                approval_dispatch_saw_resolution: None,
            }
        }
    }

    impl CodexDriverPort for ResolutionOrderDriver {
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.inner.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            if let DriverCommand::ResolveInnerApproval {
                target,
                request_ref,
                ..
            } = &envelope.command
            {
                self.approval_dispatch_saw_resolution = Some(self.resolution_polled);
                let thread_ref = envelope
                    .binding
                    .thread_ref()
                    .expect("approval response is thread bound")
                    .clone();
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        &self.inner.route,
                        thread_ref,
                        target.turn_generation,
                        DriverEvent::ServerRequestResult {
                            target: target.clone(),
                            request_ref: request_ref.clone(),
                            state: if self.resolution_polled {
                                DriverServerRequestState::Stale
                            } else {
                                DriverServerRequestState::Applied
                            },
                        },
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            self.inner.dispatch(envelope)
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            let event = self.inner.poll_event()?;
            if event.as_ref().is_some_and(|event| {
                matches!(event.event, DriverEvent::ServerRequestResolved { .. })
            }) {
                self.resolution_polled = true;
            }
            Ok(event)
        }
    }

    struct ObservedAdoptionDriver {
        inner: ResolutionOrderDriver,
        thread_ref: OpaqueRef,
        target: TurnTarget,
    }

    impl ObservedAdoptionDriver {
        fn new() -> Self {
            let inner = ResolutionOrderDriver::active();
            let thread_ref = opaque("codex-thread-reference-observed-adoption");
            let target =
                TurnTarget::new(opaque("codex-turn-reference-observed-adoption"), 1).unwrap();
            Self {
                inner,
                thread_ref,
                target,
            }
        }
    }

    impl CodexDriverPort for ObservedAdoptionDriver {
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.inner.inner.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            if matches!(
                &envelope.command,
                DriverCommand::StartTurn { .. } | DriverCommand::ResumeTurn { .. }
            ) {
                let observation_id = id("observation:controller-adoption");
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        observation_id.clone(),
                        0,
                        &self.inner.inner.route,
                        self.thread_ref.clone(),
                        self.target.turn_generation,
                        DriverEvent::ActiveTurnObserved {
                            turn: self.target.clone(),
                        },
                        timestamp(),
                    )
                    .unwrap(),
                    DriverEventEnvelope::new_thread(
                        observation_id,
                        1,
                        &self.inner.inner.route,
                        self.thread_ref.clone(),
                        self.target.turn_generation,
                        DriverEvent::InnerApprovalRequest {
                            target: self.target.clone(),
                            request_ref: opaque("approval-request-observed-adoption"),
                            text: BoundedText::new("Allow the adopted turn action?").unwrap(),
                        },
                        timestamp(),
                    )
                    .unwrap(),
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        &self.inner.inner.route,
                        self.thread_ref.clone(),
                        self.target.turn_generation,
                        DriverEvent::Accepted {
                            turn: self.target.clone(),
                        },
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            self.inner.dispatch(envelope)
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            self.inner.poll_event()
        }
    }

    #[derive(Clone, Debug, Eq, PartialEq)]
    struct RestartRecoveryCall {
        thread_ref: Option<OpaqueRef>,
        thread_generation: u64,
        recovery_command_id: Option<RadioId>,
        retained_active: Option<TurnTarget>,
    }

    struct RestartDriver {
        route: DriverRouteBinding,
        retained: bool,
        calls: Arc<Mutex<Vec<RestartRecoveryCall>>>,
        events: VecDeque<DriverEventEnvelope>,
    }

    impl RestartDriver {
        fn new(
            route: DriverRouteBinding,
            retained: bool,
        ) -> (Self, Arc<Mutex<Vec<RestartRecoveryCall>>>) {
            let calls = Arc::new(Mutex::new(Vec::new()));
            (
                Self {
                    route,
                    retained,
                    calls: Arc::clone(&calls),
                    events: VecDeque::new(),
                },
                calls,
            )
        }
    }

    impl CodexDriverPort for RestartDriver {
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            panic!("restart recovery must not dispatch {:?}", envelope.command);
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(self.events.pop_front())
        }

        fn restore_after_app_server_restart(
            &mut self,
            thread_ref: Option<&OpaqueRef>,
            thread_generation: u64,
            recovery_command_id: Option<&RadioId>,
            retained_active: Option<&TurnTarget>,
        ) -> Result<bool, RadioError> {
            self.calls.lock().unwrap().push(RestartRecoveryCall {
                thread_ref: thread_ref.cloned(),
                thread_generation,
                recovery_command_id: recovery_command_id.cloned(),
                retained_active: retained_active.cloned(),
            });
            Ok(self.retained)
        }
    }

    struct LostForkResultDriver {
        route: DriverRouteBinding,
    }

    impl CodexDriverPort for LostForkResultDriver {
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            assert!(matches!(envelope.command, DriverCommand::ForkThread));
            Ok(Vec::new())
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(None)
        }
    }

    #[derive(Default)]
    struct ResultDriverState {
        prepared: usize,
        cleaned: usize,
    }

    struct ResultDriver {
        inner: FakeDriver,
        descriptor: OutboundAttachment,
        result_path: PathBuf,
        state: Arc<Mutex<ResultDriverState>>,
    }

    impl ResultDriver {
        fn new(root: &Path) -> (Self, Arc<Mutex<ResultDriverState>>) {
            let result_path = root.join("controller-result.bin");
            let bytes = b"bounded controller result";
            fs::write(&result_path, bytes).unwrap();
            let descriptor = OutboundAttachment::new(
                id("result-1"),
                opaque("controller-owned-result-reference-1"),
                Digest::of_bytes(bytes),
                u64::try_from(bytes.len()).unwrap(),
                "result.txt",
            )
            .unwrap();
            let state = Arc::new(Mutex::new(ResultDriverState::default()));
            (
                Self {
                    inner: FakeDriver::new(),
                    descriptor,
                    result_path,
                    state: Arc::clone(&state),
                },
                state,
            )
        }
    }

    impl CodexDriverPort for ResultDriver {
        fn conversation_delivery(&self) -> bool {
            true
        }

        fn request_user_input_qualified(&self) -> bool {
            self.inner.request_user_input_qualified()
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            self.inner.route_binding()
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            self.inner.dispatch(envelope)
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            self.inner.poll_event()
        }

        fn prepare_result_drop(
            &mut self,
            _command_id: &RadioId,
            _job_id: &RadioId,
            _binding_id: &RadioId,
            _plan_fingerprint: &Digest,
        ) -> Result<(), RadioError> {
            self.state.lock().unwrap().prepared += 1;
            Ok(())
        }

        fn collect_result_artifacts(
            &mut self,
            _command_id: &RadioId,
            _job_id: &RadioId,
        ) -> Result<Vec<OutboundAttachment>, RadioError> {
            Ok(vec![self.descriptor.clone()])
        }

        fn result_artifact_sources(
            &self,
            descriptors: &[OutboundAttachment],
        ) -> Result<Vec<ResultArtifactSource>, RadioError> {
            assert_eq!(descriptors, std::slice::from_ref(&self.descriptor));
            Ok(vec![ResultArtifactSource {
                descriptor: self.descriptor.clone(),
                host_path: self.result_path.clone(),
            }])
        }

        fn cleanup_result_artifacts(
            &mut self,
            descriptors: &[OutboundAttachment],
        ) -> Result<(), RadioError> {
            assert_eq!(descriptors, std::slice::from_ref(&self.descriptor));
            fs::remove_file(&self.result_path).unwrap();
            self.state.lock().unwrap().cleaned += 1;
            Ok(())
        }
    }

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-controller-{suffix}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn opaque(value: &str) -> OpaqueRef {
        OpaqueRef::new(value).unwrap()
    }

    fn timestamp() -> RadioTimestamp {
        RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap()
    }

    fn driver_route() -> DriverRouteBinding {
        DriverRouteBinding::new(
            id("driver-route-1"),
            id("project-1"),
            id("environment-1"),
            1,
            id("agent-session-1"),
            1,
            id("app-server-1"),
            1,
            Digest::of_text("plan"),
            Digest::of_text("compatibility"),
        )
        .unwrap()
    }

    fn replacement_driver_route(
        environment_generation: u64,
        process_generation: u64,
        connection_generation: u64,
    ) -> DriverRouteBinding {
        DriverRouteBinding::new(
            id("driver-route-1"),
            id("project-1"),
            id("environment-1"),
            environment_generation,
            id("agent-session-1"),
            connection_generation,
            id("app-server-1"),
            process_generation,
            Digest::of_text("plan"),
            Digest::of_text("compatibility"),
        )
        .unwrap()
    }

    fn binding() -> RadioBinding {
        RadioBinding::new(
            id("binding-1"),
            ProviderIdentity::slack(id("installation-1"), id("team-1"), id("app-1")),
            id("owner-1"),
            id("channel-1"),
            id("thread-1"),
            LocalBindingTarget {
                project_id: id("project-1"),
                environment_id: id("environment-1"),
                environment_generation: 1,
                stable_app_server_id: id("app-server-1"),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan"),
                driver_compatibility_key: Digest::of_text("compatibility"),
            },
            None,
            RadioFence::new(1).unwrap(),
        )
        .unwrap()
    }

    fn ingress(binding: &RadioBinding) -> ProviderInboundEnvelope {
        let conversation = ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        );
        ProviderInboundEnvelope::new(
            id("job-1"),
            id("delivery-1"),
            id("message-1"),
            id("correlation-1"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            conversation,
            ActionSource::OrdinaryMessage,
            InboundAction::message(Some(BoundedText::new("do the work").unwrap()), vec![]).unwrap(),
            Digest::of_text("do the work"),
        )
        .unwrap()
    }

    fn action_ingress(
        binding: &RadioBinding,
        suffix: &str,
        action: InboundAction,
    ) -> ProviderInboundEnvelope {
        ProviderInboundEnvelope::new(
            id(&format!("job-{suffix}")),
            id(&format!("delivery-{suffix}")),
            id(&format!("message-{suffix}")),
            id(&format!("correlation-{suffix}")),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            if matches!(action, InboundAction::Message { .. }) {
                ActionSource::OrdinaryMessage
            } else {
                ActionSource::TextCommand
            },
            action,
            Digest::of_text(suffix),
        )
        .unwrap()
    }

    fn authorized_job(action_kind: ActionKind) -> RadioJob {
        RadioJob {
            job_id: id("job-control"),
            message_id: id("message-control"),
            correlation_id: Some(id("correlation-control")),
            provider_timestamp: timestamp(),
            action_kind,
            state: JobState::Authorized,
            command_id: None,
            driver_sequence: None,
            control_target: None,
            interaction_request_ref: None,
            attachment_refs: Vec::new(),
        }
    }

    fn native_settings_controller(
        root: &TestRoot,
        keys: &MemoryKeyStore,
        driver: FakeDriver,
    ) -> RadioController<FakeDriver> {
        let mut attached = binding();
        attached.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let mut controller = RadioController::create(
            crate::RadioCore::new(attached),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), keys, true).unwrap(),
            root.path().join("staging"),
            driver,
        )
        .unwrap();
        controller
            .accept_provider_capabilities(crate::AcceptedProviderCapabilities::slack(
                controller.core.binding().provider.clone(),
            ))
            .unwrap();
        controller
    }

    fn native_settings_selection(
        controller: &RadioController<FakeDriver>,
        suffix: &str,
    ) -> (ProviderInboundEnvelope, RadioId, Digest, u64) {
        let mut input = action_ingress(
            controller.core.binding(),
            suffix,
            InboundAction::SetModel {
                model_id: id("model-1"),
            },
        );
        input.action_source = ActionSource::HubAuthoredInteraction;
        let revision = controller.native_settings_revision();
        let digest = controller
            .settings_authority_digest(&input.action, revision)
            .unwrap();
        let key =
            crate::mission_control_correlation::MissionControlCorrelationKey::from_bytes([19; 32]);
        let token = key
            .issue(
                crate::mission_control_correlation::MissionControlCorrelationPurpose::Settings,
                crate::mission_control_correlation::MissionControlStaticAction::SetModel,
                digest.as_str().as_bytes(),
                &timestamp(),
            )
            .unwrap();
        input.interaction_correlation_ref = Some(OpaqueRef::new(token.as_str()).unwrap());
        (input, token, digest, revision)
    }

    fn attachment_controller(
        root: &TestRoot,
        keys: &MemoryKeyStore,
        driver: FakeDriver,
    ) -> RadioController<FakeDriver> {
        RadioController::create(
            crate::RadioCore::new(binding()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), keys, true).unwrap(),
            root.path().join("staging"),
            driver,
        )
        .unwrap()
    }

    fn queued_attachment(
        controller: &mut RadioController<FakeDriver>,
    ) -> (ProviderInboundEnvelope, PathBuf) {
        let owned_ref = opaque(&format!(
            "radio-attachment-v1.{}.{}",
            "a".repeat(32),
            "b".repeat(32)
        ));
        let source = controller.attachment_staging.path_for(&owned_ref).unwrap();
        fs::create_dir_all(source.parent().unwrap()).unwrap();
        fs::write(&source, b"owned bytes").unwrap();
        let attachment = crate::InboundAttachment {
            attachment_id: id("attachment-1"),
            owned_ref,
            content_digest: Digest::of_bytes(b"owned bytes"),
            byte_length: 11,
            media_class: crate::MediaClass::Text,
            display_name: "fixture.txt".to_owned(),
            display_name_untrusted: true,
        };
        let input = action_ingress(
            controller.core.binding(),
            "attachment",
            InboundAction::message(
                Some(BoundedText::new("Read the supplied file").unwrap()),
                vec![attachment],
            )
            .unwrap(),
        );
        controller.ingest(input.clone(), timestamp()).unwrap();
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Queued
        );
        (input, source)
    }

    // TC-ACC-RADIO-001 / TC-SEC-RADIO-003: expired input never reaches the
    // agent, and its terminal state cannot outlive its visible failure.
    #[test]
    fn expired_attachment_is_visible_and_durable_without_dispatch() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::new());
        let (input, source) = queued_attachment(&mut controller);
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        let before = controller.core.clone();
        let output = controller.pump(expired.clone()).unwrap();
        assert!(matches!(
            &output[..],
            [ProviderOutboundEnvelope {
                command_id: None,
                presentation: OutboundPresentation::Rejection { text },
                notification_hint: NotificationHint::Attention,
                ..
            }] if text.as_str().contains("expired")
        ));
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Expired
        );
        assert!(controller.driver.dispatched.is_empty());
        assert_eq!(controller.driver.removed_attachments, 0);
        assert!(!source.exists());
        // Reopen with the pre-commit core and the durable outbox to replay a
        // crash after output staging but before the terminal state was saved.
        controller.state_store.write(&before).unwrap();
        drop(controller);
        let mut restored = RadioController::restore(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, false).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        // Restore the expired ingress too: cleanup happens only after the
        // terminal state commits, so it still exists at this crash boundary.
        restored
            .spool
            .put(
                SpoolScope::Ingress,
                &restored.ingress_identity(&input.job_id),
                expired.clone(),
                &serde_json::to_vec(&input).unwrap(),
            )
            .unwrap();
        assert_eq!(restored.pump(expired.clone()).unwrap(), output);
        assert!(restored.pump(expired).unwrap().is_empty());
        assert_eq!(
            restored.core.job(&input.job_id).unwrap().state,
            JobState::Expired
        );
        assert_eq!(restored.core.pending_outbound().count(), 1);
        assert_eq!(
            restored.spool.identities(SpoolScope::Outbox).unwrap().len(),
            1
        );
        assert!(restored.driver.dispatched.is_empty());
    }

    #[test]
    fn expired_attachment_is_settled_before_runtime_authorization_recovery() {
        for retain_unexpired in [false, true] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = attachment_controller(&root, &keys, FakeDriver::new());
            let (input, _) = queued_attachment(&mut controller);
            let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
            if retain_unexpired {
                let fresh = action_ingress(
                    controller.core.binding(),
                    "still-current",
                    InboundAction::message(
                        Some(BoundedText::new("unexpired input").unwrap()),
                        Vec::new(),
                    )
                    .unwrap(),
                );
                controller.ingest(fresh, expired.clone()).unwrap();
            }
            let mut replacement = controller.core.binding().clone();
            replacement.target.environment_generation = 2;
            replacement.target.app_server_process_generation = 2;
            replacement.target.plan_fingerprint = Digest::of_text("new-plan");
            replacement.target.driver_compatibility_key = Digest::of_text("new-driver");
            drop(controller);
            let mut route = replacement_driver_route(2, 2, 2);
            route.plan_fingerprint = replacement.target.plan_fingerprint.clone();
            route.driver_compatibility_digest = replacement.target.driver_compatibility_key.clone();
            let (driver, calls) = RestartDriver::new(route, false);
            let result = RadioController::restore_after_app_server_restart(
                RadioStateStore::open(root.path().join("state")).unwrap(),
                EncryptedSpool::open(root.path().join("spool"), &keys, false).unwrap(),
                root.path().join("staging"),
                driver,
                &replacement,
                &expired,
            );
            let (restored, attention) = result.unwrap();
            assert_eq!(attention.len(), 1);
            assert_eq!(restored.core.binding().target, replacement.target);
            assert_eq!(calls.lock().unwrap().len(), 1);
            assert!(calls.lock().unwrap()[0].recovery_command_id.is_none());
            assert!(restored.core.active_turn().is_none());
            let persisted = RadioStateStore::open(root.path().join("state"))
                .unwrap()
                .read()
                .unwrap()
                .unwrap();
            assert_eq!(
                persisted.job(&input.job_id).unwrap().state,
                JobState::Expired
            );
            assert!(persisted.job(&input.job_id).unwrap().command_id.is_none());
            assert_eq!(persisted.pending_outbound().count(), 1);
            if retain_unexpired {
                assert_eq!(
                    persisted.job(&id("job-still-current")).unwrap().state,
                    JobState::Queued
                );
                assert_eq!(persisted.binding().target, replacement.target);
            } else {
                assert_eq!(persisted.binding().target, replacement.target);
            }
        }
    }

    #[test]
    fn expired_attachment_cannot_commit_without_its_presentation() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::new());
        let (input, source) = queued_attachment(&mut controller);
        let before = controller.core.snapshot_bytes().unwrap();
        let outbox = root.path().join("spool/outbox");
        fs::remove_dir(&outbox).unwrap();
        fs::write(&outbox, b"test-owned storage fault").unwrap();
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        assert!(controller.pump(expired.clone()).is_err());
        assert_eq!(controller.core.snapshot_bytes().unwrap(), before);
        assert_eq!(
            controller
                .state_store
                .read()
                .unwrap()
                .unwrap()
                .snapshot_bytes()
                .unwrap(),
            before
        );
        assert!(source.exists());
        assert!(controller.driver.dispatched.is_empty());
        fs::remove_file(&outbox).unwrap();
        fs::create_dir(&outbox).unwrap();
        assert_eq!(controller.pump(expired).unwrap().len(), 1);
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Expired
        );
    }

    #[test]
    fn expired_attachment_preserves_an_already_dispatched_turn() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::active());
        controller.ingest(ingress(&binding()), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        let active = controller.core.active_turn().cloned();
        assert!(active.is_some());
        let commands = controller.driver.dispatched.len();
        let (input, _) = queued_attachment(&mut controller);
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        assert_eq!(controller.pump(expired).unwrap().len(), 1);
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Expired
        );
        assert_eq!(controller.core.active_turn(), active.as_ref());
        assert_eq!(controller.driver.dispatched.len(), commands);
    }

    // TC-SEC-RADIO-003: permanent rejection is durable, visible and never text-only.
    #[test]
    fn attachment_staging_failure_survives_restart_without_dispatch_or_environment_cleanup() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut driver = FakeDriver::new();
        driver.staging_error = Some(RadioError::new(
            crate::RadioErrorCode::DriverEnforcement,
            false,
            "fixture rejected",
        ));
        let mut controller = attachment_controller(&root, &keys, driver);
        let (input, source) = queued_attachment(&mut controller);
        let output = controller.pump(timestamp()).unwrap();
        assert_eq!(output.len(), 1);
        assert!(matches!(
            output[0].presentation,
            OutboundPresentation::Failure { .. }
        ));
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Failed
        );
        assert!(controller.driver.dispatched.is_empty());
        assert_eq!(controller.driver.removed_attachments, 0);
        assert!(!source.exists());
        drop(controller);
        let mut restored = RadioController::restore(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        assert_eq!(
            restored.core.job(&input.job_id).unwrap().state,
            JobState::Failed
        );
        assert_eq!(restored.core.pending_outbound().count(), 1);
        assert_eq!(
            restored.spool.identities(SpoolScope::Outbox).unwrap().len(),
            1
        );
        assert!(restored.pump(timestamp()).unwrap().is_empty());
        assert!(restored.driver.dispatched.is_empty());
        assert_eq!(restored.driver.removed_attachments, 0);
    }

    #[test]
    fn attachment_transport_failure_keeps_queued_work_for_recovery() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut driver = FakeDriver::new();
        driver.staging_error = Some(RadioError::new(
            crate::RadioErrorCode::DriverSession,
            true,
            "fixture transport loss",
        ));
        let mut controller = attachment_controller(&root, &keys, driver);
        let (input, source) = queued_attachment(&mut controller);
        assert!(controller.pump(timestamp()).unwrap_err().retryable);
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Queued
        );
        assert!(controller.core.pending_outbound().next().is_none());
        assert!(controller.driver.dispatched.is_empty());
        assert!(source.exists());
        drop(controller);
        let mut restored = RadioController::restore(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        restored.pump(timestamp()).unwrap();
        assert_eq!(
            restored.core.job(&input.job_id).unwrap().state,
            JobState::Succeeded
        );
        assert_eq!(restored.driver.staged_attachments, 1);
        assert_eq!(restored.driver.dispatched.len(), 1);
        assert!(!source.exists());
    }

    // TC-ACC-RADIO-003 / TC-SEC-RADIO-004: a lost ACK never replays or reallocates expired ingress.
    #[test]
    fn native_settings_success_is_modal_only_and_duplicate_ack_survives_expiry_and_restart() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = native_settings_controller(&root, &keys, FakeDriver::new());
        let (input, token, digest, revision) = native_settings_selection(&controller, "native");
        let (first_ack, immediate) = controller
            .ingest_native_settings(
                input.clone(),
                token.clone(),
                digest.clone(),
                revision,
                timestamp(),
            )
            .unwrap();
        assert_eq!(first_ack.disposition, AcknowledgementDisposition::Persisted);
        assert!(immediate.is_empty());
        assert!(controller.has_unsettled_settings());
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Succeeded
        );
        assert_eq!(controller.driver.dispatched.len(), 1);
        assert!(controller.core.pending_outbound().next().is_none());
        assert!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .is_empty()
        );
        assert!(
            controller
                .spool
                .identities(SpoolScope::Outbox)
                .unwrap()
                .is_empty()
        );
        drop(controller);
        let mut controller = RadioController::restore(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        let (duplicate, output) = controller
            .ingest_native_settings(input.clone(), token, digest, revision, expired.clone())
            .unwrap();
        assert_eq!(duplicate.disposition, AcknowledgementDisposition::Duplicate);
        assert_eq!(duplicate.durable_ingress_id, first_ack.durable_ingress_id);
        assert!(output.is_empty());
        assert_eq!(controller.native_settings_revision(), 1);
        assert!(controller.pump(expired).unwrap().is_empty());
        assert!(controller.driver.dispatched.is_empty());
        assert!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .is_empty()
        );
        let mut crossed = input;
        crossed.content_digest = Digest::of_text("different-native-selection");
        assert!(
            controller
                .native_settings_duplicate_ack(
                    &crossed.principal.provider,
                    &crossed.principal.user_id,
                    &crossed.job_id,
                    &crossed.delivery_id,
                    &crossed.message_id,
                    &crossed.content_digest,
                    timestamp()
                )
                .is_err()
        );
    }

    #[test]
    fn native_settings_dispatch_rechecks_expiry_and_exact_driver_authority() {
        for expire in [false, true] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = native_settings_controller(&root, &keys, FakeDriver::new());
            let (input, token, digest, revision) = native_settings_selection(&controller, "native");
            controller
                .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
                .unwrap();
            let observed = if expire {
                // Also exceeds ingress retention: rejection must not need its removed/expired content.
                RadioTimestamp::new("2026-09-01T18:00:00Z").unwrap()
            } else {
                controller.driver.route.environment_id = id("different-environment");
                timestamp()
            };
            let output = controller.pump(observed).unwrap();
            assert_eq!(output.len(), 1);
            assert!(matches!(
                output[0].presentation,
                OutboundPresentation::Failure { .. }
            ));
            assert_eq!(output[0].notification_hint, NotificationHint::Attention);
            assert!(controller.driver.dispatched.is_empty());
            assert_eq!(
                controller.core.job(&input.job_id).unwrap().state,
                JobState::Failed
            );
            let durable = controller.state_store.read().unwrap().unwrap();
            assert!(durable.pending_native_settings().is_none());
            assert_eq!(durable.native_settings_revision(), 1);
            assert_eq!(durable.pending_outbound().count(), 1);
        }
    }

    #[test]
    fn native_settings_dispatches_after_runtime_observations_change() {
        for generation in [1, 5] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = native_settings_controller(&root, &keys, FakeDriver::new());
            let (input, token, digest, revision) = native_settings_selection(&controller, "native");
            controller
                .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
                .unwrap();
            controller.driver.route.environment_generation = generation;
            controller.driver.route.app_server_process_generation = generation;
            controller.driver.route.agent_session_connection_generation = 9;
            controller.driver.route.plan_fingerprint = Digest::of_text("current-plan");
            controller.driver.route.driver_compatibility_digest = Digest::of_text("current-driver");
            controller
                .core
                .set_current_plan_fingerprint(Digest::of_text("current-plan"));
            controller.pump(timestamp()).unwrap();
            assert_eq!(controller.driver.dispatched.len(), 1);
            assert!(matches!(
                controller.driver.dispatched[0].command,
                DriverCommand::SetModel { .. }
            ));
            assert_eq!(
                controller.core.job(&input.job_id).unwrap().state,
                JobState::Succeeded
            );
            assert!(controller.core.pending_native_settings().is_none());
        }
    }

    #[test]
    fn native_settings_failed_commit_does_not_publish_memory_or_acknowledge() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = native_settings_controller(&root, &keys, FakeDriver::new());
        let (input, token, digest, revision) = native_settings_selection(&controller, "native");
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(root.path().join("state/radio-state.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(
            controller
                .ingest_native_settings(
                    input.clone(),
                    token.clone(),
                    digest.clone(),
                    revision,
                    timestamp()
                )
                .is_err()
        );
        assert_eq!(controller.native_settings_revision(), 0);
        assert!(controller.core.job(&input.job_id).is_none());
        assert!(controller.driver.dispatched.is_empty());
        lock.unlock().unwrap();
        assert_eq!(
            controller
                .state_store
                .read()
                .unwrap()
                .unwrap()
                .native_settings_revision(),
            0
        );
        controller
            .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
            .unwrap();
        assert_eq!(controller.native_settings_revision(), 1);
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(controller.driver.dispatched.len(), 1);
    }

    #[test]
    fn native_settings_refusal_retains_attention_and_consumed_revision() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = native_settings_controller(
            &root,
            &keys,
            FakeDriver::thread_operation(DriverOperationState::Refused),
        );
        let (input, token, digest, revision) = native_settings_selection(&controller, "native");
        controller
            .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
            .unwrap();
        let output = controller.pump(timestamp()).unwrap();
        assert_eq!(output.len(), 1);
        assert!(matches!(
            output[0].presentation,
            OutboundPresentation::Failure { .. }
        ));
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Failed
        );
        let durable = controller.state_store.read().unwrap().unwrap();
        assert_eq!(durable.native_settings_revision(), 1);
        assert!(durable.pending_native_settings().is_none());
        assert_eq!(durable.pending_outbound().count(), 1);
    }

    #[test]
    fn native_settings_uncertain_reconnect_preserves_retained_active_turn() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = native_settings_controller(&root, &keys, FakeDriver::active());
        let work = ingress(controller.core.binding());
        controller.ingest(work.clone(), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        let active = controller.core.active_turn().cloned().unwrap();
        let (input, token, digest, revision) = native_settings_selection(&controller, "native");
        controller
            .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
            .unwrap();
        assert!(
            controller
                .dispatch_job(input.job_id.clone(), &timestamp())
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Dispatched
        );
        let expected_binding = controller.core.binding().clone();
        drop(controller);
        let (driver, _) = RestartDriver::new(replacement_driver_route(1, 1, 2), true);
        let (controller, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            driver,
            &expected_binding,
            &timestamp(),
        )
        .unwrap();
        assert_eq!(attention.len(), 1);
        assert!(matches!(
            attention[0].presentation,
            OutboundPresentation::Failure { .. }
        ));
        assert_eq!(controller.core.active_turn(), Some(&active));
        assert_eq!(
            controller.core.job(&work.job_id).unwrap().state,
            JobState::Running
        );
        assert_eq!(
            controller.core.job(&input.job_id).unwrap().state,
            JobState::Failed
        );
        assert_eq!(controller.native_settings_revision(), 1);
        assert!(!controller.has_unsettled_settings());
        assert!(controller.core.pending_native_settings().is_none());
        assert_eq!(
            controller
                .state_store
                .read()
                .unwrap()
                .unwrap()
                .pending_outbound()
                .filter(|pending| pending.job_id == input.job_id)
                .count(),
            1
        );
    }

    #[test]
    fn native_settings_failure_requires_durable_outbox_before_terminal_state() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = native_settings_controller(
            &root,
            &keys,
            FakeDriver::thread_operation(DriverOperationState::Refused),
        );
        let (input, token, digest, revision) = native_settings_selection(&controller, "native");
        controller
            .ingest_native_settings(input.clone(), token, digest, revision, timestamp())
            .unwrap();
        let expected_binding = controller.core.binding().clone();
        let outbox = root.path().join("spool/outbox");
        let retained_outbox = root.path().join("retained-outbox");
        fs::rename(&outbox, &retained_outbox).unwrap();
        fs::write(&outbox, b"simulate unavailable outbox storage").unwrap();
        assert!(controller.pump(timestamp()).is_err());
        let durable = controller.state_store.read().unwrap().unwrap();
        assert_eq!(
            durable.job(&input.job_id).unwrap().state,
            JobState::Dispatched
        );
        assert!(durable.pending_native_settings().is_some());
        assert_eq!(durable.native_settings_revision(), 1);
        assert_eq!(controller.driver.dispatched.len(), 1);
        drop(controller);
        fs::remove_file(&outbox).unwrap();
        fs::rename(&retained_outbox, &outbox).unwrap();
        let (driver, _) = RestartDriver::new(replacement_driver_route(1, 1, 2), false);
        let (controller, output) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            driver,
            &expected_binding,
            &timestamp(),
        )
        .unwrap();
        assert_eq!(output.len(), 1);
        assert!(matches!(
            output[0].presentation,
            OutboundPresentation::Failure { .. }
        ));
        assert!(controller.core.pending_native_settings().is_none());
        let durable = controller.state_store.read().unwrap().unwrap();
        assert_eq!(durable.native_settings_revision(), 1);
        assert_eq!(
            durable.job(&input.job_id).unwrap().state,
            JobState::Interrupted
        );
        assert_eq!(durable.pending_outbound().count(), 1);
    }

    #[test]
    fn connected_controller_dispatches_with_older_and_newer_cached_observations() {
        for (core_generation, driver_generation) in [(1, 3), (5, 3)] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut binding = binding();
            binding.target.environment_generation = core_generation;
            binding.target.app_server_process_generation = core_generation;
            let mut driver = FakeDriver::new();
            driver.route.environment_generation = driver_generation;
            driver.route.app_server_process_generation = driver_generation;
            driver.route.plan_fingerprint = Digest::of_text("current-plan");
            driver.route.driver_compatibility_digest = Digest::of_text("current-driver");
            let mut controller = RadioController::create(
                crate::RadioCore::new(binding.clone()),
                RadioStateStore::open(root.path().join("state")).unwrap(),
                EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
                root.path().join("staging"),
                driver,
            )
            .unwrap();
            controller.ingest(ingress(&binding), timestamp()).unwrap();
            let output = controller.pump(timestamp()).unwrap();
            assert_eq!(controller.driver.dispatched.len(), 1);
            assert_eq!(
                controller.core.job(&id("job-1")).unwrap().state,
                JobState::Succeeded
            );
            assert!(
                output
                    .iter()
                    .any(|item| matches!(item.presentation, OutboundPresentation::Final { .. }))
            );
        }
    }

    #[test]
    fn current_attachment_actions_map_to_exact_driver_commands_and_bindings() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let controller = RadioController::create(
            crate::RadioCore::new(binding),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();

        for (action, expected) in [
            (
                InboundAction::message(
                    Some(BoundedText::new("continue the exact thread").unwrap()),
                    vec![],
                )
                .unwrap(),
                DriverCommand::resume(
                    Some(BoundedText::new("continue the exact thread").unwrap()),
                    vec![],
                )
                .unwrap(),
            ),
            (InboundAction::ForkThread, DriverCommand::ForkThread),
            (InboundAction::ArchiveThread, DriverCommand::ArchiveThread),
            (InboundAction::DeleteThread, DriverCommand::DeleteThread),
            (InboundAction::ListModels, DriverCommand::ListModels),
            (
                InboundAction::SetModel {
                    model_id: id("gpt-5.6-codex"),
                },
                DriverCommand::SetModel {
                    model_id: id("gpt-5.6-codex"),
                },
            ),
            (
                InboundAction::SetEffort {
                    effort: id("xhigh"),
                },
                DriverCommand::SetEffort {
                    effort: id("xhigh"),
                },
            ),
        ] {
            let command = controller
                .build_command(&authorized_job(action.kind()), &action)
                .unwrap();
            assert_eq!(command, expected);
            if matches!(command, DriverCommand::ListModels) {
                assert!(matches!(
                    controller.driver_binding(&command).unwrap(),
                    DriverBinding::Route(_)
                ));
            } else {
                assert!(matches!(
                    controller.driver_binding(&command).unwrap(),
                    DriverBinding::Existing(_)
                ));
            }
        }
    }

    #[test]
    fn applied_fork_preserves_the_source_attachment_for_a_new_provider_root() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let state_path = root.path().join("state");
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::thread_operation(DriverOperationState::Applied),
        )
        .unwrap();

        controller
            .ingest(
                action_ingress(&binding, "fork", InboundAction::ForkThread),
                timestamp(),
            )
            .unwrap();
        let output = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &output[0].presentation,
            OutboundPresentation::Status { text } if text.as_str().contains("forked")
        ));
        let fork = opaque("codex-fork-thread-reference-0001");
        assert_eq!(
            controller.core().binding().codex_thread_ref.as_ref(),
            binding.codex_thread_ref.as_ref()
        );
        assert_eq!(controller.core().thread_generation(), 1);

        let restored = RadioStateStore::open(&state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert_eq!(
            restored.binding().codex_thread_ref.as_ref(),
            binding.codex_thread_ref.as_ref()
        );
        assert_eq!(
            restored.last_thread_fork(),
            Some((
                &opaque("codex-thread-reference-0001"),
                &opaque("codex-fork-thread-reference-0001")
            ))
        );

        assert!(
            controller
                .acknowledge_thread_fork_projection(
                    &opaque("codex-thread-reference-0001"),
                    &fork,
                    1,
                )
                .unwrap()
        );
        let acknowledged = RadioStateStore::open(&state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(acknowledged.last_thread_fork().is_none());
        assert_eq!(
            acknowledged.binding().codex_thread_ref.as_ref(),
            binding.codex_thread_ref.as_ref()
        );
    }

    #[test]
    fn restart_terminalizes_an_uncertain_fork_without_replaying_it() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        let source_thread = opaque("codex-thread-reference-0001");
        binding.codex_thread_ref = Some(source_thread.clone());
        let state_path = root.path().join("uncertain-fork-state");
        let spool_path = root.path().join("uncertain-fork-spool");
        let staging_path = root.path().join("uncertain-fork-staging");
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            LostForkResultDriver {
                route: driver_route(),
            },
        )
        .unwrap();
        let fork_job_id = id("job-uncertain-fork");

        controller
            .ingest(
                action_ingress(&binding, "uncertain-fork", InboundAction::ForkThread),
                timestamp(),
            )
            .unwrap();
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller.core().job(&fork_job_id).unwrap().state,
            JobState::Dispatched
        );
        drop(controller);

        let mut restored = RadioController::restore(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            FakeDriver::new(),
        )
        .unwrap();
        restored.recover_uncertain_forks(&timestamp()).unwrap();
        let recovered = restored.recover_pending_outbound(&timestamp()).unwrap();

        assert_eq!(
            restored.core().job(&fork_job_id).unwrap().state,
            JobState::Failed
        );
        assert_eq!(
            restored.core().binding().codex_thread_ref.as_ref(),
            Some(&source_thread)
        );
        assert!(restored.core().last_thread_fork().is_none());
        assert_eq!(recovered.len(), 1);
        assert!(matches!(
            &recovered[0].presentation,
            OutboundPresentation::Failure { text }
                if text.as_str().contains("outcome is uncertain")
                    && text.as_str().contains("was not replayed")
        ));

        restored.recover_uncertain_forks(&timestamp()).unwrap();
        restored
            .ingest(
                action_ingress(&binding, "after-uncertain-fork", InboundAction::Status),
                timestamp(),
            )
            .unwrap();
        assert!(!restored.pump(timestamp()).unwrap().is_empty());
    }

    #[test]
    fn explicit_new_starts_only_from_an_unattached_slack_root() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("new-state")).unwrap(),
            EncryptedSpool::open(root.path().join("new-spool"), &keys, true).unwrap(),
            root.path().join("new-staging"),
            FakeDriver::new(),
        )
        .unwrap();
        let explicit_new = ProviderInboundEnvelope::new(
            id("job-new"),
            id("delivery-new"),
            id("message-new"),
            id("correlation-new"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::TextCommand,
            InboundAction::NewThread {
                text: BoundedText::new("start explicit work").unwrap(),
            },
            Digest::of_text("new explicit work"),
        )
        .unwrap();

        let (acknowledgement, immediate) = controller.ingest(explicit_new, timestamp()).unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::Persisted
        );
        assert!(immediate.is_empty());
        controller.pump(timestamp()).unwrap();
        assert_eq!(
            controller.core().binding().codex_thread_ref,
            Some(opaque("codex-thread-reference-0001"))
        );

        let attached_new = ProviderInboundEnvelope::new(
            id("job-new-again"),
            id("delivery-new-again"),
            id("message-new-again"),
            id("correlation-new-again"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            ActionSource::TextCommand,
            InboundAction::NewThread {
                text: BoundedText::new("must not remap this root").unwrap(),
            },
            Digest::of_text("new attached work"),
        )
        .unwrap();
        let (rejected, output) = controller.ingest(attached_new, timestamp()).unwrap();
        assert_eq!(
            rejected.disposition,
            AcknowledgementDisposition::PermanentlyRejected
        );
        assert!(matches!(
            &output[0].presentation,
            OutboundPresentation::Rejection { text }
                if text.as_str().contains("unattached Slack root")
        ));
        assert_eq!(
            controller.core().binding().codex_thread_ref,
            Some(opaque("codex-thread-reference-0001"))
        );
    }

    #[test]
    fn bound_thread_actions_are_rejected_before_dispatch_when_attachment_is_empty() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        let action = InboundAction::ArchiveThread;
        let envelope = ProviderInboundEnvelope::new(
            id("job-archive"),
            id("delivery-archive"),
            id("message-archive"),
            id("correlation-archive"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::TextCommand,
            action,
            Digest::of_text("archive"),
        )
        .unwrap();

        let (acknowledgement, outbound) = controller.ingest(envelope, timestamp()).unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::PermanentlyRejected
        );
        assert!(matches!(
            &outbound[0].presentation,
            OutboundPresentation::Rejection { text }
                if text.as_str().contains(RadioErrorCode::DriverConflict.as_str())
        ));
    }

    #[test]
    fn only_applied_thread_operations_create_durable_tombstones() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let state_path = root.path().join("applied-state");
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(root.path().join("applied-spool"), &keys, true).unwrap(),
            root.path().join("applied-staging"),
            FakeDriver::thread_operation(DriverOperationState::Applied),
        )
        .unwrap();

        controller
            .ingest(
                action_ingress(&binding, "archive", InboundAction::ArchiveThread),
                timestamp(),
            )
            .unwrap();
        controller.pump(timestamp()).unwrap();
        assert_eq!(
            controller.core().thread_lifecycle(),
            ThreadLifecycle::Archived
        );
        assert_eq!(
            RadioStateStore::open(&state_path)
                .unwrap()
                .read()
                .unwrap()
                .unwrap()
                .thread_lifecycle(),
            ThreadLifecycle::Archived
        );

        let (rejected, _) = controller
            .ingest(
                action_ingress(
                    &binding,
                    "continuation",
                    InboundAction::message(
                        Some(BoundedText::new("must not continue").unwrap()),
                        vec![],
                    )
                    .unwrap(),
                ),
                timestamp(),
            )
            .unwrap();
        assert_eq!(
            rejected.disposition,
            AcknowledgementDisposition::PermanentlyRejected
        );
        let (status, _) = controller
            .ingest(
                action_ingress(&binding, "status", InboundAction::Status),
                timestamp(),
            )
            .unwrap();
        assert_eq!(status.disposition, AcknowledgementDisposition::Persisted);

        controller
            .ingest(
                action_ingress(&binding, "delete", InboundAction::DeleteThread),
                timestamp(),
            )
            .unwrap();
        controller.pump(timestamp()).unwrap();
        assert_eq!(
            controller.core().thread_lifecycle(),
            ThreadLifecycle::Deleted
        );

        let refused_path = root.path().join("refused-state");
        let mut refused = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&refused_path).unwrap(),
            EncryptedSpool::open(root.path().join("refused-spool"), &keys, false).unwrap(),
            root.path().join("refused-staging"),
            FakeDriver::thread_operation(DriverOperationState::Refused),
        )
        .unwrap();
        refused
            .ingest(
                action_ingress(&binding, "refused-archive", InboundAction::ArchiveThread),
                timestamp(),
            )
            .unwrap();
        refused.pump(timestamp()).unwrap();
        assert_eq!(refused.core().thread_lifecycle(), ThreadLifecycle::Active);
    }

    #[test]
    fn queued_continuation_never_dispatches_across_an_inflight_archive() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::pending_thread_operation(DriverOperationState::Applied),
        )
        .unwrap();
        controller
            .ingest(
                action_ingress(&binding, "archive", InboundAction::ArchiveThread),
                timestamp(),
            )
            .unwrap();
        controller
            .ingest(
                action_ingress(
                    &binding,
                    "queued-continuation",
                    InboundAction::message(
                        Some(BoundedText::new("must stay queued").unwrap()),
                        vec![],
                    )
                    .unwrap(),
                ),
                timestamp(),
            )
            .unwrap();

        controller.pump(timestamp()).unwrap();
        assert_eq!(
            controller.core().thread_lifecycle(),
            ThreadLifecycle::Archived
        );
        assert_eq!(
            controller
                .core()
                .job(&id("job-queued-continuation"))
                .unwrap()
                .state,
            JobState::Queued
        );

        controller.pump(timestamp()).unwrap();
        assert_eq!(
            controller
                .core()
                .job(&id("job-queued-continuation"))
                .unwrap()
                .state,
            JobState::Cancelled
        );
        assert!(controller.core().active_turn().is_none());
    }

    #[test]
    fn provider_redelivery_may_change_transport_metadata_but_not_logical_content() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();

        controller.ingest(ingress(&binding), timestamp()).unwrap();

        let mut redelivery = ingress(&binding);
        redelivery.delivery_id = id("delivery-2");
        redelivery.received_at = RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap();
        let (acknowledgement, outbound) = controller
            .ingest(
                redelivery.clone(),
                RadioTimestamp::new("2026-08-23T18:00:02Z").unwrap(),
            )
            .unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::Duplicate
        );
        assert_eq!(acknowledgement.delivery_id, id("delivery-2"));
        assert!(outbound.is_empty());

        redelivery.content_digest = Digest::of_text("other logical content");
        assert_eq!(
            controller
                .ingest(
                    redelivery,
                    RadioTimestamp::new("2026-08-23T18:00:03Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    #[test]
    fn queued_source_continuation_stays_on_the_source_after_a_fork() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("fork-queue-state")).unwrap(),
            EncryptedSpool::open(root.path().join("fork-queue-spool"), &keys, true).unwrap(),
            root.path().join("fork-queue-staging"),
            FakeDriver::pending_thread_operation(DriverOperationState::Applied),
        )
        .unwrap();
        controller
            .ingest(
                action_ingress(&binding, "fork-then-continue", InboundAction::ForkThread),
                timestamp(),
            )
            .unwrap();
        controller
            .ingest(
                action_ingress(
                    &binding,
                    "continuation-after-fork",
                    InboundAction::message(
                        Some(BoundedText::new("continue in the source").unwrap()),
                        Vec::new(),
                    )
                    .unwrap(),
                ),
                timestamp(),
            )
            .unwrap();

        let fork_output = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &fork_output[0].presentation,
            OutboundPresentation::Status { text } if text.as_str().contains("forked")
        ));
        let fork_thread = opaque("codex-fork-thread-reference-0001");
        assert_eq!(
            controller.core().binding().codex_thread_ref.as_ref(),
            binding.codex_thread_ref.as_ref()
        );
        assert_eq!(
            controller.core().last_thread_fork(),
            Some((binding.codex_thread_ref.as_ref().unwrap(), &fork_thread))
        );
        assert_eq!(
            controller
                .core()
                .job(&id("job-continuation-after-fork"))
                .unwrap()
                .state,
            JobState::Queued
        );

        assert!(!controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller
                .core()
                .job(&id("job-continuation-after-fork"))
                .unwrap()
                .state,
            JobState::Running
        );
        assert!(controller.core().active_turn().is_some());
        assert_eq!(
            controller.core().binding().codex_thread_ref.as_ref(),
            binding.codex_thread_ref.as_ref()
        );
    }

    #[test]
    fn stale_control_is_durably_rejected_without_stopping_the_controller() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        let mut stale = ingress(&binding);
        stale.job_id = id("job-stale-steer");
        stale.delivery_id = id("delivery-stale-steer");
        stale.message_id = id("message-stale-steer");
        stale.correlation_id = id("correlation-stale-steer");
        stale.action_source = ActionSource::TextCommand;
        stale.action = InboundAction::steer(BoundedText::new("steer text").unwrap());
        stale.content_digest = Digest::of_text("stale steer");

        let (acknowledgement, outbound) = controller.ingest(stale, timestamp()).unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::PermanentlyRejected
        );
        assert_eq!(
            controller.core().job(&id("job-stale-steer")).unwrap().state,
            JobState::Failed
        );
        assert!(matches!(
            &outbound[0].presentation,
            OutboundPresentation::Rejection { text }
                if text.as_str().contains(RadioErrorCode::StaleTurn.as_str())
        ));
    }

    fn active_work_controller(
        root: &TestRoot,
        keys: &MemoryKeyStore,
        observed: bool,
    ) -> RadioController<FakeDriver> {
        let mut core = crate::RadioCore::new(binding());
        if observed {
            core.register_observed_turn(
                opaque("codex-thread-reference-0001"),
                crate::ActiveTurn {
                    radio_job_id: None,
                    turn_ref: opaque("codex-turn-reference-00001"),
                    turn_generation: 1,
                    app_server_process_generation: 1,
                    radio_fence: RadioFence::new(1).unwrap(),
                },
            )
            .unwrap();
        }
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        if !observed {
            controller.ingest(ingress(&binding()), timestamp()).unwrap();
            controller.pump(timestamp()).unwrap();
        }
        controller
    }

    // TC-ACC-RADIO-003: a native reply may precede the Slack delivery receipt.
    #[test]
    fn async_question_closes_the_original_delivered_card_and_preserves_its_sibling() {
        for observed in [false, true] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = active_work_controller(&root, &keys, observed);
            let turn = controller.core.active_turn().unwrap();
            let target = TurnTarget::new(turn.turn_ref.clone(), turn.turn_generation).unwrap();
            let questions = [crate::InteractiveQuestion {
                question_id: id("answer"),
                text: BoundedText::new("Choose a sample").unwrap(),
                response_mode: crate::QuestionResponseMode::FreeText,
                options: vec![],
                choice_details: None,
            }];
            let first = opaque("question-request-first");
            let sibling = opaque("question-request-sibling");
            let card = controller
                .stage_async_question(&target, &first, &questions, &timestamp())
                .unwrap()
                .remove(0);
            controller
                .stage_async_question(&target, &sibling, &questions, &timestamp())
                .unwrap();
            controller.core.invalidate_resolved_server_request(&first);
            assert!(controller.pump(timestamp()).unwrap().is_empty());
            let message_id = id("1234567890.000002");
            controller
                .record_delivery(
                    &ProviderDeliveryReceipt::new(
                        card.presentation_id,
                        card.job_id,
                        card.command_id,
                        DeliveryState::Delivered,
                        Some(message_id.clone()),
                        timestamp(),
                        None,
                    )
                    .unwrap(),
                )
                .unwrap();

            // Retained state must survive reconnect with a late receipt.
            controller.core =
                crate::RadioCore::restore(&controller.core.snapshot_bytes().unwrap()).unwrap();
            let closed = controller.pump(timestamp()).unwrap();
            assert_eq!(closed.len(), 1);
            assert_eq!(
                closed[0].presentation,
                OutboundPresentation::QuestionClosed {
                    provider_message_id: message_id
                }
            );
            assert_eq!(
                ProviderOutboundEnvelope::from_json(&serde_json::to_value(&closed[0]).unwrap())
                    .unwrap(),
                closed[0]
            );
            assert_eq!(controller.core.async_question_cards.len(), 1);
            assert!(
                controller
                    .core
                    .async_question_cards
                    .values()
                    .all(|card| card.request_ref == sibling && !card.closed)
            );
            assert!(controller.pump(timestamp()).unwrap().is_empty());
        }
    }

    fn interrupted_turn(controller: &RadioController<FakeDriver>) -> DriverEventEnvelope {
        let active = controller.core.active_turn().unwrap();
        let command_id = active.radio_job_id.as_ref().map_or_else(
            || id("observation:environment-stop"),
            |job_id| {
                controller
                    .core
                    .job(job_id)
                    .unwrap()
                    .command_id
                    .clone()
                    .unwrap()
            },
        );
        DriverEventEnvelope::new_thread(
            command_id,
            20,
            &controller.driver.route,
            controller.core.binding().codex_thread_ref.clone().unwrap(),
            active.turn_generation,
            DriverEvent::Terminal {
                target: TurnTarget::new(active.turn_ref.clone(), active.turn_generation).unwrap(),
                outcome: DriverTerminalOutcome::Interrupted,
                text: BoundedText::new("The exact task was interrupted.").unwrap(),
                error_code: None,
            },
            timestamp(),
        )
        .unwrap()
    }

    #[test]
    fn held_control_checks_actual_turn_and_writer_before_io() {
        for (field, value, action) in [
            (
                "radioJobId",
                serde_json::json!("another-job"),
                InboundAction::interrupt(),
            ),
            (
                "turnRef",
                serde_json::json!("another-turn-reference"),
                InboundAction::interrupt(),
            ),
            (
                "turnGeneration",
                serde_json::json!(2),
                InboundAction::interrupt(),
            ),
            (
                "radioFence",
                serde_json::json!(2),
                InboundAction::interrupt(),
            ),
            (
                "turnRef",
                serde_json::json!("completed-turn-reference"),
                InboundAction::message(Some(BoundedText::new("status update?").unwrap()), vec![])
                    .unwrap(),
            ),
        ] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = active_work_controller(&root, &keys, true);
            let ingress = action_ingress(controller.core.binding(), "held-control", action);
            controller.ingest(ingress, timestamp()).unwrap();
            let mut snapshot: serde_json::Value =
                serde_json::from_slice(&controller.core.snapshot_bytes().unwrap()).unwrap();
            let job = snapshot["jobs"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|job| job["jobId"] == "job-held-control")
                .unwrap();
            job["controlTarget"][field] = value;
            controller.core =
                crate::RadioCore::restore(&serde_json::to_vec(&snapshot).unwrap()).unwrap();
            let output = controller.pump(timestamp()).unwrap();
            assert!(controller.driver.dispatched.is_empty(), "{field}");
            assert_eq!(
                controller.core.job(&id("job-held-control")).unwrap().state,
                JobState::Failed,
                "{field}"
            );
            assert!(matches!(
                output[0].presentation,
                OutboundPresentation::Failure { .. }
            ));
        }
    }

    #[test]
    fn interrupted_turn_outbox_failure_preserves_durable_active_work() {
        for observed in [false, true] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let mut controller = active_work_controller(&root, &keys, observed);
            let active = controller.core.active_turn().cloned();
            let terminal = interrupted_turn(&controller);
            let outbox = root.path().join("spool/outbox");
            let retained_outbox = root.path().join("retained-outbox");
            fs::rename(&outbox, &retained_outbox).unwrap();
            fs::write(&outbox, b"simulate unavailable outbox storage").unwrap();
            assert_eq!(
                controller
                    .process_event(terminal.clone(), &timestamp())
                    .unwrap_err()
                    .code,
                RadioErrorCode::Storage
            );
            let persisted = RadioStateStore::open(root.path().join("state"))
                .unwrap()
                .read()
                .unwrap()
                .unwrap();
            assert_eq!(persisted.active_turn(), active.as_ref());
            assert!(!persisted.is_quiescent_for_environment_restart());
            fs::remove_file(&outbox).unwrap();
            fs::rename(&retained_outbox, &outbox).unwrap();
            controller.core = persisted;
            let output = controller.process_event(terminal, &timestamp()).unwrap();
            let persisted = RadioStateStore::open(root.path().join("state"))
                .unwrap()
                .read()
                .unwrap()
                .unwrap();
            assert!(persisted.is_quiescent_for_environment_restart());
            assert!(
                persisted
                    .pending_outbound_by_id(&output[0].presentation_id)
                    .is_some()
            );
            assert!(
                controller
                    .recover_pending_outbound(&timestamp())
                    .unwrap()
                    .iter()
                    .any(|pending| pending.presentation_id == output[0].presentation_id)
            );
        }
    }

    #[test]
    fn configured_statusline_is_included_in_slack_status() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        controller.set_statusline(Some(
            BoundedText::new("gpt-test high · /workspace").unwrap(),
        ));

        let status = ProviderInboundEnvelope::new(
            id("job-status"),
            id("delivery-status"),
            id("message-status"),
            id("correlation-status"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::TextCommand,
            InboundAction::Status,
            Digest::of_text("status"),
        )
        .unwrap();
        let (_, immediate) = controller.ingest(status, timestamp()).unwrap();
        assert!(immediate.is_empty());
        let output = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &output[0].presentation,
            OutboundPresentation::Status { text }
                if text.as_str().contains("Codex 0.150.1")
                    && text.as_str().ends_with("\ngpt-test high · /workspace")
        ));
    }

    #[test]
    fn idle_status_clears_a_durable_unowned_turn() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let thread_ref = opaque("codex-thread-reference-observed-idle");
        let mut binding = binding();
        binding.codex_thread_ref = Some(thread_ref.clone());
        let mut core = crate::RadioCore::new(binding.clone());
        core.register_observed_turn(
            thread_ref,
            crate::ActiveTurn {
                radio_job_id: None,
                turn_ref: opaque("codex-turn-reference-observed-idle"),
                turn_generation: 2,
                app_server_process_generation: 1,
                radio_fence: binding.radio_fence,
            },
        )
        .unwrap();
        let state_path = root.path().join("idle-observed-state");
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(root.path().join("idle-observed-spool"), &keys, true).unwrap(),
            root.path().join("idle-observed-staging"),
            FakeDriver::new(),
        )
        .unwrap();

        controller
            .ingest(
                action_ingress(&binding, "idle-observed-status", InboundAction::Status),
                timestamp(),
            )
            .unwrap();
        let output = controller.pump(timestamp()).unwrap();

        assert!(matches!(
            &output[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Status { .. },
                ..
            }]
        ));
        assert!(controller.core().active_turn().is_none());
        assert!(
            RadioStateStore::open(state_path)
                .unwrap()
                .read()
                .unwrap()
                .unwrap()
                .active_turn()
                .is_none()
        );
    }

    #[test]
    fn peer_terminal_preserves_approval_and_clears_active_state_without_a_user_final() {
        for peer_only in [false, true] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let state_path = root.path().join("peer-observed-state");
            let thread = opaque("native-peer-thread");
            let target = TurnTarget::new(opaque("native-peer-turn-id"), 1).unwrap();
            let observation = id("observation:peer-turn");
            let mut driver = FakeDriver::active();
            driver.peer_only = peer_only;
            for (sequence, event) in [
                DriverEvent::ActiveTurnObserved {
                    turn: target.clone(),
                },
                DriverEvent::InnerApprovalRequest {
                    target: target.clone(),
                    request_ref: opaque("native-peer-approval"),
                    text: BoundedText::new("Approve this native action?").unwrap(),
                },
            ]
            .into_iter()
            .enumerate()
            {
                driver.pending.push_back(
                    DriverEventEnvelope::new_thread(
                        observation.clone(),
                        sequence as u64,
                        &driver_route(),
                        thread.clone(),
                        1,
                        event,
                        timestamp(),
                    )
                    .unwrap(),
                );
            }
            let mut controller = RadioController::create(
                crate::RadioCore::new(binding()),
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(root.path().join("peer-spool"), &keys, true).unwrap(),
                root.path().join("peer-staging"),
                driver,
            )
            .unwrap();
            let pending = controller.pump(timestamp()).unwrap();
            assert!(pending.iter().any(|event| matches!(
                event.presentation,
                OutboundPresentation::InnerApproval { .. }
            )));
            assert!(controller.core().active_turn().is_some());
            controller.driver.pending.push_back(
                DriverEventEnvelope::new_thread(
                    observation,
                    2,
                    &driver_route(),
                    thread,
                    1,
                    DriverEvent::Terminal {
                        target,
                        outcome: DriverTerminalOutcome::Succeeded,
                        text: BoundedText::new("Native result text").unwrap(),
                        error_code: None,
                    },
                    timestamp(),
                )
                .unwrap(),
            );
            let output = controller.pump(timestamp()).unwrap();
            assert_eq!(
                output
                    .iter()
                    .filter(|event| matches!(
                        event.presentation,
                        OutboundPresentation::Final { .. }
                    ))
                    .count(),
                usize::from(!peer_only)
            );
            assert!(controller.core().active_turn().is_none());
            assert!(
                RadioStateStore::open(&state_path)
                    .unwrap()
                    .read()
                    .unwrap()
                    .unwrap()
                    .active_turn()
                    .is_none()
            );
        }
    }

    #[test]
    fn externally_observed_approval_recovers_resolves_and_completes_without_job_ownership() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("observed-approval-state");
        let spool_path = root.path().join("observed-approval-spool");
        let staging_path = root.path().join("observed-approval-staging");
        let binding = binding();
        let thread_ref = opaque("codex-thread-reference-external-approval");
        let target = TurnTarget::new(opaque("codex-turn-reference-external-approval"), 1).unwrap();
        let observation_id = id("observation:external-approval");
        let request_ref = opaque("approval-request-external-client");
        let route = driver_route();
        let mut driver = ResolutionOrderDriver::active();
        driver.inner.pending.extend([
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                0,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::ActiveTurnObserved {
                    turn: target.clone(),
                },
                timestamp(),
            )
            .unwrap(),
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                1,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::InnerApprovalRequest {
                    target: target.clone(),
                    request_ref: request_ref.clone(),
                    text: BoundedText::new("Allow the external turn action?").unwrap(),
                },
                timestamp(),
            )
            .unwrap(),
        ]);
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            driver,
        )
        .unwrap();

        let approval = controller.pump(timestamp()).unwrap();
        let correlation = approval
            .iter()
            .find_map(|envelope| match envelope {
                ProviderOutboundEnvelope {
                    job_id,
                    command_id: Some(command_id),
                    presentation:
                        OutboundPresentation::InnerApproval {
                            interaction_correlation_ref,
                            ..
                        },
                    notification_hint: NotificationHint::Attention,
                    ..
                } if job_id == &observation_id && command_id == &observation_id => {
                    Some(interaction_correlation_ref.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("observed approval was not projected: {approval:?}"));
        assert!(approval.iter().any(|envelope| matches!(
            envelope.presentation,
            OutboundPresentation::ActiveTurn { .. }
        )));
        assert!(controller.core().job(&observation_id).is_none());
        assert_eq!(
            controller
                .core()
                .active_turn()
                .and_then(|turn| turn.radio_job_id.as_ref()),
            None
        );
        drop(controller);

        let mut controller = RadioController::restore(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            ResolutionOrderDriver::active(),
        )
        .unwrap();
        assert_eq!(
            controller.recover_pending_outbound(&timestamp()).unwrap(),
            approval
        );
        let response_job_id = id("job-external-approval-response");
        let response = ProviderInboundEnvelope::new(
            response_job_id.clone(),
            id("delivery-external-approval-response"),
            id("message-external-approval-response"),
            id("correlation-external-approval-response"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: correlation,
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
            },
            Digest::of_text("external approval response"),
        )
        .unwrap();
        controller.ingest(response, timestamp()).unwrap();
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller.core().job(&response_job_id).unwrap().state,
            JobState::Succeeded
        );
        assert!(controller.core().job(&observation_id).is_none());

        controller.driver.inner.pending.push_back(
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                2,
                &route,
                thread_ref,
                1,
                DriverEvent::Terminal {
                    target,
                    outcome: DriverTerminalOutcome::Succeeded,
                    text: BoundedText::new("external turn complete").unwrap(),
                    error_code: None,
                },
                timestamp(),
            )
            .unwrap(),
        );
        let completion = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &completion[..],
            [ProviderOutboundEnvelope {
                job_id,
                command_id: Some(command_id),
                presentation: OutboundPresentation::Final { text, .. },
                notification_hint: NotificationHint::Normal,
                ..
            }] if job_id == &observation_id
                && command_id == &observation_id
                && text.as_str() == "external turn complete"
        ));
        assert!(controller.core().active_turn().is_none());
        assert!(controller.core().job(&observation_id).is_none());
    }

    #[test]
    fn externally_observed_question_is_projected_without_job_ownership() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let thread_ref = opaque("codex-thread-reference-external-question");
        let target = TurnTarget::new(opaque("codex-turn-reference-external-question"), 1).unwrap();
        let observation_id = id("observation:external-question");
        let route = driver_route();
        let mut driver = FakeDriver::active();
        driver.pending.extend([
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                0,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::ActiveTurnObserved {
                    turn: target.clone(),
                },
                timestamp(),
            )
            .unwrap(),
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                1,
                &route,
                thread_ref,
                1,
                DriverEvent::RequestUserInput {
                    target,
                    request_ref: opaque("question-request-external-client"),
                    questions: vec![crate::InteractiveQuestion {
                        choice_details: None,
                        question_id: id("question-external-client"),
                        text: BoundedText::new("Which path should Codex use?").unwrap(),
                        response_mode: crate::QuestionResponseMode::SingleChoice,
                        options: vec![
                            BoundedText::new("first").unwrap(),
                            BoundedText::new("second").unwrap(),
                        ],
                    }],
                },
                timestamp(),
            )
            .unwrap(),
        ]);
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding),
            RadioStateStore::open(root.path().join("observed-question-state")).unwrap(),
            EncryptedSpool::open(root.path().join("observed-question-spool"), &keys, true).unwrap(),
            root.path().join("observed-question-staging"),
            driver,
        )
        .unwrap();

        let question = controller.pump(timestamp()).unwrap();
        assert!(question.iter().any(|envelope| matches!(
            envelope,
            ProviderOutboundEnvelope {
                job_id,
                command_id: Some(command_id),
                presentation: OutboundPresentation::RequestUserInput { questions, .. },
                notification_hint: NotificationHint::Attention,
                ..
            } if job_id == &observation_id
                && command_id == &observation_id
                && questions.len() == 1
        )));
        assert_eq!(
            controller
                .core()
                .active_turn()
                .and_then(|turn| turn.radio_job_id.as_ref()),
            None
        );
        assert!(controller.core().job(&observation_id).is_none());
    }

    #[test]
    fn externally_observed_turn_projects_single_use_steer_and_interrupt_controls_once() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let thread_ref = opaque("codex-thread-reference-external-controls");
        let target = TurnTarget::new(opaque("codex-turn-reference-external-controls"), 1).unwrap();
        let observation_id = id("observation:external-controls");
        let route = driver_route();
        let observed = |sequence| {
            DriverEventEnvelope::new_thread(
                observation_id.clone(),
                sequence,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::ActiveTurnObserved {
                    turn: target.clone(),
                },
                timestamp(),
            )
            .unwrap()
        };
        let mut driver = FakeDriver::active();
        driver.pending.extend([observed(0), observed(1)]);
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("observed-controls-state")).unwrap(),
            EncryptedSpool::open(root.path().join("observed-controls-spool"), &keys, true).unwrap(),
            root.path().join("observed-controls-staging"),
            driver,
        )
        .unwrap();

        let output = controller.pump(timestamp()).unwrap();
        let (steer_correlation, interrupt_correlation) = match &output[..] {
            [
                ProviderOutboundEnvelope {
                    presentation:
                        OutboundPresentation::ActiveTurn {
                            steer_interaction_correlation_ref,
                            interrupt_interaction_correlation_ref,
                            ..
                        },
                    ..
                },
            ] => (
                steer_interaction_correlation_ref.clone(),
                interrupt_interaction_correlation_ref.clone(),
            ),
            other => panic!("expected exactly one active-turn projection, got {other:?}"),
        };
        for (suffix, action) in [
            (
                "external-steer",
                InboundAction::interactive_steer(
                    BoundedText::new("use the safer path").unwrap(),
                    steer_correlation,
                ),
            ),
            (
                "external-interrupt",
                InboundAction::interactive_interrupt(interrupt_correlation),
            ),
        ] {
            let job_id = id(&format!("job-{suffix}"));
            let envelope = ProviderInboundEnvelope::new(
                job_id.clone(),
                id(&format!("delivery-{suffix}")),
                id(&format!("message-{suffix}")),
                id(&format!("correlation-{suffix}")),
                timestamp(),
                timestamp(),
                RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
                ProviderConversation::private(
                    binding.provider.clone(),
                    binding.conversation_id.clone(),
                    binding.provider_thread_id.clone(),
                ),
                ActionSource::HubAuthoredInteraction,
                action,
                Digest::of_text(suffix),
            )
            .unwrap();
            let (acknowledgement, immediate) = controller.ingest(envelope, timestamp()).unwrap();
            assert_eq!(
                acknowledgement.disposition,
                AcknowledgementDisposition::Persisted
            );
            assert!(immediate.is_empty());
            assert_eq!(
                controller.core().job(&job_id).unwrap().control_target,
                Some(crate::TargetedControl {
                    radio_job_id: None,
                    turn_ref: target.turn_ref.clone(),
                    turn_generation: target.turn_generation,
                    app_server_process_generation: 1,
                    radio_fence: binding.radio_fence,
                })
            );
        }
        assert!(controller.core().job(&observation_id).is_none());
    }

    #[test]
    fn radio_acceptance_adopts_an_observed_turn_and_preserves_its_pending_approval() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("observed-adoption-state");
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(root.path().join("observed-adoption-spool"), &keys, true).unwrap(),
            root.path().join("observed-adoption-staging"),
            ObservedAdoptionDriver::new(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();

        let output = controller.pump(timestamp()).unwrap();
        let approval_correlation = output
            .iter()
            .find_map(|envelope| match &envelope.presentation {
                OutboundPresentation::InnerApproval {
                    interaction_correlation_ref,
                    ..
                } => Some(interaction_correlation_ref.clone()),
                _ => None,
            })
            .expect("observed approval is projected before adoption");
        assert_eq!(
            controller
                .core()
                .active_turn()
                .and_then(|turn| turn.radio_job_id.as_ref()),
            Some(&id("job-1"))
        );
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Running
        );
        assert!(
            RadioStateStore::open(&state_path)
                .unwrap()
                .read()
                .unwrap()
                .is_some()
        );

        let response_job_id = id("job-observed-adoption-response");
        let response = ProviderInboundEnvelope::new(
            response_job_id.clone(),
            id("delivery-observed-adoption-response"),
            id("message-observed-adoption-response"),
            id("correlation-observed-adoption-response"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: approval_correlation,
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
            },
            Digest::of_text("observed adoption approval response"),
        )
        .unwrap();
        controller.ingest(response, timestamp()).unwrap();
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller.core().job(&response_job_id).unwrap().state,
            JobState::Succeeded
        );
    }

    #[test]
    fn slack_follow_ups_select_the_active_turn_and_the_native_queue_independently() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut driver = FakeDriver::new();
        driver.complete_immediately = false;
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            driver,
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let follow_up = |suffix: &str, body: &str| {
            let (source, action) = crate::parse_slack_message(
                crate::SlackEventKind::Message,
                body,
                &id("bot"),
                vec![],
            )
            .unwrap();
            let mut input = action_ingress(&binding, suffix, action);
            input.action_source = source;
            input
        };
        // The second input arrives while the native start is still unobserved.
        let early = follow_up("two", "What is the status?");
        controller.ingest(early.clone(), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        let active = controller.core.active_turn().unwrap().clone();
        // A later input sees the active turn while the older input is still queued.
        let mut later = follow_up("later", "Another update");
        later.provider_timestamp = RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap();
        controller.ingest(later, timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        let queued = follow_up("three", "<@bot> queue Save this for later");
        controller.ingest(queued.clone(), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        controller
            .ingest(follow_up("four", "Please clarify"), timestamp())
            .unwrap();
        controller.pump(timestamp()).unwrap();
        let sent = &controller.driver.dispatched;
        assert_eq!(sent.len(), 5);
        assert!(matches!(&sent[0].command, DriverCommand::StartTurn { .. }));
        assert!(
            matches!(&sent[1].command, DriverCommand::SteerTurn { target,text } if target.turn_ref==active.turn_ref && text.as_str()=="What is the status?")
        );
        assert!(
            matches!(&sent[2].command, DriverCommand::SteerTurn { target,text } if target.turn_ref==active.turn_ref && text.as_str()=="Another update")
        );
        assert!(
            matches!(&sent[3].command, DriverCommand::QueueMessage {text} if text.as_str()=="Save this for later")
        );
        assert!(
            matches!(&sent[4].command, DriverCommand::SteerTurn {target,text} if target.turn_ref==active.turn_ref && text.as_str()=="Please clarify")
        );
        assert_eq!(controller.core.active_turn(), Some(&active));
        for retry in [early, queued] {
            assert_eq!(
                controller.ingest(retry, timestamp()).unwrap().0.disposition,
                AcknowledgementDisposition::Duplicate
            );
        }
        controller.pump(timestamp()).unwrap();
        assert_eq!(controller.driver.dispatched.len(), 5);
    }

    #[test]
    fn cancelling_queued_work_releases_only_that_jobs_ingress() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        assert!(
            controller
                .core()
                .queued_job_ids()
                .any(|job| job == &id("job-1"))
        );

        let cancel_job_id = id("job-cancel");
        let cancel = ProviderInboundEnvelope::new(
            cancel_job_id.clone(),
            id("delivery-cancel"),
            id("message-cancel"),
            id("correlation-cancel"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::TextCommand,
            InboundAction::cancel(id("job-1")),
            Digest::of_text("cancel job-1"),
        )
        .unwrap();
        controller.ingest(cancel, timestamp()).unwrap();

        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Cancelled
        );
        let ingress = controller.spool.identities(SpoolScope::Ingress).unwrap();
        assert_eq!(ingress.len(), 1);
        assert_eq!(ingress[0].record_id, cancel_job_id);
        controller.release_ingress(&cancel_job_id).unwrap();
        assert!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn local_panic_closes_admission_and_interrupts_only_the_active_turn() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let state_path = root.path().join("state");
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let active = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &active[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::ActiveTurn { .. },
                ..
            }]
        ));
        assert!(controller.core().active_turn().is_some());

        assert!(controller.panic().unwrap());
        assert!(!controller.core().workload_admission_open());
        assert!(controller.core().active_turn().is_none());
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Interrupted
        );
        drop(controller);
        let restored = RadioStateStore::open(state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(!restored.workload_admission_open());
        assert_eq!(
            restored.job(&id("job-1")).unwrap().state,
            JobState::Interrupted
        );
    }

    #[test]
    fn resolved_server_request_rejects_a_later_approval_response() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();

        let command_id = controller
            .core()
            .job(&id("job-1"))
            .and_then(|job| job.command_id.clone())
            .unwrap();
        let thread_ref = opaque("codex-thread-reference-0001");
        let target = TurnTarget::new(opaque("codex-turn-reference-00001"), 1).unwrap();
        let request_ref = opaque("approval-request-reference-0001");
        let route = controller.driver.route.clone();
        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                1,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::InnerApprovalRequest {
                    target: target.clone(),
                    request_ref: request_ref.clone(),
                    text: BoundedText::new("Allow the bounded action?").unwrap(),
                },
                timestamp(),
            )
            .unwrap(),
        );
        let approval = controller.pump(timestamp()).unwrap();
        let correlation = match &approval[..] {
            [
                ProviderOutboundEnvelope {
                    presentation:
                        OutboundPresentation::InnerApproval {
                            interaction_correlation_ref,
                            ..
                        },
                    ..
                },
            ] => interaction_correlation_ref.clone(),
            other => panic!("expected one approval presentation, got {other:?}"),
        };

        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id,
                2,
                &route,
                thread_ref,
                1,
                DriverEvent::ServerRequestResolved {
                    target,
                    request_ref,
                },
                timestamp(),
            )
            .unwrap(),
        );
        assert!(controller.pump(timestamp()).unwrap().is_empty());

        let late_response = ProviderInboundEnvelope::new(
            id("job-late-approval"),
            id("delivery-late-approval"),
            id("message-late-approval"),
            id("correlation-late-approval"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: correlation,
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
            },
            Digest::of_text("late approval response"),
        )
        .unwrap();
        let (acknowledgement, outbound) = controller.ingest(late_response, timestamp()).unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::PermanentlyRejected
        );
        assert!(matches!(
            &outbound[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Rejection { text },
                ..
            }] if text.as_str().contains(RadioErrorCode::Authority.as_str())
        ));
    }

    #[test]
    fn queued_resolution_is_observed_before_an_admitted_approval_dispatch() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("resolution-order-state")).unwrap(),
            EncryptedSpool::open(root.path().join("resolution-order-spool"), &keys, true).unwrap(),
            root.path().join("resolution-order-staging"),
            ResolutionOrderDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();

        let active_command_id = controller
            .core()
            .job(&id("job-1"))
            .and_then(|job| job.command_id.clone())
            .unwrap();
        let thread_ref = opaque("codex-thread-reference-0001");
        let target = TurnTarget::new(opaque("codex-turn-reference-00001"), 1).unwrap();
        let request_ref = opaque("approval-request-resolution-order");
        let route = controller.driver.inner.route.clone();
        controller.driver.inner.pending.push_back(
            DriverEventEnvelope::new_thread(
                active_command_id.clone(),
                1,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::InnerApprovalRequest {
                    target: target.clone(),
                    request_ref: request_ref.clone(),
                    text: BoundedText::new("Allow the bounded action?").unwrap(),
                },
                timestamp(),
            )
            .unwrap(),
        );
        let approval = controller.pump(timestamp()).unwrap();
        let correlation = match &approval[..] {
            [
                ProviderOutboundEnvelope {
                    presentation:
                        OutboundPresentation::InnerApproval {
                            interaction_correlation_ref,
                            ..
                        },
                    ..
                },
            ] => interaction_correlation_ref.clone(),
            other => panic!("expected one approval presentation, got {other:?}"),
        };

        let response_job_id = id("job-resolution-order-response");
        let response = ProviderInboundEnvelope::new(
            response_job_id.clone(),
            id("delivery-resolution-order-response"),
            id("message-resolution-order-response"),
            id("correlation-resolution-order-response"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: correlation,
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
            },
            Digest::of_text("approval response admitted before resolution drain"),
        )
        .unwrap();
        let (acknowledgement, immediate) = controller.ingest(response, timestamp()).unwrap();
        assert_eq!(
            acknowledgement.disposition,
            AcknowledgementDisposition::Persisted
        );
        assert!(immediate.is_empty());

        controller.driver.inner.pending.push_back(
            DriverEventEnvelope::new_thread(
                active_command_id,
                2,
                &route,
                thread_ref,
                1,
                DriverEvent::ServerRequestResolved {
                    target,
                    request_ref,
                },
                timestamp(),
            )
            .unwrap(),
        );
        let output = controller.pump(timestamp()).unwrap();

        assert_eq!(
            controller.driver.approval_dispatch_saw_resolution,
            Some(true)
        );
        assert_eq!(
            controller.core().job(&response_job_id).unwrap().state,
            JobState::Failed
        );
        assert!(matches!(
            &output[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Failure { text },
                ..
            }] if text.as_str().contains("did not accept")
        ));
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: routine progress stays in Home.
    #[test]
    fn token_deltas_preserve_work_without_staging_partial_conversation_replies() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let active = controller.pump(timestamp()).unwrap();
        assert!(matches!(
            &active[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::ActiveTurn { .. },
                ..
            }]
        ));
        assert!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .is_empty(),
            "driver acceptance releases normalized message content"
        );

        let job = controller.core().job(&id("job-1")).unwrap().clone();
        let command_id = job.command_id.unwrap();
        let thread_ref = opaque("codex-thread-reference-0001");
        let target = TurnTarget::new(opaque("codex-turn-reference-00001"), 1).unwrap();
        let route = controller.driver.route.clone();
        controller
            .ingest(
                action_ingress(
                    &binding,
                    "progress-queued",
                    InboundAction::message(
                        Some(BoundedText::new("continue later").unwrap()),
                        vec![crate::InboundAttachment::text_fixture()],
                    )
                    .unwrap(),
                ),
                timestamp(),
            )
            .unwrap();
        let original_core = controller.core().snapshot_bytes().unwrap();
        for (sequence, text) in [(1, "working "), (2, "carefully")] {
            controller.driver.pending.push_back(
                DriverEventEnvelope::new_thread(
                    command_id.clone(),
                    sequence,
                    &route,
                    thread_ref.clone(),
                    1,
                    DriverEvent::Progress {
                        target: target.clone(),
                        text: BoundedText::new(text).unwrap(),
                    },
                    timestamp(),
                )
                .unwrap(),
            );
        }
        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert!(
            controller
                .pump(RadioTimestamp::new("2026-08-23T18:01:00Z").unwrap())
                .unwrap()
                .is_empty()
        );

        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                3,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::Progress {
                    target: target.clone(),
                    text: BoundedText::new("next window").unwrap(),
                },
                RadioTimestamp::new("2026-08-23T18:01:01Z").unwrap(),
            )
            .unwrap(),
        );
        assert!(
            controller
                .pump_for_environment_drain(RadioTimestamp::new("2026-08-23T18:01:01Z").unwrap())
                .unwrap()
                .is_empty()
        );
        let later = RadioTimestamp::new("2026-08-23T18:02:00Z").unwrap();
        assert!(
            controller
                .pump_for_environment_drain(later.clone())
                .unwrap()
                .is_empty()
        );
        assert_eq!(controller.core().snapshot_bytes().unwrap(), original_core);
        assert_eq!(controller.recover_pending_outbound(&later).unwrap(), active);

        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                4,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::Progress {
                    target: TurnTarget::new(opaque("another-active-turn"), 1).unwrap(),
                    text: BoundedText::new("crossed progress").unwrap(),
                },
                later.clone(),
            )
            .unwrap(),
        );
        assert_eq!(
            controller.pump(later.clone()).unwrap_err().code,
            RadioErrorCode::StaleTurn
        );
        assert_eq!(controller.core().snapshot_bytes().unwrap(), original_core);

        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                5,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::InnerApprovalRequest {
                    target: target.clone(),
                    request_ref: opaque("progress-approval-request"),
                    text: BoundedText::new("Review this allowed action.").unwrap(),
                },
                later.clone(),
            )
            .unwrap(),
        );
        let approval = controller.pump(later.clone()).unwrap();
        assert!(matches!(&approval[..], [ProviderOutboundEnvelope {
            presentation: OutboundPresentation::InnerApproval { text, .. },
            notification_hint: NotificationHint::Attention,
            ..
        }] if text.as_str() == "Review this allowed action."));

        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id,
                6,
                &route,
                thread_ref,
                1,
                DriverEvent::Terminal {
                    target,
                    outcome: DriverTerminalOutcome::Succeeded,
                    text: BoundedText::new("done").unwrap(),
                    error_code: None,
                },
                later.clone(),
            )
            .unwrap(),
        );
        let terminal = controller
            .pump_for_environment_drain(later.clone())
            .unwrap();
        assert!(matches!(
            &terminal[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Final { text, .. },
                ..
            }] if text.as_str() == "done"
        ));
        assert_eq!(controller.core().queued_job_ids().count(), 1);
        let mut expected = active;
        expected.extend(approval);
        expected.extend(terminal);
        let recovered = controller.recover_pending_outbound(&later).unwrap();
        assert_eq!(recovered.len(), expected.len());
        for envelope in expected {
            assert!(recovered.contains(&envelope));
        }
    }

    // TC-ACC-RADIO-003: existing durable progress keeps its delivery lifecycle.
    #[test]
    fn durable_progress_retains_its_record_until_a_delivery_receipt() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("state");
        let spool_path = root.path().join("spool");
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let active = controller.pump(timestamp()).unwrap().remove(0);
        let receipt = |envelope: &ProviderOutboundEnvelope, state, observed_at| {
            ProviderDeliveryReceipt::new(
                envelope.presentation_id.clone(),
                envelope.job_id.clone(),
                envelope.command_id.clone(),
                state,
                (state == DeliveryState::Delivered).then(|| id("provider-delivered-message")),
                observed_at,
                (state == DeliveryState::DeliveryFailed).then_some(60),
            )
            .unwrap()
        };
        controller
            .record_delivery(&receipt(&active, DeliveryState::Delivered, timestamp()))
            .unwrap();
        let job = controller.core().job(&id("job-1")).unwrap().clone();
        let progress = controller
            .stage_job_presentation(
                &job,
                job.command_id.clone(),
                OutboundPresentation::Progress {
                    text: BoundedText::new("Already queued progress").unwrap(),
                },
                NotificationHint::None,
                &timestamp(),
                "retained-progress",
            )
            .unwrap();
        let record_path = fs::read_dir(spool_path.join("outbox"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let original_record = fs::read(&record_path).unwrap();
        controller
            .record_delivery(&receipt(
                &progress,
                DeliveryState::DeliveryFailed,
                timestamp(),
            ))
            .unwrap();
        drop(controller);

        let mut restored = RadioController::restore(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        let later = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        assert_eq!(
            restored
                .recover_pending_outbound(&later)
                .unwrap()
                .as_slice(),
            std::slice::from_ref(&progress)
        );
        assert_eq!(
            fs::read(&record_path).unwrap(),
            original_record,
            "recovery preserves encrypted content, identity, digest and expiry"
        );
        assert_eq!(
            restored.core().job(&job.job_id).unwrap().state,
            JobState::Running
        );
        assert_eq!(
            restored.core().job(&job.job_id).unwrap().command_id,
            job.command_id
        );
        restored
            .record_delivery(&receipt(&progress, DeliveryState::Delivered, later))
            .unwrap();
        assert!(restored.core().pending_outbound().next().is_none());
        assert!(!record_path.exists());
    }

    #[test]
    fn blocked_goal_attention_keeps_the_job_active_and_coalesces_by_revision() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();

        let job = controller.core().job(&id("job-1")).unwrap().clone();
        let command_id = job.command_id.unwrap();
        let thread_ref = opaque("codex-thread-reference-0001");
        let target = TurnTarget::new(opaque("codex-turn-reference-00001"), 1).unwrap();
        let route = controller.driver.route.clone();
        let first_revision = RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap();
        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                1,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::GoalBlocked {
                    target: target.clone(),
                    goal_updated_at: first_revision.clone(),
                },
                first_revision.clone(),
            )
            .unwrap(),
        );

        let first = controller.pump(first_revision.clone()).unwrap();
        assert!(matches!(
            &first[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Status { text },
                notification_hint: NotificationHint::Attention,
                ..
            }] if text.as_str() == "Codex reported that the goal is blocked."
        ));
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Running
        );
        assert!(controller.core().active_turn().is_some());
        let first_presentation_id = first[0].presentation_id.clone();
        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    first[0].presentation_id.clone(),
                    first[0].job_id.clone(),
                    first[0].command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("provider-blocked-1")),
                    first_revision,
                    None,
                )
                .unwrap(),
            )
            .unwrap();

        let replayed_at = RadioTimestamp::new("2026-08-23T18:00:02Z").unwrap();
        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id.clone(),
                2,
                &route,
                thread_ref.clone(),
                1,
                DriverEvent::GoalBlocked {
                    target: target.clone(),
                    goal_updated_at: RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
                },
                replayed_at.clone(),
            )
            .unwrap(),
        );
        let replay = controller.pump(replayed_at.clone()).unwrap();
        assert_eq!(replay.len(), 1);
        assert_eq!(replay[0].presentation_id, first_presentation_id);
        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    replay[0].presentation_id.clone(),
                    replay[0].job_id.clone(),
                    replay[0].command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("provider-blocked-replay")),
                    replayed_at,
                    None,
                )
                .unwrap(),
            )
            .unwrap();

        let later_revision = RadioTimestamp::new("2026-08-23T18:00:03Z").unwrap();
        controller.driver.pending.push_back(
            DriverEventEnvelope::new_thread(
                command_id,
                3,
                &route,
                thread_ref,
                1,
                DriverEvent::GoalBlocked {
                    target,
                    goal_updated_at: later_revision.clone(),
                },
                later_revision.clone(),
            )
            .unwrap(),
        );
        let later = controller.pump(later_revision).unwrap();
        assert_eq!(later.len(), 1);
        assert_ne!(later[0].presentation_id, first_presentation_id);
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Running
        );
        assert!(controller.core().active_turn().is_some());
    }

    #[test]
    fn closed_admission_never_dispatches_previously_queued_work() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        controller.set_enabled(false).unwrap();

        assert!(controller.pump(timestamp()).unwrap().is_empty());
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Queued
        );
    }

    #[test]
    fn persist_dispatch_finish_deliver_and_restart_recovery_form_one_vertical_slice() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("state");
        let spool_path = root.path().join("spool");
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();

        let (ack, receipt) = controller.ingest(ingress(&binding), timestamp()).unwrap();
        assert_eq!(ack.job_id, id("job-1"));
        assert!(receipt.is_empty());
        assert_eq!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .len(),
            1,
            "queued work retains the encrypted envelope required for dispatch"
        );

        let output = controller.pump(timestamp()).unwrap();
        assert_eq!(output.len(), 2);
        assert!(matches!(
            output[0].presentation,
            OutboundPresentation::ActiveTurn { .. }
        ));
        assert_eq!(output[1].notification_hint, NotificationHint::Normal);
        assert!(matches!(
            output[1].presentation,
            OutboundPresentation::Final { .. }
        ));
        assert_eq!(
            controller.core().job(&id("job-1")).unwrap().state,
            JobState::Succeeded
        );
        assert_eq!(
            controller.core().binding().codex_thread_ref,
            Some(opaque("codex-thread-reference-0001"))
        );
        assert!(
            controller
                .spool
                .identities(SpoolScope::Ingress)
                .unwrap()
                .is_empty(),
            "terminal work releases its message content"
        );

        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    output[0].presentation_id.clone(),
                    output[0].job_id.clone(),
                    output[0].command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("provider-message-1")),
                    timestamp(),
                    None,
                )
                .unwrap(),
            )
            .unwrap();
        drop(controller);

        let mut restored = RadioController::restore(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            root.path().join("staging"),
            FakeDriver::new(),
        )
        .unwrap();
        let recovered = restored.recover_pending_outbound(&timestamp()).unwrap();
        assert_eq!(recovered, output[1..]);
    }

    #[test]
    fn replacement_runtime_interrupts_once_and_preserves_thread_queue_and_outbox() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("restart-state");
        let spool_path = root.path().join("restart-spool");
        let staging_path = root.path().join("restart-staging");
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            FakeDriver::active(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let active_output = controller.pump(timestamp()).unwrap();
        assert_eq!(active_output.len(), 1);
        controller
            .ingest(
                action_ingress(
                    &binding,
                    "queued-after-restart",
                    InboundAction::message(
                        Some(BoundedText::new("queued work").unwrap()),
                        vec![crate::InboundAttachment::text_fixture()],
                    )
                    .unwrap(),
                ),
                timestamp(),
            )
            .unwrap();
        let original_thread = controller.core().binding().codex_thread_ref.clone();
        let original_thread_generation = controller.core().thread_generation();
        let original_fence = controller.core().binding().radio_fence;
        let original_command = controller
            .core()
            .job(&id("job-1"))
            .unwrap()
            .command_id
            .clone();
        let original_outbox = controller
            .core()
            .pending_outbound()
            .map(|pending| pending.presentation_id.clone())
            .collect::<Vec<_>>();
        let mut replacement_binding = controller.core().binding().clone();
        replacement_binding.target.environment_generation = 2;
        replacement_binding.target.app_server_process_generation = 2;
        drop(controller);

        let (driver, calls) = RestartDriver::new(replacement_driver_route(2, 2, 2), false);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &replacement_binding,
            &timestamp(),
        )
        .unwrap();
        assert!(matches!(
            &attention[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Failure { text },
                notification_hint: NotificationHint::Attention,
                ..
            }] if text.as_str().contains("outcome is uncertain")
        ));
        assert_eq!(
            restored.core().job(&id("job-1")).unwrap().state,
            JobState::Interrupted
        );
        assert_eq!(
            restored
                .core()
                .queued_job_ids()
                .cloned()
                .collect::<Vec<_>>(),
            vec![id("job-queued-after-restart")]
        );
        assert_eq!(restored.core().binding().codex_thread_ref, original_thread);
        assert_eq!(
            restored.core().thread_generation(),
            original_thread_generation
        );
        assert_eq!(restored.core().binding().radio_fence, original_fence);
        assert_eq!(restored.core().binding().target.environment_generation, 2);
        assert_eq!(
            restored
                .core()
                .binding()
                .target
                .app_server_process_generation,
            2
        );
        for presentation_id in &original_outbox {
            assert!(
                restored
                    .core()
                    .pending_outbound_by_id(presentation_id)
                    .is_some()
            );
        }
        let call = calls.lock().unwrap()[0].clone();
        assert_eq!(call.thread_ref, original_thread);
        assert_eq!(call.thread_generation, original_thread_generation);
        assert_eq!(call.recovery_command_id, original_command);
        assert!(call.retained_active.is_some());
        let outbox_count = restored.core().pending_outbound().count();
        drop(restored);

        let (retry_driver, _) = RestartDriver::new(replacement_driver_route(2, 2, 3), false);
        let (retried, repeated_attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            retry_driver,
            &replacement_binding,
            &timestamp(),
        )
        .unwrap();
        assert!(repeated_attention.is_empty());
        assert_eq!(retried.core().pending_outbound().count(), outbox_count);
    }

    #[test]
    fn reconnect_recovers_unacknowledged_acceptance_and_delivery_once() {
        // TC-INT-RADIO-001: persist an uncertain continuation, then its proof.
        for completed in [false, true] {
            for refreshed in [false, true] {
                for waiting in [false, true] {
                    let root = TestRoot::new();
                    let keys = MemoryKeyStore::new();
                    let state_path = root.path().join("state");
                    let spool_path = root.path().join("spool");
                    let staging_path = root.path().join("staging");
                    let mut original = binding();
                    original.codex_thread_ref = Some(opaque("retained-thread-0001"));
                    let mut controller = RadioController::create(
                        crate::RadioCore::new(original.clone()),
                        RadioStateStore::open(&state_path).unwrap(),
                        EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                        &staging_path,
                        FakeDriver::new(),
                    )
                    .unwrap();
                    controller.ingest(ingress(&original), timestamp()).unwrap();
                    assert_eq!(controller.core.take_next_queued(), Some(id("job-1")));
                    let command = id("command-unacknowledged");
                    controller
                        .core
                        .assign_driver_command(&id("job-1"), command.clone())
                        .unwrap();
                    if waiting {
                        controller
                            .ingest(
                                action_ingress(
                                    &original,
                                    "waiting",
                                    InboundAction::message(
                                        Some(BoundedText::new("waiting work").unwrap()),
                                        vec![],
                                    )
                                    .unwrap(),
                                ),
                                timestamp(),
                            )
                            .unwrap();
                    }
                    controller.state_store.write(&controller.core).unwrap();
                    drop(controller);
                    let mut expected = original;
                    let mut route = driver_route();
                    if refreshed {
                        expected.target.plan_fingerprint = Digest::of_text("refreshed-plan");
                        expected.target.driver_compatibility_key =
                            Digest::of_text("refreshed-driver");
                        expected.target.app_server_process_generation = 2;
                        route.plan_fingerprint = expected.target.plan_fingerprint.clone();
                        route.driver_compatibility_digest =
                            expected.target.driver_compatibility_key.clone();
                        route.app_server_process_generation = 2;
                    }
                    let target = TurnTarget::new(opaque("proven-native-turn"), 2).unwrap();
                    let (mut driver, _) = RestartDriver::new(route.clone(), true);
                    driver.events.push_back(
                        DriverEventEnvelope::new_thread(
                            command.clone(),
                            0,
                            &route,
                            opaque("retained-thread-0001"),
                            2,
                            DriverEvent::Accepted {
                                turn: target.clone(),
                            },
                            timestamp(),
                        )
                        .unwrap(),
                    );
                    if completed {
                        driver.events.push_back(
                            DriverEventEnvelope::new_thread(
                                command,
                                1,
                                &route,
                                opaque("retained-thread-0001"),
                                2,
                                DriverEvent::Terminal {
                                    target,
                                    outcome: DriverTerminalOutcome::Succeeded,
                                    text: BoundedText::new("proven completion").unwrap(),
                                    error_code: None,
                                },
                                timestamp(),
                            )
                            .unwrap(),
                        );
                    }
                    let result = RadioController::restore_after_app_server_restart(
                        RadioStateStore::open(&state_path).unwrap(),
                        EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
                        &staging_path,
                        driver,
                        &expected,
                        &timestamp(),
                    );
                    let (restored, output) = result.unwrap();
                    assert_eq!(
                        restored.core.job(&id("job-1")).unwrap().state,
                        if completed {
                            JobState::Succeeded
                        } else {
                            JobState::Running
                        }
                    );
                    assert_eq!(restored.core.thread_generation(), 2);
                    assert_eq!(restored.core.binding().target, expected.target);
                    assert_eq!(output.iter().filter(|envelope| matches!(&envelope.presentation,
                        OutboundPresentation::Final { text, .. } if text.as_str() == "proven completion")).count(), usize::from(completed));
                    assert!(!output.iter().any(|envelope| matches!(
                        envelope.presentation,
                        OutboundPresentation::Failure { .. }
                    )));
                    let pending = restored.core.pending_outbound().count();
                    drop(restored);
                    let (driver, _) = RestartDriver::new(route, !completed);
                    let (retried, repeated) = RadioController::restore_after_app_server_restart(
                        RadioStateStore::open(&state_path).unwrap(),
                        EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
                        &staging_path,
                        driver,
                        &expected,
                        &timestamp(),
                    )
                    .unwrap();
                    assert!(repeated.is_empty());
                    assert_eq!(retried.core.pending_outbound().count(), pending);
                }
            }
        }
    }

    #[test]
    fn reconnect_terminalizes_an_uncertain_first_message_once() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("state");
        let spool_path = root.path().join("spool");
        let staging_path = root.path().join("staging");
        let binding = binding();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            FakeDriver::new(),
        )
        .unwrap();
        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let command_id = id("command-first-message");
        assert_eq!(controller.core.take_next_queued(), Some(id("job-1")));
        controller
            .core
            .assign_driver_command(&id("job-1"), command_id.clone())
            .unwrap();
        controller.state_store.write(&controller.core).unwrap();
        drop(controller);

        let (driver, calls) = RestartDriver::new(driver_route(), false);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &binding,
            &timestamp(),
        )
        .unwrap();
        assert!(matches!(
            &attention[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Failure { text },
                notification_hint: NotificationHint::Attention,
                ..
            }] if text.as_str().contains("outcome is uncertain")
                && text.as_str().contains("did not replay")
        ));
        assert_eq!(
            restored.core().job(&id("job-1")).unwrap().state,
            JobState::Interrupted
        );
        assert!(restored.core().binding().codex_thread_ref.is_none());
        assert_eq!(restored.core().thread_generation(), 0);
        assert!(restored.core().active_turn().is_none());
        assert_eq!(restored.core().pending_outbound().count(), 1);
        assert_eq!(
            calls.lock().unwrap()[0].recovery_command_id,
            Some(command_id)
        );
        drop(restored);

        let (driver, _) = RestartDriver::new(driver_route(), false);
        let (retried, repeated_attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &binding,
            &timestamp(),
        )
        .unwrap();
        assert!(repeated_attention.is_empty());
        assert_eq!(retried.core().pending_outbound().count(), 1);
    }

    #[test]
    fn reconnect_preserves_a_proven_active_turn_across_runtime_observations() {
        for (recorded, generation, refreshed) in [
            (1, 1, false),
            (1, 2, false),
            (1, 1, true),
            (1, 2, true),
            (5, 1, false),
            (5, 1, true),
        ] {
            let root = TestRoot::new();
            let keys = MemoryKeyStore::new();
            let state_path = root.path().join("hub-restart-state");
            let spool_path = root.path().join("hub-restart-spool");
            let staging_path = root.path().join("hub-restart-staging");
            let binding = binding();
            let mut controller = RadioController::create(
                crate::RadioCore::new(binding.clone()),
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                &staging_path,
                FakeDriver::active(),
            )
            .unwrap();
            controller.ingest(ingress(&binding), timestamp()).unwrap();
            controller.pump(timestamp()).unwrap();
            controller
                .core
                .register_pending_inner_approval(
                    opaque("approval-before-reconnect"),
                    opaque("upstream-approval-before-reconnect"),
                    RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap(),
                )
                .unwrap();
            let mut cached_target = controller.core.binding().target.clone();
            cached_target.environment_generation = recorded;
            cached_target.app_server_process_generation = recorded;
            controller
                .core
                .rebase_runtime_target(cached_target)
                .unwrap();
            controller.state_store.write(&controller.core).unwrap();
            assert_eq!(controller.core.pending_owner_requests().approvals, 1);
            let mut active = controller.core().active_turn().unwrap().clone();
            let original_command = controller
                .core()
                .job(
                    active
                        .radio_job_id
                        .as_ref()
                        .expect("test turn is Radio-owned"),
                )
                .unwrap()
                .command_id
                .clone();
            let mut expected_binding = controller.core().binding().clone();
            expected_binding.target.environment_generation = generation;
            expected_binding.target.app_server_process_generation = generation;
            if refreshed {
                expected_binding.target.plan_fingerprint = Digest::of_text("refreshed-plan");
                expected_binding.target.driver_compatibility_key =
                    Digest::of_text("refreshed-driver");
            }
            drop(controller);

            let mut route = replacement_driver_route(generation, generation, 2);
            route.plan_fingerprint = expected_binding.target.plan_fingerprint.clone();
            route.driver_compatibility_digest =
                expected_binding.target.driver_compatibility_key.clone();
            let (driver, calls) = RestartDriver::new(route, true);
            let (restored, attention) = RadioController::restore_after_app_server_restart(
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
                &staging_path,
                driver,
                &expected_binding,
                &timestamp(),
            )
            .unwrap();
            assert!(attention.is_empty());
            active.app_server_process_generation = generation;
            assert_eq!(restored.core().active_turn(), Some(&active));
            assert_eq!(
                restored.core().pending_owner_requests().approvals,
                if generation == recorded && !refreshed {
                    1
                } else {
                    0
                }
            );
            assert_eq!(restored.core().binding().target, expected_binding.target);
            assert_eq!(
                restored.core().job(&id("job-1")).unwrap().state,
                JobState::Running
            );
            let call = calls.lock().unwrap()[0].clone();
            assert_eq!(call.recovery_command_id, original_command);
            assert_eq!(
                call.retained_active,
                Some(TurnTarget::new(active.turn_ref, active.turn_generation).unwrap())
            );
        }
    }

    #[test]
    fn reconnect_delivers_a_confirmed_result_across_runtime_observations_once() {
        // TC-INT-RADIO-001: use the existing terminal/outbox path after reconnect.
        for (generation, refreshed) in [(1, false), (2, false), (1, true), (2, true)] {
            for outcome in [
                DriverTerminalOutcome::Succeeded,
                DriverTerminalOutcome::Failed,
            ] {
                let root = TestRoot::new();
                let keys = MemoryKeyStore::new();
                let state_path = root.path().join("state");
                let spool_path = root.path().join("spool");
                let staging_path = root.path().join("staging");
                let binding = binding();
                let mut controller = RadioController::create(
                    crate::RadioCore::new(binding.clone()),
                    RadioStateStore::open(&state_path).unwrap(),
                    EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                    &staging_path,
                    FakeDriver::active(),
                )
                .unwrap();
                controller.ingest(ingress(&binding), timestamp()).unwrap();
                controller.pump(timestamp()).unwrap();
                let active = controller.core.active_turn().unwrap().clone();
                let command = controller
                    .core
                    .job(&id("job-1"))
                    .unwrap()
                    .command_id
                    .clone()
                    .unwrap();
                let mut expected = controller.core.binding().clone();
                expected.target.environment_generation = generation;
                expected.target.app_server_process_generation = generation;
                if refreshed {
                    expected.target.plan_fingerprint = Digest::of_text("refreshed-plan");
                    expected.target.driver_compatibility_key = Digest::of_text("refreshed-driver");
                }
                drop(controller);
                let mut route = replacement_driver_route(generation, generation, 2);
                route.plan_fingerprint = expected.target.plan_fingerprint.clone();
                route.driver_compatibility_digest =
                    expected.target.driver_compatibility_key.clone();
                let (mut driver, _) = RestartDriver::new(route.clone(), true);
                let text = if outcome == DriverTerminalOutcome::Failed {
                    "bwrap: No permissions to create a new namespace"
                } else {
                    "completed while Radio was disconnected"
                };
                driver.events.push_back(
                    DriverEventEnvelope::new_thread(
                        command,
                        0,
                        &driver.route,
                        expected.codex_thread_ref.clone().unwrap(),
                        active.turn_generation,
                        DriverEvent::Terminal {
                            target: TurnTarget::new(active.turn_ref, active.turn_generation)
                                .unwrap(),
                            outcome,
                            text: BoundedText::new(text).unwrap(),
                            error_code: (outcome == DriverTerminalOutcome::Failed)
                                .then_some(crate::DriverTerminalErrorCode::Terminal),
                        },
                        timestamp(),
                    )
                    .unwrap(),
                );
                let (restored, output) = RadioController::restore_after_app_server_restart(
                    RadioStateStore::open(&state_path).unwrap(),
                    EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
                    &staging_path,
                    driver,
                    &expected,
                    &timestamp(),
                )
                .unwrap();
                assert_eq!(output.len(), 1);
                assert!(matches!(&output[0].presentation,
                    OutboundPresentation::Final { text: result, .. }
                    | OutboundPresentation::Failure { text: result } if result.as_str() == text));
                assert_eq!(
                    restored.core.job(&id("job-1")).unwrap().state,
                    if outcome == DriverTerminalOutcome::Succeeded {
                        JobState::Succeeded
                    } else {
                        JobState::Failed
                    }
                );
                assert!(restored.core.active_turn().is_none());
                let pending = restored.core.pending_outbound().count();
                drop(restored);
                route.agent_session_connection_generation = 3;
                let (driver, _) = RestartDriver::new(route, false);
                let (retried, output) = RadioController::restore_after_app_server_restart(
                    RadioStateStore::open(&state_path).unwrap(),
                    EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
                    &staging_path,
                    driver,
                    &expected,
                    &timestamp(),
                )
                .unwrap();
                assert!(output.is_empty());
                assert_eq!(retried.core.pending_outbound().count(), pending);
            }
        }
    }

    #[test]
    fn replacement_accepts_current_plan_and_driver_compatibility_for_the_same_target() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("refreshed-route-state");
        let spool_path = root.path().join("refreshed-route-spool");
        let staging_path = root.path().join("refreshed-route-staging");
        let original = binding();
        drop(
            RadioController::create(
                crate::RadioCore::new(original.clone()),
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                &staging_path,
                FakeDriver::new(),
            )
            .unwrap(),
        );

        let mut expected = original;
        expected.target.plan_fingerprint = Digest::of_text("refreshed-plan");
        expected.target.driver_compatibility_key = Digest::of_text("refreshed-compatibility");

        let observed_driver = replacement_driver_route(1, 1, 2);
        let (driver, calls) = RestartDriver::new(observed_driver, false);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &expected,
            &timestamp(),
        )
        .unwrap();
        assert!(attention.is_empty());
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert!(restored.core.workload_admission_open());

        let mut current_driver = replacement_driver_route(1, 1, 2);
        current_driver.plan_fingerprint = expected.target.plan_fingerprint.clone();
        current_driver.driver_compatibility_digest =
            expected.target.driver_compatibility_key.clone();
        let (driver, calls) = RestartDriver::new(current_driver, false);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &expected,
            &timestamp(),
        )
        .unwrap();

        assert!(attention.is_empty());
        assert_eq!(restored.core().binding(), &expected);
        assert!(restored.core().workload_admission_open());
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn hub_only_restart_preserves_an_exact_upstream_active_turn() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("observed-hub-restart-state");
        let spool_path = root.path().join("observed-hub-restart-spool");
        let staging_path = root.path().join("observed-hub-restart-staging");
        let thread_ref = opaque("codex-thread-reference-observed");
        let mut expected_binding = binding();
        expected_binding.codex_thread_ref = Some(thread_ref.clone());
        let mut core = crate::RadioCore::new(expected_binding.clone());
        let observed = crate::ActiveTurn {
            radio_job_id: None,
            turn_ref: opaque("codex-turn-reference-observed"),
            turn_generation: 2,
            app_server_process_generation: 1,
            radio_fence: expected_binding.radio_fence,
        };
        core.register_observed_turn(thread_ref.clone(), observed.clone())
            .unwrap();
        let store = RadioStateStore::open(&state_path).unwrap();
        store.write(&core).unwrap();

        let (driver, calls) = RestartDriver::new(replacement_driver_route(1, 1, 2), true);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            store,
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            driver,
            &expected_binding,
            &timestamp(),
        )
        .unwrap();

        assert!(attention.is_empty());
        assert_eq!(restored.core().active_turn(), Some(&observed));
        let call = calls.lock().unwrap()[0].clone();
        assert_eq!(call.thread_ref, Some(thread_ref));
        assert_eq!(call.thread_generation, 2);
        assert_eq!(call.recovery_command_id, None);
        assert_eq!(
            call.retained_active,
            Some(TurnTarget::new(observed.turn_ref, 2).unwrap())
        );
    }

    #[test]
    fn app_server_replacement_reobserves_upstream_work_without_interrupting_it() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("observed-process-restart-state");
        let spool_path = root.path().join("observed-process-restart-spool");
        let staging_path = root.path().join("observed-process-restart-staging");
        let thread_ref = opaque("codex-thread-reference-observed");
        let mut original_binding = binding();
        original_binding.codex_thread_ref = Some(thread_ref.clone());
        let mut core = crate::RadioCore::new(original_binding.clone());
        core.register_observed_turn(
            thread_ref.clone(),
            crate::ActiveTurn {
                radio_job_id: None,
                turn_ref: opaque("codex-turn-reference-observed"),
                turn_generation: 2,
                app_server_process_generation: 1,
                radio_fence: original_binding.radio_fence,
            },
        )
        .unwrap();
        let mut observed = core.active_turn().unwrap().clone();
        let store = RadioStateStore::open(&state_path).unwrap();
        store.write(&core).unwrap();
        let mut replacement_binding = original_binding;
        replacement_binding.target.environment_generation = 2;
        replacement_binding.target.app_server_process_generation = 2;

        let (driver, calls) = RestartDriver::new(replacement_driver_route(2, 2, 2), true);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            store,
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            driver,
            &replacement_binding,
            &timestamp(),
        )
        .unwrap();

        assert!(attention.is_empty());
        observed.app_server_process_generation = 2;
        assert_eq!(restored.core().active_turn(), Some(&observed));
        let call = calls.lock().unwrap()[0].clone();
        assert_eq!(call.thread_ref, Some(thread_ref));
        assert_eq!(call.thread_generation, 2);
        assert_eq!(call.recovery_command_id, None);
        assert_eq!(
            call.retained_active,
            Some(TurnTarget::new(observed.turn_ref, 2).unwrap())
        );
    }

    #[test]
    fn replacement_rejects_a_crossed_hub_route_before_driver_recovery() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("crossed-restart-state");
        let spool_path = root.path().join("crossed-restart-spool");
        let staging_path = root.path().join("crossed-restart-staging");
        let binding = binding();
        drop(
            RadioController::create(
                crate::RadioCore::new(binding.clone()),
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                &staging_path,
                FakeDriver::active(),
            )
            .unwrap(),
        );

        let mut crossed = binding;
        crossed.provider_thread_id = id("provider-thread-crossed");
        let (driver, calls) = RestartDriver::new(replacement_driver_route(1, 1, 2), false);
        let error = match RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &crossed,
            &timestamp(),
        ) {
            Ok(_) => panic!("crossed Hub route was restored"),
            Err(error) => error,
        };
        assert_eq!(error.code, RadioErrorCode::PlanDrift);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[test]
    fn replacement_rejects_a_crossed_codex_thread_before_driver_recovery() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("crossed-thread-restart-state");
        let spool_path = root.path().join("crossed-thread-restart-spool");
        let staging_path = root.path().join("crossed-thread-restart-staging");
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        drop(
            RadioController::create(
                crate::RadioCore::new(binding.clone()),
                RadioStateStore::open(&state_path).unwrap(),
                EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
                &staging_path,
                FakeDriver::active(),
            )
            .unwrap(),
        );

        let mut crossed = binding;
        crossed.codex_thread_ref = Some(opaque("codex-thread-reference-crossed"));
        let (driver, calls) = RestartDriver::new(replacement_driver_route(1, 1, 2), false);
        let error = match RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &keys, false).unwrap(),
            &staging_path,
            driver,
            &crossed,
            &timestamp(),
        ) {
            Ok(_) => panic!("crossed Codex thread was restored"),
            Err(error) => error,
        };
        assert_eq!(error.code, RadioErrorCode::PlanDrift);
        assert!(calls.lock().unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn replacement_rebases_a_terminal_thread_without_driver_recovery() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let state_path = root.path().join("terminal-restart-state");
        let spool_path = root.path().join("terminal-restart-spool");
        let staging_path = root.path().join("terminal-restart-staging");
        let mut binding = binding();
        binding.codex_thread_ref = Some(opaque("codex-thread-reference-0001"));
        let mut core = crate::RadioCore::new(binding.clone());
        core.initialize_thread_tombstone(ThreadLifecycle::Deleted, 1)
            .unwrap();
        let store = RadioStateStore::open(&state_path).unwrap();
        store.write(&core).unwrap();
        let mut replacement_binding = binding;
        replacement_binding.target.environment_generation = 2;
        replacement_binding.target.app_server_process_generation = 2;

        let (driver, calls) = RestartDriver::new(replacement_driver_route(2, 2, 2), false);
        let (restored, attention) = RadioController::restore_after_app_server_restart(
            store,
            EncryptedSpool::open(&spool_path, &keys, true).unwrap(),
            &staging_path,
            driver,
            &replacement_binding,
            &timestamp(),
        )
        .unwrap();
        assert!(attention.is_empty());
        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(restored.core().thread_lifecycle(), ThreadLifecycle::Deleted);
        assert_eq!(restored.core().binding().target.environment_generation, 2);
        assert_eq!(
            restored
                .core()
                .binding()
                .target
                .app_server_process_generation,
            2
        );
    }

    #[test]
    fn result_artifact_survives_until_durable_delivery_then_is_removed() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let binding = binding();
        let (driver, state) = ResultDriver::new(root.path());
        let result_path = driver.result_path.clone();
        let mut controller = RadioController::create(
            crate::RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            driver,
        )
        .unwrap();

        controller.ingest(ingress(&binding), timestamp()).unwrap();
        let output = controller.pump(timestamp()).unwrap();
        assert_eq!(output.len(), 2);
        assert!(matches!(
            &output[1].presentation,
            OutboundPresentation::Final {
                attachments: Some(attachments),
                text,
            } if attachments.len() == 1 && text.as_str() == "Files from Codex."
        ));
        assert_eq!(state.lock().unwrap().prepared, 1);
        let sources = controller.result_artifact_sources(&output[1]).unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].host_path, result_path);
        assert!(result_path.is_file());

        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    output[1].presentation_id.clone(),
                    output[1].job_id.clone(),
                    output[1].command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("provider-result-message-1")),
                    timestamp(),
                    None,
                )
                .unwrap(),
            )
            .unwrap();

        assert!(!result_path.exists());
        assert_eq!(state.lock().unwrap().cleaned, 1);
    }
    #[test]
    fn sealed_turn_compaction_preserves_inflight_delivery_and_verifies_late_parts_after_restart() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::active());
        controller
            .ingest(ingress(controller.core.binding()), timestamp())
            .unwrap();
        controller.pump(timestamp()).unwrap();
        let thread = controller.core.binding().codex_thread_ref.clone().unwrap();
        let turn = opaque("sealed-native-turn");
        let messages: Vec<_> = (0..12)
            .map(|i| crate::DriverConversationMessage {
                thread_ref: thread.clone(),
                turn_ref: turn.clone(),
                item_ref: opaque(&format!("sealed-native-item-{i}")),
                part_index: 0,
                role: crate::ConversationRole::Assistant,
                final_response: true,
                text: BoundedText::new(format!("sample {i}")).unwrap(),
                client_message_id: None,
            })
            .collect();
        // An older, still open turn keeps its individual receipt while a later closed range compacts.
        let mut earlier = messages[0].clone();
        earlier.turn_ref = opaque("earlier-unsealed-turn");
        let earlier_id = super::conversation::part_proof(&earlier).unwrap().0;
        controller
            .stage_conversation_message(&earlier, &timestamp())
            .unwrap()
            .unwrap();
        let mut staged = Vec::new();
        for msg in &messages {
            staged.push(
                controller
                    .stage_conversation_message(msg, &timestamp())
                    .unwrap()
                    .unwrap(),
            );
        }
        let parts = messages
            .iter()
            .map(super::conversation::part_proof)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        controller
            .closed_conversation_turns
            .insert(turn.clone(), Some(parts.clone()));
        controller.compact_conversation().unwrap();
        assert_eq!(controller.core.confirmed_sequence, 0);
        for msg in staged {
            controller
                .record_delivery(
                    &ProviderDeliveryReceipt::new(
                        msg.presentation_id,
                        msg.job_id,
                        msg.command_id,
                        DeliveryState::Delivered,
                        Some(id("receipt")),
                        timestamp(),
                        None,
                    )
                    .unwrap(),
                )
                .unwrap();
        }
        controller.compact_conversation().unwrap();
        controller.core = controller.state_store.read().unwrap().unwrap();
        assert_eq!(controller.core.confirmed_sequence, 13);
        assert_eq!(controller.core.next_conversation_sequence().unwrap(), 14);
        assert_eq!(
            controller.core.conversation_message(&earlier_id).unwrap().1,
            1
        );
        assert!(controller.core.conversation_message(&parts[0].0).is_none());
        let mut late = vec![messages[3].clone()];
        controller
            .closed_conversation_turns
            .insert(turn.clone(), Some(parts.clone()));
        controller.filter_confirmed_turns(&mut late).unwrap();
        assert!(late.is_empty());
        let mut changed = vec![messages[3].clone()];
        changed[0].text = BoundedText::new("changed").unwrap();
        controller
            .closed_conversation_turns
            .insert(turn, Some(parts));
        assert_eq!(
            controller
                .filter_confirmed_turns(&mut changed)
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
    }

    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003: text parity, durable identity and restart recovery.
    #[test]
    fn conversation_messages_recover_in_order_without_replaying_or_copying_content_to_state() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::active());
        let input = ingress(controller.core.binding());
        controller.ingest(input, timestamp()).unwrap();
        controller.pump(timestamp()).unwrap();
        let thread = controller.core.binding().codex_thread_ref.clone().unwrap();
        let message = |index, role, text: &str| crate::DriverConversationMessage {
            thread_ref: thread.clone(),
            turn_ref: opaque("native-conversation-turn"),
            item_ref: opaque(&format!("native-message-item-{index}")),
            part_index: 0,
            role,
            text: BoundedText::new(text).unwrap(),
            final_response: role == crate::ConversationRole::Assistant,
            client_message_id: None,
        };
        let first = message(1, crate::ConversationRole::User, "Conversation input **Ω**");
        let second = message(
            2,
            crate::ConversationRole::Assistant,
            "Conversation reply **Ω**",
        );
        let a = controller
            .stage_conversation_message(&first, &timestamp())
            .unwrap()
            .unwrap();
        let b = controller
            .stage_conversation_message(&second, &timestamp())
            .unwrap()
            .unwrap();
        assert!(
            controller
                .stage_conversation_message(&first, &timestamp())
                .unwrap()
                .is_none()
        );
        let bytes = controller.core.snapshot_bytes().unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("Conversation input"));
        controller.core = crate::RadioCore::restore(&bytes).unwrap();
        let pending = controller.recover_pending_outbound(&timestamp()).unwrap();
        let messages: Vec<_> = pending
            .into_iter()
            .filter(|p| {
                matches!(
                    p.presentation,
                    OutboundPresentation::ConversationMessage { .. }
                )
            })
            .collect();
        assert_eq!(messages, vec![a.clone(), b.clone()]);
        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    a.presentation_id.clone(),
                    a.job_id.clone(),
                    a.command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("delivery-receipt-a")),
                    timestamp(),
                    None,
                )
                .unwrap(),
            )
            .unwrap();
        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    b.presentation_id.clone(),
                    b.job_id.clone(),
                    b.command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("delivery-receipt-b")),
                    timestamp(),
                    None,
                )
                .unwrap(),
            )
            .unwrap();
        controller.core = controller.state_store.read().unwrap().unwrap();
        assert!(
            controller
                .stage_conversation_message(&first, &timestamp())
                .unwrap()
                .is_none()
        );
        let mut conflicting = first.clone();
        conflicting.text = BoundedText::new("changed body").unwrap();
        assert_eq!(
            controller
                .stage_conversation_message(&conflicting, &timestamp())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
        let mut crossed = first;
        crossed.thread_ref = opaque("another-native-conversation");
        assert_eq!(
            controller
                .stage_conversation_message(&crossed, &timestamp())
                .unwrap_err()
                .code,
            RadioErrorCode::Integrity
        );
        // Equal text never means equal input: only native identity deduplicates.
        assert!(
            controller
                .stage_conversation_message(
                    &message(
                        3,
                        crate::ConversationRole::Assistant,
                        "Conversation reply **Ω**"
                    ),
                    &timestamp()
                )
                .unwrap()
                .is_some()
        );
        // Only a proven native client-message ID suppresses a Slack input echo.
        let command = controller.driver.dispatched[0].command_id.as_str();
        let mut echo = message(4, crate::ConversationRole::User, "do the work");
        echo.client_message_id = Some(BoundedText::new(command).unwrap());
        assert!(
            controller
                .stage_conversation_message(&echo, &timestamp())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn conversation_checkpoint_recovers_an_orphaned_outbox() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore::new();
        let mut controller = attachment_controller(&root, &keys, FakeDriver::active());
        controller
            .ingest(ingress(controller.core.binding()), timestamp())
            .unwrap();
        controller.pump(timestamp()).unwrap();
        let before = controller.core.snapshot_bytes().unwrap();
        let message = crate::DriverConversationMessage {
            thread_ref: controller.core.binding().codex_thread_ref.clone().unwrap(),
            turn_ref: opaque("native-conversation-turn"),
            item_ref: opaque("native-message-item-one"),
            part_index: 0,
            role: crate::ConversationRole::Assistant,
            text: BoundedText::new("Recovered reply").unwrap(),
            final_response: true,
            client_message_id: None,
        };
        let expected = controller
            .stage_conversation_message(&message, &timestamp())
            .unwrap()
            .unwrap();
        // Model a crash after outbox fsync and before the updated state becomes durable.
        controller.core = crate::RadioCore::restore(&before).unwrap();
        assert!(
            controller
                .recover_pending_outbound(&timestamp())
                .unwrap()
                .contains(&expected)
        );
        controller.core = controller.state_store.read().unwrap().unwrap();
        assert!(
            controller
                .stage_conversation_message(&message, &timestamp())
                .unwrap()
                .is_none()
        );
    }
}
