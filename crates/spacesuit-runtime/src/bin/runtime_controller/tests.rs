use std::{net::Shutdown, sync::atomic::AtomicU64};

use spacesuit_core::{
    configuration::Digest,
    runtime_control::{
        CreateFreshOperation, CreateFreshRequest, FreshHostRegistration, FreshTemplateCapability,
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerEnvironmentCapability,
        RuntimeControllerRemoteRequest,
    },
};

use super::*;
type ControllerAdminRequest =
    spacesuit_runtime::ControllerAdminRequest<spacesuit_provider_docker::DockerResourceSet>;
type ControllerAdminResponse =
    spacesuit_runtime::ControllerAdminResponse<spacesuit_provider_docker::DockerResourceSet>;

struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(std::env::temp_dir().join(format!(
            "spacesuit-connections-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )))
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn id(value: &str) -> Id {
    Id::new(value).unwrap()
}

// TC-CON-HOST-CONTROL-002: connected clients cannot starve background recovery.
#[test]
fn repeated_connection_observations_preserve_recovery_and_security_due_times() {
    let start = Instant::now();
    let mut service = QuietInterval::new(start, SERVICE_RECOVERY_IDLE_INTERVAL);
    let mut protection = QuietInterval::new(start, PROTECTION_IDLE_INTERVAL);
    let (reply, _) = mpsc::sync_channel(1);
    let read = Work::Admin(
        Box::new(ControllerAdminRequest::EnvironmentConnection {
            project_id: id("project-1"),
            environment_id: id("environment-1"),
        }),
        reply.clone(),
    );
    let step = PROTECTION_IDLE_INTERVAL / 2;
    let mut elapsed = step;
    while elapsed <= SERVICE_RECOVERY_IDLE_INTERVAL {
        assert!(!read.resets_recovery_quiet_period());
        if read.resets_recovery_quiet_period() {
            service.reset(start + elapsed);
            protection.reset(start + elapsed);
        }
        elapsed += step;
    }
    assert!(
        service
            .wait(start + SERVICE_RECOVERY_IDLE_INTERVAL, false)
            .is_zero()
    );
    assert!(
        protection
            .wait(start + PROTECTION_IDLE_INTERVAL, false)
            .is_zero()
    );
    let mutation = Work::Admin(
        Box::new(ControllerAdminRequest::UnregisterProject {
            project_id: id("project-1"),
        }),
        reply,
    );
    assert!(mutation.resets_recovery_quiet_period());
    let completed = start + SERVICE_RECOVERY_IDLE_INTERVAL;
    if mutation.resets_recovery_quiet_period() {
        service.reset(completed);
        protection.reset(completed);
    }
    assert_eq!(
        service.wait(completed, false),
        SERVICE_RECOVERY_IDLE_INTERVAL
    );
    assert_eq!(protection.wait(completed, false), PROTECTION_IDLE_INTERVAL);
}

#[test]
fn unrelated_work_preserves_live_auth_polling_and_due_service_recovery_goes_first() {
    let start = Instant::now();
    let mut retained = QuietInterval::new(start, SERVICE_RECOVERY_IDLE_INTERVAL);
    let mut auth = QuietInterval::new(start, LIVE_AUTH_POLL_INTERVAL);
    assert_eq!(ServiceSurvey::due(start, &retained, &auth), None);
    let first = start + LIVE_AUTH_POLL_INTERVAL;
    retained.reset(first);
    assert_eq!(
        ServiceSurvey::due(first, &retained, &auth),
        Some(ServiceSurvey::LiveAuthentication)
    );
    auth.reset(first);
    assert_eq!(ServiceSurvey::due(first, &retained, &auth), None);
    let both = first + SERVICE_RECOVERY_IDLE_INTERVAL;
    assert_eq!(
        ServiceSurvey::due(both, &retained, &auth),
        Some(ServiceSurvey::Retained)
    );
    retained.reset(both);
    assert_eq!(
        ServiceSurvey::due(both, &retained, &auth),
        Some(ServiceSurvey::LiveAuthentication)
    );
}

fn fixture(directory: &Directory) -> (Owner, Connections, Receiver<Work>) {
    let service = open_service(RuntimeConfiguration {
        state_root: directory.0.clone(),
        runtime_id: id("runtime-1"),
        product: DockerProduct::DockerDesktop,
        context: "default".to_owned(),
        endpoint_kind: DockerEndpointKind::UnixSocket,
        quota: RuntimeControllerQuota {
            max_environments: 32,
            max_running_environments: 16,
        },
    })
    .unwrap();
    let published = Arc::new(RwLock::new(Published {
        capability: Ok(service.capability_snapshot().unwrap()),
        lease: Weak::new(),
        native_environments: service.native_environment_ids(),
        launch: service.pending_launch_receipt(),
        launch_progress: None,
        launch_progress_active: Arc::new(AtomicBool::new(false)),
        workspace: None,
        statuses: Ok(service.environment_statuses().unwrap()),
    }));
    let (work, requests) = mpsc::sync_channel(QUEUE_LIMIT);
    let connections = Connections {
        work,
        published: Arc::clone(&published),
        quota: service.installation_quota(),
    };
    let owner = Owner {
        service,
        published,
        lease: Weak::new(),
        waiting: None,
        launch_waiters: Vec::new(),
    };
    (owner, connections, requests)
}

fn registration(generation: u64) -> ControllerAdminRequest {
    ControllerAdminRequest::RegisterFreshHost {
        registration: FreshHostRegistration {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: id("runtime-1"),
            host_id: id("host-1"),
            host_generation: generation,
            target_fingerprint: DockerTarget::new_for_host_endpoint(
                DockerProduct::DockerDesktop,
                "default",
                DockerEndpointKind::UnixSocket,
            )
            .unwrap()
            .fingerprint()
            .clone(),
            templates: vec![FreshTemplateCapability {
                project_id: id("project-1"),
                template_id: id("template-1"),
                template_revision: Digest::of_text("template"),
                project_quota: RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
                configured_ref: None,
            }],
        },
    }
}

fn wait_request() -> ControllerAdminRequest {
    ControllerAdminRequest::WaitAndClaimHostOperation {
        runtime_id: id("runtime-1"),
        host_id: id("host-1"),
        host_generation: 1,
    }
}

fn register(owner: &mut Owner) {
    let (reply, result) = mpsc::sync_channel(1);
    owner
        .handle(Work::Admin(Box::new(registration(1)), reply))
        .unwrap();
    assert!(matches!(
        result.recv().unwrap(),
        AdminReply::Complete(response) if matches!(*response, ControllerAdminResponse::FreshHostRegistered { .. })
    ));
}

fn connection(connections: &Connections, admin: bool, active: &Arc<AtomicUsize>) -> UnixStream {
    let (client, server) = UnixStream::pair().unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    dispatch(server, connections.clone(), admin, active).unwrap();
    client
}

fn health(connections: &Connections) -> RuntimeControllerCapabilitySnapshot {
    let mut client = connection(connections, false, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(&mut client, &RuntimeControllerControlRequest::Health).unwrap();
    let RuntimeControllerControlResponse::Healthy { capability } =
        read_runtime_controller_frame(&mut client).unwrap()
    else {
        panic!("expected healthy committed capability")
    };
    *capability
}

#[test]
fn stalled_execution_and_partial_frames_do_not_block_connections_or_reject_registration() {
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    let active = Arc::new(AtomicUsize::new(0));
    let mut slow = connection(&connections, true, &active);
    slow.write_all(&[0]).unwrap(); // This client cannot complete its frame yet.
    let mut registration_client = connection(&connections, true, &active);
    write_runtime_controller_frame(&mut registration_client, &registration(1)).unwrap();
    let pending = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    // Hold execution until all independent requests have completed. There is
    // no sleep or timing-dependent recovery race in this reproduction.
    for _ in 0..8 {
        assert!(health(&connections).projects.is_empty());
        let mut quota = connection(&connections, true, &active);
        write_runtime_controller_frame(&mut quota, &ControllerAdminRequest::QueryInstallationQuota)
            .unwrap();
        assert!(
            matches!(read_runtime_controller_frame(&mut quota).unwrap(), ControllerAdminResponse::InstallationQuota { quota } if quota == connections.quota)
        );
        let mut status = connection(&connections, true, &active);
        write_runtime_controller_frame(
            &mut status,
            &ControllerAdminRequest::EnvironmentStatus {
                project_id: id("project-1"),
                environment_id: id("environment-1"),
            },
        )
        .unwrap();
        let ControllerAdminResponse::EnvironmentStatus { report, target } =
            read_runtime_controller_frame(&mut status).unwrap()
        else {
            panic!("published status required")
        };
        assert_eq!(
            *report,
            spacesuit_core::operations::EnvironmentStatusReport::absent(
                id("project-1"),
                id("environment-1"),
            )
        );
        assert!(target.is_none());
        assert!(matches!(
            requests.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
    }
    registration_client.set_nonblocking(true).unwrap();
    assert_eq!(
        registration_client.read(&mut [0_u8; 1]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    registration_client.set_nonblocking(false).unwrap();
    owner.handle(pending).unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut registration_client).unwrap(),
        ControllerAdminResponse::FreshHostRegistered {
            host_generation: 1,
            ..
        }
    ));
    assert_eq!(health(&connections).runtime_id, id("runtime-1"));
    drop(slow);

    // Repetition returns the same committed identity; a stale update is still
    // a real validation failure, never a contention success or new generation.
    register(&mut owner);
    let mut stale = connection(&connections, true, &active);
    write_runtime_controller_frame(&mut stale, &registration(0)).unwrap();
    owner
        .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
        .unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut stale).unwrap(),
        ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid
        }
    ));
    assert_eq!(health(&connections).runtime_id, id("runtime-1"));
}

#[test]
fn bounded_connection_capacity_is_released_and_invalid_frames_are_isolated() {
    let directory = Directory::new();
    let (_owner, connections, _requests) = fixture(&directory);
    let active = Arc::new(AtomicUsize::new(0));
    let permits: Vec<_> = (0..CONNECTION_LIMIT)
        .map(|_| ConnectionPermit::acquire(&active).unwrap())
        .collect();
    let mut refused = connection(&connections, false, &active);
    assert_eq!(refused.read(&mut [0_u8; 1]).unwrap(), 0);
    drop(permits);
    assert_eq!(active.load(Ordering::Acquire), 0);
    let mut invalid = connection(&connections, false, &active);
    invalid.write_all(&0_u32.to_be_bytes()).unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut invalid).unwrap(),
        RuntimeControllerControlResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid
        }
    ));
    assert!(health(&connections).environments.is_empty());
}

