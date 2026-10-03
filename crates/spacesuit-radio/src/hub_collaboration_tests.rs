//! TC-CON-RADIO-004 / TC-SEC-RADIO-005: independently reject unsafe proposals.
use super::*;

fn registered_tasks() -> HubState {
    let mut state = HubState::new();
    state.local_enable();
    state
        .register_provider(crate::HubProviderRegistration {
            provider_registration_id: id("provider").unwrap(),
            provider_kind: id("slack").unwrap(),
            installation_id: id("installation").unwrap(),
            tenant_id: id("tenant").unwrap(),
            application_id: id("application").unwrap(),
            owner_user_id: id("owner").unwrap(),
            credential_ref: id("provider-credential").unwrap(),
        })
        .unwrap();
    state
        .register_project(crate::HubProjectRoute {
            project_id: id("project").unwrap(),
            display_name: Some("Project".into()),
            project_channel_registration_id: id("project-channel").unwrap(),
            provider_registration_id: id("provider").unwrap(),
            conversation_id: id("channel").unwrap(),
            default_environment_id: None,
            notification_policy: crate::ProjectNotificationPolicy::NeedsAttention,
            authorized_principals: [id("owner").unwrap()].into(),
        })
        .unwrap();
    state
        .bind_environment(
            None,
            HubEnvironmentRoute {
                project_id: id("project").unwrap(),
                environment_id: id("environment").unwrap(),
                session_name: None,
                route_generation: 1,
                environment_generation: 1,
                app_server_instance_id: id("app-server").unwrap(),
                app_server_process_generation: 1,
                plan_fingerprint: Digest::of_text("plan"),
                driver_compatibility: crate::AcceptedDriverCompatibility::new(
                    "0.150.0",
                    Digest::of_text("runtime"),
                    crate::DriverArchitecture::LinuxAmd64,
                    crate::RequestUserInputCapability::UnsupportedFailVisible,
                )
                .unwrap(),
                session: crate::HubEnvironmentSessionRoute {
                    host: id("environment.internal").unwrap(),
                    port: 22,
                    user: id("spacesuit").unwrap(),
                    credential_ref: id("environment-credential").unwrap(),
                },
            },
        )
        .unwrap();
    for name in ["source", "recipient"] {
        state
            .bind_thread(
                id("project").unwrap(),
                id("environment").unwrap(),
                id(&format!("thread-{name}")).unwrap(),
                id(&format!("driver-{name}")).unwrap(),
                None,
                1,
                1,
                crate::RadioFence::new(1).unwrap(),
            )
            .unwrap();
    }
    // Identity remains observable in internal facts while deployment is unavailable.
    state
        .replace_collaboration(HubCollaborationState {
            projects: BTreeMap::from([(
                id("project").unwrap(),
                crate::CollaborationProject {
                    configuration: wire::Configuration::default(),
                    generation: 1,
                    descriptor: None,
                    cleanup_pending: false,
                    refresh: 1,
                },
            )]),
            ..Default::default()
        })
        .unwrap();
    state
}

#[test]
fn codex_updates_preserve_task_identity_and_unknown_delivery_history() {
    let mut state = registered_tasks();
    let before = facts(&state, None, &id("project").unwrap()).unwrap();
    assert_eq!(before.participants.len(), 2);
    assert!(before.participants.iter().all(|p| !p.ready));
    let task = before.participants[0].clone();
    let guard = wire::Guard {
        participant: task.clone(),
        message: "a".repeat(64),
        attempt: "b".repeat(64),
    };
    let mut metadata = state.collaboration().unwrap().clone();
    metadata.policy.guards.push(guard.clone());
    state.replace_collaboration(metadata).unwrap();
    let mut current = state
        .environment(&id("environment").unwrap())
        .unwrap()
        .clone();
    current.route_generation += 1;
    current.environment_generation += 1;
    current.app_server_process_generation += 1;
    current.app_server_instance_id = id("updated-app-server").unwrap();
    current.driver_compatibility = crate::AcceptedDriverCompatibility::new(
        "0.160.0",
        Digest::of_text("updated-runtime"),
        crate::DriverArchitecture::LinuxAmd64,
        crate::RequestUserInputCapability::UnsupportedFailVisible,
    )
    .unwrap();
    state.bind_environment(Some(1), current.clone()).unwrap();
    state = serde_json::from_slice(&wire::canonical(&state).unwrap()).unwrap();
    let after = facts(&state, None, &id("project").unwrap()).unwrap();
    assert_eq!(before.participants, after.participants);
    assert!(task.same_task(&task_participant(&current, &task.thread, true).unwrap()));
    assert_ne!(after.participants[0].id, after.participants[1].id);
    assert_eq!(state.collaboration().unwrap().policy.guards, vec![guard]);
    let before_cleanup = state.clone();
    assert!(
        state
            .retire_deleted_collaboration_environment(
                &id("project").unwrap(),
                &id("environment").unwrap(),
            )
            .is_err()
    );
    assert_eq!(state, before_cleanup);
}

