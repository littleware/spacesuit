//! Optional native communication observations on one authenticated environment.
//! Implements TC-CON-RADIO-004 and TC-SEC-RADIO-005. No ordinary turn ownership.
use super::*;
use spacesuit_collaboration_protocol::communication;

#[cfg(unix)]
pub(crate) use observation::*;

#[cfg(any(unix, test))]
mod observation {
    use super::*;
    use serde::{Deserialize, Serialize};
    use std::sync::atomic::{AtomicUsize, Ordering};

    const CONTEXT_LIMIT: usize = communication::MAX_CONTEXTS;
    const CALL_TIMEOUT: Duration = Duration::from_secs(5);
    const INPUT_TIMEOUT: Duration = Duration::from_secs(2);

    /// One budget covers partial output, queued evidence and Hub result contexts
    /// across every observed environment. Clones share the same charged lease.
    #[derive(Debug, Default)]
    pub(crate) struct NativeContextBudget {
        used: AtomicUsize,
    }
    #[derive(Debug)]
    pub(crate) struct NativeContextLease(Arc<NativeContextBudget>);
    impl NativeContextBudget {
        #[allow(
            deprecated,
            reason = "Atomic try_update is unstable on the Rust 1.94 minimum"
        )]
        pub(crate) fn acquire(self: &Arc<Self>) -> Option<Arc<NativeContextLease>> {
            self.used
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
                    (used < CONTEXT_LIMIT).then_some(used + 1)
                })
                .ok()?;
            Some(Arc::new(NativeContextLease(Arc::clone(self))))
        }
    }
    impl Drop for NativeContextLease {
        fn drop(&mut self) {
            self.0.used.fetch_sub(1, Ordering::Relaxed);
        }
    }
    macro_rules! fixed {
        ($name:ident, $wire:literal) => {
            #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
            pub(crate) enum $name {
                #[serde(rename = $wire)]
                Value,
            }
        };
    }
    fixed!(AuxiliaryVersion, "2.0.0");
    fixed!(ReadinessKind, "readiness");
    fixed!(CompletionKind, "completion");
    fixed!(CatalogRequestKind, "catalog_request");
    fixed!(CatalogPageKind, "catalog_page");
    fixed!(InboxInputKind, "inbox_input");
    fixed!(InboxOutcomeKind, "inbox_outcome");
    fixed!(LifecycleKind, "task_lifecycle");
    fixed!(ExecutionSource, "unifiedExecStartup");

    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeToolReadiness {
        pub contract_version: AuxiliaryVersion,
        pub kind: ReadinessKind,
        pub route: DriverRouteBinding,
        pub thread_ref: OpaqueRef,
        pub target: TurnTarget,
        pub item_ref: RadioId,
        pub observation_connection: String,
        pub call_id: String,
        pub request_digest: String,
    }
    #[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeToolCompletion {
        pub contract_version: AuxiliaryVersion,
        pub kind: CompletionKind,
        pub route: DriverRouteBinding,
        pub thread_ref: OpaqueRef,
        pub target: TurnTarget,
        pub item_ref: RadioId,
        pub observation_connection: String,
        pub source: ExecutionSource,
        pub exit_code: u8,
        pub command: String,
        pub output: String,
    }
    impl std::fmt::Debug for NativeToolCompletion {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("NativeToolCompletion")
                .field("command_bytes", &self.command.len())
                .field("output_bytes", &self.output.len())
                .finish_non_exhaustive()
        }
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeTaskPageRequest {
        pub contract_version: AuxiliaryVersion,
        pub kind: CatalogRequestKind,
        pub route: DriverRouteBinding,
        pub cursor: Option<String>,
        pub limit: usize,
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeTask {
        pub thread_ref: OpaqueRef,
        pub model: Option<String>,
        pub top_level: bool,
        pub can_accept_direct_input: bool,
    }
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum NativeSourceStatus {
        Observed,
        Unavailable,
        Unsupported,
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeTaskPage {
        pub contract_version: AuxiliaryVersion,
        pub kind: CatalogPageKind,
        pub route: DriverRouteBinding,
        pub tasks: Vec<NativeTask>,
        pub next_cursor: Option<String>,
        pub observed_at: RadioTimestamp,
        pub source_status: NativeSourceStatus,
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeInboxInput {
        pub contract_version: AuxiliaryVersion,
        pub kind: InboxInputKind,
        pub route: DriverRouteBinding,
        pub thread_ref: OpaqueRef,
        pub event: communication::Inbox,
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeInboxOutcome {
        pub contract_version: AuxiliaryVersion,
        pub kind: InboxOutcomeKind,
        pub route: DriverRouteBinding,
        pub thread_ref: OpaqueRef,
        pub outcome: communication::NotificationOutcome,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub target: Option<TurnTarget>,
    }
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum NativeTaskState {
        Active,
        Archived,
        Deleted,
        Unknown,
    }
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum NativeLifecycleEvidence {
        NativeEvent,
        NativeMetadata,
        MissingAfterCompleteCatalogs,
        Unavailable,
    }
    #[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub(crate) struct NativeTaskLifecycle {
        pub contract_version: AuxiliaryVersion,
        pub kind: LifecycleKind,
        pub route: DriverRouteBinding,
        pub thread_ref: OpaqueRef,
        pub state: NativeTaskState,
        pub evidence: NativeLifecycleEvidence,
    }
    #[derive(Clone, Debug)]
    pub(crate) enum NativeObservation {
        Readiness(NativeToolReadiness, Arc<NativeContextLease>),
        Completion(NativeToolCompletion, Arc<NativeContextLease>),
        Lifecycle(NativeTaskLifecycle),
    }
    #[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
    struct ItemIdentity {
        thread: OpaqueRef,
        turn: OpaqueRef,
        item: RadioId,
    }
    struct OutputContext {
        lease: Arc<NativeContextLease>,
        identity: ItemIdentity,
        target: TurnTarget,
        carry: String,
        total: usize,
        ready: bool,
        expires: Instant,
    }
    #[derive(Debug)]
    enum NativeFailure {
        Transport,
        Unsupported,
        Rejected { code: i64, message: String },
    }
    impl NativeFailure {
        fn status(&self) -> NativeSourceStatus {
            match self {
                Self::Unsupported | Self::Rejected { code: -32601, .. } => {
                    NativeSourceStatus::Unsupported
                }
                _ => NativeSourceStatus::Unavailable,
            }
        }
    }

    /// Recovery progress is transient. A restart must prove both catalogs again.
    /// There is no task-count cap; each step advances at most one native page.
    pub(crate) struct NativeRetirementCheck {
        pub thread_ref: OpaqueRef,
        archived: bool,
        cursor: Option<String>,
        catalogs_complete: bool,
        route: DriverRouteBinding,
    }
    pub(crate) struct NativeTaskObserver {
        wire: Box<dyn AppServerWire>,
        route: DriverRouteBinding,
        executable: String,
        connection: String,
        sequence: u64,
        contexts: BTreeMap<ItemIdentity, OutputContext>,
        observations: VecDeque<NativeObservation>,
        subscribe: VecDeque<OpaqueRef>,
        loaded_cursor: Option<String>,
        scan_loaded: bool,
        reconcile: bool,
        budget: Arc<NativeContextBudget>,
        #[cfg(unix)]
        io_deadline: Option<Arc<crate::hub_ssh::SshIoDeadline>>,
    }
    impl NativeTaskObserver {
        #[cfg(unix)]
        pub(crate) fn connect_environment_session(
            connection: crate::HubSshConnection,
            identity: AgentSessionIdentity,
            pending: crate::PendingDriverRouteBinding,
            compatibility: &AcceptedDriverCompatibility,
            executable: String,
            budget: Arc<NativeContextBudget>,
            io_deadline: Arc<crate::hub_ssh::SshIoDeadline>,
        ) -> Result<Self, RadioError> {
            if pending.project_id.as_str() != identity.project_id.as_str()
                || pending.environment_id.as_str() != identity.environment_id.as_str()
                || pending.environment_generation != identity.environment_generation
                || pending.app_server_instance_id.as_str() != identity.app_server_id.as_str()
                || pending.driver_compatibility_digest != compatibility.digest()?
                || compatibility.runtime_version != "0.160.0"
            {
                return Err(unavailable());
            }
            let deadline = Instant::now() + CALL_TIMEOUT;
            io_deadline.arm(deadline).map_err(|_| unavailable())?;
            let connection = connection.bounded(Arc::clone(&io_deadline))?;
            let wire =
                SessionAppServerWire::connect(connection.reader, connection.writer, identity)?;
            let route = pending.bind_connection(wire.session.connection_generation())?;
            let mut observer = Self::new(Box::new(wire), route, executable, budget)?;
            observer.io_deadline = Some(io_deadline);
            let value = observer.request("initialize", json!({
            "clientInfo":{"name":"spacesuit-radio","title":"Spacesuit Radio","version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"experimentalApi":true,"requestAttestation":false,
                "mcpServerOpenaiFormElicitation":false,"optOutNotificationMethods":[],"extensions":null}
        }), deadline).map_err(|_| unavailable())?;
            if value.get("platformFamily").and_then(Value::as_str) != Some("unix")
                || value.get("platformOs").and_then(Value::as_str) != Some("linux")
            {
                return Err(unavailable());
            }
            observer.wire.send(&json!({"method":"initialized"}))?;
            Ok(observer)
        }
        fn new(
            wire: Box<dyn AppServerWire>,
            route: DriverRouteBinding,
            executable: String,
            budget: Arc<NativeContextBudget>,
        ) -> Result<Self, RadioError> {
            if !executable.starts_with(&format!(
                "{}/",
                spacesuit_collaboration_protocol::AGENT_ROOT
            )) || !executable.ends_with("/spacesuit-collaborate")
                || executable
                    .bytes()
                    .any(|b| !b.is_ascii_alphanumeric() && !b"/-_.".contains(&b))
            {
                return Err(unavailable());
            }
            let mut random = [0_u8; 16];
            getrandom::getrandom(&mut random).map_err(|_| unavailable())?;
            Ok(Self {
                wire,
                route,
                executable,
                connection: random.iter().map(|b| format!("{b:02x}")).collect(),
                sequence: 1,
                contexts: BTreeMap::new(),
                observations: VecDeque::new(),
                subscribe: VecDeque::new(),
                loaded_cursor: None,
                scan_loaded: true,
                reconcile: true,
                budget,
                #[cfg(unix)]
                io_deadline: None,
            })
        }
        #[cfg(unix)]
        pub(crate) fn route(&self) -> &DriverRouteBinding {
            &self.route
        }
        pub(crate) fn observation_connection(&self) -> &str {
            &self.connection
        }
        pub(crate) fn take_observation(&mut self) -> Option<NativeObservation> {
            self.observations.pop_front()
        }
        pub(crate) fn take_reconciliation(&mut self) -> bool {
            std::mem::take(&mut self.reconcile)
        }
        fn next_sequence(&mut self) -> Result<u64, NativeFailure> {
            let result = self.sequence;
            self.sequence = result
                .checked_add(1)
                .filter(|s| *s <= communication::MAX_SAFE_INTEGER)
                .ok_or(NativeFailure::Transport)?;
            Ok(result)
        }
        fn request(
            &mut self,
            method: &'static str,
            params: Value,
            deadline: Instant,
        ) -> Result<Value, NativeFailure> {
            self.arm_io(deadline)?;
            let id = format!("spacesuit-collaboration-{}", self.next_sequence()?);
            self.wire
                .send(&json!({"id":id,"method":method,"params":params}))
                .map_err(|_| NativeFailure::Transport)?;
            loop {
                if Instant::now() >= deadline {
                    return Err(NativeFailure::Transport);
                }
                let received = self.wire.poll().map_err(|_| NativeFailure::Transport)?;
                self.arm_io(deadline)?;
                match received {
                    WirePoll::Idle => thread::sleep(Duration::from_millis(2)),
                    WirePoll::Closed => return Err(NativeFailure::Transport),
                    WirePoll::Message(value)
                        if value.get("id").and_then(Value::as_str) == Some(&id) =>
                    {
                        if value.get("method").is_some()
                            || value.get("params").is_some()
                            || value
                                .get("jsonrpc")
                                .is_some_and(|v| v.as_str() != Some("2.0"))
                        {
                            return Err(NativeFailure::Transport);
                        }
                        match (value.get("result"), value.get("error")) {
                            (Some(result), None) => return Ok(result.clone()),
                            (None, Some(error)) => {
                                let code = error.get("code").and_then(Value::as_i64);
                                let message = error
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .filter(|v| v.len() <= 256);
                                return Err(match (code, message) {
                                    (Some(code), Some(message)) => NativeFailure::Rejected {
                                        code,
                                        message: message.to_owned(),
                                    },
                                    _ => NativeFailure::Transport,
                                });
                            }
                            _ => return Err(NativeFailure::Transport),
                        }
                    }
                    WirePoll::Message(value) => self.observe(value),
                }
            }
        }
        fn arm_io(&self, deadline: Instant) -> Result<(), NativeFailure> {
            if Instant::now() >= deadline {
                return Err(NativeFailure::Transport);
            }
            #[cfg(unix)]
            if let Some(io) = &self.io_deadline {
                io.arm(deadline).map_err(|_| NativeFailure::Transport)?;
            }
            Ok(())
        }
        /// One bounded unit of subscription work and a bounded notification drain.
        pub(crate) fn poll(&mut self, advance_subscription: bool) -> Result<(), RadioError> {
            self.arm_io(Instant::now() + INPUT_TIMEOUT)
                .map_err(|_| unavailable())?;
            self.contexts
                .retain(|_, context| context.expires > Instant::now());
            for _ in 0..64 {
                match self.wire.poll()? {
                    WirePoll::Idle => break,
                    WirePoll::Closed => return Err(unavailable()),
                    WirePoll::Message(value) => self.observe(value),
                }
            }
            if !advance_subscription {
                return Ok(());
            }
            if let Some(thread_ref) = self.subscribe.pop_front() {
                // Errors here can mean a just-created empty task. Its later active
                // notification supplies another opportunity; no turn is created.
                let response = self.request(
                    "thread/resume",
                    json!({"threadId":thread_ref.as_str(),"excludeTurns":true}),
                    Instant::now() + INPUT_TIMEOUT,
                );
                if let Ok(response) = response
                    && response.pointer("/thread/id").and_then(Value::as_str)
                        != Some(thread_ref.as_str())
                {
                    return Err(unavailable());
                }
            } else if self.scan_loaded {
                let response = self
                    .request(
                        "thread/loaded/list",
                        json!({"cursor":self.loaded_cursor,"limit":communication::MAX_PAGE}),
                        Instant::now() + CALL_TIMEOUT,
                    )
                    .map_err(|_| unavailable())?;
                let (rows, next) =
                    page(&response, communication::MAX_PAGE).map_err(|_| unavailable())?;
                if next.is_some() && next == self.loaded_cursor {
                    return Err(unavailable());
                }
                for row in rows {
                    let thread = row.as_str().and_then(thread_id).ok_or_else(unavailable)?;
                    self.enqueue_subscription(thread);
                }
                self.loaded_cursor = next;
                self.scan_loaded = self.loaded_cursor.is_some();
            }
            Ok(())
        }
        fn enqueue_subscription(&mut self, thread: OpaqueRef) {
            if self.subscribe.contains(&thread) {
                return;
            }
            if self.subscribe.len() < CONTEXT_LIMIT {
                self.subscribe.push_back(thread);
            } else {
                self.scan_loaded = true;
                self.loaded_cursor = None;
            }
        }
        fn observe(&mut self, value: Value) {
            // This observer never answers a server request, including a replayed
            // pending approval. The task's ordinary native clients retain control.
            if value.get("id").is_some() {
                return;
            }
            let Some(method) = value.get("method").and_then(Value::as_str) else {
                return;
            };
            let Some(params) = value.get("params") else {
                return;
            };
            match method {
                "thread/started" => {
                    if let Some(thread) = params
                        .pointer("/thread/id")
                        .and_then(Value::as_str)
                        .and_then(thread_id)
                    {
                        self.enqueue_subscription(thread);
                    }
                }
                "thread/status/changed"
                    if params.pointer("/status/type").and_then(Value::as_str) == Some("active") =>
                {
                    if let Some(thread) = params
                        .get("threadId")
                        .and_then(Value::as_str)
                        .and_then(thread_id)
                    {
                        self.enqueue_subscription(thread);
                    }
                }
                "thread/archived" | "thread/unarchived" | "thread/deleted" => {
                    if let Some(thread_ref) = params
                        .get("threadId")
                        .and_then(Value::as_str)
                        .and_then(thread_id)
                    {
                        self.reconcile = true;
                        let state = match method {
                            "thread/archived" => NativeTaskState::Archived,
                            "thread/deleted" => NativeTaskState::Deleted,
                            _ => NativeTaskState::Active,
                        };
                        self.push(NativeObservation::Lifecycle(self.lifecycle(
                            thread_ref,
                            state,
                            NativeLifecycleEvidence::NativeEvent,
                        )));
                    }
                }
                "item/commandExecution/outputDelta" => self.observe_delta(params),
                "item/completed" => self.observe_completion(params),
                _ => {}
            }
        }
        fn push(&mut self, observation: NativeObservation) {
            if self.observations.len() < CONTEXT_LIMIT * 2 {
                self.observations.push_back(observation);
            }
            // A dropped lifecycle event still retains the project reconciliation
            // signal. A dropped tool event can never authorize an invocation.
        }
        fn observe_delta(&mut self, params: &Value) {
            let Some(identity) = item_identity(params, false) else {
                return;
            };
            let Some(delta) = params.get("delta").and_then(Value::as_str) else {
                return;
            };
            if delta.len() > 32 * 1024 {
                return;
            }
            if !self.contexts.contains_key(&identity) {
                let Some(lease) = self.budget.acquire() else {
                    return;
                };
                let Ok(generation) = self.next_sequence() else {
                    return;
                };
                let Ok(target) = TurnTarget::new(identity.turn.clone(), generation) else {
                    return;
                };
                self.contexts.insert(
                    identity.clone(),
                    OutputContext {
                        identity: identity.clone(),
                        target,
                        lease,
                        carry: String::new(),
                        total: 0,
                        ready: false,
                        expires: Instant::now()
                            + Duration::from_secs(communication::MAX_CONTEXT_SECONDS),
                    },
                );
            }
            let context = self.contexts.get_mut(&identity).expect("context inserted");
            context.total = context.total.saturating_add(delta.len());
            if context.total > 32 * 1024 {
                self.contexts.remove(&identity);
                return;
            }
            // Keep only a single bounded line; unrelated output is not retained.
            let mut observation = None;
            for part in delta.split_inclusive('\n') {
                if context.carry.len() + part.len() <= 257 {
                    context.carry.push_str(part);
                } else {
                    context.carry.clear();
                    context.carry.push('\0');
                }
                if part.ends_with('\n') {
                    if !context.ready
                        && let Some((call_id, request_digest)) =
                            communication::parse_readiness(context.carry.trim_end_matches('\n'))
                    {
                        context.ready = true;
                        observation = Some(NativeToolReadiness {
                            contract_version: AuxiliaryVersion::Value,
                            kind: ReadinessKind::Value,
                            route: self.route.clone(),
                            thread_ref: context.identity.thread.clone(),
                            target: context.target.clone(),
                            item_ref: context.identity.item.clone(),
                            observation_connection: self.connection.clone(),
                            call_id,
                            request_digest,
                        });
                    }
                    context.carry.clear();
                }
            }
            if let Some(observation) = observation {
                let lease = Arc::clone(&context.lease);
                self.push(NativeObservation::Readiness(observation, lease));
            }
        }
        fn observe_completion(&mut self, params: &Value) {
            let Some(identity) = item_identity(params, true) else {
                return;
            };
            let Some(context) = self.contexts.remove(&identity) else {
                return;
            };
            if !context.ready || context.expires <= Instant::now() {
                return;
            }
            let Some(item) = params.get("item") else {
                return;
            };
            if item.get("type").and_then(Value::as_str) != Some("commandExecution")
                || item.get("source").and_then(Value::as_str) != Some("unifiedExecStartup")
                || item.get("status").and_then(Value::as_str) != Some("completed")
                || item.get("exitCode").and_then(Value::as_i64) != Some(0)
            {
                return;
            }
            let (Some(command), Some(output)) = (
                item.get("command").and_then(Value::as_str),
                item.get("aggregatedOutput").and_then(Value::as_str),
            ) else {
                return;
            };
            if command.len() > 24 * 1024
                || output.len() > 32 * 1024
                || !["/bin/bash", "/usr/bin/bash"].iter().any(|shell| {
                    command.starts_with(&format!("{shell} -lc '{} request ", self.executable))
                        && command.ends_with('\'')
                })
            {
                return;
            }
            self.push(NativeObservation::Completion(
                NativeToolCompletion {
                    contract_version: AuxiliaryVersion::Value,
                    kind: CompletionKind::Value,
                    route: self.route.clone(),
                    thread_ref: identity.thread,
                    target: context.target,
                    item_ref: identity.item,
                    observation_connection: self.connection.clone(),
                    source: ExecutionSource::Value,
                    exit_code: 0,
                    command: command.to_owned(),
                    output: output.to_owned(),
                },
                context.lease,
            ));
        }
        pub(crate) fn catalog(
            &mut self,
            request: &NativeTaskPageRequest,
            deadline: Instant,
        ) -> NativeTaskPage {
            let deadline = deadline.min(Instant::now() + CALL_TIMEOUT);
            let mut result = NativeTaskPage {
                contract_version: AuxiliaryVersion::Value,
                kind: CatalogPageKind::Value,
                route: self.route.clone(),
                tasks: Vec::new(),
                next_cursor: None,
                observed_at: now(),
                source_status: NativeSourceStatus::Unavailable,
            };
            if request.route != self.route
                || !(1..=communication::MAX_PAGE).contains(&request.limit)
                || !valid_cursor(request.cursor.as_deref())
            {
                return result;
            }
            let response = self.request(
                "thread/list",
                json!({
                    "cursor":request.cursor,"limit":request.limit,"archived":false,"sourceKinds":[]
                }),
                deadline,
            );
            let parsed = response.and_then(|response| {
                let (rows, next) = page(&response, request.limit)?;
                if next.is_some() && next == request.cursor {
                    return Err(NativeFailure::Transport);
                }
                let tasks = rows
                    .iter()
                    .map(|row| self.catalog_task(row, deadline))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .flatten()
                    .collect();
                Ok((tasks, next))
            });
            match parsed {
                Ok((tasks, next)) => {
                    result.tasks = tasks;
                    result.next_cursor = next;
                    result.source_status = NativeSourceStatus::Observed;
                }
                Err(error) => result.source_status = error.status(),
            }
            result
        }
        fn catalog_task(
            &mut self,
            listed: &Value,
            deadline: Instant,
        ) -> Result<Option<NativeTask>, NativeFailure> {
            if listed.get("parentThreadId") != Some(&Value::Null)
                || listed.get("canAcceptDirectInput") != Some(&Value::Null)
            {
                return native_task(listed);
            }
            // Stock catalog rows may omit eligibility even for loaded tasks.
            // Resolve only this bounded page's unknowns, without turn history
            // or extending its original deadline.
            let thread = listed
                .get("id")
                .and_then(Value::as_str)
                .and_then(thread_id)
                .ok_or(NativeFailure::Transport)?;
            let response = self.request(
                "thread/read",
                json!({"threadId":thread.as_str(),"includeTurns":false}),
                deadline,
            )?;
            let observed = response.get("thread").ok_or(NativeFailure::Transport)?;
            if observed.get("id").and_then(Value::as_str) != Some(thread.as_str()) {
                return Err(NativeFailure::Transport);
            }
            native_task(observed)
        }
        /// Exact source check before admitting a completed helper request.
        pub(crate) fn eligible_task(
            &mut self,
            thread: &OpaqueRef,
            deadline: Instant,
        ) -> Option<NativeTask> {
            let response = self
                .request(
                    "thread/read",
                    json!({"threadId":thread.as_str(),"includeTurns":false}),
                    deadline.min(Instant::now() + CALL_TIMEOUT),
                )
                .ok()?;
            let task = native_task(response.get("thread")?).ok()??;
            (task.thread_ref == *thread).then_some(task)
        }
        pub(crate) fn notify(
            &mut self,
            input: &NativeInboxInput,
            binding: &communication::Binding,
            deadline: Instant,
        ) -> NativeInboxOutcome {
            use communication::NotificationOutcome as Outcome;
            let mut result = NativeInboxOutcome {
                contract_version: AuxiliaryVersion::Value,
                kind: InboxOutcomeKind::Value,
                route: self.route.clone(),
                thread_ref: input.thread_ref.clone(),
                outcome: Outcome::Unavailable,
                target: None,
            };
            if input.route != self.route
                || input.thread_ref.as_str().len() > 128
                || input.event.validate(binding).is_err()
                || Instant::now() >= deadline
            {
                return result;
            }
            let Ok(output) = communication::canonical(&input.event).and_then(|b| {
                String::from_utf8(b).map_err(|_| spacesuit_collaboration_protocol::Error::Invalid)
            }) else {
                return result;
            };
            let response = self.request("turn/start", json!({
            "threadId":input.thread_ref.as_str(),"input":[],
            "toolOutput":{"name":"inbox","namespace":"spacesuit_collaboration","output":output}
        }), deadline.min(Instant::now() + INPUT_TIMEOUT));
            // From the write onward, a timeout or ambiguous response cannot be
            // retried. No native settings, approval, interrupt or user text is sent.
            result.outcome = Outcome::OutcomeUnknown;
            if let Ok(response) = response
                && let Some(turn) = response
                    .pointer("/turn/id")
                    .and_then(Value::as_str)
                    .and_then(thread_id)
                && let Ok(generation) = self.next_sequence()
                && let Ok(target) = TurnTarget::new(turn, generation)
            {
                result.outcome = Outcome::Accepted;
                result.target = Some(target);
            }
            result
        }
        pub(crate) fn retirement_check(&self, thread_ref: OpaqueRef) -> NativeRetirementCheck {
            NativeRetirementCheck {
                thread_ref,
                archived: false,
                cursor: None,
                catalogs_complete: false,
                route: self.route.clone(),
            }
        }
        pub(crate) fn inspect_retirement(
            &mut self,
            check: &mut NativeRetirementCheck,
            deadline: Instant,
        ) -> Result<Option<NativeTaskLifecycle>, RadioError> {
            if check.route != self.route {
                return Err(unavailable());
            }
            if !check.catalogs_complete {
                let response = self
                    .request(
                        "thread/list",
                        json!({"cursor":check.cursor,
                "limit":communication::MAX_PAGE,"archived":check.archived,"sourceKinds":[]}),
                        deadline.min(Instant::now() + CALL_TIMEOUT),
                    )
                    .map_err(|_| unavailable())?;
                let (rows, next) =
                    page(&response, communication::MAX_PAGE).map_err(|_| unavailable())?;
                if next.is_some() && next == check.cursor {
                    return Err(unavailable());
                }
                for row in rows {
                    let thread = row
                        .get("id")
                        .and_then(Value::as_str)
                        .and_then(thread_id)
                        .ok_or_else(unavailable)?;
                    if thread == check.thread_ref {
                        return Ok(Some(self.lifecycle(
                            thread,
                            if check.archived {
                                NativeTaskState::Archived
                            } else {
                                NativeTaskState::Active
                            },
                            NativeLifecycleEvidence::NativeMetadata,
                        )));
                    }
                }
                check.cursor = next;
                if check.cursor.is_none() {
                    if check.archived {
                        check.catalogs_complete = true;
                    } else {
                        check.archived = true;
                    }
                }
                return Ok(None);
            }
            let state = match self.request(
                "thread/read",
                json!({"threadId":check.thread_ref.as_str(),"includeTurns":false}),
                deadline.min(Instant::now() + CALL_TIMEOUT),
            ) {
                Err(NativeFailure::Rejected {
                    code: -32600,
                    message,
                }) if message == format!("thread not loaded: {}", check.thread_ref.as_str()) => (
                    NativeTaskState::Deleted,
                    NativeLifecycleEvidence::MissingAfterCompleteCatalogs,
                ),
                _ => (
                    NativeTaskState::Unknown,
                    NativeLifecycleEvidence::Unavailable,
                ),
            };
            Ok(Some(self.lifecycle(
                check.thread_ref.clone(),
                state.0,
                state.1,
            )))
        }
        fn lifecycle(
            &self,
            thread_ref: OpaqueRef,
            state: NativeTaskState,
            evidence: NativeLifecycleEvidence,
        ) -> NativeTaskLifecycle {
            NativeTaskLifecycle {
                contract_version: AuxiliaryVersion::Value,
                kind: LifecycleKind::Value,
                route: self.route.clone(),
                thread_ref,
                state,
                evidence,
            }
        }
        #[cfg(unix)]
        pub(crate) fn stage_file(
            &mut self,
            call: &str,
            result: bool,
            source: &Path,
            digest: &Digest,
            bytes: u64,
        ) -> Result<String, RadioError> {
            if bytes == 0
                || bytes
                    > if result {
                        communication::MAX_RESULT as u64
                    } else {
                        1024
                    }
            {
                return Err(unavailable());
            }
            let owned = communication::owned_file_id(call, result).map_err(|_| unavailable())?;
            self.arm_io(Instant::now() + INPUT_TIMEOUT)
                .map_err(|_| unavailable())?;
            let path = self.wire.stage_attachment(source, &owned, digest, bytes)?;
            if Path::new(&path)
                != communication::owned_file_path(call, result).map_err(|_| unavailable())?
            {
                return Err(unavailable());
            }
            Ok(path)
        }
        #[cfg(unix)]
        pub(crate) fn remove_file(&mut self, call: &str, result: bool) -> Result<(), RadioError> {
            let owned = communication::owned_file_id(call, result).map_err(|_| unavailable())?;
            self.arm_io(Instant::now() + INPUT_TIMEOUT)
                .map_err(|_| unavailable())?;
            self.wire.remove_attachment(&owned)
        }
        #[cfg(unix)]
        pub(crate) fn refresh_skills(&mut self) -> Result<(), RadioError> {
            let result = self
                .request(
                    "skills/list",
                    json!({"cwds":["/workspace"],"forceReload":true}),
                    Instant::now() + INPUT_TIMEOUT,
                )
                .map_err(|_| unavailable())?;
            if !result
                .get("data")
                .and_then(Value::as_array)
                .is_some_and(|rows| {
                    rows.len() == 1
                        && rows[0].get("cwd").and_then(Value::as_str) == Some("/workspace")
                        && rows[0]
                            .get("errors")
                            .and_then(Value::as_array)
                            .is_some_and(Vec::is_empty)
                        && rows[0].get("skills").and_then(Value::as_array).is_some()
                })
            {
                return Err(unavailable());
            }
            Ok(())
        }
    }
    fn unavailable() -> RadioError {
        driver_error(
            RadioErrorCode::DriverSession,
            true,
            "native communication observation is unavailable",
        )
    }
    fn thread_id(text: &str) -> Option<OpaqueRef> {
        (!text.is_empty() && text.len() <= 128)
            .then(|| OpaqueRef::new(text.to_owned()).ok())
            .flatten()
    }
    fn valid_cursor(cursor: Option<&str>) -> bool {
        cursor.is_none_or(|value| !value.is_empty() && value.len() <= 4096 && !value.contains('\0'))
    }
    fn page(value: &Value, limit: usize) -> Result<(&Vec<Value>, Option<String>), NativeFailure> {
        let rows = value
            .get("data")
            .and_then(Value::as_array)
            .filter(|v| v.len() <= limit)
            .ok_or(NativeFailure::Transport)?;
        let cursor = match value.get("nextCursor") {
            Some(Value::Null) => None,
            Some(Value::String(text)) if valid_cursor(Some(text)) => Some(text.clone()),
            _ => return Err(NativeFailure::Transport),
        };
        Ok((rows, cursor))
    }
    fn native_task(value: &Value) -> Result<Option<NativeTask>, NativeFailure> {
        let thread_ref = value
            .get("id")
            .and_then(Value::as_str)
            .and_then(thread_id)
            .ok_or(NativeFailure::Transport)?;
        let parent = value
            .get("parentThreadId")
            .ok_or(NativeFailure::Transport)?;
        let direct = value
            .get("canAcceptDirectInput")
            .ok_or(NativeFailure::Transport)?;
        if !(parent.is_null() || parent.is_string()) || !(direct.is_null() || direct.is_boolean()) {
            return Err(NativeFailure::Transport);
        }
        if !parent.is_null() || direct.as_bool() == Some(false) {
            return Ok(None);
        }
        if direct.is_null() {
            return Err(NativeFailure::Unsupported);
        }
        let model = value
            .get("model")
            .and_then(Value::as_str)
            .filter(|v| {
                !v.is_empty() && v.len() <= 96 && serde_json::to_vec(v).is_ok_and(|b| b.len() <= 98)
            })
            .map(str::to_owned);
        Ok(Some(NativeTask {
            thread_ref,
            model,
            top_level: true,
            can_accept_direct_input: true,
        }))
    }
    fn item_identity(params: &Value, completed: bool) -> Option<ItemIdentity> {
        Some(ItemIdentity {
            thread: params
                .get("threadId")
                .and_then(Value::as_str)
                .and_then(thread_id)?,
            turn: params
                .get("turnId")
                .and_then(Value::as_str)
                .and_then(thread_id)?,
            item: RadioId::new(
                if completed {
                    params.pointer("/item/id")
                } else {
                    params.get("itemId")
                }?
                .as_str()?
                .to_owned(),
            )
            .ok()?,
        })
    }

    #[cfg(test)]
    #[path = "driver_collaboration_tests.rs"]
    mod tests;
}

// Classification is intentionally limited to this native tool-output shape.
// Peer text in an ordinary user message or assistant prose has no such effect.
#[derive(Default)]
pub(super) struct PeerTurnInputs {
    thread: String,
    turn: String,
    inbox: bool,
    user: bool,
}
impl PeerTurnInputs {
    fn add(&mut self, item: &Value) {
        if item.get("type").and_then(Value::as_str) == Some("userMessage") {
            self.user = true;
        }
        if item.get("type").and_then(Value::as_str) == Some("functionCallOutput")
            && item.get("name").and_then(Value::as_str) == Some("inbox")
            && item.get("namespace").and_then(Value::as_str) == Some("spacesuit_collaboration")
            && item
                .get("output")
                .and_then(Value::as_str)
                .filter(|s| s.len() <= communication::MAX_RESULT)
                .and_then(|s| serde_json::from_str::<communication::Inbox>(s).ok())
                .is_some_and(|event| {
                    event.kind == communication::RecordKind::PeerMessage
                        && event.version == communication::VERSION
                })
        {
            self.inbox = true;
        }
    }
    pub(super) fn is_peer_turn(&self, thread: &str, turn: &str) -> bool {
        self.thread == thread && self.turn == turn && self.peer_only()
    }
    fn peer_only(&self) -> bool {
        self.inbox && !self.user
    }
}
pub(super) fn peer_only_snapshot(turn: &Value) -> bool {
    let mut inputs = PeerTurnInputs::default();
    if let Some(items) = turn.get("items").and_then(Value::as_array) {
        for item in items {
            inputs.add(item);
        }
    }
    inputs.peer_only()
}
impl NativeCodexDriver {
    pub(crate) fn peer_only_turn(&self, thread: &OpaqueRef, target: &TurnTarget) -> bool {
        self.peer_terminals
            .contains(&(thread.clone(), target.turn_ref.clone()))
            || self.peer_inputs.as_ref().is_some_and(|inputs| {
                inputs.thread == thread.as_str()
                    && inputs.turn == target.turn_ref.as_str()
                    && inputs.peer_only()
            })
    }
    pub(super) fn observe_peer_turn(&mut self, thread: &OpaqueRef, turn: &Value) {
        let Some(turn_ref) = turn.get("id").and_then(Value::as_str) else {
            return;
        };
        if let Some(items) = turn.get("items").and_then(Value::as_array) {
            for item in items {
                self.observe_peer_item(thread.as_str(), turn_ref, item);
            }
        }
    }
    pub(super) fn observe_peer_item_notification(&mut self, params: &Value) {
        let (Some(thread), Some(turn), Some(item)) = (
            params.get("threadId").and_then(Value::as_str),
            params.get("turnId").and_then(Value::as_str),
            params.get("item"),
        ) else {
            return;
        };
        if self
            .attached_thread
            .as_ref()
            .is_some_and(|(attached, _)| attached.as_str() == thread)
        {
            self.observe_peer_item(thread, turn, item);
        }
    }
    fn observe_peer_item(&mut self, thread: &str, turn: &str, item: &Value) {
        if !matches!(
            item.get("type").and_then(Value::as_str),
            Some("userMessage" | "functionCallOutput")
        ) {
            return;
        }
        if self
            .peer_inputs
            .as_ref()
            .is_none_or(|inputs| inputs.thread != thread || inputs.turn != turn)
        {
            self.peer_inputs = Some(PeerTurnInputs {
                thread: thread.to_owned(),
                turn: turn.to_owned(),
                ..PeerTurnInputs::default()
            });
        }
        self.peer_inputs
            .as_mut()
            .expect("inputs initialized")
            .add(item);
    }
}
