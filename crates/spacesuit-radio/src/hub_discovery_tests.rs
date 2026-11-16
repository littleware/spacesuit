use super::*;
use crate::hub::tests::{
    assert_exact_thread_resume_requests, config, environment, existing_driver_binding, idle_thread,
    project, provider, resumed_thread, root, scripted_driver,
};

fn fixture(name: &str) -> (HubConfig, HubRuntime, Context) {
    let config = config(name);
    let mut runtime = HubRuntime::open(&config).unwrap();
    let context = Context {
        provider: provider(),
        project: project(),
        environment: environment(),
    };
    let mut state = HubState::new();
    state.local_enable();
    state.register_provider(context.provider.clone()).unwrap();
    state.register_project(context.project.clone()).unwrap();
    state
        .bind_environment(None, context.environment.clone())
        .unwrap();
    runtime.commit(state).unwrap();
    (config, runtime, context)
}

fn task(number: u8, state: DriverThreadState) -> DriverThreadRecord {
    DriverThreadRecord {
        thread_ref: OpaqueRef::new(format!("019c1234-1234-7000-8000-123456789ab{number}")).unwrap(),
        thread_generation: 1,
        state,
        title: Some(BoundedText::new(format!("Native task {number}")).unwrap()),
        updated_at: RadioTimestamp::new("2026-11-15T20:00:00Z").unwrap(),
    }
}