#[test]
fn queue_exhaustion_and_owner_loss_are_explicit_without_effects() {
    let directory = Directory::new();
    let (owner, connections, requests) = fixture(&directory);
    for _ in 0..QUEUE_LIMIT {
        connections
            .submit(|reply| Work::Admin(Box::new(registration(1)), reply))
            .unwrap();
    }
    assert!(matches!(
        connections.submit(|reply| Work::Admin(Box::new(registration(1)), reply)),
        Err(RuntimeControllerControlFailure::Unavailable)
    ));
    assert!(health(&connections).projects.is_empty());
    drop(requests.recv().unwrap());
    connections
        .submit(|reply| Work::Admin(Box::new(registration(1)), reply))
        .unwrap();
    drop(requests);
    assert!(matches!(
        connections.submit(|reply| Work::Admin(Box::new(registration(1)), reply)),
        Err(RuntimeControllerControlFailure::Unavailable)
    ));
    drop(owner);
    let mut client = connection(&connections, false, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(&mut client, &RuntimeControllerControlRequest::Health).unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut client).unwrap(),
        RuntimeControllerControlResponse::Failed {
            failure: RuntimeControllerControlFailure::Unavailable
        }
    ));
    let mut status = connection(&connections, true, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(
        &mut status,
        &ControllerAdminRequest::EnvironmentStatus {
            project_id: id("project-1"),
            environment_id: id("environment-1"),
        },
    )
    .unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut status).unwrap(),
        ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Unavailable
        }
    ));
}

