use crate::{
    AcquiredAttachment, ActionSource, AttachmentAcquisition, CodexDriverPort,
    ProviderAttachmentIntent, ProviderDeliveryReceipt, ProviderInboundEnvelope,
    ProviderOutboundEnvelope, ProviderWatermark, RadioBinding, RadioController, RadioError,
    RadioErrorCode, RadioId, RadioTimestamp, ResultArtifactSource, SlackConnection, SlackReceive,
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
    Complete {
        items: Vec<ProviderHistoryItem>,
        watermark: Option<ProviderWatermark>,
    },
    Gap,
}

/// The narrow provider boundary used by the production Radio loop.
pub trait RadioProviderPort {
    fn reconcile(
        &mut self,
        _binding: &RadioBinding,
        watermark: Option<&ProviderWatermark>,
        _observed_at: RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        Ok(ProviderReconciliation::Complete {
            items: Vec::new(),
            watermark: watermark.cloned(),
        })
    }

    fn poll(
        &mut self,
        binding: &RadioBinding,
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

impl RadioProviderPort for SlackConnection {
    fn reconcile(
        &mut self,
        binding: &RadioBinding,
        watermark: Option<&ProviderWatermark>,
        observed_at: RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        SlackConnection::reconcile(self, binding, watermark, observed_at)
    }

    fn poll(
        &mut self,
        binding: &RadioBinding,
        observed_at: RadioTimestamp,
    ) -> Result<ProviderPoll, RadioError> {
        match self.receive(binding, observed_at)? {
            SlackReceive::Delivery(envelope) => Ok(ProviderPoll::Delivery(envelope)),
            SlackReceive::AttachmentIntent(intent) => Ok(ProviderPoll::AttachmentIntent(intent)),
            SlackReceive::PermanentlyRejected(delivery_id) => {
                Ok(ProviderPoll::PermanentlyRejected(delivery_id))
            }
            SlackReceive::Idle => Ok(ProviderPoll::Idle),
            SlackReceive::Disconnect => Ok(ProviderPoll::Disconnected),
        }
    }

    fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        SlackConnection::acknowledge(self, delivery_id)
    }

    fn acquire_attachments(
        &mut self,
        acquisition: &AttachmentAcquisition,
    ) -> Result<Vec<AcquiredAttachment>, RadioError> {
        SlackConnection::acquire_attachments(self, acquisition)
    }

    fn present(
        &mut self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
    ) -> Result<ProviderDeliveryReceipt, RadioError> {
        SlackConnection::present(self, envelope, artifacts, observed_at)
    }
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
}

impl<D: CodexDriverPort, P: RadioProviderPort> RadioService<D, P> {
    #[must_use]
    pub const fn new(controller: RadioController<D>, provider: P) -> Self {
        Self {
            controller,
            provider,
        }
    }

    /// Re-post only the durable undelivered outbox after connecting.
    pub fn recover(&mut self, observed_at: RadioTimestamp) -> Result<usize, RadioError> {
        self.controller.reconcile_ingress(&observed_at)?;
        self.controller.recover_uncertain_forks(&observed_at)?;
        let pending = self.controller.recover_pending_outbound(&observed_at)?;
        let mut presentations = self.deliver(pending, &observed_at)?;
        for acquisition in self
            .controller
            .recover_attachment_acquisitions(&observed_at)?
        {
            presentations += self.acquire_one(acquisition, &observed_at)?;
        }
        if self.controller.core().reconciliation_gap() {
            return Ok(presentations);
        }
        let binding = self.controller.core().binding().clone();
        let watermark = self.controller.core().history_watermark().cloned();
        match self
            .provider
            .reconcile(&binding, watermark.as_ref(), observed_at.clone())?
        {
            ProviderReconciliation::Gap => {
                self.controller.record_history_gap(observed_at)?;
            }
            ProviderReconciliation::Complete { items, watermark } => {
                for item in items {
                    match item {
                        ProviderHistoryItem::Delivery(envelope) => {
                            let job_id = envelope.job_id.clone();
                            let (_, immediate) =
                                self.controller.ingest(*envelope, observed_at.clone())?;
                            self.controller.release_ingress(&job_id)?;
                            presentations += self.deliver(immediate, &observed_at)?;
                        }
                        ProviderHistoryItem::AttachmentIntent(intent) => {
                            let job_id = intent.job_id.clone();
                            let (_, immediate, acquire) = self
                                .controller
                                .persist_attachment_intent(*intent, observed_at.clone())?;
                            presentations += self.deliver(immediate, &observed_at)?;
                            if acquire
                                && let Some(acquisition) = self
                                    .controller
                                    .attachment_acquisition(&job_id, &observed_at)?
                            {
                                presentations += self.acquire_one(acquisition, &observed_at)?;
                            }
                        }
                    }
                }
                self.controller
                    .complete_history_reconciliation(watermark, observed_at)?;
            }
        }
        Ok(presentations)
    }