// TC-ACC-RADIO-003: discovery attaches native work without a provider command,
// and the ordinary continuation path targets that same original task.
#[test]
fn native_tasks_are_discovered_once_and_continue_the_exact_thread_after_restart() {
    let name = "native-task-discovery";
    let (config, mut runtime, context) = fixture(name);
    let records = vec![
        task(1, DriverThreadState::Active),
        task(2, DriverThreadState::Active),
        task(3, DriverThreadState::Archived),
    ];
    let mut discovery = Discovery {
        catalog: Some((context.clone(), records.clone().into())),
        ..Discovery::default()
    };
    let mut posted = Vec::new();
    for _ in &records {
        discovery
            .step(
                &mut runtime,
                &config,
                &context.provider.provider_registration_id,
                |channel, request, text| {
                    assert_eq!(channel, &context.project.conversation_id);
                    assert_eq!(text, format!("Native task {}", posted.len() + 1));
                    assert!(!posted.contains(request));
                    posted.push(request.clone());
                    RadioId::new(format!("1700000000.00000{}", posted.len()))
                },
            )
            .unwrap();
    }
    assert_eq!(posted.len(), 2);
    assert_eq!(runtime.state.thread_count(), 2);
    let attachments = runtime
        .state
        .provider_attachments()
        .cloned()
        .collect::<Vec<_>>();
    drop(runtime);
    let mut runtime = HubRuntime::open(&config).unwrap();
    let mut discovery = Discovery {
        catalog: Some((context.clone(), records.clone().into())),
        ..Discovery::default()
    };
    for _ in &records {
        discovery
            .step(
                &mut runtime,
                &config,
                &context.provider.provider_registration_id,
                |_, _, _| panic!("existing tasks must retain their roots"),
            )
            .unwrap();
    }
    assert_eq!(
        runtime
            .state
            .provider_attachments()
            .cloned()
            .collect::<Vec<_>>(),
        attachments
    );
    // A later native task is discovered without disturbing either existing root.
    discovery.catalog = Some((
        context.clone(),
        vec![task(4, DriverThreadState::Active)].into(),
    ));
    discovery
        .step(
            &mut runtime,
            &config,
            &context.provider.provider_registration_id,
            |_, _, _| RadioId::new("1700000000.000004"),
        )
        .unwrap();
    assert_eq!(runtime.state.thread_count(), 3);
    let thread_id = RadioId::new(records[0].thread_ref.as_str()).unwrap();
    let route = runtime.state.thread(&thread_id).unwrap();
    let attachment = runtime
        .state
        .provider_attachment(&route.driver_route_id)
        .unwrap();
    let binding = persisted_attachment_binding(&runtime.state, attachment).unwrap();
    let (mut driver, output) = scripted_driver(
        &binding,
        context.environment.driver_compatibility.clone(),
        vec![
            idle_thread(thread_id.as_str()),
            resumed_thread(thread_id.as_str()),
            json!({"turn":{"id":"019c1234-1234-7000-8000-111111111111"}}),
        ],
        config.state_root.join("native-continuation"),
    );
    let driver_binding = existing_driver_binding(&driver, &binding);
    driver
        .dispatch(
            DriverCommandEnvelope::new(
                RadioId::new("continue-native").unwrap(),
                RadioId::new("continue-native-key").unwrap(),
                0,
                driver_binding,
                DriverCommand::resume(
                    Some(BoundedText::new("Continue this task").unwrap()),
                    vec![],
                )
                .unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
    assert_exact_thread_resume_requests(&output, thread_id.as_str());
    drop(driver);
    drop(runtime);
    fs::remove_dir_all(root(name)).unwrap();
}

#[test]
fn native_discovery_rejects_revoked_unavailable_and_replaced_routes_before_posting() {
    let name = "native-task-discovery-stale";
    let (_, mut runtime, context) = fixture(name);
    let saved = runtime.state.clone();
    for case in 0..4 {
        runtime.state = saved.clone();
        let mut observed = context.clone();
        match case {
            0 => {
                runtime
                    .state
                    .set_environment_ready(
                        &context.project.project_id,
                        &context.environment.environment_id,
                        false,
                    )
                    .unwrap();
            }
            1 => {
                observed.project.authorized_principals.clear();
            }
            2 => {
                observed.environment.app_server_instance_id = RadioId::new("other-server").unwrap();
            }
            3 => {
                observed.provider.owner_user_id = RadioId::new("other-owner").unwrap();
            }
            _ => unreachable!(),
        }
        attach_native_task(
            &mut runtime,
            &observed,
            &task(1, DriverThreadState::Active),
            |_, _, _| panic!("stale discovery must not publish"),
        )
        .unwrap();
        assert_eq!(runtime.state.thread_count(), 0);
        assert_eq!(runtime.state.provider_attachments().count(), 0);
    }
    drop(runtime);
    fs::remove_dir_all(root(name)).unwrap();
}

#[test]
fn a_delayed_native_catalog_does_not_block_the_provider_pump() {
    let name = "native-task-discovery-delayed";
    let (config, mut runtime, context) = fixture(name);
    let (send, receive) = mpsc::sync_channel(1);
    let mut discovery = Discovery {
        pending: Some(Pending {
            context: context.clone(),
            deadline: Arc::default(),
            worker: Some(thread::spawn(move || {
                receive.recv().unwrap();
                Ok(vec![task(1, DriverThreadState::Active)])
            })),
        }),
        ..Discovery::default()
    };
    let started = Instant::now();
    discovery
        .step(
            &mut runtime,
            &config,
            &context.provider.provider_registration_id,
            |_, _, _| panic!("catalog still pending"),
        )
        .unwrap();
    let elapsed = started.elapsed();
    send.send(()).unwrap();
    assert!(elapsed < Duration::from_millis(250));
    while !discovery
        .pending
        .as_ref()
        .unwrap()
        .worker
        .as_ref()
        .unwrap()
        .is_finished()
    {
        thread::sleep(Duration::from_millis(1));
    }
    let mut posted = false;
    discovery
        .step(
            &mut runtime,
            &config,
            &context.provider.provider_registration_id,
            |_, _, _| {
                posted = true;
                RadioId::new("1700000000.000001")
            },
        )
        .unwrap();
    assert!(posted);
    assert_eq!(runtime.state.thread_count(), 1);
    drop(discovery);
    drop(runtime);
    fs::remove_dir_all(root(name)).unwrap();
}

#[test]
fn native_catalog_rejects_ambiguous_thread_identities() {
    use crate::hub::tests::{install_environment_credential_for, resume_session_input};
    let name = "native-task-discovery-ambiguous";
    let (config, runtime, context) = fixture(name);
    install_environment_credential_for(
        &config,
        &context.environment.session.credential_ref,
        &context.environment.session.host,
    );
    let identity = AgentSessionIdentity::new(
        session_identifier(&context.project.project_id).unwrap(),
        session_identifier(&context.environment.environment_id).unwrap(),
        session_identifier(&context.environment.app_server_instance_id).unwrap(),
        context.environment.environment_generation,
    )
    .unwrap();
    // The fixture's other row has this same ID; neither row may be adopted.
    let id = RadioId::new("codex-thread-unrelated").unwrap();
    TEST_HUB_RESUME_SESSION_INPUT.with(|input| {
        *input.borrow_mut() = Some(resume_session_input(&identity, &id));
    });
    let error = inspect_hub_thread_catalog(
        &runtime.ssh_credentials,
        &context.environment,
        &id,
        &id,
        None,
    )
    .unwrap_err();
    assert_eq!(error.code, RadioErrorCode::Conflict);
    assert_eq!(runtime.state.thread_count(), 0);
    drop(runtime);
    fs::remove_dir_all(root(name)).unwrap();
}

#[test]
fn first_native_attachment_reads_its_current_task_before_provider_input() {
    use crate::hub::tests::{
        install_environment_credential_for, resume_session_frame, scripted_session_input,
        slack_identity,
    };
    use std::net::{TcpListener, TcpStream};
    let name = "native-task-first-attachment";
    let (config, mut runtime, context) = fixture(name);
    let record = task(1, DriverThreadState::Active);
    attach_native_task(&mut runtime, &context, &record, |_, _, text| {
        assert_eq!(text, "Native task 1");
        RadioId::new("1700000000.000001")
    })
    .unwrap();
    let attachment = runtime.state.provider_attachments().next().unwrap();
    let binding = persisted_attachment_binding(&runtime.state, attachment).unwrap();
    install_environment_credential_for(
        &config,
        &context.environment.session.credential_ref,
        &context.environment.session.host,
    );
    let identity = AgentSessionIdentity::new(
        session_identifier(&context.project.project_id).unwrap(),
        session_identifier(&context.environment.environment_id).unwrap(),
        session_identifier(&context.environment.app_server_instance_id).unwrap(),
        context.environment.environment_generation,
    )
    .unwrap();
    let mut read = idle_thread(record.thread_ref.as_str());
    let mut resume = resumed_thread(record.thread_ref.as_str());
    read["thread"]["name"] = json!("Native task 1");
    resume["thread"]["name"] = json!("Native task 1");
    let mut input = scripted_session_input(&identity, vec![read, resume]);
    input.extend(resume_session_frame(
        json!({
            "kind": "session-response",
            "requestId": "request-10",
            "outcome": "idle",
            "bodyLength": 0,
        }),
        &[],
    ));
    TEST_HUB_RESUME_SESSION_INPUT.with(|slot| {
        *slot.borrow_mut() = Some(input);
    });
    let http = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
    let (_server, _) = socket.accept().unwrap();
    let router = HubSlackRouter::new(SlackConnection::local_test_connection(
        client,
        http.local_addr().unwrap(),
        slack_identity(),
        RadioId::new("application-1").unwrap(),
    ));
    let port = router
        .route_port(
            binding.binding_id.clone(),
            context.project.notification_policy,
            context.provider.owner_user_id.clone(),
        )
        .unwrap();
    let service = open_hub_radio_service(
        &config.state_root,
        &config.secrets_root,
        &runtime.state,
        binding.clone(),
        port,
    )
    .unwrap();
    let snapshot = service
        .mission_control_agent()
        .expect("native task is observed before a provider message");
    assert_eq!(snapshot.title.as_deref(), Some("Native task 1"));
    assert_eq!(
        service
            .service
            .controller()
            .core()
            .binding()
            .codex_thread_ref,
        Some(record.thread_ref)
    );
    assert!(service.service.controller().core().active_turn().is_none());
    assert_eq!(runtime.state.thread_count(), 1);
    drop(service);
    drop(runtime);
    fs::remove_dir_all(root(name)).unwrap();
}
