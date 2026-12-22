//! Hub authority, transient native tool contexts and provider-owned lifecycle.
//! Implements WP-022 / TC-CON-RADIO-004 / TC-SEC-RADIO-005.
use super::*;
use crate::EnvironmentSession;
use crate::collaboration_worker::Worker;
use crate::driver::collaboration::{
    AuxiliaryVersion, CatalogRequestKind, InboxInputKind, NativeContextBudget, NativeContextLease,
    NativeInboxInput, NativeObservation, NativeRetirementCheck, NativeSourceStatus,
    NativeTaskObserver, NativeTaskPageRequest, NativeTaskState, NativeToolCompletion,
    NativeToolReadiness,
};
use crate::hub_collaboration_state::{
    CollaborationFiles, CompanionBinding, CompanionSetup, CompanionSetupPhase,
    HubCollaborationState,
};
use spacesuit_collaboration_protocol::{self as protocol, communication as wire};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

const CALL_DEADLINE: Duration = Duration::from_secs(30);
const RESOLUTION_DEADLINE: Duration = Duration::from_secs(5);
const RESTART_LIMIT: usize = 3;

pub(super) struct OwnerMessage {
    pub project: RadioId,
    pub channel: RadioId,
    pub root: RadioId,
    pub message: RadioId,
    pub event_id: RadioId,
    pub delivery_id: RadioId,
    pub expires_at: u64,
}
struct Observer {
    fingerprint: String,
    native: NativeTaskObserver,
}
struct CallContext {
    _lease: Arc<NativeContextLease>,
    source: NativeToolReadiness,
    binding: wire::Binding,
    release: String,
    refresh: u64,
    challenge: wire::Challenge,
    submitted: bool,
}
impl CallContext {
    fn request(
        &self,
        completion: &NativeToolCompletion,
        executable: &str,
        now: u64,
    ) -> Result<wire::Request, RadioError> {
        if self.submitted
            || self.challenge.expires_at <= now
            || completion.exit_code != 0
            || self.source.route != completion.route
            || self.source.thread_ref != completion.thread_ref
            || self.source.target != completion.target
            || self.source.item_ref != completion.item_ref
            || self.source.observation_connection != completion.observation_connection
        {
            return Err(error());
        }
        let request = wire::completed_request(
            executable,
            &completion.command,
            &completion.output,
            &self.challenge,
        )
        .map_err(|_| error())?;
        Ok(request)
    }
}
enum PendingTarget {
    Agent(String),
    Inspect(RadioId),
    Close(RadioId),
}
struct Pending {
    call: wire::WorkerCall,
    target: PendingTarget,
    deadline: Instant,
}
struct Scan {
    entries: Vec<wire::InternalConversation>,
    next_cursor: Option<wire::Cursor>,
    index: usize,
    check: Option<NativeRetirementCheck>,
    binding: wire::Binding,
}
#[derive(Default)]
pub(super) struct Collaboration {
    worker: Option<Worker>,
    release: Option<String>,
    generation: u64,
    starts: VecDeque<Instant>,
    pending: Option<Pending>,
    observers: BTreeMap<RadioId, Observer>,
    contexts: BTreeMap<String, CallContext>,
    context_budget: Arc<NativeContextBudget>,
    scans: BTreeMap<RadioId, Scan>,
    retry: BTreeMap<String, (Instant, u64)>,
    refresh: String,
    next_project: Option<RadioId>,
    next_observer: Option<RadioId>,
    stopping: bool,
    io_deadline: Arc<crate::hub_ssh::SshIoDeadline>,
}
fn error() -> RadioError {
    radio_error(
        RadioErrorCode::Authority,
        false,
        "collaboration authority or transport is unavailable",
    )
}
fn id(value: &str) -> Result<RadioId, RadioError> {
    RadioId::new(value.to_owned())
}
fn now() -> u64 {
    jiff::Timestamp::now().as_second().max(0) as u64
}
fn nonce() -> Result<String, RadioError> {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| error())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}
fn enabled(state: &HubState, project: &RadioId) -> bool {
    state.mode().enabled()
        && !state.mode().panic_locked()
        && state.project(project).is_some()
        && state
            .collaboration()
            .filter(|m| m.supported())
            .and_then(|m| m.projects.get(project))
            .is_some_and(|p| p.configuration.enabled)
}
fn binding(state: &HubState, project: &RadioId) -> Result<wire::Binding, RadioError> {
    if !enabled(state, project) {
        return Err(error());
    }
    let route = state.project(project).ok_or_else(error)?;
    let record = state
        .collaboration()
        .and_then(|m| m.projects.get(project))
        .ok_or_else(error)?;
    let companion = record.binding.as_ref().ok_or_else(error)?;
    if companion.provider_registration_id != route.provider_registration_id
        || companion.conversation_id == route.conversation_id
    {
        return Err(error());
    }
    let provider = state
        .provider(&companion.provider_registration_id)
        .ok_or_else(error)?;
    let result = wire::Binding {
        project_id: project.as_str().into(),
        provider_kind: provider.provider_kind.as_str().into(),
        provider_installation_id: provider.installation_id.as_str().into(),
        tenant_id: provider.tenant_id.as_str().into(),
        space_id: companion.conversation_id.as_str().into(),
        application_id: provider.application_id.as_str().into(),
        credential_ref: provider.credential_ref.as_str().into(),
        configuration_generation: record.generation,
        lobby_id: companion.lobby_id.as_str().into(),
        owner_id: provider.owner_user_id.as_str().into(),
    };
    result.validate().map_err(|_| error())?;
    Ok(result)
}
fn deployed(state: &HubState, environment: &HubEnvironmentRoute) -> bool {
    enabled(state, &environment.project_id)
        && state.environment_ready(&environment.environment_id)
        && state.collaboration().is_some_and(|metadata| {
            metadata
                .environments
                .get(&environment.environment_id)
                .is_some_and(|deployment| {
                    deployment.ready
                        && !deployment.cleanup_pending
                        && deployment.environment_generation == environment.environment_generation
                        && metadata
                            .projects
                            .get(&environment.project_id)
                            .is_some_and(|project| {
                                deployment.configuration_generation == project.generation
                                    && project
                                        .descriptor
                                        .as_ref()
                                        .is_some_and(|d| d.release == deployment.descriptor.release)
                            })
                })
        })
}
fn reference(
    binding: &wire::Binding,
    kind: wire::ReferenceKind,
    object: &str,
    root: Option<&str>,
) -> Result<wire::ProviderRef, RadioError> {
    wire::ReferenceData {
        version: 1,
        provider_kind: binding.provider_kind.clone(),
        tenant_id: binding.tenant_id.clone(),
        space_id: binding.space_id.clone(),
        kind,
        object_id: object.into(),
        root_id: root.map(str::to_owned),
    }
    .reference()
    .map_err(|_| error())
}
impl Collaboration {
    pub(super) fn new(configuration_revision: Arc<AtomicU64>) -> Self {
        Self {
            io_deadline: Arc::new(crate::hub_ssh::SshIoDeadline::new(configuration_revision)),
            ..Self::default()
        }
    }
    pub(super) fn step(
        &mut self,
        runtime: &mut HubRuntime,
        mut live: Option<&mut HubLiveSlack>,
        config: &HubConfig,
        observed_configuration_revision: u64,
    ) -> Result<(), RadioError> {
        self.io_deadline
            .observe_revision(observed_configuration_revision);
        if !self.io_deadline.current() {
            return Ok(());
        }
        if self.stopping {
            self.stop_worker();
            if self.stopping {
                return Ok(());
            }
        }
        let Some(metadata) = runtime.state.collaboration().filter(|m| m.supported()) else {
            self.observers.clear();
            self.contexts.clear();
            self.scans.clear();
            self.stop_worker();
            return Ok(());
        };
        let refresh = protocol::digest(
            &protocol::canonical(
                &metadata
                    .projects
                    .iter()
                    .map(|(id, p)| (id, p.refresh, p.generation, p.configuration.enabled))
                    .collect::<Vec<_>>(),
            )
            .map_err(|_| error())?,
        );
        if self.refresh != refresh {
            self.refresh = refresh;
            self.starts.clear();
            self.retry.clear();
        }
        self.sync_observers(runtime)?;
        if !self.io_deadline.current() {
            return Ok(());
        }
        self.contexts.retain(|_, context| {
            context.challenge.expires_at > now()
                && context_current(&runtime.state, &self.observers, context)
        });
        self.scans.retain(|project, scan| {
            binding(&runtime.state, project).is_ok_and(|b| b == scan.binding)
        });
        let revoked = self.pending.as_ref().is_some_and(|pending| {
            id(&pending.call.binding.project_id)
                .ok()
                .and_then(|project| binding(&runtime.state, &project).ok())
                .is_none_or(|current| current != pending.call.binding)
        });
        if revoked {
            self.pending = None;
            self.stop_worker();
            self.record_worker(runtime, None)?;
        }
        self.cleanup_files(runtime, config)?;
        if !self.io_deadline.current() {
            return Ok(());
        }
        if !runtime
            .state
            .collaboration()
            .is_some_and(|m| m.projects.keys().any(|p| enabled(&runtime.state, p)))
        {
            self.pending = None;
            self.stop_worker();
            self.record_worker(runtime, None)?;
            return Ok(());
        }
        self.poll_native(runtime, config)?;
        if !self.io_deadline.current() {
            return Ok(());
        }
        self.poll_worker(runtime, config)?;
        if !self.io_deadline.current() {
            return Ok(());
        }
        if self.worker.as_ref().is_none_or(|w| !w.busy()) && self.pending.is_none() {
            self.take_owner(runtime, live.as_deref_mut())?;
        }
        if !self.io_deadline.current() {
            return Ok(());
        }
        self.setup_one(runtime, live.as_deref())?;
        if !self.io_deadline.current() {
            return Ok(());
        }
        if runtime.state.collaboration().is_some_and(|m| {
            m.projects
                .keys()
                .any(|p| binding(&runtime.state, p).is_ok())
        }) {
            let _ = self.ensure_worker(runtime, config);
        }
        if self.pending.is_none() {
            self.drive_retirement(runtime)?;
        }
        Ok(())
    }
    pub(super) fn wait_bound(&self) -> Option<Duration> {
        // Session I/O has a cancellable operation deadline. Disabled-idle
        // retains no observation or catalog work.
        if !self.observers.is_empty()
            || self.worker.as_ref().is_some_and(Worker::busy)
            || self.stopping
        {
            Some(Duration::from_millis(20))
        } else {
            self.retry
                .values()
                .map(|(at, _)| at.saturating_duration_since(Instant::now()))
                .min()
        }
    }
    fn due(&self, key: &str) -> bool {
        self.retry
            .get(key)
            .is_none_or(|(at, _)| *at <= Instant::now())
    }
    fn defer(&mut self, key: String, retry_after_ms: Option<u64>) {
        let seconds = self
            .retry
            .get(&key)
            .map_or(1, |(_, seconds)| seconds.saturating_mul(2).min(60));
        let delay =
            Duration::from_secs(seconds).max(Duration::from_millis(retry_after_ms.unwrap_or(0)));
        self.retry.insert(key, (Instant::now() + delay, seconds));
    }
    fn sync_observers(&mut self, runtime: &mut HubRuntime) -> Result<(), RadioError> {
        let metadata = runtime.state.collaboration().ok_or_else(error)?;
        let desired = runtime
            .state
            .environment_routes()
            .filter(|e| deployed(&runtime.state, e))
            .map(|e| {
                let p = metadata.projects.get(&e.project_id).ok_or_else(error)?;
                let deployment = metadata
                    .environments
                    .get(&e.environment_id)
                    .ok_or_else(error)?;
                let fingerprint = protocol::digest(
                    &protocol::canonical(&(e, deployment, p.refresh)).map_err(|_| error())?,
                );
                Ok((
                    e.environment_id.clone(),
                    (e.clone(), fingerprint, deployment.descriptor.command_path()),
                ))
            })
            .collect::<Result<BTreeMap<_, _>, RadioError>>()?;
        self.observers.retain(|id, observer| {
            desired
                .get(id)
                .is_some_and(|(_, fingerprint, _)| fingerprint == &observer.fingerprint)
        });
        let candidate = desired.into_iter().find(|(id, _)| {
            !self.observers.contains_key(id) && self.due(&format!("environment:{id}"))
        });
        if let Some((environment_id, (environment, fingerprint, executable))) = candidate {
            let key = format!("environment:{environment_id}");
            let connection = (|| {
                runtime
                    .ssh_credentials
                    .ensure_complete(&environment.session.credential_ref)?;
                let connection = runtime.ssh_credentials.connect(&environment.session)?;
                let identity = environment_identity(&environment)?;
                let pending = PendingDriverRouteBinding::new(
                    id(&format!(
                        "collaboration:{}",
                        protocol::digest(environment_id.as_str().as_bytes())
                    ))?,
                    environment.project_id.clone(),
                    environment_id.clone(),
                    environment.environment_generation,
                    environment.session.credential_ref.clone(),
                    environment.app_server_instance_id.clone(),
                    environment.app_server_process_generation,
                    environment.plan_fingerprint.clone(),
                    environment.driver_compatibility.digest()?,
                )?;
                let connection = connection.bounded(Arc::clone(&self.io_deadline))?;
                let mut native = NativeTaskObserver::connect_environment_session(
                    (connection.reader, connection.writer),
                    identity,
                    pending,
                    &environment.driver_compatibility,
                    executable,
                    Arc::clone(&self.context_budget),
                    Arc::clone(&self.io_deadline),
                )?;
                native.refresh_skills()?;
                Ok::<_, RadioError>(native)
            })();
            match connection {
                Ok(native) => {
                    self.observers.insert(
                        environment_id,
                        Observer {
                            fingerprint,
                            native,
                        },
                    );
                    self.retry.remove(&key);
                }
                Err(_) => self.defer(key, None),
            }
        }
        Ok(())
    }
    fn poll_native(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
    ) -> Result<(), RadioError> {
        let ids = self.observers.keys().cloned().collect::<Vec<_>>();
        let subscription = ids
            .iter()
            .find(|id| self.next_observer.as_ref().is_none_or(|last| *id > last))
            .or_else(|| ids.first())
            .cloned();
        self.next_observer = subscription.clone();
        for environment in ids {
            let failed = self.observers.get_mut(&environment).is_some_and(|o| {
                o.native
                    .poll(subscription.as_ref() == Some(&environment))
                    .is_err()
            });
            if failed {
                self.observers.remove(&environment);
                self.defer(format!("environment:{environment}"), None);
                continue;
            }
            let reconcile = self
                .observers
                .get_mut(&environment)
                .is_some_and(|o| o.native.take_reconciliation());
            if reconcile && let Some(route) = runtime.state.environment(&environment) {
                let project = route.project_id.clone();
                self.request_reconciliation(runtime, &project)?;
            }
            // Each native drain and the global call context table are bounded.
            for _ in 0..64 {
                let Some(observation) = self
                    .observers
                    .get_mut(&environment)
                    .and_then(|o| o.native.take_observation())
                else {
                    break;
                };
                match observation {
                    NativeObservation::Readiness(source, lease) => {
                        self.ready(runtime, config, source, lease)?;
                    }
                    NativeObservation::Completion(completion, _lease) => {
                        self.complete(runtime, config, completion)?;
                    }
                    NativeObservation::Lifecycle(event) => {
                        if matches!(
                            event.state,
                            NativeTaskState::Archived
                                | NativeTaskState::Deleted
                                | NativeTaskState::Active
                        ) {
                            self.request_reconciliation(runtime, &event.route.project_id)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn request_reconciliation(
        &mut self,
        runtime: &mut HubRuntime,
        project: &RadioId,
    ) -> Result<(), RadioError> {
        let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
        if let Some(record) = metadata.projects.get_mut(project) {
            record.reconciliation.request();
        }
        self.save(runtime, metadata)
    }
    fn ready(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        source: NativeToolReadiness,
        lease: Arc<NativeContextLease>,
    ) -> Result<(), RadioError> {
        if self.contexts.contains_key(&source.call_id) {
            return Ok(());
        }
        let Some(metadata) = runtime.state.collaboration() else {
            return Ok(());
        };
        if self.contexts.len() >= wire::MAX_CONTEXTS
            || metadata.files.len() >= wire::MAX_CONTEXTS
            || metadata.files.iter().any(|f| f.call_id == source.call_id)
        {
            return Ok(());
        }
        let Ok(binding) = binding(&runtime.state, &source.route.project_id) else {
            return Ok(());
        };
        let Some(observer) = self.observers.get(&source.route.environment_id) else {
            return Ok(());
        };
        if observer.native.route() != &source.route
            || observer.native.observation_connection() != source.observation_connection
        {
            return Ok(());
        }
        let project = metadata
            .projects
            .get(&source.route.project_id)
            .ok_or_else(error)?;
        let release = project
            .descriptor
            .as_ref()
            .ok_or_else(error)?
            .release
            .clone();
        let refresh = project.refresh;
        let challenge = wire::Challenge {
            kind: wire::RecordKind::Challenge,
            version: wire::VERSION,
            call_id: source.call_id.clone(),
            request_digest: source.request_digest.clone(),
            challenge: nonce()?,
            expires_at: now() + wire::MAX_CONTEXT_SECONDS,
        };
        challenge.validate().map_err(|_| error())?;
        let mut metadata = metadata.clone();
        metadata.files.push(CollaborationFiles {
            project_id: source.route.project_id.clone(),
            environment_id: source.route.environment_id.clone(),
            environment_generation: source.route.environment_generation,
            call_id: source.call_id.clone(),
            expires_at: challenge.expires_at,
        });
        self.save(runtime, metadata)?;
        let bytes = wire::canonical(&challenge).map_err(|_| error())?;
        let call = source.call_id.clone();
        let environment = source.route.environment_id.clone();
        self.contexts.insert(
            call.clone(),
            CallContext {
                source,
                binding,
                release,
                refresh,
                challenge,
                submitted: false,
                _lease: lease,
            },
        );
        self.stage(config, &environment, &call, false, &bytes)
    }
    fn complete(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        completion: NativeToolCompletion,
    ) -> Result<(), RadioError> {
        let Some(call_id) = self.contexts.iter().find_map(|(id, c)| {
            (c.source.route == completion.route
                && c.source.target == completion.target
                && c.source.thread_ref == completion.thread_ref
                && c.source.item_ref == completion.item_ref)
                .then(|| id.clone())
        }) else {
            return Ok(());
        };
        let context = self.contexts.get(&call_id).ok_or_else(error)?;
        if !context_current(&runtime.state, &self.observers, context) {
            return Ok(());
        }
        let executable = runtime
            .state
            .collaboration()
            .and_then(|m| m.projects.get(&completion.route.project_id))
            .and_then(|p| p.descriptor.as_ref())
            .ok_or_else(error)?
            .command_path();
        let Ok(request) = context.request(&completion, &executable, now()) else {
            return Ok(());
        };
        let binding = context.binding.clone();
        self.contexts.get_mut(&call_id).ok_or_else(error)?.submitted = true;
        // A verified native completion owns a result even when its requested
        // scope is denied. Reject before native resolution or provider dispatch.
        if let Err(failure) = request.validate_scope(&binding) {
            return self.finish(config, &call_id, wire::Outcome::Error(failure.into()));
        }
        let deadline = Instant::now() + CALL_DEADLINE;
        let eligible = self
            .observers
            .get_mut(&completion.route.environment_id)
            .and_then(|o| {
                o.native
                    .eligible_task(&completion.thread_ref, Instant::now() + RESOLUTION_DEADLINE)
            });
        if eligible.is_none() {
            return self.finish(
                config,
                &call_id,
                wire::Outcome::error(wire::ErrorCode::Unavailable),
            );
        }
        if self.pending.is_some() || self.worker.as_ref().is_some_and(Worker::busy) {
            return self.finish(
                config,
                &call_id,
                wire::Outcome::error(wire::ErrorCode::Busy),
            );
        }
        if self.ensure_worker(runtime, config).is_err() {
            return self.finish(
                config,
                &call_id,
                wire::Outcome::error(wire::ErrorCode::Unavailable),
            );
        }
        let catalog = if matches!(request.operation, wire::Operation::Discover { .. }) {
            match self.discovery(&runtime.state, &binding, &request, deadline) {
                Ok(page) => Some(page),
                Err(_) => {
                    return self.finish(
                        config,
                        &call_id,
                        wire::Outcome::error(wire::ErrorCode::StaleCursor),
                    );
                }
            }
        } else {
            None
        };
        let call = wire::WorkerCall {
            kind: wire::RecordKind::Call,
            version: wire::VERSION,
            call_id: call_id.clone(),
            release: self.release.clone().ok_or_else(error)?,
            worker_generation: self.generation,
            binding: binding.clone(),
            caller: Some(
                binding
                    .agent(completion.thread_ref.as_str())
                    .map_err(|_| error())?,
            ),
            caller_locator: Some(wire::TaskLocator {
                environment_id: completion.route.environment_id.as_str().into(),
                thread_id: completion.thread_ref.as_str().into(),
            }),
            request: Some(request),
            catalog,
            maintenance: None,
        };
        call.validate().map_err(|_| error())?;
        if self
            .worker
            .as_mut()
            .ok_or_else(error)?
            .submit(call.clone(), deadline)
            .is_err()
        {
            return self.finish(
                config,
                &call_id,
                wire::Outcome::error(wire::ErrorCode::Busy),
            );
        }
        self.pending = Some(Pending {
            call,
            target: PendingTarget::Agent(call_id),
            deadline,
        });
        Ok(())
    }
    fn discovery(
        &mut self,
        state: &HubState,
        binding: &wire::Binding,
        request: &wire::Request,
        deadline: Instant,
    ) -> Result<wire::CatalogPage, RadioError> {
        let environments = state
            .environment_routes()
            .filter(|e| e.project_id.as_str() == binding.project_id)
            .map(|e| e.environment_id.clone())
            .collect::<Vec<_>>();
        let wire::Operation::Discover { query, cursor } = &request.operation else {
            return Err(error());
        };
        let (index, native_cursor) = match cursor {
            None => (0, None),
            Some(cursor) => {
                let wire::CursorData::Catalog {
                    environment_id,
                    native_cursor,
                    ..
                } = cursor.resolve(binding).map_err(|_| error())?
                else {
                    return Err(error());
                };
                (
                    environments
                        .iter()
                        .position(|e| e.as_str() == environment_id)
                        .ok_or_else(error)?,
                    native_cursor,
                )
            }
        };
        let mut agents = Vec::new();
        let mut unavailable_sources = 0;
        let mut observed_at = jiff::Timestamp::now().to_string();
        let mut next = None;
        if let Some(environment) = environments.get(index) {
            let page = self.observers.get_mut(environment).map(|o| {
                let request = NativeTaskPageRequest {
                    contract_version: AuxiliaryVersion::Value,
                    kind: CatalogRequestKind::Value,
                    route: o.native.route().clone(),
                    cursor: native_cursor,
                    limit: wire::MAX_PAGE,
                };
                o.native
                    .catalog(&request, deadline.min(Instant::now() + RESOLUTION_DEADLINE))
            });
            let cursor = match page {
                Some(page) if page.source_status == NativeSourceStatus::Observed => {
                    observed_at = page.observed_at.as_str().to_owned();
                    agents = page
                        .tasks
                        .into_iter()
                        .map(|task| {
                            binding
                                .agent(task.thread_ref.as_str())
                                .map(|agent| wire::Agent::observed(agent, task.model.as_deref()))
                                .map_err(|_| error())
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    page.next_cursor
                }
                _ => {
                    unavailable_sources = 1;
                    None
                }
            };
            let following = cursor
                .as_ref()
                .map(|_| environment)
                .or_else(|| environments.get(index + 1));
            if let Some(environment) = following {
                next = Some(
                    wire::CursorData::Catalog {
                        version: 1,
                        space_hash: binding.space_hash(),
                        configuration_generation: binding.configuration_generation,
                        environment_id: environment.as_str().into(),
                        query: query.clone(),
                        native_cursor: cursor,
                    }
                    .encoded()
                    .map_err(|_| error())?,
                );
            }
        }
        Ok(wire::CatalogPage {
            agents,
            observed_at,
            unavailable_sources,
            next_cursor: next,
        })
    }
    fn notifications(
        &mut self,
        runtime: &HubRuntime,
        binding: &wire::Binding,
        plan: &wire::NotificationPlan,
        deadline: Instant,
    ) -> Vec<wire::Notification> {
        let resolution_deadline = deadline.min(Instant::now() + RESOLUTION_DEADLINE);
        let mut resolved = BTreeMap::new();
        let targets = plan.targets.iter().cloned().collect::<BTreeSet<_>>();
        for environment in runtime
            .state
            .environment_routes()
            .filter(|e| e.project_id.as_str() == binding.project_id)
        {
            let Some(observer) = self.observers.get_mut(&environment.environment_id) else {
                continue;
            };
            let mut cursor = None;
            loop {
                if Instant::now() >= resolution_deadline || resolved.len() == targets.len() {
                    break;
                }
                let page = observer.native.catalog(
                    &NativeTaskPageRequest {
                        contract_version: AuxiliaryVersion::Value,
                        kind: CatalogRequestKind::Value,
                        route: observer.native.route().clone(),
                        cursor: cursor.clone(),
                        limit: wire::MAX_PAGE,
                    },
                    resolution_deadline,
                );
                if page.source_status != NativeSourceStatus::Observed {
                    break;
                }
                for task in page.tasks {
                    if let Ok(agent) = binding.agent(task.thread_ref.as_str())
                        && targets.contains(&agent)
                    {
                        resolved
                            .insert(agent, (environment.environment_id.clone(), task.thread_ref));
                    }
                }
                if page.next_cursor.is_none() || page.next_cursor == cursor {
                    break;
                }
                cursor = page.next_cursor;
            }
        }
        plan.targets
            .iter()
            .map(|agent| {
                let current = runtime.store.read().ok().flatten();
                let authorized = current.as_ref().is_some_and(|state| {
                    id(&binding.project_id)
                        .ok()
                        .and_then(|project| self::binding(state, &project).ok())
                        .as_ref()
                        == Some(binding)
                });
                let outcome = if !authorized {
                    wire::NotificationOutcome::Disabled
                } else if Instant::now() >= deadline {
                    wire::NotificationOutcome::Unavailable
                } else if let Some((environment, thread)) = resolved.get(agent) {
                    self.observers.get_mut(environment).map_or(
                        wire::NotificationOutcome::Unavailable,
                        |o| {
                            let input = NativeInboxInput {
                                contract_version: AuxiliaryVersion::Value,
                                kind: InboxInputKind::Value,
                                route: o.native.route().clone(),
                                thread_ref: thread.clone(),
                                event: wire::Inbox::from_plan(plan),
                            };
                            o.native.notify(&input, binding, deadline).outcome
                        },
                    )
                } else {
                    wire::NotificationOutcome::Unavailable
                };
                wire::Notification {
                    agent: agent.clone(),
                    outcome,
                }
            })
            .collect()
    }
    fn poll_worker(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
    ) -> Result<(), RadioError> {
        let Some(worker) = self.worker.as_mut() else {
            return Ok(());
        };
        let response = worker.poll();
        if matches!(response, Ok(None)) {
            return Ok(());
        }
        let Some(pending) = self.pending.take() else {
            if response.is_err() {
                self.defer("worker".into(), None);
                self.stop_worker();
                self.record_worker(runtime, None)?;
            }
            return Ok(());
        };
        let project = id(&pending.call.binding.project_id)?;
        let current = binding(&runtime.state, &project).is_ok_and(|b| b == pending.call.binding);
        let result =
            match response {
                Ok(Some(result)) if current && Instant::now() < pending.deadline => result,
                _ => {
                    self.defer("worker".into(), None);
                    self.stop_worker();
                    self.record_worker(runtime, None)?;
                    match pending.target {
                        PendingTarget::Agent(call) => {
                            if self.contexts.get(&call).is_some_and(|c| {
                                context_current(&runtime.state, &self.observers, c)
                            }) {
                                self.finish(
                                    config,
                                    &call,
                                    wire::Outcome::error(if current {
                                        wire::ErrorCode::OutcomeUnknown
                                    } else {
                                        wire::ErrorCode::Disabled
                                    }),
                                )?;
                            }
                        }
                        PendingTarget::Inspect(project) | PendingTarget::Close(project) => {
                            self.retirement_failure(
                                runtime,
                                &project,
                                &wire::Failure::new(wire::ErrorCode::Unavailable),
                            )?;
                        }
                    }
                    return Ok(());
                }
            };
        match pending.target {
            PendingTarget::Agent(call) => {
                let wire::WorkerOutcome::Agent(mut outcome) = result.result else {
                    return Err(error());
                };
                if let Some(plan) = result.notify
                    && let wire::Outcome::Posted(posted) = &mut outcome
                {
                    posted.notifications =
                        self.notifications(runtime, &pending.call.binding, &plan, pending.deadline);
                }
                if self
                    .contexts
                    .get(&call)
                    .is_some_and(|c| context_current(&runtime.state, &self.observers, c))
                {
                    self.finish(config, &call, outcome)?;
                }
            }
            PendingTarget::Inspect(project) => match result.result {
                wire::WorkerOutcome::Maintenance(wire::MaintenanceResult::RetirementPage {
                    entries,
                    next_cursor,
                }) => {
                    self.scans.insert(
                        project,
                        Scan {
                            entries,
                            next_cursor,
                            index: 0,
                            check: None,
                            binding: pending.call.binding,
                        },
                    );
                }
                wire::WorkerOutcome::Agent(wire::Outcome::Error(failure)) => {
                    self.retirement_failure(runtime, &project, &failure)?
                }
                _ => return Err(error()),
            },
            PendingTarget::Close(project) => match result.result {
                wire::WorkerOutcome::Maintenance(wire::MaintenanceResult::Closed { .. }) => {
                    let scan = self.scans.get_mut(&project).ok_or_else(error)?;
                    scan.index += 1;
                    scan.check = None;
                    self.retry.remove(&format!("retirement:{project}"));
                }
                wire::WorkerOutcome::Agent(wire::Outcome::Error(failure)) => {
                    self.retirement_failure(runtime, &project, &failure)?
                }
                _ => return Err(error()),
            },
        }
        Ok(())
    }
    fn ensure_worker(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
    ) -> Result<(), RadioError> {
        let descriptor = runtime
            .state
            .collaboration()
            .and_then(|m| {
                m.projects
                    .iter()
                    .find(|(project, _)| enabled(&runtime.state, project))
                    .and_then(|(_, p)| p.descriptor.clone())
            })
            .ok_or_else(error)?;
        if self
            .release
            .as_ref()
            .is_some_and(|release| release != &descriptor.release)
        {
            self.stop_worker();
        }
        if self.stopping {
            return Err(error());
        }
        if self.worker.is_some() {
            return Ok(());
        }
        self.starts
            .retain(|at| at.elapsed() < Duration::from_secs(60));
        if self.starts.len() >= RESTART_LIMIT || !self.due("worker") {
            return Err(error());
        }
        self.starts.push_back(Instant::now());
        let worker =
            Worker::start(&config.state_root, &config.secrets_root, &descriptor).map_err(|_| {
                self.defer("worker".into(), None);
                error()
            })?;
        self.generation = self.generation.checked_add(1).ok_or_else(error)?;
        self.release = Some(descriptor.release.clone());
        self.worker = Some(worker);
        self.record_worker(runtime, Some(descriptor.release))?;
        Ok(())
    }
    fn stop_worker(&mut self) {
        self.stopping = true;
        if self.worker.as_mut().is_some_and(|w| !w.stop()) {
            return;
        }
        self.worker = None;
        self.release = None;
        self.stopping = false;
    }
    fn record_worker(
        &self,
        runtime: &mut HubRuntime,
        release: Option<String>,
    ) -> Result<(), RadioError> {
        if let Some(mut metadata) = runtime.state.collaboration().cloned() {
            if !metadata.supported() {
                return Ok(());
            }
            metadata.worker_release = release;
            self.save(runtime, metadata)?;
        }
        Ok(())
    }
    fn finish(
        &mut self,
        config: &HubConfig,
        call: &str,
        outcome: wire::Outcome,
    ) -> Result<(), RadioError> {
        let context = self.contexts.get(call).ok_or_else(error)?;
        outcome.validate(&context.binding).map_err(|_| error())?;
        let result = wire::ToolResult {
            kind: wire::RecordKind::ToolResult,
            version: wire::VERSION,
            call_id: call.into(),
            expires_at: context.challenge.expires_at,
            result: outcome,
        };
        result.validate(call, now()).map_err(|_| error())?;
        let bytes = wire::canonical(&result).map_err(|_| error())?;
        let environment = context.source.route.environment_id.clone();
        self.stage(config, &environment, call, true, &bytes)
    }
    fn stage(
        &mut self,
        config: &HubConfig,
        environment: &RadioId,
        call: &str,
        result: bool,
        bytes: &[u8],
    ) -> Result<(), RadioError> {
        let root = fs::symlink_metadata(&config.state_root).map_err(|_| error())?;
        if !root.is_dir() || root.file_type().is_symlink() || root.mode() & 0o077 != 0 {
            return Err(error());
        }
        let path = transport_path(config, call, result)?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .map_err(|_| error())?;
        file.write_all(bytes).map_err(|_| error())?;
        file.sync_all().map_err(|_| error())?;
        drop(file);
        let staged = self
            .observers
            .get_mut(environment)
            .ok_or_else(error)?
            .native
            .stage_file(
                call,
                result,
                &path,
                &Digest::of_bytes(bytes),
                bytes.len() as u64,
            );
        let cleanup = remove_transport(config, &path);
        staged?;
        cleanup
    }
    fn cleanup_files(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
    ) -> Result<(), RadioError> {
        let selected = runtime.state.collaboration().and_then(|m| {
            m.files
                .iter()
                .find(|file| {
                    (file.expires_at <= now() || !enabled(&runtime.state, &file.project_id))
                        && self.due(&format!("file:{}", file.call_id))
                })
                .cloned()
        });
        let Some(file) = selected else {
            return self.settle_cleanup(runtime);
        };
        let result = (|| {
            for result in [false, true] {
                remove_transport(config, &transport_path(config, &file.call_id, result)?)?;
            }
            let environment = runtime
                .state
                .environment(&file.environment_id)
                .filter(|e| {
                    e.project_id == file.project_id
                        && e.environment_generation == file.environment_generation
                })
                .ok_or_else(error)?;
            if let Some(observer) = self.observers.get_mut(&file.environment_id) {
                for result in [false, true] {
                    observer.native.remove_file(&file.call_id, result)?;
                }
            } else {
                runtime
                    .ssh_credentials
                    .ensure_complete(&environment.session.credential_ref)?;
                self.io_deadline
                    .arm(Instant::now() + Duration::from_secs(2))
                    .map_err(|_| error())?;
                let connection = runtime
                    .ssh_credentials
                    .connect(&environment.session)?
                    .bounded(Arc::clone(&self.io_deadline))?;
                let mut session = EnvironmentSession::connect(
                    connection.reader,
                    connection.writer,
                    environment_identity(environment)?,
                )?;
                for result in [false, true] {
                    session.remove_attachment(
                        &wire::owned_file_id(&file.call_id, result).map_err(|_| error())?,
                    )?;
                }
            }
            Ok::<_, RadioError>(())
        })();
        let key = format!("file:{}", file.call_id);
        if result.is_err() {
            self.defer(key, None);
            return Ok(());
        }
        self.retry.remove(&key);
        self.contexts.remove(&file.call_id);
        let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
        metadata.files.retain(|f| f.call_id != file.call_id);
        self.save(runtime, metadata)?;
        self.settle_cleanup(runtime)
    }
    fn settle_cleanup(&self, runtime: &mut HubRuntime) -> Result<(), RadioError> {
        let Some(mut metadata) = runtime
            .state
            .collaboration()
            .cloned()
            .filter(|m| m.supported())
        else {
            return Ok(());
        };
        for (id, project) in &mut metadata.projects {
            if !project.configuration.enabled {
                project.cleanup_pending = metadata.files.iter().any(|f| &f.project_id == id)
                    || metadata
                        .environments
                        .values()
                        .any(|e| &e.project_id == id && e.cleanup_pending);
            }
        }
        self.save(runtime, metadata)
    }
    fn setup_one(
        &mut self,
        runtime: &mut HubRuntime,
        live: Option<&HubLiveSlack>,
    ) -> Result<(), RadioError> {
        let Some(live) = live else {
            return Ok(());
        };
        let selected = runtime
            .state
            .collaboration()
            .and_then(|m| {
                m.projects.iter().find(|(id, p)| {
                    enabled(&runtime.state, id)
                        && p.binding.is_none()
                        && self.due(&format!("setup:{id}"))
                        && p.setup
                            .as_ref()
                            .is_none_or(|s| s.phase != CompanionSetupPhase::Blocked)
                })
            })
            .map(|(id, p)| (id.clone(), p.clone()));
        let Some((project_id, project)) = selected else {
            return Ok(());
        };
        let route = runtime.state.project(&project_id).ok_or_else(error)?;
        if route.provider_registration_id != live.provider_registration_id {
            return Ok(());
        }
        let provider = runtime
            .state
            .provider(&route.provider_registration_id)
            .ok_or_else(error)?;
        let owner = provider.owner_user_id.clone();
        let mut setup = match project.setup {
            Some(setup) => setup,
            None => CompanionSetup {
                intent: nonce()?,
                provider_registration_id: route.provider_registration_id.clone(),
                phase: CompanionSetupPhase::CreateChannel,
                channel: None,
                cursor: None,
                failure: None,
            },
        };
        if setup.provider_registration_id != route.provider_registration_id {
            return Err(error());
        }
        match setup.phase {
            CompanionSetupPhase::CreatingChannel => setup.phase = CompanionSetupPhase::FindChannel,
            CompanionSetupPhase::CreatingLobby => setup.phase = CompanionSetupPhase::FindLobby,
            CompanionSetupPhase::CreateChannel => {
                setup.phase = CompanionSetupPhase::CreatingChannel
            }
            CompanionSetupPhase::CreateLobby => setup.phase = CompanionSetupPhase::CreatingLobby,
            _ => {}
        }
        // This commit is before either non-idempotent call. A crash leaves only
        // Creating*, which the next pass interprets as read-only reconciliation.
        let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
        metadata
            .projects
            .get_mut(&project_id)
            .ok_or_else(error)?
            .setup = Some(setup.clone());
        self.save(runtime, metadata)?;
        let result =
            live.router
                .shared
                .borrow()
                .connection
                .provision_companion(&project_id, &owner, &setup);
        let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
        let record = metadata.projects.get_mut(&project_id).ok_or_else(error)?;
        match result {
            Ok(crate::collaboration_provider::CompanionProgress::Ready { channel, lobby }) => {
                record.binding = Some(CompanionBinding {
                    provider_registration_id: setup.provider_registration_id,
                    conversation_id: channel,
                    lobby_id: lobby,
                });
                record.setup = None;
                record.reconciliation.request();
                self.retry.remove(&format!("setup:{project_id}"));
            }
            Ok(crate::collaboration_provider::CompanionProgress::Pending(next)) => {
                record.setup = Some(next);
                self.retry.remove(&format!("setup:{project_id}"));
            }
            Err(failure) => {
                setup.failure = Some(failure.code);
                setup.cursor = None;
                if failure.submission == wire::Submission::NotSubmitted {
                    setup.phase = match setup.phase {
                        CompanionSetupPhase::CreatingChannel => CompanionSetupPhase::CreateChannel,
                        CompanionSetupPhase::CreatingLobby => CompanionSetupPhase::CreateLobby,
                        phase => phase,
                    };
                } else {
                    setup.phase = match setup.phase {
                        CompanionSetupPhase::CreatingChannel => CompanionSetupPhase::FindChannel,
                        CompanionSetupPhase::CreatingLobby => CompanionSetupPhase::FindLobby,
                        phase => phase,
                    };
                }
                record.setup = Some(setup);
                self.defer(format!("setup:{project_id}"), failure.retry_after_ms);
            }
        }
        self.save(runtime, metadata)
    }
    fn take_owner(
        &mut self,
        runtime: &mut HubRuntime,
        live: Option<&mut HubLiveSlack>,
    ) -> Result<(), RadioError> {
        let Some(live) = live else {
            return Ok(());
        };
        let Some(message) = live
            .router
            .shared
            .borrow_mut()
            .collaboration_incoming
            .pop_front()
        else {
            return Ok(());
        };
        let admitted = (|| {
            let binding = binding(&runtime.state, &message.project)?;
            let project = runtime.state.project(&message.project).ok_or_else(error)?;
            if live.provider_registration_id != project.provider_registration_id
                || message.channel.as_str() != binding.space_id
                || message.expires_at <= now()
            {
                return Err(error());
            }
            let conversation = reference(
                &binding,
                wire::ReferenceKind::Conversation,
                message.root.as_str(),
                None,
            )?;
            let reference = reference(
                &binding,
                wire::ReferenceKind::Message,
                message.message.as_str(),
                Some(message.root.as_str()),
            )?;
            let mut provider = live
                .router
                .shared
                .borrow()
                .connection
                .collaboration_provider(binding.clone())
                .map_err(|_| error())?;
            let plan = provider
                .owner_notification(&conversation, &reference)
                .map_err(|_| error())?;
            let mut next = runtime.state.clone();
            let fresh = next.remember_event(
                &project.provider_registration_id,
                &message.channel,
                message.event_id,
                Digest::of_bytes(
                    &wire::canonical(&(&conversation, &reference)).map_err(|_| error())?,
                ),
            )?;
            runtime.commit(next)?;
            if fresh {
                self.notifications(runtime, &binding, &plan, Instant::now() + CALL_DEADLINE);
            }
            Ok::<_, RadioError>(())
        })();
        // Current provider history remains readable even if notification was
        // unavailable. No owner text or recipient retry queue is retained.
        live.router.acknowledge(&message.delivery_id)?;
        admitted
    }
    fn drive_retirement(&mut self, runtime: &mut HubRuntime) -> Result<(), RadioError> {
        let projects = runtime
            .state
            .collaboration()
            .map(|m| {
                m.projects
                    .iter()
                    .filter(|(id, p)| {
                        enabled(&runtime.state, id)
                            && p.binding.is_some()
                            && p.reconciliation.pending
                            && self.due(&format!("retirement:{id}"))
                    })
                    .map(|(id, _)| id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let project = projects
            .iter()
            .find(|id| self.next_project.as_ref().is_none_or(|last| *id > last))
            .or_else(|| projects.first())
            .cloned();
        let Some(project) = project else {
            return Ok(());
        };
        self.next_project = Some(project.clone());
        let binding = binding(&runtime.state, &project)?;
        if self.worker.is_none() {
            return Ok(());
        }
        if let Some(scan) = self.scans.get_mut(&project) {
            if scan.index >= scan.entries.len() {
                let scan = self.scans.remove(&project).ok_or_else(error)?;
                let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
                let state = &mut metadata
                    .projects
                    .get_mut(&project)
                    .ok_or_else(error)?
                    .reconciliation;
                state.pages_completed = state.pages_completed.saturating_add(1);
                state.cursor = scan.next_cursor;
                state.failure = None;
                if state.cursor.is_none() {
                    state.pending = state.rescan;
                    state.rescan = false;
                }
                return self.save(runtime, metadata);
            }
            let entry = &scan.entries[scan.index];
            if entry.state == wire::DiscussionState::Closed {
                scan.index += 1;
                return Ok(());
            }
            let environment_id = id(&entry.creator_locator.environment_id)?;
            if runtime
                .state
                .environment(&environment_id)
                .is_none_or(|e| e.project_id != project)
                || binding
                    .agent(&entry.creator_locator.thread_id)
                    .map_err(|_| error())?
                    != entry.creator
            {
                return self.retirement_failure(
                    runtime,
                    &project,
                    &wire::Failure::new(wire::ErrorCode::Unavailable),
                );
            }
            let Some(observer) = self.observers.get_mut(&environment_id) else {
                return self.retirement_failure(
                    runtime,
                    &project,
                    &wire::Failure::new(wire::ErrorCode::Unavailable),
                );
            };
            let Ok(thread) = OpaqueRef::new(entry.creator_locator.thread_id.clone()) else {
                return self.retirement_failure(
                    runtime,
                    &project,
                    &wire::Failure::new(wire::ErrorCode::Unavailable),
                );
            };
            let check = scan
                .check
                .get_or_insert_with(|| observer.native.retirement_check(thread));
            let state = match observer
                .native
                .inspect_retirement(check, Instant::now() + RESOLUTION_DEADLINE)
            {
                Ok(None) => return Ok(()),
                Ok(Some(state)) => state.state,
                Err(_) => {
                    return self.retirement_failure(
                        runtime,
                        &project,
                        &wire::Failure::new(wire::ErrorCode::Unavailable),
                    );
                }
            };
            match state {
                NativeTaskState::Active => {
                    scan.index += 1;
                    scan.check = None;
                    return Ok(());
                }
                NativeTaskState::Unknown => {
                    return self.retirement_failure(
                        runtime,
                        &project,
                        &wire::Failure::new(wire::ErrorCode::Unavailable),
                    );
                }
                NativeTaskState::Archived | NativeTaskState::Deleted => {
                    let maintenance = wire::Maintenance::Close {
                        conversation: entry.conversation.clone(),
                        creator: entry.creator.clone(),
                    };
                    return self.submit_maintenance(
                        binding,
                        maintenance,
                        PendingTarget::Close(project),
                    );
                }
            }
        }
        let cursor = runtime
            .state
            .collaboration()
            .and_then(|m| m.projects.get(&project))
            .and_then(|p| p.reconciliation.cursor.clone());
        self.submit_maintenance(
            binding,
            wire::Maintenance::InspectRetirement { cursor },
            PendingTarget::Inspect(project),
        )
    }
    fn submit_maintenance(
        &mut self,
        binding: wire::Binding,
        maintenance: wire::Maintenance,
        target: PendingTarget,
    ) -> Result<(), RadioError> {
        let deadline = Instant::now() + CALL_DEADLINE;
        let call = wire::WorkerCall {
            kind: wire::RecordKind::Call,
            version: wire::VERSION,
            call_id: nonce()?,
            release: self.release.clone().ok_or_else(error)?,
            worker_generation: self.generation,
            binding,
            caller: None,
            caller_locator: None,
            request: None,
            catalog: None,
            maintenance: Some(maintenance),
        };
        self.worker
            .as_mut()
            .ok_or_else(error)?
            .submit(call.clone(), deadline)
            .map_err(|_| error())?;
        self.pending = Some(Pending {
            call,
            target,
            deadline,
        });
        Ok(())
    }
    fn retirement_failure(
        &mut self,
        runtime: &mut HubRuntime,
        project: &RadioId,
        failure: &wire::Failure,
    ) -> Result<(), RadioError> {
        if let Some(scan) = self.scans.get_mut(project) {
            scan.check = None;
        }
        let mut metadata = runtime.state.collaboration().ok_or_else(error)?.clone();
        if let Some(record) = metadata.projects.get_mut(project) {
            record.reconciliation.failure = Some(failure.code);
        }
        self.defer(format!("retirement:{project}"), failure.retry_after_ms);
        self.save(runtime, metadata)
    }
    fn save(
        &self,
        runtime: &mut HubRuntime,
        metadata: HubCollaborationState,
    ) -> Result<(), RadioError> {
        if runtime.state.collaboration() == Some(&metadata) {
            return Ok(());
        }
        let mut next = runtime.state.clone();
        next.replace_collaboration(metadata)?;
        runtime.commit(next)?;
        Ok(())
    }
}
fn context_current(
    state: &HubState,
    observers: &BTreeMap<RadioId, Observer>,
    context: &CallContext,
) -> bool {
    let project_id = &context.source.route.project_id;
    binding(state, project_id).is_ok_and(|b| b == context.binding)
        && state
            .collaboration()
            .and_then(|m| m.projects.get(project_id))
            .is_some_and(|p| {
                p.refresh == context.refresh
                    && p.descriptor
                        .as_ref()
                        .is_some_and(|d| d.release == context.release)
            })
        && observers
            .get(&context.source.route.environment_id)
            .is_some_and(|o| {
                o.native.route() == &context.source.route
                    && o.native.observation_connection() == context.source.observation_connection
            })
}
fn environment_identity(
    environment: &HubEnvironmentRoute,
) -> Result<AgentSessionIdentity, RadioError> {
    AgentSessionIdentity::new(
        session_identifier(&environment.project_id)?,
        session_identifier(&environment.environment_id)?,
        session_identifier(&environment.app_server_instance_id)?,
        environment.environment_generation,
    )
    .map_err(|_| error())
}
fn transport_path(config: &HubConfig, call: &str, result: bool) -> Result<PathBuf, RadioError> {
    Ok(config
        .state_root
        .join(wire::owned_file_id(call, result).map_err(|_| error())?))
}
fn remove_transport(config: &HubConfig, path: &Path) -> Result<(), RadioError> {
    let root = fs::symlink_metadata(&config.state_root).map_err(|_| error())?;
    if !root.is_dir()
        || root.file_type().is_symlink()
        || root.mode() & 0o077 != 0
        || path.parent() != Some(config.state_root.as_path())
    {
        return Err(error());
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(metadata)
            if metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.uid() == root.uid()
                && metadata.nlink() == 1
                && metadata.len() <= wire::MAX_RESULT as u64
                && metadata.mode() & 0o777 == 0o600 =>
        {
            fs::remove_file(path).map_err(|_| error())
        }
        _ => Err(error()),
    }
}

#[cfg(test)]
#[path = "hub_collaboration_tests.rs"]
mod tests;