#[test]
fn only_confirmed_task_deletion_retires_that_tasks_hold() {
    let mut state = registered_tasks();
    let tasks = facts(&state, None, &id("project").unwrap())
        .unwrap()
        .participants;
    let guards = tasks
        .iter()
        .map(|participant| wire::Guard {
            participant: participant.clone(),
            message: "a".repeat(64),
            attempt: "b".repeat(64),
        })
        .collect::<Vec<_>>();
    let mut metadata = state.collaboration().unwrap().clone();
    metadata.policy.guards = guards.clone();
    state.replace_collaboration(metadata).unwrap();
    let task = state
        .thread(&id(&tasks[0].thread).unwrap())
        .unwrap()
        .clone();
    let mut saturated = state.clone();
    let mut full = saturated.collaboration().unwrap().clone();
    full.policy.revision = u64::MAX;
    saturated.replace_collaboration(full).unwrap();
    let before = saturated.clone();
    assert!(
        saturated
            .tombstone_thread(
                &task.codex_thread_id,
                &task.driver_route_id,
                1,
                2,
                task.radio_fence,
                crate::ThreadLifecycle::Deleted,
            )
            .is_err()
    );
    assert_eq!(saturated, before);
    assert!(
        state
            .retire_deleted_collaboration_task(&task.project_id, &task.codex_thread_id)
            .is_err()
    );
    state
        .tombstone_thread(
            &task.codex_thread_id,
            &task.driver_route_id,
            1,
            2,
            task.radio_fence,
            crate::ThreadLifecycle::Archived,
        )
        .unwrap();
    assert_eq!(state.collaboration().unwrap().policy.guards, guards);
    state
        .tombstone_thread(
            &task.codex_thread_id,
            &task.driver_route_id,
            1,
            2,
            task.radio_fence,
            crate::ThreadLifecycle::Deleted,
        )
        .unwrap();
    assert_eq!(
        state.collaboration().unwrap().policy.guards,
        vec![guards[1].clone()]
    );
    let restored: HubState = serde_json::from_slice(&wire::canonical(&state).unwrap()).unwrap();
    assert_eq!(restored, state);
}

#[test]
fn idle_and_fully_disabled_collaboration_schedule_no_periodic_work() {
    let mut collaboration = Collaboration::default();
    assert_eq!(collaboration.wait_bound(), None);
    collaboration.due.insert(id("project").unwrap(), now());
    assert_eq!(collaboration.wait_bound(), None);
    collaboration.retry_at = Some(Instant::now() + Duration::from_secs(5));
    assert!(collaboration.wait_bound().unwrap() > Duration::from_secs(4));
    collaboration.exhausted = true;
    assert_eq!(collaboration.wait_bound(), None);
}

#[test]
fn retired_unknown_history_does_not_keep_a_disabled_worker_alive() {
    let (input, _) = fixture();
    let mut metadata = HubCollaborationState {
        policy: input.state,
        ..Default::default()
    };
    let project = metadata.policy.projects.get_mut("project").unwrap();
    project.rooms[0].closed = true;
    project.messages[0].recipients[0].disposition = wire::Delivery::Unknown;
    assert!(disabled_settled(&metadata));
    metadata
        .policy
        .projects
        .get_mut("project")
        .unwrap()
        .messages[0]
        .recipients[0]
        .disposition = wire::Delivery::Attempting;
    assert!(!disabled_settled(&metadata));
}

