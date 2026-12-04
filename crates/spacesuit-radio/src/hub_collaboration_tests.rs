//! TC-CON-RADIO-004 / TC-SEC-RADIO-005: current authority and bounded transport.
use super::*;
use crate::driver::collaboration::{CompletionKind, ExecutionSource, ReadinessKind};
use crate::{DriverRouteBinding, TurnTarget};
use protocol::payload::{Architecture, Artifact, Descriptor, Target};
use std::os::unix::fs::{PermissionsExt, symlink};

fn descriptor() -> Descriptor {
    Descriptor {
        version: protocol::payload::VERSION,
        release: "a".repeat(64),
        target: Target {
            architecture: Architecture::X86_64,
            artifacts: [
                ("spacesuit-collaboration-worker", 0o500),
                ("spacesuit-collaborate", 0o555),
                ("SKILL.md", 0o444),
            ]
            .into_iter()
            .map(|(name, mode)| Artifact {
                name: name.into(),
                sha256: "b".repeat(64),
                bytes: 1,
                mode,
            })
            .collect(),
        },
    }
}
fn registered() -> HubState {
    let mut state = HubState::new();
    state.local_enable();
    state
        .register_provider(crate::HubProviderRegistration {
            provider_registration_id: id("provider").unwrap(),
            provider_kind: id("slack").unwrap(),
            installation_id: crate::slack_transport::test_slack_installation_id(
                &id("tenant").unwrap(),
                &id("app").unwrap(),
            ),
            tenant_id: id("tenant").unwrap(),
            application_id: id("app").unwrap(),
            owner_user_id: id("owner").unwrap(),
            credential_ref: id("credential").unwrap(),
        })
        .unwrap();
    for name in ["project", "neighbor"] {
        state
            .register_project(crate::HubProjectRoute {
                project_id: id(name).unwrap(),
                display_name: Some(format!("Project {name}")),
                project_channel_registration_id: id(&format!("registration-{name}")).unwrap(),
                provider_registration_id: id("provider").unwrap(),
                conversation_id: id(&format!("channel-{name}")).unwrap(),
                default_environment_id: None,
                notification_policy: crate::ProjectNotificationPolicy::NeedsAttention,
                authorized_principals: [id("owner").unwrap()].into(),
            })
            .unwrap();
        state
            .configure_collaboration(crate::CollaborationRegistration {
                project_id: id(name).unwrap(),
                configuration: protocol::Configuration {
                    enabled: true,
                    instructions: String::new(),
                },
                descriptor: Some(descriptor()),
            })
            .unwrap();
        let environment = HubEnvironmentRoute {
            project_id: id(name).unwrap(),
            environment_id: id(&format!("environment-{name}")).unwrap(),
            session_name: None,
            route_generation: 1,
            environment_generation: 1,
            app_server_instance_id: id(&format!("server-{name}")).unwrap(),
            app_server_process_generation: 1,
            plan_fingerprint: Digest::of_text(name),
            driver_compatibility: crate::AcceptedDriverCompatibility::new(
                "0.160.0",
                Digest::of_text("runtime"),
                crate::DriverArchitecture::LinuxAmd64,
                crate::RequestUserInputCapability::UnsupportedFailVisible,
            )
            .unwrap(),
            session: crate::HubEnvironmentSessionRoute {
                host: id("environment.internal").unwrap(),
                port: 22,
                user: id("spacesuit").unwrap(),
                credential_ref: id(&format!("session-credential-{name}")).unwrap(),
            },
        };
        state.bind_environment(None, environment.clone()).unwrap();
        state
            .register_collaboration_environment(crate::CollaborationEnvironment {
                project_id: id(name).unwrap(),
                environment_id: environment.environment_id,
                environment_generation: 1,
                configuration_generation: 1,
                descriptor: descriptor(),
                ready: true,
                cleanup_pending: false,
            })
            .unwrap();
    }
    let mut metadata = state.collaboration().unwrap().clone();
    for (name, project) in &mut metadata.projects {
        project.binding = Some(CompanionBinding {
            provider_registration_id: id("provider").unwrap(),
            conversation_id: id(&format!("companion-{name}")).unwrap(),
            lobby_id: id("1700000000.000001").unwrap(),
        });
    }
    state.replace_collaboration(metadata).unwrap();
    state
}
fn call_context() -> (CallContext, NativeToolCompletion, wire::Request, String) {
    call_context_for(wire::Operation::Discover {
        query: None,
        cursor: None,
    })
}
fn call_context_for(
    operation: wire::Operation,
) -> (CallContext, NativeToolCompletion, wire::Request, String) {
    let state = registered();
    let environment = state
        .environment(&id("environment-project").unwrap())
        .unwrap();
    let route = DriverRouteBinding::new(
        id("observer").unwrap(),
        id("project").unwrap(),
        environment.environment_id.clone(),
        1,
        id("session").unwrap(),
        1,
        environment.app_server_instance_id.clone(),
        1,
        environment.plan_fingerprint.clone(),
        environment.driver_compatibility.digest().unwrap(),
    )
    .unwrap();
    let request = wire::Request {
        version: wire::VERSION,
        operation,
    };
    let challenge = wire::Challenge {
        kind: wire::RecordKind::Challenge,
        version: wire::VERSION,
        call_id: "b".repeat(32),
        request_digest: request.digest().unwrap(),
        challenge: "c".repeat(32),
        expires_at: now() + 120,
    };
    let source = NativeToolReadiness {
        contract_version: AuxiliaryVersion::Value,
        kind: ReadinessKind::Value,
        route: route.clone(),
        thread_ref: OpaqueRef::new("native-source-task").unwrap(),
        target: TurnTarget::new(OpaqueRef::new("native-source-turn").unwrap(), 1).unwrap(),
        item_ref: id("source-item").unwrap(),
        observation_connection: "d".repeat(32),
        call_id: challenge.call_id.clone(),
        request_digest: challenge.request_digest.clone(),
    };
    let executable = descriptor().command_path();
    let completion = NativeToolCompletion {
        contract_version: AuxiliaryVersion::Value,
        kind: CompletionKind::Value,
        route,
        thread_ref: source.thread_ref.clone(),
        target: source.target.clone(),
        item_ref: source.item_ref.clone(),
        observation_connection: source.observation_connection.clone(),
        source: ExecutionSource::Value,
        exit_code: 0,
        command: format!(
            "/bin/bash -lc '{executable} request {}'",
            request.encoded().unwrap()
        ),
        output: format!(
            "{}\n{}\n{}\n",
            wire::readiness(&challenge.call_id, &challenge.request_digest).unwrap(),
            challenge.confirmation().unwrap(),
            String::from_utf8(wire::canonical(&challenge.ticket()).unwrap()).unwrap()
        ),
    };
    let context = CallContext {
        source,
        binding: binding(&state, &id("project").unwrap()).unwrap(),
        release: descriptor().release,
        refresh: 1,
        challenge,
        submitted: false,
        _lease: Arc::<NativeContextBudget>::default().acquire().unwrap(),
    };
    (context, completion, request, executable)
}
struct Fixture {
    root: PathBuf,
    config: HubConfig,
}
fn restore(state: &HubState) -> HubState {
    let fixture = Fixture::new();
    let store = HubStateStore::open(&fixture.config.state_root).unwrap();
    store.write(state).unwrap();
    store.read().unwrap().unwrap()
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!("ss-communication-{}", nonce().unwrap()));
        fs::create_dir(&root).unwrap();
        let config = HubConfig::new(
            root.join("state"),
            root.join("secrets"),
            root.join("run/hub.sock"),
        )
        .unwrap();
        ensure_private_directory(&config.state_root).unwrap();
        ensure_private_directory(&config.secrets_root).unwrap();
        Self { root, config }
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn native_environment_eligibility_does_not_depend_on_an_ordinary_thread_attachment() {
    let mut state = registered();
    let environment = state
        .environment(&id("environment-project").unwrap())
        .unwrap()
        .clone();
    assert_eq!(state.thread_routes().count(), 0);
    assert!(deployed(&state, &environment));
    state
        .set_environment_ready(&environment.project_id, &environment.environment_id, false)
        .unwrap();
    assert!(!deployed(&state, &environment));
    state
        .set_environment_ready(&environment.project_id, &environment.environment_id, true)
        .unwrap();
    let mut advanced = environment;
    advanced.environment_generation += 1;
    assert!(!deployed(&state, &advanced));
    let own = binding(&state, &id("project").unwrap()).unwrap();
    let neighbor = binding(&state, &id("neighbor").unwrap()).unwrap();
    assert_ne!(
        own.agent("same-native-task").unwrap(),
        neighbor.agent("same-native-task").unwrap()
    );
    let request = wire::Request {
        version: wire::VERSION,
        operation: wire::Operation::Post {
            to: vec![neighbor.agent("native-other-task").unwrap()],
            text: "question".into(),
        },
    };
    assert!(request.validate_scope(&own).is_err());
}
#[test]
fn binding_requires_exact_current_registration_and_a_distinct_companion() {
    let state = registered();
    assert_eq!(
        binding(&state, &id("project").unwrap()).unwrap().space_id,
        "companion-project"
    );
    for crossed in ["provider", "conversation"] {
        let mut candidate = state.clone();
        let mut metadata = candidate.collaboration().unwrap().clone();
        let companion = metadata
            .projects
            .get_mut(&id("project").unwrap())
            .unwrap()
            .binding
            .as_mut()
            .unwrap();
        if crossed == "provider" {
            companion.provider_registration_id = id("different-provider").unwrap();
        } else {
            companion.conversation_id = id("channel-project").unwrap();
        }
        candidate.replace_collaboration(metadata).unwrap();
        assert!(binding(&candidate, &id("project").unwrap()).is_err());
    }
}
#[test]
fn challenged_completion_requires_every_current_native_source_coordinate() {
    let (context, completion, request, executable) = call_context();
    assert_eq!(
        context.request(&completion, &executable, now()).unwrap(),
        request
    );
    for boundary in [
        "environment",
        "route",
        "thread",
        "turn",
        "generation",
        "item",
        "connection",
        "exit",
        "command",
        "nonce",
    ] {
        let mut crossed = completion.clone();
        match boundary {
            "environment" => crossed.route.environment_id = id("environment-neighbor").unwrap(),
            "route" => crossed.route.agent_session_connection_generation += 1,
            "thread" => crossed.thread_ref = OpaqueRef::new("native-other-task").unwrap(),
            "turn" => crossed.target.turn_ref = OpaqueRef::new("native-other-turn").unwrap(),
            "generation" => crossed.target.turn_generation += 1,
            "item" => crossed.item_ref = id("different-item").unwrap(),
            "connection" => crossed.observation_connection = "e".repeat(32),
            "exit" => crossed.exit_code = 1,
            "command" => crossed.command = "echo copied output".into(),
            "nonce" => {
                crossed.output = crossed
                    .output
                    .replace(&context.challenge.challenge, &"f".repeat(32))
            }
            _ => unreachable!(),
        }
        assert!(
            context.request(&crossed, &executable, now()).is_err(),
            "{boundary}"
        );
    }
    assert!(
        context
            .request(&completion, &executable, context.challenge.expires_at)
            .is_err()
    );
    let mut consumed = context;
    consumed.submitted = true;
    assert!(consumed.request(&completion, &executable, now()).is_err());
}
#[test]
fn verified_completion_preserves_scope_denial_for_the_tool_result() {
    let foreign = binding(&registered(), &id("neighbor").unwrap()).unwrap();
    let conversation = wire::ReferenceData {
        version: 1,
        provider_kind: foreign.provider_kind.clone(),
        tenant_id: foreign.tenant_id.clone(),
        space_id: foreign.space_id.clone(),
        kind: wire::ReferenceKind::Conversation,
        object_id: "1700000000.000002".into(),
        root_id: None,
    }
    .reference()
    .unwrap();
    let cursor = wire::CursorData::ProviderList {
        version: 1,
        space_hash: foreign.space_hash(),
        configuration_generation: foreign.configuration_generation,
        native_cursor: "next-page".into(),
        state: wire::ListState::Open,
    }
    .encoded()
    .unwrap();
    for operation in [
        wire::Operation::Read {
            conversation,
            cursor: None,
            page_size: Some(1),
        },
        wire::Operation::Post {
            to: vec![foreign.agent("native-other-task").unwrap()],
            text: "question".into(),
        },
        wire::Operation::List {
            cursor: Some(cursor),
            page_size: Some(1),
            state: Some(wire::ListState::Open),
        },
    ] {
        let expected_code = if matches!(&operation, wire::Operation::List { .. }) {
            wire::ErrorCode::StaleCursor
        } else {
            wire::ErrorCode::Unauthorized
        };
        let (context, completion, _, executable) = call_context_for(operation);
        let request = context
            .request(&completion, &executable, now())
            .expect("verified native completion must reach scope-result handling");
        let failure = wire::Failure::from(request.validate_scope(&context.binding).unwrap_err());
        assert_eq!(failure.code, expected_code);
        assert_eq!(failure.submission, wire::Submission::NotSubmitted);
        let mut forged = completion;
        forged.observation_connection = "e".repeat(32);
        assert!(context.request(&forged, &executable, now()).is_err());
    }
}
#[test]
fn current_context_cannot_be_restored_from_history_or_a_different_connection() {
    let (context, _, _, _) = call_context();
    assert!(!context_current(&registered(), &BTreeMap::new(), &context));
    let mut disabled = registered();
    disabled.local_disable();
    disabled.local_enable();
    assert!(binding(&disabled, &id("project").unwrap()).is_err());
    assert!(
        disabled.collaboration().unwrap().projects[&id("project").unwrap()]
            .binding
            .is_some()
    );
}
#[test]
fn owner_event_admission_is_durable_scoped_and_idempotent() {
    let mut state = registered();
    let provider = id("provider").unwrap();
    let channel = id("companion-project").unwrap();
    let event = id("owner-event").unwrap();
    let digest = Digest::of_text("provider-coordinates");
    assert!(
        state
            .remember_event(&provider, &channel, event.clone(), digest.clone())
            .unwrap()
    );
    let mut restored = restore(&state);
    assert!(
        !restored
            .remember_event(&provider, &channel, event.clone(), digest)
            .unwrap()
    );
    assert!(
        restored
            .remember_event(&provider, &channel, event, Digest::of_text("crossed"))
            .is_err()
    );
    assert!(
        restored
            .remember_event(
                &provider,
                &id("foreign-channel").unwrap(),
                id("other-event").unwrap(),
                Digest::of_text("coords")
            )
            .is_err()
    );
}
#[test]
fn transport_cleanup_removes_only_exact_owned_single_link_files() {
    let fixture = Fixture::new();
    let call = "a".repeat(32);
    assert!(transport_path(&fixture.config, "../outside", false).is_err());
    let path = transport_path(&fixture.config, &call, false).unwrap();
    let outside = fixture.root.join("foreign");
    fs::write(&outside, b"retain").unwrap();
    symlink(&outside, &path).unwrap();
    assert!(remove_transport(&fixture.config, &path).is_err());
    assert_eq!(fs::read(&outside).unwrap(), b"retain");
    fs::remove_file(&path).unwrap();
    fs::hard_link(&outside, &path).unwrap();
    assert!(remove_transport(&fixture.config, &path).is_err());
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"challenge").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(remove_transport(&fixture.config, &path).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    remove_transport(&fixture.config, &path).unwrap();
    assert!(!path.exists());
    remove_transport(&fixture.config, &path).unwrap();
    assert_eq!(fs::read(&outside).unwrap(), b"retain");
}