mod plan_fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/plan.rs"
    ));
}

fn register_project(
    owner: &mut Owner,
    directory: &Directory,
    network: &str,
) -> FreshTemplateCapability {
    let target = DockerTarget::new_for_host_endpoint(
        DockerProduct::DockerDesktop,
        "default",
        DockerEndpointKind::UnixSocket,
    )
    .unwrap();
    let configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                format!("schema_version: \"1\"\nproject:\n  name: project-1\nworkspace:\n  mode: local-only\ncontainer:\n  engine:\n    host: deny\nnetwork:\n  mode: {network}\n").as_bytes()
            ).unwrap();
    let plan = plan_fixture::compile(&configuration);
    owner.service.register_project(
        spacesuit_runtime::PreparedProject {
            prepared_input_reference: Some(spacesuit_runtime::PreparedProject::new_input_reference().unwrap()),
            codex_image_refresh_allowed: false,
            runtime_id: id("runtime-1"),
            target_fingerprint: target.fingerprint().clone(),
            configuration, plan_fingerprint: plan.fingerprint().clone(), plan,
            image: spacesuit_provider_docker::ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            image_root_layout: None,
            workspace: serde_json::from_value(serde_json::json!({
                "kind": "local", "workspace": {"workspaceId":"workspace-1", "runtimePath":"/workspace",
                "creation":{"mode":"local-only","initialBranch":"main"},
                "durability":"durable", "pushPolicy":"disabled-until-user-configures"}
            })).unwrap(),
            projections: spacesuit_core::projections::PreparedProjectionSet {
                mounts: vec![], environment: vec![], files: vec![], context_injection: vec![],
                forwarded_secrets: vec![], authentication: None, managed_codex_requirements: None,
            },
            codex_egress: None,
            authentication: None,
            dev_container_attach: spacesuit_provider_docker::DevContainerAttachIdentity::for_project_root(&directory.0).unwrap(),
            project_quota: owner.service.installation_quota(),
        }
    ).unwrap()
}

fn register_project_host(owner: &mut Owner, directory: &Directory) -> FreshTemplateCapability {
    let template = register_project(owner, directory, "default-deny");
    let ControllerAdminRequest::RegisterFreshHost { mut registration } = registration(1) else {
        unreachable!()
    };
    registration.templates = vec![template.clone()];
    owner.service.register_fresh_host(registration).unwrap();
    template
}

fn admitted_wait(owner: &mut Owner) -> Receiver<AdminReply> {
    let (reply, result) = mpsc::sync_channel(1);
    owner
        .handle(Work::Admin(Box::new(wait_request()), reply))
        .unwrap();
    result
}

#[test]
fn disconnect_and_deadline_remove_fresh_and_delete_availability_without_owner_progress() {
    for disconnect in [false, true] {
        let directory = Directory::new();
        let (mut owner, connections, _requests) = fixture(&directory);
        register_project_host(&mut owner, &directory);
        let admission = admitted_wait(&mut owner);
        // Exercise both capability bits from a validated published view. No
        // engine or state owner is consulted when the connection goes away.
        {
            let mut published = connections.published.write().unwrap();
            let capability = published.capability.as_mut().unwrap();
            capability
                .environments
                .push(RuntimeControllerEnvironmentCapability {
                    runtime_id: id("runtime-1"),
                    project_id: id("project-1"),
                    environment_id: id("env-1"),
                    profile_id: id("profile-1"),
                    profile_generation: 1,
                    environment_generation: 1,
                    app_server_process_generation: 1,
                    running: true,
                    restart_supported: true,
                    delete_supported: true,
                });
            capability.validate().unwrap();
            published.native_environments.insert(id("env-1"));
        }
        assert!(owner.service.capability_snapshot().unwrap().projects[0].available);
        let (client, mut stream) = UnixStream::pair().unwrap();
        let (finished, result) = mpsc::sync_channel(1);
        let deadline = Instant::now()
            + if disconnect {
                Duration::from_secs(60)
            } else {
                Duration::from_millis(20)
            };
        let worker = thread::spawn(move || {
            let outcome = wait_for_host(&mut stream, admission, deadline);
            let _ = finished.send(outcome);
        });
        if disconnect {
            client.shutdown(Shutdown::Both).unwrap();
        }
        let _ = result.recv_timeout(Duration::from_secs(2)).unwrap();
        worker.join().unwrap();
        let capability = health(&connections);
        assert!(!capability.projects[0].available);
        assert!(!capability.environments[0].delete_supported);
        assert!(!owner.service.capability_snapshot().unwrap().projects[0].available);
    }
}

