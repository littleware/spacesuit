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
}

mod plan_fixture {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/support/plan.rs"
    ));
}

fn register_project_host(owner: &mut Owner, directory: &Directory) -> FreshTemplateCapability {
    let target = DockerTarget::new_for_host_endpoint(
        DockerProduct::DockerDesktop,
        "default",
        DockerEndpointKind::UnixSocket,
    )
    .unwrap();
    let configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                b"schema_version: \"1\"\nproject:\n  name: project-1\nworkspace:\n  mode: local-only\ncontainer:\n  engine:\n    host: deny\nnetwork:\n  mode: default-deny\n"
            ).unwrap();
    let plan = plan_fixture::compile(&configuration);
    let template = owner.service.register_project(
        spacesuit_runtime::PreparedProject {
            codex_image_refresh_allowed: false,
            runtime_id: id("runtime-1"),
            target_fingerprint: target.fingerprint().clone(),
            configuration, plan_fingerprint: plan.fingerprint().clone(), plan,
            image: spacesuit_provider_docker::ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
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
    ).unwrap();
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
