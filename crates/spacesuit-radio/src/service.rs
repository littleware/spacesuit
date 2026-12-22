use crate::{
    AcquiredAttachment, ActionSource, AttachmentAcquisition, CodexDriverPort,
    ProviderAttachmentIntent, ProviderDeliveryReceipt, ProviderInboundEnvelope,
    ProviderOutboundEnvelope, ProviderWatermark, RadioController, RadioError, RadioErrorCode,
    RadioId, RadioTimestamp, ResultArtifactSource,
};

pub enum ProviderPoll {
    Delivery(Box<ProviderInboundEnvelope>),
    AttachmentIntent(Box<ProviderAttachmentIntent>),
    PermanentlyRejected(RadioId),
    Idle,
    Disconnected,
}

pub enum ProviderHistoryItem {
    Delivery(Box<ProviderInboundEnvelope>),
    AttachmentIntent(Box<ProviderAttachmentIntent>),
}

pub enum ProviderReconciliation {
    More {
        items: Vec<ProviderHistoryItem>,
        watermark: Option<ProviderWatermark>,
    },
    Complete {
        items: Vec<ProviderHistoryItem>,
        watermark: Option<ProviderWatermark>,
    },
    Gap,
}

/// The narrow provider boundary used by the production Radio loop.
pub trait RadioProviderPort {
    fn capabilities(
        &mut self,
        provider: &crate::ProviderIdentity,
    ) -> Result<crate::AcceptedProviderCapabilities, RadioError>;
    fn history_cutover(&self, observed_at: &RadioTimestamp) -> Result<RadioTimestamp, RadioError> {
        Ok(observed_at.clone())
    }

    fn reconcile(
        &mut self,
        _binding: &crate::ProviderRoute,
        watermark: Option<&ProviderWatermark>,
        _observed_at: RadioTimestamp,
        _until: &RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        Ok(ProviderReconciliation::Complete {
            items: Vec::new(),
            watermark: watermark.cloned(),
        })
    }

    fn reset_history_walk(&mut self) {}

    fn poll(
        &mut self,
        binding: &crate::ProviderRoute,
        observed_at: RadioTimestamp,
    ) -> Result<ProviderPoll, RadioError>;

    fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError>;

    fn acquire_attachments(
        &mut self,
        _acquisition: &AttachmentAcquisition,
    ) -> Result<Vec<AcquiredAttachment>, RadioError> {
        Err(RadioError::new(
            RadioErrorCode::Unsupported,
            false,
            "provider does not support attachment acquisition",
        ))
    }

    fn present(
        &mut self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
    ) -> Result<ProviderDeliveryReceipt, RadioError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RadioServiceStep {
    Idle,
    ProviderDisconnected,
    Activity { presentations: usize },
}

/// One foreground Radio controller. It has no listener and performs no work
/// while Radio is disabled or this owner-started loop is not running.
pub struct RadioService<D, P> {
    controller: RadioController<D>,
    provider: P,
    catching_up: bool,
    requested_until: Option<RadioTimestamp>,
    history_retry: Option<(std::time::Instant, RadioErrorCode)>,
}

impl<D: CodexDriverPort, P: RadioProviderPort> RadioService<D, P> {
    pub fn new(mut controller: RadioController<D>, mut provider: P) -> Result<Self, RadioError> {
        let capabilities = provider.capabilities(&controller.core().binding().provider)?;
        controller.accept_provider_capabilities(capabilities)?;
        Ok(Self {
            controller,
            provider,
            catching_up: false,
            requested_until: None,
            history_retry: None,
        })
    }

    /// Re-post only the durable undelivered outbox after connecting.
    pub fn recover(&mut self, observed_at: RadioTimestamp) -> Result<usize, RadioError> {
        self.recover_with_pre_delivery(observed_at, |_, _, _| Ok(()))
    }

    pub(crate) fn recover_with_pre_delivery<F>(
        &mut self,
        observed_at: RadioTimestamp,
        mut before_delivery: F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        let presentations =
            self.begin_recovery_with_pre_delivery(observed_at.clone(), &mut before_delivery)?;
        Ok(presentations + self.recover_history_page(observed_at, &mut before_delivery)?)
    }

    /// Restore local obligations and schedule the history walk before installing a Hub route.
    pub(crate) fn begin_recovery_with_pre_delivery<F>(
        &mut self,
        observed_at: RadioTimestamp,
        mut before_delivery: F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        self.begin_catch_up(&observed_at)?;
        self.controller.reconcile_ingress(&observed_at)?;
        self.controller.recover_uncertain_forks(&observed_at)?;
        let pending = self.controller.recover_pending_outbound(&observed_at)?;
        let mut presentations =
            self.deliver_with_pre_delivery(pending, &observed_at, &mut before_delivery)?;
        for acquisition in self
            .controller
            .recover_attachment_acquisitions(&observed_at)?
        {
            presentations += self.acquire_one(acquisition, &observed_at, &mut before_delivery)?;
        }
        self.controller.compact_conversation()?;
        self.controller.compact_input_receipts()?;
        Ok(presentations)
    }

    pub(crate) fn begin_catch_up(
        &mut self,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let until = self.provider.history_cutover(observed_at)?;
        self.require_history_through(until)?;

        self.provider.reset_history_walk();
        self.history_retry = None;
        Ok(())
    }

    fn require_history_through(&mut self, until: RadioTimestamp) -> Result<(), RadioError> {
        self.controller.start_history_interval(until.clone())?;
        if self
            .requested_until
            .as_ref()
            .is_none_or(|old| old.instant() < until.instant())
        {
            self.requested_until = Some(until);
        }
        self.catching_up = true;
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn history_status(&self) -> Option<&'static str> {
        if self.controller.core().reconciliation_gap() {
            Some("Slack history is missing at the saved position.")
        } else if self.catching_up {
            Some(match self.history_retry {
                Some((_, RadioErrorCode::ProviderUnauthorized)) => {
                    "Slack history access is unavailable."
                }
                Some((_, RadioErrorCode::ProviderRateLimit)) => {
                    "Slack requested a pause during catch-up."
                }
                _ => "Catching up with Slack replies.",
            })
        } else {
            None
        }
    }

    fn recover_history_page<F>(
        &mut self,
        observed_at: RadioTimestamp,
        before_delivery: &mut F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        if !self.catching_up
            || self
                .history_retry
                .is_some_and(|(when, _)| std::time::Instant::now() < when)
        {
            return Ok(0);
        }
        let binding = self.controller.core().binding().provider_route();
        let watermark = self.controller.core().history_watermark().cloned();
        let until = self
            .controller
            .core()
            .history_until
            .as_ref()
            .expect("active history interval has a cutoff")
            .clone();
        let page =
            match self
                .provider
                .reconcile(&binding, watermark.as_ref(), observed_at.clone(), &until)
            {
                Ok(page) => page,
                Err(error)
                    if error.retryable || error.code == RadioErrorCode::ProviderUnauthorized =>
                {
                    let default_delay = if error.code == RadioErrorCode::ProviderUnauthorized {
                        60
                    } else {
                        1
                    };
                    self.history_retry = Some((
                        std::time::Instant::now()
                            + std::time::Duration::from_secs(
                                error
                                    .retry_after_seconds()
                                    .unwrap_or(default_delay)
                                    .clamp(1, 3600),
                            ),
                        error.code,
                    ));
                    return Ok(0);
                }
                Err(error) => return Err(error),
            };
        self.history_retry = None;
        let more = matches!(page, ProviderReconciliation::More { .. });
        let mut presentations = 0;
        match page {
            ProviderReconciliation::Gap => {
                self.controller.record_history_gap(observed_at)?;
                self.catching_up = false;
            }
            ProviderReconciliation::Complete { items, watermark }
            | ProviderReconciliation::More { items, watermark } => {
                // This page proved continuity from the previously missing anchor.
                // Clear the old fence before admitting the recovered prefix.
                if self.controller.core().reconciliation_gap() && watermark.is_some() {
                    self.controller.complete_history_reconciliation(
                        self.controller.core().history_watermark().cloned(),
                        observed_at.clone(),
                    )?;
                }
                let mut processed = None;
                for item in items {
                    let (message_id, job, digest, timestamp) = match &item {
                        ProviderHistoryItem::Delivery(input) => (
                            &input.message_id,
                            &input.job_id,
                            &input.content_digest,
                            &input.provider_timestamp,
                        ),
                        ProviderHistoryItem::AttachmentIntent(input) => (
                            &input.message_id,
                            &input.job_id,
                            &input.content_digest,
                            &input.provider_timestamp,
                        ),
                    };
                    if self.controller.core().waiting_work_count() >= crate::MAX_QUEUED_JOBS
                        && !self.controller.knows_input(message_id, job, digest)?
                    {
                        // Leave the remainder in Slack until the resident queue can drain.
                        if let Some(boundary) = processed {
                            self.controller.advance_history_watermark(boundary)?;
                        }
                        self.provider.reset_history_walk();
                        return Ok(presentations);
                    }
                    processed = Some(ProviderWatermark::new(
                        message_id.clone(),
                        timestamp.clone(),
                    ));
                    match item {
                        ProviderHistoryItem::Delivery(envelope) => {
                            let job_id = envelope.job_id.clone();
                            let (_, immediate) =
                                self.controller.ingest(*envelope, observed_at.clone())?;
                            self.controller.release_ingress(&job_id)?;
                            presentations += self.deliver_with_pre_delivery(
                                immediate,
                                &observed_at,
                                before_delivery,
                            )?;
                        }
                        ProviderHistoryItem::AttachmentIntent(intent) => {
                            let job_id = intent.job_id.clone();
                            let (_, immediate, acquire) = self
                                .controller
                                .persist_attachment_intent(*intent, observed_at.clone())?;
                            presentations += self.deliver_with_pre_delivery(
                                immediate,
                                &observed_at,
                                before_delivery,
                            )?;
                            if acquire
                                && let Some(acquisition) = self
                                    .controller
                                    .attachment_acquisition(&job_id, &observed_at)?
                            {
                                presentations +=
                                    self.acquire_one(acquisition, &observed_at, before_delivery)?;
                            }
                        }
                    }
                }
                if more {
                    if let Some(boundary) = watermark {
                        self.controller.advance_history_watermark(boundary)?;
                    }
                } else {
                    let next = self
                        .requested_until
                        .as_ref()
                        .filter(|end| end.instant() > until.instant())
                        .cloned();
                    self.controller.finish_history_interval(
                        watermark,
                        observed_at,
                        next.clone(),
                    )?;
                    self.catching_up = next.is_some();
                    self.requested_until = next;
                    self.provider.reset_history_walk();
                }
            }
        }
        Ok(presentations)
    }