#[test]
fn abandoned_admission_does_not_hold_authority_or_prevent_a_new_waiter() {
    let directory = Directory::new();
    let (mut owner, connections, _requests) = fixture(&directory);
    register_project_host(&mut owner, &directory);
    let (reply, result) = mpsc::sync_channel(1);
    drop(result); // Client disconnected while this admission was queued.
    owner
        .handle(Work::Admin(Box::new(wait_request()), reply))
        .unwrap();
    assert!(owner.waiting.is_none());
    assert!(!health(&connections).projects[0].available);
    let admission = admitted_wait(&mut owner);
    assert!(health(&connections).projects[0].available);
    drop(admission);
    assert!(!health(&connections).projects[0].available);
}

#[test]
fn waiting_host_receives_the_durable_claim_after_admission_and_rejects_a_second_waiter() {
    let directory = Directory::new();
    let (mut owner, connections, _requests) = fixture(&directory);
    // Strong-mode launch still requires the native worker, but admission uses
    // the same saved project registration as other launch clients.
    let template = register_project_host(&mut owner, &directory);
    let first = admitted_wait(&mut owner);
    let second = admitted_wait(&mut owner);
    assert!(matches!(
        second.recv().unwrap(),
        AdminReply::Complete(response) if matches!(*response, ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid
        })
    ));
    let AdminReply::Waiting { lease, completion } = first.recv().unwrap() else {
        panic!("expected admitted wait")
    };
    let request = RuntimeControllerControlRequest::Runtime {
        request: Box::new(RuntimeControllerRemoteRequest::CreateFresh(
            CreateFreshRequest {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                operation: CreateFreshOperation::CreateFreshEnvironment,
                runtime_id: id("runtime-1"),
                project_id: id("project-1"),
                template_id: template.template_id,
                template_revision: template.template_revision,
                idempotency_key: id("create-1"),
                session_name: None,
                source_ref: None,
            },
        )),
    };
    let (reply, result) = mpsc::sync_channel(1);
    owner.handle(Work::Control(request, reply)).unwrap();
    assert!(matches!(
        result.recv().unwrap(),
        RuntimeControllerControlResponse::Runtime { .. }
    ));
    let ControllerAdminResponse::FreshClaim { claim } = completion.recv().unwrap() else {
        panic!("expected exact durable claim")
    };
    assert_eq!(claim.host_id, id("host-1"));
    assert_eq!(claim.host_generation, 1);
    drop(lease);
    assert!(!health(&connections).projects[0].available);
}

fn registered_launch_request() -> ControllerAdminRequest {
    ControllerAdminRequest::LaunchRegistered {
        wait_for_services: true,
        observe_progress: false,
        prepared_input_reference: None,
        project_id: id("project-1"),
        environment_instance: spacesuit_core::environment::EnvironmentInstanceId::default(),
        idempotency_key: id("launch-1"),
        desktop_public_key: Some(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH"
                .to_owned(),
        ),
    }
}

fn launch_receipt(key: &str, outcome: FreshOutcome) -> FreshReceipt {
    serde_json::from_value(serde_json::json!({
        "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
        "operation": "create-fresh-environment",
        "idempotencyKey": key, "creationIdempotencyKey": key,
        "runtimeId": "runtime-1", "projectId": "project-1", "outcome": outcome,
        "errorCode": (outcome == FreshOutcome::Uncertain).then_some("RTC_UNCERTAIN"),
        "retryable": (outcome == FreshOutcome::Uncertain).then_some(true),
    }))
    .unwrap()
}

fn launch_response(receipt: FreshReceipt) -> ControllerAdminResponse {
    ControllerAdminResponse::Launch {
        receipt,
        connection: None,
    }
}