#[test]
fn companion_socket_messages_never_become_ordinary_task_inputs_or_controls() {
    use std::net::{TcpListener, TcpStream};
    use tungstenite::{Message, WebSocket, protocol::Role};
    for (feature_enabled, owner, text, accepted) in [
        (true, "owner", "stop".to_owned(), true),
        (true, "owner", "&lt;".repeat(wire::MAX_TEXT), true),
        (true, "different-owner", "stop".to_owned(), false),
        (false, "owner", "stop".to_owned(), false),
    ] {
        let fixture = Fixture::new();
        let mut runtime = HubRuntime::open(&fixture.config).unwrap();
        let mut state = registered();
        if !feature_enabled {
            state.local_disable();
        }
        runtime.commit(state).unwrap();
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        http.set_nonblocking(true).unwrap();
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (server, _) = socket.accept().unwrap();
        let mut server = WebSocket::from_raw_socket(server, Role::Server, None);
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http.local_addr().unwrap(),
            crate::SlackAuthIdentity {
                team_id: id("tenant").unwrap(),
                bot_user_id: id("bot-user").unwrap(),
                bot_id: id("bot").unwrap(),
            },
            id("app").unwrap(),
        ));
        let observed = RadioTimestamp::new(jiff::Timestamp::now().to_string()).unwrap();
        server
            .send(Message::text(
                serde_json::json!({"type":"hello","connection_info":{"app_id":"app"}}).to_string(),
            ))
            .unwrap();
        router
            .route_once(
                observed.clone(),
                &mut runtime.state,
                &runtime.store,
                &mut BTreeMap::new(),
                &runtime.mission_control_correlations,
                None,
            )
            .unwrap();
        server.send(Message::text(serde_json::json!({
            "type":"events_api","envelope_id":"owner-delivery","payload":{
                "api_app_id":"app","team_id":"tenant","event":{
                    "type":"message","user":owner,"channel":"companion-project",
                    "thread_ts":"1700000000.000001","ts":format!("{}.000002",now()),"text":text
                }
            }
        }).to_string())).unwrap();
        let step = router
            .route_once(
                observed,
                &mut runtime.state,
                &runtime.store,
                &mut BTreeMap::new(),
                &runtime.mission_control_correlations,
                None,
            )
            .unwrap();
        if accepted {
            assert!(matches!(step, HubSlackPumpStep::Idle));
            let shared = router.shared.borrow();
            assert_eq!(shared.collaboration_incoming.len(), 1);
            let queued = &shared.collaboration_incoming[0];
            assert_eq!(queued.project, id("project").unwrap());
            assert_eq!(queued.root, id("1700000000.000001").unwrap());
        } else {
            assert!(matches!(step, HubSlackPumpStep::PermanentlyRejected { .. }));
            assert!(router.shared.borrow().collaboration_incoming.is_empty());
        }
        assert_eq!(router.queued_deliveries(), 0);
        assert_eq!(runtime.state.thread_routes().count(), 0);
        assert_eq!(runtime.state.mode().enabled(), feature_enabled);
        assert!(
            matches!(http.accept(),Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
        );
    }
}
#[test]
fn disable_settles_completed_transport_cleanup_and_keeps_provider_history_binding() {
    let fixture = Fixture::new();
    let mut runtime = HubRuntime::open(&fixture.config).unwrap();
    let mut state = registered();
    state.local_disable();
    let mut metadata = state.collaboration().unwrap().clone();
    for deployment in metadata.environments.values_mut() {
        deployment.cleanup_pending = false;
    }
    state.replace_collaboration(metadata).unwrap();
    runtime.commit(state).unwrap();
    let mut collaboration = Collaboration::default();
    collaboration
        .step(&mut runtime, None, &fixture.config, 0)
        .unwrap();
    assert!(collaboration.observers.is_empty());
    assert!(collaboration.contexts.is_empty());
    assert!(collaboration.worker.is_none());
    assert_eq!(collaboration.wait_bound(), None);
    let restored = runtime.store.read().unwrap().unwrap();
    assert!(
        restored
            .collaboration()
            .unwrap()
            .projects
            .values()
            .all(|p| !p.cleanup_pending && p.binding.is_some())
    );
}
#[test]
fn retirement_progress_and_provider_rate_limit_survive_bounded_steps() {
    let fixture = Fixture::new();
    let mut runtime = HubRuntime::open(&fixture.config).unwrap();
    runtime.commit(registered()).unwrap();
    let project = id("project").unwrap();
    let own = binding(&runtime.state, &project).unwrap();
    let mut metadata = runtime.state.collaboration().unwrap().clone();
    let progress = &mut metadata.projects.get_mut(&project).unwrap().reconciliation;
    progress.pending = true;
    progress.rescan = false;
    runtime.state.replace_collaboration(metadata).unwrap();
    let mut collaboration = Collaboration::default();
    collaboration.scans.insert(
        project.clone(),
        Scan {
            entries: vec![],
            next_cursor: None,
            index: 0,
            check: None,
            binding: own,
        },
    );
    collaboration
        .request_reconciliation(&mut runtime, &project)
        .unwrap();
    assert!(
        runtime.state.collaboration().unwrap().projects[&project]
            .reconciliation
            .rescan
    );
    let failure = wire::Failure {
        retry_after_ms: Some(90_000),
        ..wire::Failure::new(wire::ErrorCode::RateLimited)
    };
    collaboration
        .retirement_failure(&mut runtime, &project, &failure)
        .unwrap();
    let progress = &runtime.state.collaboration().unwrap().projects[&project].reconciliation;
    assert!(progress.pending);
    assert_eq!(progress.failure, Some(wire::ErrorCode::RateLimited));
    let delay = collaboration.retry[&format!("retirement:{project}")]
        .0
        .saturating_duration_since(Instant::now());
    assert!(delay > Duration::from_secs(89));
    assert!(delay <= Duration::from_secs(90));
    assert!(
        restore(&runtime.state).collaboration().unwrap().projects[&project]
            .reconciliation
            .pending
    );
}