    /// Recovery for a fenced lifecycle only drains existing events and outbox.
    #[cfg(any(unix, test))]
    pub(crate) fn recover_for_environment_drain<F>(
        &mut self,
        observed_at: RadioTimestamp,
        mut before_delivery: F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        self.controller
            .pump_for_environment_drain(observed_at.clone())?;
        let pending = self.controller.recover_pending_outbound(&observed_at)?;
        self.deliver_with_pre_delivery(pending, &observed_at, &mut before_delivery)
    }

    #[cfg(any(unix, test))]
    pub(crate) fn step_for_environment_drain_with_pre_delivery<F>(
        &mut self,
        observed_at: RadioTimestamp,
        before_driver_delivery: F,
    ) -> Result<RadioServiceStep, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        let drained = self
            .controller
            .pump_for_environment_drain(observed_at.clone());
        self.finish_environment_drain(drained, observed_at, before_driver_delivery)
    }

    #[cfg(any(unix, test))]
    fn finish_environment_drain<F>(
        &mut self,
        drained: Result<Vec<ProviderOutboundEnvelope>, RadioError>,
        observed_at: RadioTimestamp,
        mut before_driver_delivery: F,
    ) -> Result<RadioServiceStep, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        // Every produced presentation is already durable. Include pending
        // delivery from an earlier attempt; Hub retains its existing backoff.
        let pending = self.controller.recover_pending_outbound(&observed_at)?;
        before_driver_delivery(&self.controller, &mut self.provider, &pending)?;
        let delivered = self.deliver(pending, &observed_at);
        // A publication failure must not hide an event-processing failure.
        drained?;
        let presentations = delivered?;
        if presentations == 0 {
            Ok(RadioServiceStep::Idle)
        } else {
            Ok(RadioServiceStep::Activity { presentations })
        }
    }

    /// Poll Slack once, then drain all currently available app-server events.
    /// The 250 ms provider poll bound keeps terminal results moving even when
    /// no new Slack message arrives.
    pub fn step(&mut self, observed_at: RadioTimestamp) -> Result<RadioServiceStep, RadioError> {
        self.step_with_pre_delivery(observed_at, |_, _, _| Ok(()))
    }

    pub(crate) fn step_with_pre_delivery<F>(
        &mut self,
        observed_at: RadioTimestamp,
        mut before_delivery: F,
    ) -> Result<RadioServiceStep, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        let binding = self.controller.core().binding().provider_route();
        let mut presentations = 0;
        let poll = self.provider.poll(&binding, observed_at.clone())?;
        // Reserve a slot for the next chronological input. Slack retains an
        // ordinary live reply until we recover it and redelivers unacknowledged events.
        let history_needs_slot =
            self.controller.core().waiting_work_count() >= crate::MAX_QUEUED_JOBS - 1;
        if history_needs_slot {
            let deferred = match &poll {
                ProviderPoll::Delivery(input)
                    if input.action_source == ActionSource::OrdinaryMessage =>
                {
                    Some(&input.provider_timestamp)
                }
                ProviderPoll::AttachmentIntent(input) => Some(&input.provider_timestamp),
                _ => None,
            };
            if let Some(stamp) = deferred {
                self.require_history_through(stamp.clone())?;
            }
        }
        match poll {
            ProviderPoll::Delivery(ref envelope)
                if history_needs_slot
                    && envelope.action_source == ActionSource::OrdinaryMessage => {}
            ProviderPoll::AttachmentIntent(_) if history_needs_slot => {}
            ProviderPoll::Delivery(envelope) => {
                let job_id = envelope.job_id.clone();
                let delivery_id = envelope.delivery_id.clone();
                let (_, immediate) = self.controller.ingest(*envelope, observed_at.clone())?;
                // Controller ingress, authorization state, and immediate
                // outbox are durable before the live Socket acknowledgement.
                self.provider.acknowledge(&delivery_id)?;
                self.controller.release_ingress(&job_id)?;
                presentations +=
                    self.deliver_with_pre_delivery(immediate, &observed_at, &mut before_delivery)?;
            }
            ProviderPoll::AttachmentIntent(intent) => {
                let delivery_id = intent.delivery_id.clone();
                let job_id = intent.job_id.clone();
                let (_, immediate, acquire) = self
                    .controller
                    .persist_attachment_intent(*intent, observed_at.clone())?;
                // The encrypted intent and pending job are durable before any
                // potentially large HTTPS transfer begins.
                self.provider.acknowledge(&delivery_id)?;
                presentations +=
                    self.deliver_with_pre_delivery(immediate, &observed_at, &mut before_delivery)?;
                if acquire
                    && let Some(acquisition) = self
                        .controller
                        .attachment_acquisition(&job_id, &observed_at)?
                {
                    presentations +=
                        self.acquire_one(acquisition, &observed_at, &mut before_delivery)?;
                }
            }
            ProviderPoll::PermanentlyRejected(delivery_id) => {
                self.provider.acknowledge(&delivery_id)?;
            }
            ProviderPoll::Disconnected => return Ok(RadioServiceStep::ProviderDisconnected),
            ProviderPoll::Idle => {}
        }
        presentations += self.recover_history_page(observed_at.clone(), &mut before_delivery)?;
        let driver_output = if self.catching_up {
            self.controller.pump_confirmed(observed_at.clone())?
        } else {
            self.controller.pump(observed_at.clone())?
        };
        presentations +=
            self.deliver_with_pre_delivery(driver_output, &observed_at, &mut before_delivery)?;
        self.controller.compact_conversation()?;
        self.controller.compact_input_receipts()?;
        if presentations == 0 {
            Ok(RadioServiceStep::Idle)
        } else {
            Ok(RadioServiceStep::Activity { presentations })
        }
    }

    #[must_use]
    pub fn into_parts(self) -> (RadioController<D>, P) {
        (self.controller, self.provider)
    }

    #[must_use]
    pub const fn controller(&self) -> &RadioController<D> {
        &self.controller
    }

    #[cfg(unix)]
    pub(crate) fn controller_mut(&mut self) -> &mut RadioController<D> {
        &mut self.controller
    }

    #[must_use]
    #[cfg(unix)]
    pub(crate) const fn provider(&self) -> &P {
        &self.provider
    }

    #[cfg(unix)]
    pub(crate) fn provider_mut(&mut self) -> &mut P {
        &mut self.provider
    }

    #[cfg(unix)]
    pub(crate) fn acknowledge_thread_fork_projection(
        &mut self,
        source: &crate::OpaqueRef,
        fork: &crate::OpaqueRef,
        fork_generation: u64,
    ) -> Result<bool, RadioError> {
        self.controller
            .acknowledge_thread_fork_projection(source, fork, fork_generation)
    }

    pub fn set_controller_enabled(&mut self, enabled: bool) -> Result<(), RadioError> {
        self.controller.set_enabled(enabled)
    }

    pub fn panic_controller(&mut self) -> Result<bool, RadioError> {
        self.controller.panic()
    }

    fn deliver_with_pre_delivery<F>(
        &mut self,
        envelopes: Vec<ProviderOutboundEnvelope>,
        observed_at: &RadioTimestamp,
        before_delivery: &mut F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        let envelopes = if envelopes.iter().any(|envelope| {
            matches!(
                envelope.presentation,
                crate::OutboundPresentation::ConversationMessage { .. }
            )
        }) {
            self.controller.recover_pending_outbound(observed_at)?
        } else {
            envelopes
        };
        before_delivery(&self.controller, &mut self.provider, &envelopes)?;
        self.deliver(envelopes, observed_at)
    }

    fn deliver(
        &mut self,
        envelopes: Vec<ProviderOutboundEnvelope>,
        observed_at: &RadioTimestamp,
    ) -> Result<usize, RadioError> {
        let count = envelopes.len();
        for envelope in envelopes {
            let artifacts = self.controller.result_artifact_sources(&envelope)?;
            let receipt = self
                .provider
                .present(&envelope, &artifacts, observed_at.clone())?;
            self.controller.record_delivery(&receipt)?;
            if matches!(
                envelope.presentation,
                crate::OutboundPresentation::ConversationMessage { .. }
            ) && receipt.state != crate::DeliveryState::Delivered
            {
                return Err(RadioError::new(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "native conversation delivery is pending; later messages remain queued",
                ));
            }
        }
        Ok(count)
    }

    fn acquire_one<F>(
        &mut self,
        acquisition: AttachmentAcquisition,
        observed_at: &RadioTimestamp,
        before_delivery: &mut F,
    ) -> Result<usize, RadioError>
    where
        F: FnMut(
            &RadioController<D>,
            &mut P,
            &[ProviderOutboundEnvelope],
        ) -> Result<(), RadioError>,
    {
        match self.provider.acquire_attachments(&acquisition) {
            Ok(acquired) => {
                let outbound = self.controller.complete_attachment_acquisition(
                    acquisition,
                    acquired,
                    observed_at,
                )?;
                self.deliver_with_pre_delivery(outbound, observed_at, before_delivery)
            }
            Err(error) if error.retryable => Err(error),
            Err(error) => {
                let outbound = self.controller.reject_attachment_acquisition(
                    acquisition,
                    &error,
                    observed_at,
                )?;
                self.deliver_with_pre_delivery(outbound, observed_at, before_delivery)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::RadioBinding;
    use std::{
        collections::VecDeque,
        fs,
        path::{Path, PathBuf},
        sync::{Mutex, OnceLock},
    };

    use spacesuit_core::configuration::Digest;

    use super::{
        ProviderHistoryItem, ProviderPoll, ProviderReconciliation, RadioProviderPort, RadioService,
        RadioServiceStep,
    };
    use crate::{
        AcquiredAttachment, ActionSource, AttachmentAcquisition, BoundedText, CodexDriverPort,
        ContentKeyStore, DeliveryState, DriverAttachmentInput, DriverCommand,
        DriverCommandEnvelope, DriverEvent, DriverEventEnvelope, DriverPreflightRejection,
        DriverRouteBinding, EncryptedSpool, InboundAction, JobState, LocalBindingTarget,
        MediaClass, OpaqueRef, ProviderAttachmentIntent, ProviderAttachmentMetadata,
        ProviderConversation, ProviderDeliveryReceipt, ProviderIdentity, ProviderInboundEnvelope,
        ProviderOutboundEnvelope, ProviderWatermark, RadioController, RadioCore, RadioError,
        RadioErrorCode, RadioFence, RadioId, RadioStateStore, RadioTimestamp, RemotePrincipal,
        TurnTarget,
    };

    struct NoopDriver;

    impl CodexDriverPort for NoopDriver {
        fn request_user_input_qualified(&self) -> bool {
            false
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            driver_route()
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            if let DriverCommand::InterruptTurn { target } = &envelope.command {
                return Ok(vec![
                    DriverEventEnvelope::new_thread(
                        envelope.command_id,
                        0,
                        driver_route(),
                        envelope.binding.thread_ref().unwrap().clone(),
                        target.turn_generation,
                        DriverEvent::ControlResult {
                            target: target.clone(),
                            state: crate::DriverControlState::Refused,
                        },
                        timestamp(),
                    )
                    .unwrap(),
                ]);
            }
            assert!(matches!(envelope.command, DriverCommand::Status));
            Ok(vec![
                DriverEventEnvelope::new_thread(
                    envelope.command_id,
                    0,
                    driver_route(),
                    envelope
                        .binding
                        .thread_ref()
                        .expect("status is thread bound")
                        .clone(),
                    envelope.expected_thread_generation,
                    DriverEvent::Status {
                        text: BoundedText::new("Codex exact status").unwrap(),
                        active_turn: false,
                        active_target: None,
                        model_id: None,
                        effort: None,
                    },
                    timestamp(),
                )
                .unwrap(),
            ])
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(None)
        }
    }

    #[derive(Default)]
    struct FakeProvider {
        #[cfg(unix)]
        slack_history: Option<(
            crate::slack_transport::SlackConnection,
            crate::slack_transport::SlackHistoryWalk,
        )>,
        polls: VecDeque<ProviderPoll>,
        reconciliations: VecDeque<ProviderReconciliation>,
        acknowledged: Vec<RadioId>,
        presented: Vec<RadioId>,
        attachment_bytes: Option<Vec<u8>>,
        attachment_error: Option<RadioError>,
        presentation_error: Option<RadioError>,
        prepared_presentations: Option<VecDeque<RadioId>>,
        events: Vec<&'static str>,
    }

    impl RadioProviderPort for FakeProvider {
        fn capabilities(
            &mut self,
            provider: &crate::ProviderIdentity,
        ) -> Result<crate::AcceptedProviderCapabilities, RadioError> {
            Ok(crate::AcceptedProviderCapabilities::new(
                provider.clone(),
                crate::IngressTransport::OutboundSession,
            ))
        }

        fn reconcile(
            &mut self,
            _binding: &crate::ProviderRoute,
            watermark: Option<&ProviderWatermark>,
            _observed_at: RadioTimestamp,
            _until: &RadioTimestamp,
        ) -> Result<ProviderReconciliation, RadioError> {
            #[cfg(unix)]
            if let Some((slack, walk)) = &mut self.slack_history {
                return slack.reconcile_history_page(
                    _binding,
                    watermark,
                    _observed_at,
                    _until,
                    None,
                    walk,
                );
            }
            Ok(self.reconciliations.pop_front().unwrap_or_else(|| {
                ProviderReconciliation::Complete {
                    items: Vec::new(),
                    watermark: watermark.cloned(),
                }
            }))
        }

        fn poll(
            &mut self,
            _binding: &crate::ProviderRoute,
            _observed_at: RadioTimestamp,
        ) -> Result<ProviderPoll, RadioError> {
            Ok(self.polls.pop_front().unwrap_or(ProviderPoll::Idle))
        }

        fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
            self.acknowledged.push(delivery_id.clone());
            self.events.push("acknowledge");
            Ok(())
        }

        fn acquire_attachments(
            &mut self,
            acquisition: &AttachmentAcquisition,
        ) -> Result<Vec<AcquiredAttachment>, RadioError> {
            assert!(self.events.contains(&"acknowledge"));
            self.events.push("acquire");
            if let Some(error) = self.attachment_error.take() {
                return Err(error);
            }
            let bytes = self.attachment_bytes.as_ref().unwrap();
            acquisition
                .destinations
                .iter()
                .map(|destination| {
                    fs::write(&destination.final_path, bytes).unwrap();
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt as _;
                        fs::set_permissions(
                            &destination.final_path,
                            fs::Permissions::from_mode(0o400),
                        )
                        .unwrap();
                    }
                    #[cfg(windows)]
                    {
                        let mut permissions =
                            fs::metadata(&destination.final_path).unwrap().permissions();
                        permissions.set_readonly(true);
                        fs::set_permissions(&destination.final_path, permissions).unwrap();
                    }
                    Ok(AcquiredAttachment {
                        attachment_id: destination.attachment_id.clone(),
                        content_digest: Digest::of_bytes(bytes),
                        byte_length: bytes.len() as u64,
                        media_class: MediaClass::Text,
                        host_path: destination.final_path.clone(),
                    })
                })
                .collect()
        }

        fn present(
            &mut self,
            envelope: &ProviderOutboundEnvelope,
            _artifacts: &[crate::ResultArtifactSource],
            observed_at: RadioTimestamp,
        ) -> Result<ProviderDeliveryReceipt, RadioError> {
            if let Some(prepared) = &mut self.prepared_presentations {
                assert_eq!(prepared.pop_front(), Some(envelope.presentation_id.clone()));
            }
            if let Some(error) = self.presentation_error.take() {
                return Err(error);
            }
            self.presented.push(envelope.presentation_id.clone());
            self.events.push("present");
            ProviderDeliveryReceipt::new(
                envelope.presentation_id.clone(),
                envelope.job_id.clone(),
                envelope.command_id.clone(),
                DeliveryState::Delivered,
                Some(id("slack-message-1")),
                observed_at,
                None,
            )
        }
    }

    fn prepare_presentations<D: CodexDriverPort>(
        controller: &RadioController<D>,
        provider: &mut FakeProvider,
        outbound: &[ProviderOutboundEnvelope],
    ) -> Result<(), RadioError> {
        for envelope in outbound {
            let pending = controller
                .core()
                .pending_outbound_by_id(&envelope.presentation_id)
                .expect("publication is already durable before preparation");
            assert_eq!(pending.job_id, envelope.job_id);
            assert_eq!(pending.command_id, envelope.command_id);
        }
        provider.prepared_presentations = Some(
            outbound
                .iter()
                .map(|envelope| envelope.presentation_id.clone())
                .collect(),
        );
        provider.events.push("prepare");
        Ok(())
    }

    struct AttachmentDriver;

    impl CodexDriverPort for AttachmentDriver {
        fn request_user_input_qualified(&self) -> bool {
            false
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            driver_route()
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            Ok(vec![
                DriverEventEnvelope::new_thread(
                    envelope.command_id,
                    0,
                    driver_route(),
                    OpaqueRef::new("codex-thread-attachment-test").unwrap(),
                    1,
                    DriverEvent::Accepted {
                        turn: TurnTarget::new(
                            OpaqueRef::new("codex-turn-attachment-test").unwrap(),
                            1,
                        )
                        .unwrap(),
                    },
                    timestamp(),
                )
                .unwrap(),
            ])
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(None)
        }

        fn stage_attachment(
            &mut self,
            source: &Path,
            descriptor: &DriverAttachmentInput,
        ) -> Result<(), RadioError> {
            let bytes = fs::read(source).unwrap();
            assert_eq!(Digest::of_bytes(&bytes), descriptor.content_digest);
            assert_eq!(bytes.len() as u64, descriptor.byte_length);
            Ok(())
        }
    }

    struct MemoryKeyStore(Mutex<Option<Vec<u8>>>);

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

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            let mut random = [0_u8; 8];
            getrandom::getrandom(&mut random).unwrap();
            let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("spacesuit-radio-service-{suffix}"));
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

    fn timestamp() -> RadioTimestamp {
        RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap()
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

    fn driver_route() -> &'static DriverRouteBinding {
        static ROUTE: OnceLock<DriverRouteBinding> = OnceLock::new();
        ROUTE.get_or_init(|| {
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
        })
    }

    fn status(binding: &RadioBinding) -> ProviderInboundEnvelope {
        ProviderInboundEnvelope::new(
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
        .unwrap()
    }

    fn message(
        binding: &RadioBinding,
        suffix: &str,
        provider_timestamp: &str,
    ) -> ProviderInboundEnvelope {
        ProviderInboundEnvelope::new(
            id(&format!("job-{suffix}")),
            id(&format!("history-delivery-{suffix}")),
            id(&format!("message-{suffix}")),
            id(&format!("correlation-{suffix}")),
            timestamp(),
            RadioTimestamp::new(provider_timestamp).unwrap(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::OrdinaryMessage,
            InboundAction::message(
                Some(BoundedText::new(format!("prompt {suffix}")).unwrap()),
                Vec::new(),
            )
            .unwrap(),
            Digest::of_text(&format!("prompt {suffix}")),
        )
        .unwrap()
    }

    fn attachment_intent(binding: &RadioBinding, bytes: &[u8]) -> ProviderAttachmentIntent {
        ProviderAttachmentIntent::new(
            id("job-attachment"),
            id("delivery-attachment"),
            id("message-attachment"),
            id("correlation-attachment"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::OrdinaryMessage,
            Some(BoundedText::new("inspect the attachment").unwrap()),
            vec![
                ProviderAttachmentMetadata::new(
                    id("provider-file-1"),
                    bytes.len() as u64,
                    "attachment-1",
                )
                .unwrap(),
            ],
            Digest::of_text("attachment-intent"),
            b"private-provider-reference".to_vec(),
        )
        .unwrap()
    }

    // TC-ACC-RADIO-001: recovery delivers expiry for queued messages,
    // authorized controls and pending files before deleting their private input.
    #[test]
    fn recovery_delivers_expired_input_without_acquisition_or_driver_work() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore(Mutex::new(None));
        let mut binding = binding();
        binding.codex_thread_ref = Some(OpaqueRef::new("codex-thread-expiry").unwrap());
        let mut controller = RadioController::create(
            RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        controller.ingest(status(&binding), timestamp()).unwrap();
        controller
            .ingest(message(&binding, "held", timestamp().as_str()), timestamp())
            .unwrap();
        controller
            .persist_attachment_intent(attachment_intent(&binding, b"held bytes"), timestamp())
            .unwrap();
        let expired = RadioTimestamp::new("2026-08-24T18:00:00Z").unwrap();
        let mut service = RadioService::new(controller, FakeProvider::default()).unwrap();
        assert_eq!(service.recover(expired.clone()).unwrap(), 3);
        assert_eq!(service.recover(expired).unwrap(), 0);
        let (controller, provider) = service.into_parts();
        for job_id in ["job-status", "job-held", "job-attachment"] {
            let job = controller.core().job(&id(job_id)).unwrap();
            assert_eq!(job.state, crate::JobState::Expired);
            assert!(job.command_id.is_none());
        }
        assert_eq!(provider.presented.len(), 3);
        assert!(!provider.events.contains(&"acquire"));
        assert_eq!(controller.core().pending_outbound().count(), 0);
        assert!(controller.core().active_turn().is_none());
        for scope in ["ingress", "inbox", "outbox"] {
            assert_eq!(
                fs::read_dir(root.path().join("spool").join(scope))
                    .unwrap()
                    .count(),
                0
            );
        }
    }

    #[test]
    fn durable_ingress_precedes_ack_and_provider_delivery_is_recorded() {
        let root = TestRoot::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(OpaqueRef::new("codex-thread-status").unwrap());
        let state = RadioStateStore::open(root.path().join("state")).unwrap();
        let spool = EncryptedSpool::open(
            root.path().join("spool"),
            &MemoryKeyStore(Mutex::new(None)),
            true,
        )
        .unwrap();
        let controller = RadioController::create(
            RadioCore::new(binding.clone()),
            state,
            spool,
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        let mut provider = FakeProvider::default();
        provider
            .polls
            .push_back(ProviderPoll::Delivery(Box::new(status(&binding))));
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(
            service.step(timestamp()).unwrap(),
            RadioServiceStep::Activity { presentations: 1 }
        );
        let (controller, provider) = service.into_parts();
        assert_eq!(provider.acknowledged, [id("delivery-status")]);
        assert_eq!(provider.presented.len(), 1);
        assert_eq!(controller.core().pending_outbound().count(), 0);
        assert_eq!(
            fs::read_dir(root.path().join("spool/ingress"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn environment_drain_holds_ingress_history_and_acquisition() {
        let root = TestRoot::new();
        let keys = MemoryKeyStore(Mutex::new(None));
        let binding = binding();
        let mut core = RadioCore::new(binding.clone());
        core.register_observed_turn(
            OpaqueRef::new("codex-thread-stop-service").unwrap(),
            crate::ActiveTurn {
                radio_job_id: None,
                turn_ref: OpaqueRef::new("codex-turn-stop-service").unwrap(),
                turn_generation: 1,
                app_server_process_generation: 1,
                radio_fence: binding.radio_fence,
            },
        )
        .unwrap();
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        controller.ingest(status(&binding), timestamp()).unwrap();
        controller
            .ingest(message(&binding, "held", timestamp().as_str()), timestamp())
            .unwrap();
        controller
            .persist_attachment_intent(attachment_intent(&binding, b"held bytes"), timestamp())
            .unwrap();
        let held = ["job-status", "job-held", "job-attachment"]
            .map(|job_id| controller.core().job(&id(job_id)).unwrap().clone());
        let provider = FakeProvider {
            polls: VecDeque::from([ProviderPoll::Delivery(Box::new(message(
                &binding,
                "incoming",
                timestamp().as_str(),
            )))]),
            reconciliations: VecDeque::from([ProviderReconciliation::Complete {
                items: vec![ProviderHistoryItem::Delivery(Box::new(message(
                    &binding,
                    "history",
                    timestamp().as_str(),
                )))],
                watermark: None,
            }]),
            presentation_error: Some(RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                true,
                "provider presentation unavailable",
            )),
            ..FakeProvider::default()
        };
        let mut service = RadioService::new(controller, provider).unwrap();
        assert_eq!(
            service
                .recover_for_environment_drain(timestamp(), prepare_presentations)
                .unwrap(),
            0
        );
        assert_eq!(
            service
                .step_for_environment_drain_with_pre_delivery(
                    timestamp(),
                    |controller, provider, output| {
                        assert!(output.is_empty());
                        prepare_presentations(controller, provider, output)
                    }
                )
                .unwrap(),
            RadioServiceStep::Idle
        );
        assert!(service.controller.core().active_turn().is_some());
        for job in held {
            assert_eq!(service.controller.core().job(&job.job_id), Some(&job));
        }
        assert_eq!(service.provider.polls.len(), 1);
        assert_eq!(service.provider.reconciliations.len(), 1);
        assert!(service.provider.acknowledged.is_empty());
        assert!(!service.provider.events.contains(&"acquire"));
        assert!(service.controller.core().job(&id("job-incoming")).is_none());
        assert!(service.controller.core().job(&id("job-history")).is_none());
    }

    #[test]
    fn pre_delivery_commit_failure_keeps_driver_output_durable_and_unpublished() {
        let root = TestRoot::new();
        let mut binding = binding();
        binding.codex_thread_ref = Some(OpaqueRef::new("codex-thread-status").unwrap());
        let controller = RadioController::create(
            RadioCore::new(binding.clone()),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(
                root.path().join("spool"),
                &MemoryKeyStore(Mutex::new(None)),
                true,
            )
            .unwrap(),
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        let mut provider = FakeProvider::default();
        provider
            .polls
            .push_back(ProviderPoll::Delivery(Box::new(status(&binding))));
        let mut service = RadioService::new(controller, provider).unwrap();

        let error = service
            .step_with_pre_delivery(timestamp(), |_controller, _provider, output| {
                if output.is_empty() {
                    return Ok(());
                }
                assert_eq!(output.len(), 1);
                Err(RadioError::new(
                    RadioErrorCode::Storage,
                    true,
                    "simulated Hub commit failure",
                ))
            })
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Storage);
        let (controller, provider) = service.into_parts();
        assert_eq!(provider.acknowledged, [id("delivery-status")]);
        assert!(provider.presented.is_empty());
        assert_eq!(controller.core().pending_outbound().count(), 1);
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: every publication batch
    // refreshes current descriptive context after durable admission.
    #[test]
    fn pre_delivery_refreshes_pending_history_and_live_immediate_batches() {
        for (source, expected_batches) in [("pending", 1), ("history", 3), ("live", 4)] {
            let root = TestRoot::new();
            let binding = binding();
            let mut core = RadioCore::new(binding.clone());
            core.set_enforcement_healthy(false);
            let mut controller = RadioController::create(
                core,
                RadioStateStore::open(root.path().join("state")).unwrap(),
                EncryptedSpool::open(
                    root.path().join("spool"),
                    &MemoryKeyStore(Mutex::new(None)),
                    true,
                )
                .unwrap(),
                root.path().join("staging"),
                NoopDriver,
            )
            .unwrap();
            let message = message(&binding, "unhealthy-enforcement", timestamp().as_str());
            let attachment = attachment_intent(&binding, b"bounded bytes");
            let mut provider = FakeProvider {
                prepared_presentations: Some(VecDeque::new()),
                ..FakeProvider::default()
            };
            match source {
                "pending" => {
                    assert_eq!(controller.ingest(message, timestamp()).unwrap().1.len(), 1);
                    let (_, pending, acquire) = controller
                        .persist_attachment_intent(attachment, timestamp())
                        .unwrap();
                    assert_eq!(pending.len(), 1);
                    assert!(!acquire);
                }
                "history" => provider
                    .reconciliations
                    .push_back(ProviderReconciliation::Complete {
                        items: vec![
                            ProviderHistoryItem::Delivery(Box::new(message)),
                            ProviderHistoryItem::AttachmentIntent(Box::new(attachment)),
                        ],
                        watermark: None,
                    }),
                "live" => provider.polls.extend([
                    ProviderPoll::Delivery(Box::new(message)),
                    ProviderPoll::AttachmentIntent(Box::new(attachment)),
                ]),
                _ => unreachable!(),
            }
            let mut service = RadioService::new(controller, provider).unwrap();
            if source == "live" {
                for _ in 0..2 {
                    assert_eq!(
                        service
                            .step_with_pre_delivery(timestamp(), prepare_presentations)
                            .unwrap(),
                        RadioServiceStep::Activity { presentations: 1 },
                    );
                }
            } else {
                assert_eq!(
                    service
                        .recover_with_pre_delivery(timestamp(), prepare_presentations)
                        .unwrap(),
                    2,
                );
            }
            let (controller, provider) = service.into_parts();
            assert_eq!(provider.presented.len(), 2);
            assert_eq!(
                provider
                    .events
                    .iter()
                    .filter(|event| **event == "prepare")
                    .count(),
                expected_batches
            );
            assert!(provider.prepared_presentations.unwrap().is_empty());
            assert!(!provider.events.contains(&"acquire"));
            assert_eq!(controller.core().pending_outbound().count(), 0);
            assert!(controller.core().queued_job_ids().next().is_none());
        }
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: failed pre-dispatch
    // acquisition publishes its current bound rejection through the same hook.
    #[test]
    fn pre_delivery_refreshes_attachment_rejection_after_live_or_recovered_intent() {
        for recovering in [false, true] {
            let root = TestRoot::new();
            let binding = binding();
            let mut controller = RadioController::create(
                RadioCore::new(binding.clone()),
                RadioStateStore::open(root.path().join("state")).unwrap(),
                EncryptedSpool::open(
                    root.path().join("spool"),
                    &MemoryKeyStore(Mutex::new(None)),
                    true,
                )
                .unwrap(),
                root.path().join("staging"),
                AttachmentDriver,
            )
            .unwrap();
            let intent = attachment_intent(&binding, b"bounded bytes");
            let mut provider = FakeProvider {
                attachment_error: Some(RadioError::new(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "provider rejected attachment acquisition",
                )),
                prepared_presentations: Some(VecDeque::new()),
                ..FakeProvider::default()
            };
            if recovering {
                assert!(
                    controller
                        .persist_attachment_intent(intent, timestamp())
                        .unwrap()
                        .2
                );
                provider.events.push("acknowledge");
            } else {
                provider
                    .polls
                    .push_back(ProviderPoll::AttachmentIntent(Box::new(intent)));
            }
            let mut service = RadioService::new(controller, provider).unwrap();
            let mut saw_rejection = false;
            let mut before_delivery =
                |controller: &RadioController<AttachmentDriver>,
                 provider: &mut FakeProvider,
                 outbound: &[ProviderOutboundEnvelope]| {
                    for envelope in outbound {
                        assert!(matches!(
                            envelope.presentation,
                            crate::OutboundPresentation::Rejection { .. }
                        ));
                        assert_eq!(envelope.job_id, id("job-attachment"));
                        assert!(envelope.command_id.is_none());
                        saw_rejection = true;
                    }
                    prepare_presentations(controller, provider, outbound)
                };
            if recovering {
                assert_eq!(
                    service
                        .recover_with_pre_delivery(timestamp(), &mut before_delivery)
                        .unwrap(),
                    1
                );
            } else {
                assert_eq!(
                    service
                        .step_with_pre_delivery(timestamp(), &mut before_delivery)
                        .unwrap(),
                    RadioServiceStep::Activity { presentations: 1 },
                );
            }
            assert!(saw_rejection);
            let (controller, provider) = service.into_parts();
            assert_eq!(provider.presented.len(), 1);
            assert!(provider.prepared_presentations.unwrap().is_empty());
            assert_eq!(
                controller.core().job(&id("job-attachment")).unwrap().state,
                JobState::Failed
            );
            assert_eq!(controller.core().pending_outbound().count(), 0);
        }
    }

    #[test]
    fn permanently_rejected_provider_input_is_acked_without_stopping_service() {
        let root = TestRoot::new();
        let binding = binding();
        let state = RadioStateStore::open(root.path().join("state")).unwrap();
        let spool = EncryptedSpool::open(
            root.path().join("spool"),
            &MemoryKeyStore(Mutex::new(None)),
            true,
        )
        .unwrap();
        let controller = RadioController::create(
            RadioCore::new(binding),
            state,
            spool,
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        let mut provider = FakeProvider::default();
        provider
            .polls
            .push_back(ProviderPoll::PermanentlyRejected(id("delivery-malformed")));
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(service.step(timestamp()).unwrap(), RadioServiceStep::Idle);
        assert_eq!(service.step(timestamp()).unwrap(), RadioServiceStep::Idle);
        let (_, provider) = service.into_parts();
        assert_eq!(provider.acknowledged, [id("delivery-malformed")]);
        assert!(provider.presented.is_empty());
    }

    #[test]
    fn attachment_intent_is_acked_before_bytes_and_dispatches_only_after_staging() {
        let root = TestRoot::new();
        let binding = binding();
        let bytes = b"bounded attachment bytes".to_vec();
        let state = RadioStateStore::open(root.path().join("state")).unwrap();
        let spool = EncryptedSpool::open(
            root.path().join("spool"),
            &MemoryKeyStore(Mutex::new(None)),
            true,
        )
        .unwrap();
        let controller = RadioController::create(
            RadioCore::new(binding.clone()),
            state,
            spool,
            root.path().join("staging"),
            AttachmentDriver,
        )
        .unwrap();
        let mut provider = FakeProvider {
            attachment_bytes: Some(bytes.clone()),
            ..FakeProvider::default()
        };
        provider
            .polls
            .push_back(ProviderPoll::AttachmentIntent(Box::new(attachment_intent(
                &binding, &bytes,
            ))));
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(
            service
                .step_with_pre_delivery(timestamp(), prepare_presentations)
                .unwrap(),
            RadioServiceStep::Activity { presentations: 1 }
        );
        let (controller, provider) = service.into_parts();
        let acknowledged = provider
            .events
            .iter()
            .position(|event| *event == "acknowledge")
            .unwrap();
        let acquired = provider
            .events
            .iter()
            .position(|event| *event == "acquire")
            .unwrap();
        assert!(acknowledged < acquired);
        assert_eq!(provider.acknowledged, [id("delivery-attachment")]);
        assert_eq!(
            controller.core().job(&id("job-attachment")).unwrap().state,
            JobState::Running
        );
    }

    #[test]
    fn attachment_acquisition_resumes_after_acknowledged_intent_restart() {
        let root = TestRoot::new();
        let binding = binding();
        let bytes = b"restart-safe attachment bytes".to_vec();
        let key_store = MemoryKeyStore(Mutex::new(None));
        let state_root = root.path().join("state");
        let spool_root = root.path().join("spool");
        let staging_root = root.path().join("staging");
        let state = RadioStateStore::open(&state_root).unwrap();
        let spool = EncryptedSpool::open(&spool_root, &key_store, true).unwrap();
        let mut controller = RadioController::create(
            RadioCore::new(binding.clone()),
            state,
            spool,
            &staging_root,
            AttachmentDriver,
        )
        .unwrap();

        let (_, pending, acquire) = controller
            .persist_attachment_intent(attachment_intent(&binding, &bytes), timestamp())
            .unwrap();
        assert!(acquire);
        assert!(pending.is_empty());
        assert_eq!(
            controller.core().job(&id("job-attachment")).unwrap().state,
            JobState::AttachmentPending
        );
        drop(controller);

        let state = RadioStateStore::open(&state_root).unwrap();
        let spool = EncryptedSpool::open(&spool_root, &key_store, false).unwrap();
        let controller =
            RadioController::restore(state, spool, &staging_root, AttachmentDriver).unwrap();
        let mut provider = FakeProvider {
            attachment_bytes: Some(bytes),
            ..FakeProvider::default()
        };
        // The provider acknowledgement happened before the simulated process
        // loss, so recovery must not require a redelivery to acquire bytes.
        provider.events.push("acknowledge");
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(
            service
                .recover_with_pre_delivery(timestamp(), prepare_presentations)
                .unwrap(),
            0
        );
        assert_eq!(
            service
                .provider
                .events
                .iter()
                .filter(|event| **event == "prepare")
                .count(),
            2
        );
        assert_eq!(
            service
                .step_with_pre_delivery(timestamp(), prepare_presentations)
                .unwrap(),
            RadioServiceStep::Activity { presentations: 1 }
        );
        let (controller, provider) = service.into_parts();
        assert_eq!(
            controller.core().job(&id("job-attachment")).unwrap().state,
            JobState::Running
        );
        assert!(provider.events.contains(&"acquire"));
        assert!(provider.acknowledged.is_empty());
    }

    #[test]
    fn reconnect_history_is_persisted_in_order_without_socket_acknowledgements() {
        let root = TestRoot::new();
        let binding = binding();
        let state = RadioStateStore::open(root.path().join("state")).unwrap();
        let spool = EncryptedSpool::open(
            root.path().join("spool"),
            &MemoryKeyStore(Mutex::new(None)),
            true,
        )
        .unwrap();
        let controller = RadioController::create(
            RadioCore::new(binding.clone()),
            state,
            spool,
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        let final_watermark = ProviderWatermark::new(
            id("message-2"),
            RadioTimestamp::new("2026-08-23T18:00:02Z").unwrap(),
        );
        let mut provider = FakeProvider::default();
        provider
            .reconciliations
            .push_back(ProviderReconciliation::Complete {
                items: vec![
                    ProviderHistoryItem::Delivery(Box::new(message(
                        &binding,
                        "1",
                        "2026-08-23T18:00:01Z",
                    ))),
                    ProviderHistoryItem::Delivery(Box::new(message(
                        &binding,
                        "2",
                        "2026-08-23T18:00:02Z",
                    ))),
                ],
                watermark: Some(final_watermark.clone()),
            });
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(service.recover(timestamp()).unwrap(), 0);
        let (controller, provider) = service.into_parts();
        assert_eq!(
            controller
                .core()
                .queued_job_ids()
                .cloned()
                .collect::<Vec<_>>(),
            [id("job-1"), id("job-2")]
        );
        assert_eq!(
            controller.core().history_watermark(),
            Some(&final_watermark)
        );
        assert!(!controller.core().reconciliation_gap());
        assert!(provider.acknowledged.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn long_slack_history_resumes_from_disk_while_newer_live_input_waits() {
        use serde_json::json;
        struct QuestionDriver;
        impl CodexDriverPort for QuestionDriver {
            fn request_user_input_qualified(&self) -> bool {
                true
            }
            fn route_binding(&self) -> &DriverRouteBinding {
                driver_route()
            }
            fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
                Ok(None)
            }
            fn dispatch(
                &mut self,
                envelope: DriverCommandEnvelope,
            ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
                let command = envelope.command_id.clone();
                if let DriverCommand::ResolveRequestUserInput {
                    target,
                    request_ref,
                    answers,
                } = &envelope.command
                {
                    assert_eq!(request_ref.as_str(), "open-question-number-8");
                    assert_eq!(answers[0].values[0].as_str(), "Second option");
                    return Ok(vec![
                        DriverEventEnvelope::new_thread(
                            command,
                            0,
                            driver_route(),
                            OpaqueRef::new("codex-thread-attachment-test").unwrap(),
                            1,
                            DriverEvent::ServerRequestResult {
                                target: target.clone(),
                                request_ref: request_ref.clone(),
                                state: crate::DriverServerRequestState::Applied,
                            },
                            timestamp(),
                        )
                        .unwrap(),
                    ]);
                }
                if let DriverCommand::SteerTurn { target, .. } = &envelope.command {
                    return Ok(vec![
                        DriverEventEnvelope::new_thread(
                            command,
                            0,
                            driver_route(),
                            envelope.binding.thread_ref().unwrap().clone(),
                            target.turn_generation,
                            DriverEvent::ControlResult {
                                target: target.clone(),
                                state: crate::DriverControlState::Applied,
                            },
                            timestamp(),
                        )
                        .unwrap(),
                    ]);
                }
                let mut events = AttachmentDriver.dispatch(envelope)?;
                for n in 1..=9 {
                    let target =
                        TurnTarget::new(OpaqueRef::new("codex-turn-attachment-test").unwrap(), 1)
                            .unwrap();
                    let request_ref = OpaqueRef::new(format!("open-question-number-{n}")).unwrap();
                    let questions = vec![crate::InteractiveQuestion {
                        question_id: id("choice"),
                        text: BoundedText::new(format!("Choose an answer for {n}")).unwrap(),
                        response_mode: crate::QuestionResponseMode::SingleChoice,
                        options: vec![
                            BoundedText::new("First option").unwrap(),
                            BoundedText::new("Second option").unwrap(),
                        ],
                        choice_details: None,
                    }];
                    events.push(
                        DriverEventEnvelope::new_thread(
                            command.clone(),
                            n,
                            driver_route(),
                            OpaqueRef::new("codex-thread-attachment-test").unwrap(),
                            1,
                            DriverEvent::AsyncQuestion {
                                target,
                                request_ref,
                                questions,
                            },
                            timestamp(),
                        )
                        .unwrap(),
                    );
                }
                Ok(events)
            }
        }

        // A second process owns the first three pages. The parent reopens only durable state.
        const FIRST_PHASE_ROOT: &str = "SPACESUIT_RADIO_TEST_FIRST_PHASE_ROOT";
        let child_root = std::env::var_os(FIRST_PHASE_ROOT).map(PathBuf::from);
        let owned = child_root.is_none().then(TestRoot::new);
        let root = child_root
            .as_deref()
            .or_else(|| owned.as_ref().map(TestRoot::path))
            .unwrap();
        let key = MemoryKeyStore(Mutex::new(Some(vec![0x52; 32])));
        let state = || RadioStateStore::open(root.join("state")).unwrap();
        let spool = |create| EncryptedSpool::open(root.join("spool"), &key, create).unwrap();
        let stamp = |i: usize| format!("1700000000.{i:06}");
        let cutoff = |n| crate::slack_transport::slack_timestamp(&id(&stamp(n))).unwrap();
        let mut binding = binding();
        binding.owner_user_id = id("U123");
        binding.conversation_id = id("C123");
        binding.provider_thread_id = id(&stamp(1));
        let page = |page: usize| {
            let mut messages = vec![
                json!({"type":"message","ts":stamp(1),"user":"UBOT","bot_id":"B123","text":"root"}),
            ];
            for i in 0..200 {
                let n = 2 + 199 * page + i;
                let owner = n > 2 && (n - 2).is_multiple_of(199);
                messages.push(json!({"type":"message","ts":stamp(n),"thread_ts":stamp(1),
                    "user": if owner { "U123" } else { "U999" }, "text":format!("reply {n}")}));
            }
            (
                "conversations.replies",
                json!({"ok":true,"messages":messages,"has_more": page < 6,
                "response_metadata":{"next_cursor": if page < 6 { "continue" } else { "" }}}),
            )
        };
        if child_root.is_some() {
            let (mut connection, first_reads) =
                crate::slack_transport::project_setup_test_connection(
                    (0..3)
                        .map(page)
                        .chain([("conversations.replies", json!({"test_http_429": 3}))])
                        .collect(),
                );
            connection.use_reply_quota(root).unwrap();
            let mut controller = RadioController::create(
                RadioCore::new(binding.clone()),
                state(),
                spool(true),
                root.join("staging"),
                QuestionDriver,
            )
            .unwrap();
            controller
                .advance_history_watermark(ProviderWatermark::new(id(&stamp(2)), cutoff(2)))
                .unwrap();
            let mut provider = FakeProvider {
                slack_history: Some((connection, Default::default())),
                ..Default::default()
            };
            provider.polls.push_back(ProviderPoll::Idle);
            let live = message(&binding, "live", timestamp().as_str());
            provider
                .polls
                .push_back(ProviderPoll::Delivery(Box::new(live.clone())));
            provider
                .polls
                .push_back(ProviderPoll::Delivery(Box::new(live)));
            let mut service = RadioService::new(controller, provider).unwrap();
            service
                .begin_recovery_with_pre_delivery(cutoff(1395), |_, _, _| Ok(()))
                .unwrap();
            assert_eq!(
                service
                    .controller
                    .core()
                    .history_watermark()
                    .unwrap()
                    .message_id,
                id(&stamp(2))
            );
            service.step(timestamp()).unwrap();
            service.step(timestamp()).unwrap();
            service.step(timestamp()).unwrap();
            assert_eq!(service.provider.acknowledged.len(), 2);
            assert_eq!(
                service
                    .controller
                    .core()
                    .history_watermark()
                    .unwrap()
                    .message_id,
                id(&stamp(599))
            );
            assert_eq!(
                service
                    .controller
                    .core()
                    .job(&id("job-live"))
                    .unwrap()
                    .state,
                JobState::Authorized
            );
            assert_eq!(
                service
                    .controller
                    .core()
                    .pending_owner_interactions(&timestamp())
                    .count(),
                9
            );
            let before_429 = jiff::Timestamp::now().as_millisecond();
            service.step(timestamp()).unwrap();
            assert!(matches!(
                service.history_retry,
                Some((_, RadioErrorCode::ProviderRateLimit))
            ));
            std::fs::write(root.join("before-429"), before_429.to_string()).unwrap();
            drop(service);
            let first = first_reads.join().unwrap();
            assert_eq!(first.len(), 4);
            assert!(first.iter().all(|r| r["latest"] == stamp(1395)));
            assert_eq!(first.last().unwrap()["oldest"], stamp(599));
            return;
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "service::tests::long_slack_history_resumes_from_disk_while_newer_live_input_waits",
                "--nocapture",
            ])
            .env(FIRST_PHASE_ROOT, root)
            .output()
            .unwrap();
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        let controller =
            RadioController::restore(state(), spool(false), root.join("staging"), QuestionDriver)
                .unwrap();
        // The second outage has a later cutoff. Do not widen the unfinished interval.
        let tail = (
            "conversations.replies",
            json!({"ok":true,"messages":[
                {"ts":stamp(1395), "thread_ts":stamp(1), "user":"U123", "text":"reply 1395","type":"message"},
                {"ts":stamp(1396), "thread_ts":stamp(1), "user":"U999", "text":"later","type":"message"}
            ]}),
        );
        let (mut connection, rest_reads) = crate::slack_transport::project_setup_test_connection(
            (3..7).map(page).chain([tail]).collect(),
        );
        connection.use_reply_quota(root).unwrap();
        let mut sibling = binding.provider_route();
        sibling.provider_thread_id = id(&stamp(2));
        let blocked = connection.reconcile_history_page(
            &sibling,
            None,
            timestamp(),
            &cutoff(1396),
            None,
            &mut Default::default(),
        );
        assert!(matches!(blocked, Err(e) if e.code == RadioErrorCode::ProviderRateLimit));
        let (mut independent, independent_reads) =
            crate::slack_transport::project_setup_test_connection(vec![(
                "conversations.replies",
                json!({
                    "ok":true,"messages":[{"ts":stamp(2),"type":"message","user":"UBOT","bot_id":"B123","text":"root"}]
                }),
            )]);
        // A different workspace retains its own reply budget.
        independent.transport_for_test_quota(root, "T456", "A123");
        independent
            .reconcile_history_page(
                &sibling,
                None,
                timestamp(),
                &cutoff(1396),
                None,
                &mut Default::default(),
            )
            .unwrap();
        assert_eq!(independent_reads.join().unwrap().len(), 1);
        let provider = FakeProvider {
            slack_history: Some((connection, Default::default())),
            ..Default::default()
        };
        let mut service = RadioService::new(controller, provider).unwrap();
        service
            .begin_recovery_with_pre_delivery(cutoff(1396), |_, _, _| Ok(()))
            .unwrap();
        let open: Vec<_> = service
            .controller
            .core()
            .pending_owner_interactions(&timestamp())
            .collect();
        assert_eq!(open.len(), 9);
        let eighth = open
            .iter()
            .find(|q| q.request_ref.as_str() == "open-question-number-8")
            .unwrap();
        let permit = service
            .controller
            .issue_question_submission(&eighth.correlation, &eighth.request_ref, &timestamp())
            .unwrap();
        let answer = ProviderInboundEnvelope::new(
            id("job-answer-eight"),
            id("delivery-answer-eight"),
            id("message-answer-eight"),
            id("correlation-answer-eight"),
            timestamp(),
            timestamp(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::RequestUserInputResponse {
                interaction_correlation_ref: permit,
                answers: vec![crate::contract::QuestionAnswer {
                    question_id: id("choice"),
                    values: vec![BoundedText::new("Second option").unwrap()],
                }],
            },
            Digest::of_text("answer-eight"),
        )
        .unwrap();
        service
            .provider
            .polls
            .push_back(ProviderPoll::Delivery(Box::new(answer)));
        service.step(timestamp()).unwrap();
        assert!(service.catching_up);
        assert_eq!(
            service
                .controller
                .core()
                .job(&id("job-answer-eight"))
                .unwrap()
                .state,
            JobState::Succeeded
        );
        assert!(matches!(
            service.history_retry,
            Some((_, RadioErrorCode::ProviderRateLimit))
        ));
        let before: i64 = std::fs::read_to_string(root.join("before-429"))
            .unwrap()
            .parse()
            .unwrap();
        while service.catching_up {
            service.step(timestamp()).unwrap();
            if service
                .controller
                .core()
                .history_watermark()
                .unwrap()
                .message_id
                != id(&stamp(599))
            {
                assert!(jiff::Timestamp::now().as_millisecond() >= before + 3000);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let rest = rest_reads.join().unwrap();
        assert_eq!(rest.len(), 5);
        assert!(rest[..4].iter().all(|r| r["latest"] == stamp(1395)));
        assert_eq!(rest[4]["oldest"], stamp(1395));
        assert_eq!(rest[4]["latest"], stamp(1396));
        assert_eq!(rest[0]["oldest"], stamp(599));
        assert!(rest[0].get("cursor").is_none());
        let ninth = OpaqueRef::new("open-question-number-9").unwrap();
        let after_expiry = RadioTimestamp::new("2026-08-25T18:00:00Z").unwrap();
        let open: Vec<_> = service
            .controller
            .core()
            .pending_owner_interactions(&after_expiry)
            .collect();
        assert_eq!(open.len(), 8);
        let locator = &open
            .iter()
            .find(|q| q.request_ref == ninth)
            .unwrap()
            .correlation;
        let permit = service
            .controller
            .issue_question_submission(locator, &ninth, &after_expiry)
            .unwrap();
        assert_ne!(permit, *locator);
        let core = service.controller.core();
        assert_eq!(
            core.history_watermark().unwrap().message_id,
            id(&stamp(1396))
        );
        assert!(!core.reconciliation_gap());
        let mut expected = (1..=7).map(|i| stamp(2 + i * 199)).collect::<Vec<_>>();
        expected.push("message-live".into());
        let mut submissions: Vec<_> = core
            .jobs_for_test()
            .filter(|job| {
                expected
                    .iter()
                    .any(|message| message == job.message_id.as_str())
            })
            .collect();
        submissions.sort_by_key(|job| job.driver_sequence.unwrap());
        assert_eq!(
            submissions
                .iter()
                .map(|job| job.message_id.as_str())
                .collect::<Vec<_>>(),
            expected
        );
        assert!(
            submissions[1..]
                .iter()
                .all(|job| job.state == JobState::Succeeded)
        );
    }

    #[test]
    fn unfillable_history_gap_is_durable_and_closes_workload_dispatch() {
        let root = TestRoot::new();
        let binding = binding();
        let state = RadioStateStore::open(root.path().join("state")).unwrap();
        let spool = EncryptedSpool::open(
            root.path().join("spool"),
            &MemoryKeyStore(Mutex::new(None)),
            true,
        )
        .unwrap();
        let controller = RadioController::create(
            RadioCore::new(binding.clone()),
            state,
            spool,
            root.path().join("staging"),
            NoopDriver,
        )
        .unwrap();
        let mut provider = FakeProvider::default();
        provider
            .reconciliations
            .push_back(ProviderReconciliation::Gap);
        provider
            .polls
            .push_back(ProviderPoll::Delivery(Box::new(message(
                &binding,
                "after-gap",
                "2026-08-23T18:00:03Z",
            ))));
        let mut service = RadioService::new(controller, provider).unwrap();

        assert_eq!(service.recover(timestamp()).unwrap(), 0);
        assert!(!service.controller.core().workload_admission_open());
        assert_eq!(
            service.step(timestamp()).unwrap(),
            RadioServiceStep::Activity { presentations: 1 }
        );
        let (controller, _) = service.into_parts();
        assert!(controller.core().reconciliation_gap());
        assert!(controller.core().queued_job_ids().next().is_none());
        assert_eq!(
            controller.core().job(&id("job-after-gap")).unwrap().state,
            JobState::Failed
        );
    }
    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003: a failed earlier post cannot be overtaken.
    #[test]
    fn conversation_delivery_retries_older_messages_before_new_output() {
        struct MessageDriver(Vec<crate::DriverConversationMessage>);
        impl CodexDriverPort for MessageDriver {
            fn request_user_input_qualified(&self) -> bool {
                false
            }
            fn route_binding(&self) -> &DriverRouteBinding {
                driver_route()
            }
            fn dispatch(
                &mut self,
                envelope: DriverCommandEnvelope,
            ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
                NoopDriver.dispatch(envelope)
            }
            fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
                Ok(None)
            }
            fn take_conversation_messages(&mut self) -> Vec<crate::DriverConversationMessage> {
                std::mem::take(&mut self.0)
            }
        }
        let root = TestRoot::new();
        let mut binding = binding();
        let thread = OpaqueRef::new("native-conversation-thread").unwrap();
        binding.codex_thread_ref = Some(thread.clone());
        let message = |index| crate::DriverConversationMessage {
            thread_ref: thread.clone(),
            turn_ref: OpaqueRef::new("native-conversation-turn").unwrap(),
            item_ref: OpaqueRef::new(format!("native-conversation-item-{index}")).unwrap(),
            part_index: 0,
            role: crate::ConversationRole::Assistant,
            final_response: false,
            text: BoundedText::new(format!("message {index}")).unwrap(),
            client_message_id: None,
        };
        let keys = MemoryKeyStore(Mutex::new(None));
        let controller = RadioController::create(
            RadioCore::new(binding),
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, true).unwrap(),
            root.path().join("staging"),
            MessageDriver(vec![message(1), message(2)]),
        )
        .unwrap();
        let provider = FakeProvider {
            presentation_error: Some(RadioError::new(
                RadioErrorCode::ProviderUnavailable,
                true,
                "test provider unavailable",
            )),
            ..FakeProvider::default()
        };
        let mut service = RadioService::new(controller, provider).unwrap();
        assert!(service.step(timestamp()).unwrap_err().retryable);
        let older = service
            .controller
            .recover_pending_outbound(&timestamp())
            .unwrap();
        assert_eq!(older.len(), 2);
        service.controller.set_show_slack_progress(false);
        let mut prompt = message(3);
        prompt.role = crate::ConversationRole::User;
        let hidden = message(4);
        let mut hidden_tail = hidden.clone();
        hidden_tail.part_index = 1;
        let mut answer = message(5);
        answer.text = BoundedText::new("Ω".repeat(crate::contract::MAX_TEXT_CHARACTERS)).unwrap();
        let mut answer_tail = answer.clone();
        answer_tail.part_index = 1;
        answer_tail.final_response = true;
        answer_tail.text = BoundedText::new("final tail").unwrap();
        service.controller.driver_mut().0 = vec![
            prompt,
            hidden.clone(),
            hidden_tail.clone(),
            hidden.clone(),
            hidden_tail.clone(),
            answer.clone(),
            answer_tail,
        ];
        service
            .step_with_pre_delivery(timestamp(), |_, _, output| {
                let messages: Vec<_> = output
                    .iter()
                    .filter_map(|envelope| match &envelope.presentation {
                        crate::OutboundPresentation::ConversationMessage { text, .. } => {
                            Some((text.as_str(), envelope.notification_hint))
                        }
                        _ => None,
                    })
                    .collect();
                use crate::NotificationHint::{None as Quiet, Normal};
                assert_eq!(
                    messages,
                    [
                        ("message 1", Quiet),
                        ("message 2", Quiet),
                        ("message 3", Quiet),
                        (answer.text.as_str(), Quiet),
                        ("final tail", Normal),
                    ]
                );
                Ok(())
            })
            .unwrap();
        assert_eq!(service.provider.presented.len(), 5);
        assert_eq!(service.provider.presented[0], older[0].presentation_id);
        assert_eq!(service.provider.presented[1], older[1].presentation_id);
        assert_eq!(service.controller.core().pending_outbound().count(), 0);
        drop(service);

        // Reconnect with progress enabled. An old skipped item stays checked
        // for integrity, and only newly observed commentary reaches Slack.
        let controller = RadioController::restore(
            RadioStateStore::open(root.path().join("state")).unwrap(),
            EncryptedSpool::open(root.path().join("spool"), &keys, false).unwrap(),
            root.path().join("staging"),
            MessageDriver(vec![hidden.clone(), hidden_tail, message(6)]),
        )
        .unwrap();
        let mut service = RadioService::new(controller, FakeProvider::default()).unwrap();
        service
            .step_with_pre_delivery(timestamp(), |_, _, output| {
                assert!(matches!(output, [crate::ProviderOutboundEnvelope {
                presentation: crate::OutboundPresentation::ConversationMessage { text, .. }, ..
            }] if text.as_str() == "message 6"));
                Ok(())
            })
            .unwrap();
        let mut altered = hidden;
        altered.text = BoundedText::new("changed after completion").unwrap();
        service.controller.driver_mut().0.push(altered);
        assert_eq!(
            service.step(timestamp()).unwrap_err().code,
            RadioErrorCode::Integrity
        );
    }
}