#[test]
fn workspace_completion_is_transient_and_does_not_complete_full_service_waiters() {
    let directory = Directory::new();
    let (mut owner, connections, _requests) = fixture(&directory);
    register_project(&mut owner, &directory, "default-allow");
    let response = admin_response(&mut owner.service, registered_launch_request());
    let pending = owner.service.pending_launch_receipt().unwrap();
    let AdminReply::LaunchWaiting {
        completion: early,
        live: early_live,
        ..
    } = owner.launch_reply(response.clone(), false)
    else {
        panic!("early waiter")
    };
    let AdminReply::LaunchWaiting {
        completion: full,
        live: full_live,
        ..
    } = owner.launch_reply(response, true)
    else {
        panic!("full waiter")
    };
    let environment = pending.environment_id.clone().unwrap();
    let resources = serde_json::from_value(serde_json::json!({
        "targetFingerprint": Digest::of_text("target"), "ownerId":"project-1",
        "environmentId": environment, "environmentInstanceId":"default",
        "workspaceId":"workspace-1", "creationNonce":"nonce-1",
        "image":spacesuit_provider_docker::ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
        "runtimeUser":"developer", "engineAuthority":spacesuit_provider_docker::DockerEngineAuthorityRequest::strict(),
        "containerName":"spacesuit-project-1-default", "computeInstanceId":"compute-1",
        "containerOwnership": {"ownerId":"project-1", "resourceId":"container-1", "providerId":"docker-provider-1", "creationNonce":"nonce-1", "receiptDigest":Digest::of_text("receipt")},
        "running":true
    })).unwrap();
    let workspace = spacesuit_runtime::WorkspaceReady {
        receipt: pending.clone(),
        environment_generation: 1,
        resources,
    };
    publish_workspace(
        &owner.published,
        &mut owner.launch_waiters,
        workspace.clone(),
        false,
    );
    assert!(
        matches!(early.recv().unwrap(), ControllerAdminResponse::WorkspaceReady { workspace: actual } if *actual == workspace)
    );
    assert!(matches!(full.try_recv(), Err(mpsc::TryRecvError::Empty)));
    assert_eq!(
        owner.service.pending_launch_receipt(),
        Some(pending.clone())
    );
    let query = |project: &str| {
        let mut client = connection(&connections, true, &Arc::new(AtomicUsize::new(0)));
        write_runtime_controller_frame(
            &mut client,
            &ControllerAdminRequest::PendingWorkspace {
                project_id: id(project),
                environment_instance: Default::default(),
            },
        )
        .unwrap();
        read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap()
    };
    assert!(matches!(
        query("project-1"),
        ControllerAdminResponse::NoPendingWorkspace
    ));
    publish_workspace(
        &owner.published,
        &mut owner.launch_waiters,
        workspace.clone(),
        true,
    );
    assert!(matches!(
        query("project-1"),
        ControllerAdminResponse::WorkspaceReady { .. }
    ));
    assert!(matches!(
        query("another-project"),
        ControllerAdminResponse::NoPendingWorkspace
    ));
    owner.publish().unwrap();
    assert!(matches!(
        query("project-1"),
        ControllerAdminResponse::NoPendingWorkspace
    ));
    let mut failed = pending;
    failed.outcome = FreshOutcome::Uncertain;
    owner.complete_launch(launch_response(failed.clone()));
    assert!(
        matches!(full.recv().unwrap(), ControllerAdminResponse::Launch { receipt, connection: None } if receipt == failed)
    );
    drop((early_live, full_live, owner));
    let (mut restarted, restarted_connections, _) = fixture(&directory);
    assert!(restarted.published.read().unwrap().workspace.is_none());
    publish_workspace(
        &restarted.published,
        &mut restarted.launch_waiters,
        workspace,
        true,
    );
    drop(restarted);
    let mut client = connection(&restarted_connections, true, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(
        &mut client,
        &ControllerAdminRequest::PendingWorkspace {
            project_id: id("project-1"),
            environment_instance: Default::default(),
        },
    )
    .unwrap();
    assert!(matches!(
        read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap(),
        ControllerAdminResponse::NoPendingWorkspace
    ));
}

#[test]
fn launch_socket_receives_completion_and_conflicting_duplicate_cannot_notify_it() {
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    register_project(&mut owner, &directory, "default-allow");
    let mut client = connection(&connections, true, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(&mut client, &registered_launch_request()).unwrap();
    owner
        .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
        .unwrap();
    let pending = owner.service.pending_launch_receipt().unwrap();
    assert_eq!(pending.outcome, FreshOutcome::Pending);

    let (reply, duplicate) = mpsc::sync_channel(1);
    owner
        .handle(Work::Admin(Box::new(registered_launch_request()), reply))
        .unwrap();
    let AdminReply::LaunchWaiting {
        completion, live, ..
    } = duplicate.recv().unwrap()
    else {
        panic!("identical launch must share its admitted operation")
    };
    let mut changed = registered_launch_request();
    if let ControllerAdminRequest::LaunchRegistered {
        environment_instance,
        ..
    } = &mut changed
    {
        *environment_instance =
            spacesuit_core::environment::EnvironmentInstanceId::new("other-instance").unwrap();
    }
    let (reply, conflict) = mpsc::sync_channel(1);
    owner.handle(Work::Admin(Box::new(changed), reply)).unwrap();
    assert!(matches!(
        conflict.recv().unwrap(),
        AdminReply::Complete(response) if matches!(response.as_ref(), ControllerAdminResponse::Launch {
            receipt, ..
        } if receipt.error_code == Some(spacesuit_core::runtime_control::RuntimeControllerErrorCode::Conflict))
    ));
    assert_eq!(
        owner.service.pending_launch_receipt(),
        Some(pending.clone())
    );
    assert_eq!(owner.launch_waiters.len(), 2);
    assert!(matches!(
        completion.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    client.set_nonblocking(true).unwrap();
    assert_eq!(
        client.read(&mut [0_u8; 1]).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    client.set_nonblocking(false).unwrap();

    let mut terminal = pending;
    terminal.outcome = FreshOutcome::Uncertain;
    terminal.error_code =
        Some(spacesuit_core::runtime_control::RuntimeControllerErrorCode::Uncertain);
    terminal.retryable = Some(true);
    owner.complete_launch(launch_response(terminal.clone()));
    owner.complete_launch(launch_response(terminal.clone()));
    assert!(owner.launch_waiters.is_empty());
    for response in [
        read_runtime_controller_frame(&mut client).unwrap(),
        completion.recv_timeout(Duration::from_secs(2)).unwrap(),
    ] {
        assert!(matches!(response, ControllerAdminResponse::Launch {
            receipt, connection: None
        } if receipt == terminal));
    }
    drop(live);
    assert!(matches!(
        completion.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn launch_waiters_bound_capacity_reclaim_abandoned_slots_and_match_only_the_completed_key() {
    let directory = Directory::new();
    let (mut owner, _connections, _requests) = fixture(&directory);
    let pending = launch_receipt("launch-1", FreshOutcome::Pending);
    let mut admitted: Vec<_> = (0..CONNECTION_LIMIT)
        .map(|_| owner.launch_reply(launch_response(pending.clone()), true))
        .collect();
    assert!(matches!(
        owner.launch_reply(launch_response(pending.clone()), true),
        AdminReply::Complete(response) if matches!(response.as_ref(),
            ControllerAdminResponse::Launch { receipt, connection: None } if receipt == &pending)
    ));
    drop(admitted.pop());
    let AdminReply::LaunchWaiting {
        completion: other,
        live: other_live,
        ..
    } = owner.launch_reply(
        launch_response(launch_receipt("launch-2", FreshOutcome::Pending)),
        true,
    )
    else {
        panic!("abandoned wait must release its slot")
    };
    assert_eq!(owner.launch_waiters.len(), CONNECTION_LIMIT);
    let terminal = launch_receipt("launch-1", FreshOutcome::Uncertain);
    owner.complete_launch(launch_response(terminal.clone()));
    assert_eq!(owner.launch_waiters.len(), 1);
    assert!(matches!(other.try_recv(), Err(mpsc::TryRecvError::Empty)));
    for admission in admitted {
        let AdminReply::LaunchWaiting {
            completion, live, ..
        } = admission
        else {
            panic!("expected admitted wait")
        };
        assert!(
            matches!(completion.recv_timeout(Duration::from_secs(2)).unwrap(),
            ControllerAdminResponse::Launch { receipt, .. } if receipt == terminal)
        );
        drop(live);
    }
    drop(other_live);
    owner.prune_launch_waiters();
    assert!(owner.launch_waiters.is_empty());
}

#[test]
fn launch_wait_returns_pending_only_after_observed_admission_on_deadline_or_owner_loss() {
    for admitted in [false, true] {
        for owner_lost in [false, true] {
            let (mut client, mut stream) = UnixStream::pair().unwrap();
            let (reply, admission) = mpsc::sync_channel::<AdminReply>(1);
            let (completion, receiver) = mpsc::sync_channel::<ControllerAdminResponse>(1);
            let pending = launch_receipt("launch-1", FreshOutcome::Pending);
            let live = Arc::new(());
            let weak = Arc::downgrade(&live);
            if admitted {
                reply
                    .send(AdminReply::LaunchWaiting {
                        pending: Box::new(pending.clone()),
                        completion: receiver,
                        live,
                    })
                    .unwrap();
            } else {
                drop(live);
            }
            let owners = (!owner_lost).then_some((reply, completion));
            let result = wait_for_launch(
                &mut stream,
                admission,
                Instant::now() + Duration::from_millis(100),
                None,
            );
            assert_eq!(weak.strong_count(), 0);
            if admitted {
                result.unwrap();
                assert!(
                    matches!(read_runtime_controller_frame(&mut client).unwrap(),
                    ControllerAdminResponse::Launch { receipt, connection: None } if receipt == pending)
                );
            } else {
                assert!(result.is_err());
                client.set_nonblocking(true).unwrap();
                assert_eq!(
                    client.read(&mut [0_u8; 1]).unwrap_err().kind(),
                    io::ErrorKind::WouldBlock
                );
            }
            drop(owners);
        }
    }
}

#[test]
fn disconnected_launch_socket_releases_its_waiter_without_owner_progress() {
    let directory = Directory::new();
    let (mut owner, _connections, _requests) = fixture(&directory);
    let pending = launch_receipt("launch-1", FreshOutcome::Pending);
    let admission = owner.launch_reply(launch_response(pending.clone()), true);
    let live = owner.launch_waiters[0].live.clone();
    let (reply, result) = mpsc::sync_channel(1);
    reply.send(admission).unwrap();
    let (client, mut stream) = UnixStream::pair().unwrap();
    client.shutdown(Shutdown::Both).unwrap();
    assert!(wait_for_launch(&mut stream, result, Instant::now() + WAIT_TIMEOUT, None).is_err());
    assert_eq!(live.strong_count(), 0);
    let replacement = owner.launch_reply(launch_response(pending), true);
    assert!(matches!(&replacement, AdminReply::LaunchWaiting { .. }));
    assert_eq!(owner.launch_waiters.len(), 1);
}

fn clone_sample(completed: u64) -> LaunchProgressEvent {
    LaunchProgressEvent::Clone(spacesuit_core::backend::CloneProgress {
        phase: spacesuit_core::backend::ClonePhase::Receiving,
        completed,
        total: 100,
    })
}

#[test]
fn clone_progress_coalesces_counts_but_publishes_phase_changes_and_clear() {
    let start = Instant::now();
    let mut throttle = ProgressThrottle::default();
    assert!(!throttle.take(None, start));
    assert!(throttle.take(Some(clone_sample(10)), start));
    assert!(!throttle.take(Some(clone_sample(10)), start + Duration::from_secs(1)));
    assert!(!throttle.take(Some(clone_sample(20)), start + Duration::from_millis(999)));
    assert!(throttle.take(Some(clone_sample(30)), start + Duration::from_secs(1)));
    assert!(throttle.take(
        Some(LaunchProgressEvent::Clone(
            spacesuit_core::backend::CloneProgress {
                phase: spacesuit_core::backend::ClonePhase::Resolving,
                completed: 1,
                total: 5,
            }
        )),
        start + Duration::from_millis(1001)
    ));
    assert!(throttle.take(None, start + Duration::from_millis(1002)));
    assert!(throttle.take(
        Some(LaunchProgressEvent::Stage(
            spacesuit_core::backend::LaunchStage::StartingCodex
        )),
        start + Duration::from_millis(1003)
    ));
}

#[test]
fn clone_progress_query_uses_exact_pending_operation_without_owner_work() {
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    register_project(&mut owner, &directory, "default-allow");
    admin_response(&mut owner.service, registered_launch_request());
    owner.publish().unwrap();
    let pending = owner.service.pending_launch_receipt().unwrap();
    let observer = launch_progress_observer(
        Arc::clone(&owner.published),
        pending.idempotency_key.clone(),
    );
    observer(Some(clone_sample(10)));
    // Contended displays may drop observations; they cannot block the provider.
    let held = owner.published.read().unwrap();
    observer(Some(clone_sample(20)));
    assert_eq!(held.launch_progress, Some(clone_sample(10)));
    observer(None);
    assert_eq!(held.launch_progress(), None);
    drop(held);
    observer(Some(clone_sample(10)));
    let stale = launch_progress_observer(Arc::clone(&owner.published), id("another-launch"));
    stale(Some(clone_sample(30)));
    for observe_progress in [false, true] {
        let mut client = connection(&connections, true, &Arc::new(AtomicUsize::new(0)));
        write_runtime_controller_frame(
            &mut client,
            &ControllerAdminRequest::QueryLaunch {
                idempotency_key: pending.idempotency_key.clone(),
                observe_progress,
            },
        )
        .unwrap();
        match read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap() {
            ControllerAdminResponse::Launch { receipt, .. } if !observe_progress => {
                assert_eq!(receipt, pending)
            }
            ControllerAdminResponse::LaunchProgress { receipt, progress } if observe_progress => {
                assert_eq!(receipt, pending);
                assert_eq!(progress, Some(clone_sample(10)));
            }
            _ => panic!("unexpected query response"),
        }
    }
    assert!(matches!(
        requests.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    owner.complete_launch(launch_response(pending));
    assert!(owner.published.read().unwrap().launch_progress.is_none());
    drop(owner);
    assert!(
        connections
            .published
            .read()
            .unwrap()
            .launch_progress
            .is_none()
    );
}

#[test]
fn clone_progress_stream_keeps_terminal_separate_and_stops_after_completion() {
    for terminal_failed in [false, true] {
        let directory = Directory::new();
        let (mut owner, connections, requests) = fixture(&directory);
        register_project(&mut owner, &directory, "default-allow");
        let mut request = registered_launch_request();
        if let ControllerAdminRequest::LaunchRegistered {
            observe_progress, ..
        } = &mut request
        {
            *observe_progress = true;
        }
        let mut client = connection(&connections, true, &Arc::new(AtomicUsize::new(0)));
        write_runtime_controller_frame(&mut client, &request).unwrap();
        owner
            .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
            .unwrap();
        let pending = owner.service.pending_launch_receipt().unwrap();
        let observer = launch_progress_observer(
            Arc::clone(&owner.published),
            pending.idempotency_key.clone(),
        );
        for sample in [
            LaunchProgressEvent::Stage(spacesuit_core::backend::LaunchStage::CloningRepository),
            clone_sample(10),
            LaunchProgressEvent::Stage(spacesuit_core::backend::LaunchStage::StartingCodex),
        ] {
            observer(Some(sample));
            assert!(
                matches!(read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap(),
                    ControllerAdminResponse::LaunchProgress { receipt, progress: Some(progress) }
                    if receipt == pending && progress == sample)
            );
        }
        let mut terminal = pending;
        if terminal_failed {
            terminal.outcome = FreshOutcome::Uncertain;
            terminal.error_code =
                Some(spacesuit_core::runtime_control::RuntimeControllerErrorCode::Uncertain);
            terminal.retryable = Some(true);
        }
        owner.complete_launch(launch_response(terminal.clone()));
        assert!(
            matches!(read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap(),
            ControllerAdminResponse::Launch { receipt, .. } if receipt == terminal)
        );
        assert!(owner.launch_waiters.is_empty());
        let mut byte = [0];
        assert_eq!(client.read(&mut byte).unwrap(), 0);
    }
}

#[test]
fn clone_progress_ready_terminal_has_priority_over_refresh() {
    let directory = Directory::new();
    let (mut owner, _connections, _requests) = fixture(&directory);
    let pending = launch_receipt("launch-1", FreshOutcome::Pending);
    {
        let mut view = owner.published.write().unwrap();
        view.launch = Some(pending.clone());
        view.launch_progress = Some(clone_sample(10));
        view.launch_progress_active.store(true, Ordering::Release);
    }
    let admission = owner.launch_reply(launch_response(pending.clone()), true);
    let (reply, receiver) = mpsc::sync_channel(1);
    reply.send(admission).unwrap();
    let completion = owner.launch_waiters.pop().unwrap();
    completion
        .completion
        .send(launch_response(pending.clone()))
        .unwrap();
    let (mut client, mut stream) = UnixStream::pair().unwrap();
    wait_for_launch(
        &mut stream,
        receiver,
        Instant::now() + WAIT_TIMEOUT,
        Some(&owner.published),
    )
    .unwrap();
    assert!(
        matches!(read_runtime_controller_frame::<ControllerAdminResponse>(&mut client).unwrap(),
        ControllerAdminResponse::Launch { receipt, .. } if receipt == pending)
    );
}

#[test]
fn clone_progress_slow_socket_abandons_observation_without_lifecycle_effect() {
    let directory = Directory::new();
    let (mut owner, _connections, _requests) = fixture(&directory);
    register_project(&mut owner, &directory, "default-allow");
    admin_response(&mut owner.service, registered_launch_request());
    owner.publish().unwrap();
    let pending = owner.service.pending_launch_receipt().unwrap();
    let observer = launch_progress_observer(
        Arc::clone(&owner.published),
        pending.idempotency_key.clone(),
    );
    observer(Some(clone_sample(10)));
    let admission = owner.launch_reply(launch_response(pending.clone()), true);
    let (reply, receiver) = mpsc::sync_channel(1);
    reply.send(admission).unwrap();
    let (_client, mut stream) = UnixStream::pair().unwrap();
    stream.set_nonblocking(true).unwrap();
    while stream.write(&[0; 4096]).is_ok() {}
    assert!(
        wait_for_launch(
            &mut stream,
            receiver,
            Instant::now() + WAIT_TIMEOUT,
            Some(&owner.published)
        )
        .is_err()
    );
    assert_eq!(
        owner.service.pending_launch_receipt(),
        Some(pending.clone())
    );
    owner.complete_launch(launch_response(pending));
    assert!(owner.launch_waiters.is_empty());
}

#[test]
fn clone_progress_helper_forwards_only_numeric_samples_and_one_terminal_response() {
    let directory = Directory::new();
    let (mut owner, _connections, _requests) = fixture(&directory);
    register_project(&mut owner, &directory, "default-allow");
    let mut request = registered_launch_request();
    if let ControllerAdminRequest::LaunchRegistered {
        observe_progress, ..
    } = &mut request
    {
        *observe_progress = true;
    }
    admin_response(&mut owner.service, request.clone());
    let pending = owner.service.pending_launch_receipt().unwrap();
    let mut bytes = Vec::new();
    for progress in [
        Some(LaunchProgressEvent::Stage(
            spacesuit_core::backend::LaunchStage::CloningRepository,
        )),
        Some(clone_sample(10)),
        None,
    ] {
        write_runtime_controller_frame(
            &mut bytes,
            &ControllerAdminResponse::LaunchProgress {
                receipt: pending.clone(),
                progress,
            },
        )
        .unwrap();
    }
    write_runtime_controller_frame(&mut bytes, &launch_response(pending.clone())).unwrap();
    let terminal_end = bytes.len() as u64;
    write_runtime_controller_frame(
        &mut bytes,
        &ControllerAdminResponse::LaunchProgress {
            receipt: pending.clone(),
            progress: Some(clone_sample(20)),
        },
    )
    .unwrap();
    let mut input = std::io::Cursor::new(bytes);
    let mut stderr = Vec::new();
    assert!(
        matches!(read_admin_terminal_response(&mut input, &request, &mut stderr).unwrap(),
        ControllerAdminResponse::Launch { receipt, .. } if receipt == pending)
    );
    assert_eq!(input.position(), terminal_end);
    assert_eq!(
        String::from_utf8(stderr).unwrap(),
        "spacesuit-launch-progress {\"kind\":\"stage\",\"value\":\"cloning-repository\"}\nspacesuit-launch-progress {\"kind\":\"clone\",\"value\":{\"phase\":\"receiving\",\"completed\":10,\"total\":100}}\nspacesuit-launch-progress null\n"
    );
    let mut invalid = pending;
    invalid.idempotency_key = id("different-launch");
    let mut bytes = Vec::new();
    write_runtime_controller_frame(
        &mut bytes,
        &ControllerAdminResponse::LaunchProgress {
            receipt: invalid,
            progress: Some(clone_sample(10)),
        },
    )
    .unwrap();
    assert!(
        read_admin_terminal_response(&mut std::io::Cursor::new(bytes), &request, &mut Vec::new())
            .is_err()
    );
}