#[test]
fn confirmed_environment_deletion_retires_only_its_tasks_delivery_holds() {
    let (input, _) = fixture();
    let original = input.facts.participants[1].clone();
    let mut neighbor = original.clone();
    neighbor.environment = "neighbor-environment".into();
    neighbor.thread = "neighbor-task".into();
    neighbor.id = "neighbor-agent".into();
    let mut foreign = original.clone();
    foreign.project = "foreign".into();
    let guard = |participant: Participant| wire::Guard {
        participant,
        message: "a".repeat(64),
        attempt: "b".repeat(64),
    };
    let metadata = HubCollaborationState {
        policy: wire::State {
            guards: vec![
                guard(original.clone()),
                guard(neighbor.clone()),
                guard(foreign.clone()),
            ],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut state = HubState::new();
    state.replace_collaboration(metadata).unwrap();
    state
        .retire_deleted_collaboration_environment(
            &id("project").unwrap(),
            &id(&original.environment).unwrap(),
        )
        .unwrap();
    assert_eq!(
        state.collaboration().unwrap().policy.guards,
        vec![guard(neighbor), guard(foreign)]
    );
}

fn fixture() -> (wire::Evaluate, wire::Proposal) {
    let participant = |name: &str| Participant {
        id: name.into(),
        project: "project".into(),
        environment: format!("env-{name}"),
        thread: format!("thread-{name}"),
        description: String::new(),
        ready: true,
    };
    let source = participant("source");
    let recipient = participant("recipient");
    let room = wire::Room {
        id: "a".repeat(64),
        kind: wire::RoomKind::Direct,
        scope: wire::RoomScope::Consultation,
        members: vec![source.clone(), recipient.clone()],
        generation: 1,
        created_at: 1000,
        touched_at: 1000,
        expires_at: 1500,
        mirror: wire::Publication::Confirmed,
        closed: false,
    };
    let message = wire::Message {
        id: "b".repeat(64),
        request_id: "request".into(),
        room: room.id.clone(),
        room_generation: 1,
        source: wire::Source::Agent {
            participant: source.clone(),
        },
        body_ref: "c".repeat(64),
        body_digest: wire::digest(b"Advice"),
        created_at: 1000,
        expires_at: 1400,
        position: 1,
        mirror: wire::Publication::Confirmed,
        recipients: vec![wire::Recipient {
            participant: recipient.clone(),
            disposition: wire::Delivery::Queued,
            attempts: 0,
            last_attempt_at: 0,
            attempt: None,
        }],
        body_removed: false,
    };
    let project = wire::ProjectState {
        configuration_generation: 1,
        rooms: vec![room],
        messages: vec![message.clone()],
        next_position: 1,
        ..wire::ProjectState::default()
    };
    let state = wire::State {
        revision: 4,
        projects: BTreeMap::from([("project".into(), project)]),
        ..wire::State::default()
    };
    let facts = wire::Facts {
        project: "project".into(),
        configuration: wire::Configuration {
            enabled: true,
            ..wire::Configuration::default()
        },
        configuration_generation: 1,
        participants: vec![source, recipient.clone()],
        mirror_ready: true,
        now: 1100,
    };
    let input = wire::Evaluate {
        correlation: wire::Correlation {
            version: wire::WORKER_VERSION,
            release: "d".repeat(64),
            worker_generation: 1,
            request_sequence: 2,
            configuration_generation: 1,
            state_revision: 4,
        },
        state,
        facts,
        event: Event::Drive,
    };
    let attempt = "e".repeat(64);
    let mut proposal = wire::Proposal {
        correlation: input.correlation.clone(),
        state: input.state.clone(),
        deadline: Some(1400),
        failure: None,
        actions: vec![Action::Deliver {
            message: message.id,
            recipient,
            attempt: attempt.clone(),
            body_ref: message.body_ref,
            source: message.source,
        }],
    };
    proposal.state.revision = 5;
    let next = &mut proposal.state.projects.get_mut("project").unwrap().messages[0].recipients[0];
    next.disposition = wire::Delivery::Attempting;
    next.attempts = 1;
    next.last_attempt_at = 1100;
    next.attempt = Some(attempt);
    (input, proposal)
}

#[test]
fn worker_cannot_rewrite_admitted_content_identity_deadline_or_snapshot() {
    let (input, proposal) = fixture();
    validate_proposal(&input, &proposal, &input.facts).unwrap();
    for field in [
        "body",
        "expiry",
        "source",
        "snapshot",
        "position",
        "project",
        "correlation",
    ] {
        let mut forged = proposal.clone();
        let message = &mut forged.state.projects.get_mut("project").unwrap().messages[0];
        match field {
            "body" => message.body_ref = "f".repeat(64),
            "expiry" => message.expires_at += 1,
            "source" => message.source = wire::Source::Owner,
            "snapshot" => message.recipients[0].participant.thread = "another-thread".into(),
            "position" => message.position += 1,
            "project" => {
                forged
                    .state
                    .projects
                    .insert("other".into(), input.state.projects["project"].clone());
            }
            "correlation" => forged.correlation.request_sequence += 1,
            _ => unreachable!(),
        }
        assert!(
            validate_proposal(&input, &forged, &input.facts).is_err(),
            "{field}"
        );
    }
}

#[test]
fn owner_mirror_repair_cannot_change_room_identity_or_membership() {
    let (mut input, mut proposal) = fixture();
    let room = input.state.projects["project"].rooms[0].id.clone();
    input.event = Event::ReattachMirror {
        room: room.clone(),
        generation: 1,
    };
    proposal.state = input.state.clone();
    proposal.state.revision += 1;
    proposal.state.projects.get_mut("project").unwrap().rooms[0].mirror =
        wire::Publication::Attempting;
    proposal.state.projects.get_mut("project").unwrap().messages[0].recipients[0].disposition =
        wire::Delivery::Revoked;
    proposal.actions = vec![Action::CreateMirror { room }];
    validate_proposal(&input, &proposal, &input.facts).unwrap();
    let mut crossed = proposal.clone();
    crossed.state.projects.get_mut("project").unwrap().rooms[0]
        .members
        .swap(0, 1);
    assert!(validate_proposal(&input, &crossed, &input.facts).is_err());
    let mut crossed = proposal;
    crossed.state.projects.get_mut("project").unwrap().rooms[0].generation += 1;
    assert!(validate_proposal(&input, &crossed, &input.facts).is_err());
}

#[test]
fn worker_cannot_resend_a_persisted_attempt_or_clear_an_unsettled_hold() {
    let (mut input, proposal) = fixture();
    input.state = proposal.state.clone();
    input.correlation.state_revision = input.state.revision;
    let mut replay = proposal.clone();
    replay.correlation = input.correlation.clone();
    replay.state.revision += 1;
    assert!(validate_proposal(&input, &replay, &input.facts).is_err());

    let (mut input, mut proposal) = fixture();
    let guard = wire::Guard {
        participant: input.facts.participants[1].clone(),
        message: "b".repeat(64),
        attempt: "f".repeat(64),
    };
    input.state.guards.push(guard.clone());
    proposal.actions.clear();
    proposal.state = input.state.clone();
    proposal.state.revision += 1;
    proposal.state.guards.clear();
    assert!(validate_proposal(&input, &proposal, &input.facts).is_err());
    proposal.state.guards.push(guard);
    validate_proposal(&input, &proposal, &input.facts).unwrap();
}

#[test]
fn metadata_rejects_duplicate_destinations_and_escaping_content_references() {
    let (input, _) = fixture();
    let mut duplicate = input.state.clone();
    let recipients = &mut duplicate.projects.get_mut("project").unwrap().messages[0].recipients;
    recipients.push(recipients[0].clone());
    assert!(duplicate.validate_bounds().is_err());
    let mut escaping = input.state;
    escaping.projects.get_mut("project").unwrap().messages[0].body_ref = "../other".into();
    assert!(escaping.validate_bounds().is_err());
}

/// TC-ACC-RADIO-004 D1-A04/A05 and TC-CON-RADIO-004 D1-A10/A13/A14:
/// execute the release child through the production Hub loop, including crash
/// exhaustion, explicit refresh and compatible replacement without a provider.
#[test]
#[ignore = "requires SPACESUIT_COLLABORATION_TEST_BUNDLE built for the current Linux architecture"]
fn release_worker_is_shared_and_final_revocation_reaps_without_provider() {
    use std::os::unix::fs::PermissionsExt;
    use wire::payload::{Architecture, Bundle, WORKER_NAME};
    let bundle_path = std::env::var("SPACESUIT_COLLABORATION_TEST_BUNDLE")
        .expect("provide the verified release bundle");
    let bundle: Bundle = serde_json::from_slice(&fs::read(bundle_path).unwrap()).unwrap();
    bundle.validate().unwrap();
    let architecture = Architecture::current().unwrap();
    let mut descriptor = bundle.descriptor(architecture).unwrap();
    let root =
        std::env::temp_dir().join(format!("ss-collaboration-release-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let config = HubConfig::new(
        root.join("state"),
        root.join("secrets"),
        root.join("run/hub.sock"),
    )
    .unwrap();
    let mut runtime = HubRuntime::open(&config).unwrap();
    let directory = config
        .state_root
        .join("collaboration")
        .join(&descriptor.release);
    fs::create_dir_all(&directory).unwrap();
    for path in [config.state_root.join("collaboration"), directory.clone()] {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    let executable = directory.join(WORKER_NAME);
    fs::write(&executable, bundle.file(architecture, WORKER_NAME).unwrap()).unwrap();
    fs::set_permissions(executable, fs::Permissions::from_mode(0o500)).unwrap();
    let mut next = runtime.state.clone();
    next.local_enable();
    next.register_provider(crate::HubProviderRegistration {
        provider_registration_id: id("provider").unwrap(),
        provider_kind: id("slack").unwrap(),
        installation_id: id("installation").unwrap(),
        tenant_id: id("tenant").unwrap(),
        application_id: id("application").unwrap(),
        owner_user_id: id("owner").unwrap(),
        credential_ref: id("credential").unwrap(),
    })
    .unwrap();
    for name in ["project", "neighbor"] {
        next.register_project(crate::HubProjectRoute {
            project_id: id(name).unwrap(),
            display_name: Some(name.to_owned()),
            project_channel_registration_id: id(&format!("route-{name}")).unwrap(),
            provider_registration_id: id("provider").unwrap(),
            conversation_id: id(&format!("channel-{name}")).unwrap(),
            default_environment_id: None,
            notification_policy: crate::ProjectNotificationPolicy::NeedsAttention,
            authorized_principals: [id("owner").unwrap()].into(),
        })
        .unwrap();
        next.configure_collaboration(crate::CollaborationRegistration {
            project_id: id(name).unwrap(),
            descriptor: Some(descriptor.clone()),
            configuration: wire::Configuration {
                enabled: true,
                ..Default::default()
            },
        })
        .unwrap();
    }
    runtime.commit(next).unwrap();
    let mut collaboration = Collaboration::default();
    let startup = Instant::now();
    while collaboration.recovered.len() < 2 || collaboration.pending.is_some() {
        assert!(startup.elapsed() < Duration::from_secs(5));
        collaboration.step(&mut runtime, None, &config).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(collaboration.generation, 1);
    assert_eq!(collaboration.starts.len(), 1);
    assert_eq!(collaboration.wait_bound(), None);

    // Retained uncertainty must outlive both worker crashes and replacement.
    let (input, _) = fixture();
    let guard = wire::Guard {
        participant: input.facts.participants[1].clone(),
        message: "d".repeat(64),
        attempt: "e".repeat(64),
    };
    let mut metadata = runtime.state.collaboration().unwrap().clone();
    metadata.policy.guards.push(guard.clone());
    let mut next = runtime.state.clone();
    next.replace_collaboration(metadata).unwrap();
    runtime.commit(next).unwrap();
    for failure in 1..=RESTART_LIMIT {
        let stopped = Instant::now();
        while !collaboration.worker.as_mut().unwrap().stop() {
            assert!(stopped.elapsed() < Duration::from_secs(1));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(collaboration.step(&mut runtime, None, &config).is_err());
        assert_eq!(collaboration.starts.len(), failure);
        assert!(collaboration.wait_bound().unwrap() > Duration::from_millis(500));
        let recovered = Instant::now();
        loop {
            assert!(recovered.elapsed() < Duration::from_secs(5));
            collaboration.step(&mut runtime, None, &config).unwrap();
            if collaboration.exhausted
                || (collaboration.recovered.len() == 2 && collaboration.pending.is_none())
            {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            runtime.state.collaboration().unwrap().policy.guards,
            vec![guard.clone()]
        );
    }
    assert!(collaboration.exhausted);
    assert!(collaboration.worker.is_none());
    assert_eq!(collaboration.generation, RESTART_LIMIT as u64);
    assert_eq!(collaboration.wait_bound(), None);

    // An explicit same-configuration refresh restores availability without
    // silently changing the project's permission generation.
    let mut next = runtime.state.clone();
    assert_eq!(
        next.configure_collaboration(crate::CollaborationRegistration {
            project_id: id("project").unwrap(),
            descriptor: Some(descriptor.clone()),
            configuration: wire::Configuration {
                enabled: true,
                ..Default::default()
            },
        })
        .unwrap(),
        1
    );
    runtime.commit(next).unwrap();
    let refreshed = Instant::now();
    while collaboration.worker.is_none()
        || collaboration.recovered.len() < 2
        || collaboration.pending.is_some()
    {
        assert!(refreshed.elapsed() < Duration::from_secs(5));
        collaboration.step(&mut runtime, None, &config).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(!collaboration.exhausted);
    assert_eq!(collaboration.starts.len(), 1);

    let mut compatible = bundle.clone();
    compatible
        .manifest
        .release_version
        .push_str("+compatible-test");
    descriptor = compatible.descriptor(architecture).unwrap();
    let replacement = config
        .state_root
        .join("collaboration")
        .join(&descriptor.release);
    fs::create_dir(&replacement).unwrap();
    fs::set_permissions(&replacement, fs::Permissions::from_mode(0o700)).unwrap();
    let executable = replacement.join(WORKER_NAME);
    fs::write(
        &executable,
        compatible.file(architecture, WORKER_NAME).unwrap(),
    )
    .unwrap();
    fs::set_permissions(executable, fs::Permissions::from_mode(0o500)).unwrap();
    let mut next = runtime.state.clone();
    next.set_collaboration_payload(descriptor.clone()).unwrap();
    runtime.commit(next).unwrap();
    let replaced = Instant::now();
    while collaboration.release.as_deref() != Some(&descriptor.release)
        || collaboration.recovered.len() < 2
        || collaboration.pending.is_some()
    {
        assert!(replaced.elapsed() < Duration::from_secs(5));
        collaboration.step(&mut runtime, None, &config).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(collaboration.generation, RESTART_LIMIT as u64 + 2);
    assert_eq!(collaboration.starts.len(), 1);
    assert_eq!(
        runtime.state.collaboration().unwrap().policy.guards,
        vec![guard]
    );

    let mut next = runtime.state.clone();
    next.configure_collaboration(crate::CollaborationRegistration {
        project_id: id("project").unwrap(),
        descriptor: Some(descriptor.clone()),
        configuration: wire::Configuration::default(),
    })
    .unwrap();
    runtime.commit(next).unwrap();
    let changed = Instant::now();
    while runtime.state.collaboration().unwrap().policy.projects["project"].configuration_generation
        != 2
        || collaboration.pending.is_some()
    {
        assert!(changed.elapsed() < Duration::from_secs(5));
        collaboration.step(&mut runtime, None, &config).unwrap();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(collaboration.generation, RESTART_LIMIT as u64 + 2);
    assert!(collaboration.worker.is_some());
    assert!(
        runtime.state.collaboration().unwrap().projects[&id("neighbor").unwrap()]
            .configuration
            .enabled
    );

    // An in-flight input must become a durable hold before terminal body removal.
    let (_, proposal) = fixture();
    let mut metadata = runtime.state.collaboration().unwrap().clone();
    let mut retained = proposal.state.projects["project"].clone();
    retained.configuration_generation = 1;
    for member in &mut retained.rooms[0].members {
        member.project = "neighbor".into();
    }
    if let wire::Source::Agent { participant } = &mut retained.messages[0].source {
        participant.project = "neighbor".into();
    }
    for recipient in &mut retained.messages[0].recipients {
        recipient.participant.project = "neighbor".into();
    }
    retained.rooms[0].expires_at = now() + 300;
    retained.messages[0].expires_at = now() + 300;
    let reference = retained.messages[0].body_ref.clone();
    metadata.policy.projects.insert("neighbor".into(), retained);
    let mut next = runtime.state.clone();
    next.replace_collaboration(metadata).unwrap();
    next.local_disable();
    runtime.commit(next).unwrap();
    collaboration
        .save_body(
            &config,
            &id("neighbor").unwrap(),
            &reference,
            "Advice",
            now() + 300,
        )
        .unwrap();
    let disabled = Instant::now();
    loop {
        assert!(disabled.elapsed() < Duration::from_secs(5));
        collaboration.step(&mut runtime, None, &config).unwrap();
        if collaboration.worker.is_none()
            && runtime
                .state
                .collaboration()
                .unwrap()
                .policy
                .projects
                .values()
                .all(|p| p.messages.is_empty())
        {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        runtime.state.collaboration().unwrap().policy.guards.len(),
        2
    );
    assert!(
        !config
            .state_root
            .join("controllers/collaboration-v1")
            .exists()
    );
    assert!(
        !config
            .secrets_root
            .join("radio-content-keys/collaboration-v1.key")
            .exists()
    );
    assert_eq!(collaboration.wait_bound(), None);
    println!(
        "release-worker: shared=1; restart-budget=3; refresh=pass; replacement=pass; provider=absent; final-cleanup-ms={}; retained-unknown-guards=2",
        disabled.elapsed().as_millis()
    );
    drop(collaboration);
    drop(runtime);
    fs::remove_dir_all(root).unwrap();
}