    /// Poll Slack once, then drain all currently available app-server events.
    /// The 250 ms provider poll bound keeps terminal results moving even when
    /// no new Slack message arrives.
    pub fn step(&mut self, observed_at: RadioTimestamp) -> Result<RadioServiceStep, RadioError> {
        self.step_with_pre_delivery(observed_at, |_, _| Ok(()))
    }

    pub(crate) fn step_with_pre_delivery<F>(
        &mut self,
        observed_at: RadioTimestamp,
        before_driver_delivery: F,
    ) -> Result<RadioServiceStep, RadioError>
    where
        F: FnOnce(&RadioController<D>, &[ProviderOutboundEnvelope]) -> Result<(), RadioError>,
    {
        let binding = self.controller.core().binding().clone();
        let mut presentations = 0;
        match self.provider.poll(&binding, observed_at.clone())? {
            ProviderPoll::Delivery(envelope) => {
                let job_id = envelope.job_id.clone();
                let watermark = (envelope.action_source
                    != ActionSource::ControllerAuthoredInteraction)
                    .then(|| {
                        ProviderWatermark::new(
                            envelope.message_id.clone(),
                            envelope.provider_timestamp.clone(),
                        )
                    });
                let delivery_id = envelope.delivery_id.clone();
                let (_, immediate) = self.controller.ingest(*envelope, observed_at.clone())?;
                // Controller ingress, authorization state, and immediate
                // outbox are durable before the live Socket acknowledgement.
                self.provider.acknowledge(&delivery_id)?;
                if let Some(watermark) = watermark {
                    self.controller.advance_history_watermark(watermark)?;
                }
                self.controller.release_ingress(&job_id)?;
                presentations += self.deliver(immediate, &observed_at)?;
            }
            ProviderPoll::AttachmentIntent(intent) => {
                let watermark = ProviderWatermark::new(
                    intent.message_id.clone(),
                    intent.provider_timestamp.clone(),
                );
                let delivery_id = intent.delivery_id.clone();
                let job_id = intent.job_id.clone();
                let (_, immediate, acquire) = self
                    .controller
                    .persist_attachment_intent(*intent, observed_at.clone())?;
                // The encrypted intent and pending job are durable before any
                // potentially large HTTPS transfer begins.
                self.provider.acknowledge(&delivery_id)?;
                self.controller.advance_history_watermark(watermark)?;
                presentations += self.deliver(immediate, &observed_at)?;
                if acquire
                    && let Some(acquisition) = self
                        .controller
                        .attachment_acquisition(&job_id, &observed_at)?
                {
                    presentations += self.acquire_one(acquisition, &observed_at)?;
                }
            }
            ProviderPoll::PermanentlyRejected(delivery_id) => {
                self.provider.acknowledge(&delivery_id)?;
            }
            ProviderPoll::Disconnected => return Ok(RadioServiceStep::ProviderDisconnected),
            ProviderPoll::Idle => {}
        }
        let driver_output = self.controller.pump(observed_at.clone())?;
        before_driver_delivery(&self.controller, &driver_output)?;
        presentations += self.deliver(driver_output, &observed_at)?;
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

    pub fn set_controller_enabled(&mut self, enabled: bool) -> Result<(), RadioError> {
        self.controller.set_enabled(enabled)
    }

    pub fn panic_controller(&mut self) -> Result<bool, RadioError> {
        self.controller.panic()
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
        }
        Ok(count)
    }

    fn acquire_one(
        &mut self,
        acquisition: AttachmentAcquisition,
        observed_at: &RadioTimestamp,
    ) -> Result<usize, RadioError> {
        match self.provider.acquire_attachments(&acquisition) {
            Ok(acquired) => {
                let outbound = self.controller.complete_attachment_acquisition(
                    acquisition,
                    acquired,
                    observed_at,
                )?;
                self.deliver(outbound, observed_at)
            }
            Err(error) if error.retryable => Err(error),
            Err(error) => {
                let outbound = self.controller.reject_attachment_acquisition(
                    acquisition,
                    &error,
                    observed_at,
                )?;
                self.deliver(outbound, observed_at)
            }
        }
    }
}

impl<D: CodexDriverPort> RadioService<D, SlackConnection> {
    /// Reopen Slack's rotating Socket Mode URL without rebuilding controller
    /// or driver state.
    pub fn reconnect_provider(&mut self) -> Result<(), RadioError> {
        self.provider.reconnect()
    }
}

#[cfg(test)]
mod tests {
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
        ContentKeyStore, ControllerLease, ControllerRole, DeliveryState, DriverAttachmentInput,
        DriverCommand, DriverCommandEnvelope, DriverEvent, DriverEventEnvelope,
        DriverPreflightRejection, DriverRouteBinding, EncryptedSpool, InboundAction, JobState,
        LocalBindingTarget, MediaClass, OpaqueRef, ProviderAttachmentIntent,
        ProviderAttachmentMetadata, ProviderConversation, ProviderDeliveryReceipt,
        ProviderIdentity, ProviderInboundEnvelope, ProviderOutboundEnvelope, ProviderWatermark,
        RadioBinding, RadioController, RadioCore, RadioError, RadioErrorCode, RadioId,
        RadioStateStore, RadioTimestamp, RemotePrincipal, TurnTarget,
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
        polls: VecDeque<ProviderPoll>,
        reconciliations: VecDeque<ProviderReconciliation>,
        acknowledged: Vec<RadioId>,
        presented: Vec<RadioId>,
        attachment_bytes: Option<Vec<u8>>,
        events: Vec<&'static str>,
    }

    impl RadioProviderPort for FakeProvider {
        fn reconcile(
            &mut self,
            _binding: &RadioBinding,
            watermark: Option<&ProviderWatermark>,
            _observed_at: RadioTimestamp,
        ) -> Result<ProviderReconciliation, RadioError> {
            Ok(self.reconciliations.pop_front().unwrap_or_else(|| {
                ProviderReconciliation::Complete {
                    items: Vec::new(),
                    watermark: watermark.cloned(),
                }
            }))
        }

        fn poll(
            &mut self,
            _binding: &RadioBinding,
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
            ControllerLease::new(ControllerRole::Radio, 1).unwrap(),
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
            ActionSource::LeadingAppMention,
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
        let mut service = RadioService::new(controller, provider);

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
        let mut service = RadioService::new(controller, provider);

        let error = service
            .step_with_pre_delivery(timestamp(), |_controller, output| {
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
        let mut service = RadioService::new(controller, provider);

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
        let mut service = RadioService::new(controller, provider);

        assert_eq!(
            service.step(timestamp()).unwrap(),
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
        let mut service = RadioService::new(controller, provider);

        assert_eq!(service.recover(timestamp()).unwrap(), 0);
        assert_eq!(
            service.step(timestamp()).unwrap(),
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
        let mut service = RadioService::new(controller, provider);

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
        let mut service = RadioService::new(controller, provider);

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
}
