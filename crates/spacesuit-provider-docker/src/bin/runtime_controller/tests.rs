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
        runtime_owned: BTreeSet::new(),
        project_checks: BTreeMap::new(),
        lease: Weak::new(),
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
        lifecycle: None,
        retained_failed: None,
        reported_recovery_failure: false,
        project_checks: BTreeMap::new(),
    };
    (owner, connections, requests)
}

fn registration(generation: u64) -> DockerControllerAdminRequest {
    DockerControllerAdminRequest::RegisterFreshHost {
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

fn wait_request() -> DockerControllerAdminRequest {
    DockerControllerAdminRequest::WaitAndClaimHostOperation {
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
        AdminReply::Complete(response) if matches!(*response, DockerControllerAdminResponse::FreshHostRegistered { .. })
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

fn publish_runtime(owner: &mut Owner) -> spacesuit_core::runtime_control::CreateRuntimeRequest {
    publish_runtime_revision(owner, 1)
}

fn publish_runtime_revision(
    owner: &mut Owner,
    revision: u64,
) -> spacesuit_core::runtime_control::CreateRuntimeRequest {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde_json::json;
    use spacesuit_core::configuration::ConfigurationDocument;

    let document = ConfigurationDocument::from_yaml_bytes(br#"{"schema_version":"1","project":{"name":"project-1"},"workspace":{"mode":"local-only"}}"#).unwrap();
    let claim = spacesuit_core::projections::projection_target_claims(&document)
        .unwrap()
        .remove(0);
    let input = format!("approval_policy = 'never'\n# revision {revision}\n");
    let input = input.as_bytes();
    let expected = (revision > 1).then_some(revision - 1);
    let definition = serde_json::to_vec(&json!({
        "runtimeId":"runtime-1", "projectId":"project-1", "configuration":document.runtime_configuration().unwrap(),
        "imageIdentity":Digest::of_text("synthetic-image"), "platform":"linux/amd64",
        "projectQuota":{"maxEnvironments":2,"maxRunningEnvironments":2},"liveBindings":[],
        "projections":[{"projectionId":"codex-configuration","mechanism":"context","outputs":[{
            "delivery":"file","target":claim.normalized_target,"permissions":384,"sourceVersion":"auth-source-00000000000000000000000000000000",
            "reference":{"runtimeId":"runtime-1","projectId":"project-1","objectId":"config","consumer":"workspace","targetClaimId":claim.claim_id,"kind":"copied"}
        }]}]
    })).unwrap();
    let staged = owner.service.begin_project_publication(serde_json::from_value(json!({
        "contractVersion":"5.0.0", "operation":"begin-project-publication", "runtimeId":"runtime-1", "projectId":"project-1",
        "idempotencyKey":format!("begin-{revision}"), "expectedRevision":expected, "declaredBytes":definition.len()+input.len(), "objects":[
            {"objectId":"definition", "kind":"definition", "byteLength":definition.len(), "digest":Digest::of_bytes(&definition), "consumer":"controller"},
            {"objectId":"config", "kind":"input", "byteLength":input.len(), "digest":Digest::of_bytes(input), "consumer":"workspace"}
        ]
    })).unwrap()).unwrap();
    for (object, bytes) in [("definition", definition.as_slice()), ("config", input)] {
        owner.service.write_project_publication(&serde_json::from_value(json!({
            "contractVersion":"5.0.0","operation":"write-project-publication", "runtimeId":"runtime-1", "projectId":"project-1",
            "publicationId":staged.publication_id,"objectId":object,"offset":0,"bytes":STANDARD.encode(bytes)
        })).unwrap()).unwrap();
    }
    owner.service.commit_project_publication(&serde_json::from_value(json!({
        "contractVersion":"5.0.0","operation":"commit-project-publication", "runtimeId":"runtime-1", "projectId":"project-1",
        "publicationId":staged.publication_id,"idempotencyKey":format!("commit-{revision}"), "expectedRevision":expected,"mode":"publish-latest","definitionObjectId":"definition"
    })).unwrap()).unwrap();
    let mut key = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
    key.extend_from_slice(&[23; 32]);
    let request: spacesuit_core::runtime_control::CreateRuntimeRequest = serde_json::from_value(json!({
        "contractVersion":"5.0.0", "operation":"create-runtime-environment", "runtimeId":"runtime-1", "projectId":"project-1",
        "definitionRevision":revision,"idempotencyKey":format!("create-{revision}"), "sessionPublicKey":format!("ssh-ed25519 {}", STANDARD.encode(key))
    })).unwrap();
    request
}

fn admit_runtime(owner: &mut Owner) -> spacesuit_core::runtime_control::CreateRuntimeRequest {
    let request = publish_runtime(owner);
    owner
        .service
        .admit_runtime_launch(request.clone(), 100)
        .unwrap();
    request
}

fn runtime_exchange(
    owner: &mut Owner,
    connections: &Connections,
    requests: &Receiver<Work>,
    request: RuntimeControllerRemoteRequest,
) -> RuntimeControllerControlResponse {
    let mut client = connection(connections, false, &Arc::new(AtomicUsize::new(0)));
    write_runtime_controller_frame(
        &mut client,
        &RuntimeControllerControlRequest::Runtime {
            request: Box::new(request.clone()),
        },
    )
    .unwrap();
    owner
        .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
        .unwrap();
    let response = read_runtime_controller_frame(&mut client).unwrap();
    if let RuntimeControllerControlResponse::Runtime { receipt } = &response {
        receipt.validate_for_request(&request).unwrap();
    }
    response
}

// TC-INT-HOST-CONTROL-001 I04/I11: truthful capability during slow inspection.
#[test]
fn project_capability_requires_current_input_evidence_without_blocking_health() {
    let directory = Directory::new();
    let (mut owner, connections, _) = fixture(&directory);
    publish_runtime(&mut owner);
    owner.publish().unwrap();
    let project = health(&connections).projects.remove(0);
    assert!(!project.launchable);
    let (release, held) = mpsc::sync_channel(1);
    owner.lifecycle = Some(ActiveLifecycle::InspectProject {
        capability: project.clone(),
        worker: thread::spawn(move || {
            held.recv_timeout(Duration::from_secs(2)).unwrap();
            Ok(())
        }),
    });
    let started = Instant::now();
    assert!(!health(&connections).projects[0].launchable);
    assert!(started.elapsed() < Duration::from_secs(2));
    release.send(()).unwrap();
    while owner.lifecycle.is_some() {
        assert!(started.elapsed() < Duration::from_secs(2));
        owner.advance_lifecycle(100).unwrap();
        thread::yield_now();
    }
    let available = health(&connections);
    available.validate().unwrap();
    assert!(available.projects[0].launchable);
    assert!(available.environments.is_empty());
    assert!(available.fresh_host.is_none());

    // A held lifecycle cannot prolong availability evidence in a published view.
    connections
        .published
        .write()
        .unwrap()
        .project_checks
        .get_mut(&project.project_id)
        .unwrap()
        .1 = Instant::now() - Duration::from_secs(61);
    assert!(!health(&connections).projects[0].launchable);
    publish_runtime_revision(&mut owner, 2);
    owner.publish().unwrap();
    let replacement = health(&connections);
    assert_eq!(replacement.projects[0].definition_revision, 2);
    assert!(!replacement.projects[0].launchable);
}

#[test]
fn explicit_observation_rejects_invalid_authority_without_starting_work() {
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    for case in 0..4 {
        let request = RuntimeControllerRequest {
            contract_version: if case == 0 { "99.0.0" } else { "5.0.0" }.into(),
            operation: RuntimeControllerOperation::ObserveEnvironment,
            runtime_id: id(if case == 2 {
                "another-runtime"
            } else {
                "runtime-1"
            }),
            project_id: (case == 1).then(|| id("project-1")),
            environment_id: id("unregistered-environment"),
            profile_generation: None,
            expected_environment_generation: None,
            idempotency_key: id("observation"),
            retain_state: None,
        };
        let response = runtime_exchange(
            &mut owner,
            &connections,
            &requests,
            RuntimeControllerRemoteRequest::Retained(request.clone()),
        );
        if case < 2 {
            assert_eq!(
                response,
                RuntimeControllerControlResponse::Failed {
                    failure: RuntimeControllerControlFailure::Invalid
                }
            );
        } else {
            let RuntimeControllerControlResponse::Runtime { receipt } = response else {
                panic!("expected bounded authority failure");
            };
            receipt
                .validate_for_request(&RuntimeControllerRemoteRequest::Retained(request))
                .unwrap();
            let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
                unreachable!()
            };
            assert_eq!(
                receipt.error_code,
                Some(if case == 2 {
                    RuntimeControllerErrorCode::Auth
                } else {
                    RuntimeControllerErrorCode::Registration
                })
            );
        }
        assert!(owner.lifecycle.is_none());
        assert!(health(&connections).environments.is_empty());
    }
}

fn observe_runtime(
    receipt: &spacesuit_core::runtime_control::RuntimeLaunchReceipt,
) -> RuntimeControllerRemoteRequest {
    serde_json::from_value(serde_json::json!({
        "contractVersion":"5.0.0", "operation":"observe-operation", "runtimeId":receipt.runtime_id,
        "projectId":receipt.project_id, "operationId":receipt.operation_id,"idempotencyKey":"observe"
    })).unwrap()
}

fn cancel_runtime(
    receipt: &spacesuit_core::runtime_control::RuntimeLaunchReceipt,
) -> RuntimeControllerRemoteRequest {
    serde_json::from_value(serde_json::json!({
        "contractVersion":"5.0.0", "operation":"cancel-runtime-environment", "runtimeId":receipt.runtime_id,
        "projectId":receipt.project_id, "operationId":receipt.operation_id,"idempotencyKey":"cancel"
    })).unwrap()
}

#[test]
// TC-INT-HOST-CONTROL-001 I04/I16: normal owner ticks collect cancelled
// inputs; a held cleanup worker cannot stall health or operation-status sockets.
fn cancelled_launch_inputs_are_collected_without_restart_or_blocking_status() {
    for hold_cleanup in [false, true] {
        let directory = Directory::new();
        let (mut owner, connections, requests) = fixture(&directory);
        let create = admit_runtime(&mut owner);
        let (execution, _) = owner
            .service
            .next_runtime_launch_execution(101)
            .unwrap()
            .unwrap();
        publish_runtime_revision(&mut owner, 2);
        let cancellation = cancel_runtime(&execution.receipt);
        let cancelled = runtime_exchange(&mut owner, &connections, &requests, cancellation.clone());
        assert!(execution.inputs.load_definition().is_ok());
        let release = if hold_cleanup {
            let cleanup = owner.service.next_project_input_cleanup().unwrap().unwrap();
            let work = cleanup.clone();
            let (release, held) = mpsc::sync_channel(1);
            owner.lifecycle = Some(ActiveLifecycle::InputCleanup {
                cleanup,
                worker: thread::spawn(move || {
                    held.recv_timeout(Duration::from_secs(2)).unwrap();
                    work.execute()
                }),
            });
            Some(release)
        } else {
            owner.advance_lifecycle(102).unwrap();
            assert!(matches!(
                owner.lifecycle,
                Some(ActiveLifecycle::InputCleanup { .. })
            ));
            None
        };
        let started = Instant::now();
        assert!(health(&connections).environments.is_empty());
        assert!(matches!(
            runtime_exchange(
                &mut owner,
                &connections,
                &requests,
                observe_runtime(&execution.receipt),
            ),
            RuntimeControllerControlResponse::Runtime { .. }
        ));
        assert_eq!(
            runtime_exchange(&mut owner, &connections, &requests, cancellation),
            cancelled
        );
        assert!(started.elapsed() < Duration::from_secs(2));
        if let Some(release) = release {
            owner.advance_lifecycle(103).unwrap();
            assert!(matches!(&owner.lifecycle,
                Some(ActiveLifecycle::InputCleanup { worker, .. }) if !worker.is_finished()));
            assert!(execution.inputs.load_definition().is_ok());
            release.send(()).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while owner.lifecycle.is_some() {
            assert!(
                Instant::now() < deadline,
                "input cleanup was not acknowledged"
            );
            owner.advance_lifecycle(104).unwrap();
            thread::yield_now();
        }
        assert!(execution.inputs.load_definition().is_err());
        assert!(
            owner
                .service
                .next_project_input_cleanup()
                .unwrap()
                .is_none()
        );
        assert!(
            owner
                .service
                .admit_runtime_launch(create, 105)
                .unwrap()
                .cancellation_requested
        );
        owner.advance_lifecycle(106).unwrap();
        assert!(owner.lifecycle.is_none());
    }
}

#[test]
fn runtime_public_cancellation_before_effect_replays_without_launching() {
    use spacesuit_core::runtime_control::{RuntimeControllerRemoteReceipt, RuntimeLaunchStage};
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    let create = admit_runtime(&mut owner);
    let admitted = owner
        .service
        .admit_runtime_launch(create.clone(), 101)
        .unwrap();
    let cancellation = cancel_runtime(&admitted);
    let RuntimeControllerControlResponse::Runtime { receipt } =
        runtime_exchange(&mut owner, &connections, &requests, cancellation.clone())
    else {
        panic!("cancel must return a receipt")
    };
    assert!(
        matches!(receipt.as_ref(), RuntimeControllerRemoteReceipt::Launch(receipt) if receipt.cancellation_requested && receipt.stage == RuntimeLaunchStage::FailedNoEffect)
    );
    owner.advance_lifecycle(102).unwrap();
    assert!(owner.lifecycle.is_none());
    drop(owner);
    let (mut owner, connections, requests) = fixture(&directory);
    assert_eq!(
        runtime_exchange(&mut owner, &connections, &requests, cancellation),
        RuntimeControllerControlResponse::Runtime { receipt }
    );
    owner.advance_lifecycle(103).unwrap();
    assert!(owner.lifecycle.is_none());
}

// C08/C09: both actual socket paths retry one creation and preserve replay.
// Public requests cannot retry a private operation; status cannot mutate it.
#[test]
fn runtime_retry_socket_scope_and_replay_survive_reopening() {
    use spacesuit_core::runtime_control::{RuntimeControllerRemoteReceipt, RuntimeLaunchRequest};
    for has_session in [true, false] {
        let directory = Directory::new();
        let (mut owner, connections, requests) = fixture(&directory);
        let mut create = RuntimeLaunchRequest::from(publish_runtime(&mut owner));
        if !has_session {
            create.session_public_key = None;
        }
        let now = u64::try_from(jiff::Timestamp::now().as_millisecond()).unwrap();
        let admitted = owner
            .service
            .admit_native_runtime_launch(create, now)
            .unwrap();
        owner
            .service
            .fail_runtime_launch(
                &admitted.operation_id,
                1,
                RuntimeLaunchReason::RuntimeUnavailable,
            )
            .unwrap();
        let retry = serde_json::json!({
            "contractVersion":"5.0.0", "operation":"retry-runtime-environment", "runtimeId":admitted.runtime_id,
            "projectId":admitted.project_id, "operationId":admitted.operation_id,"idempotencyKey":"retry"
        });
        let exchange = |owner: &mut Owner, connections: &Connections, requests: &Receiver<Work>| {
            if has_session {
                let RuntimeControllerControlResponse::Runtime { receipt } = runtime_exchange(
                    owner,
                    connections,
                    requests,
                    serde_json::from_value(retry.clone()).unwrap(),
                ) else {
                    panic!("public retry failed")
                };
                let RuntimeControllerRemoteReceipt::Launch(receipt) = *receipt else {
                    panic!("wrong retry receipt")
                };
                receipt
            } else {
                let mut client = connection(connections, true, &Arc::new(AtomicUsize::new(0)));
                write_runtime_controller_frame(
                    &mut client,
                    &DockerControllerAdminRequest::RetryRuntimeLaunch {
                        request: spacesuit_core::runtime_control::RuntimeLaunchRetryRequest {
                            request: serde_json::from_value(retry.clone()).unwrap(),
                            inputs: None,
                        },
                    },
                )
                .unwrap();
                owner
                    .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
                    .unwrap();
                let DockerControllerAdminResponse::RuntimeLaunch { receipt } =
                    read_runtime_controller_frame(&mut client).unwrap()
                else {
                    panic!("private retry failed")
                };
                receipt
            }
        };
        let state = directory.0.join("controller/controller-state.json");
        let before = std::fs::read(&state).unwrap();
        assert!(
            owner
                .service
                .native_runtime_launch_status(&serde_json::from_value(retry.clone()).unwrap())
                .is_err()
        );
        if !has_session {
            assert!(matches!(
                runtime_exchange(
                    &mut owner,
                    &connections,
                    &requests,
                    serde_json::from_value(retry.clone()).unwrap()
                ),
                RuntimeControllerControlResponse::Failed { .. }
            ));
        }
        assert_eq!(std::fs::read(&state).unwrap(), before);
        let accepted = exchange(&mut owner, &connections, &requests);
        assert_eq!(accepted.attempt, 2);
        assert_eq!(accepted.environment_id, admitted.environment_id);
        drop(owner);
        let (mut owner, connections, requests) = fixture(&directory);
        assert_eq!(exchange(&mut owner, &connections, &requests), accepted);
        let (job, _) = owner
            .service
            .next_runtime_launch_execution(now + 1)
            .unwrap()
            .unwrap();
        assert_eq!(job.receipt.attempt, 2);
        assert_eq!(job.receipt.environment_id, admitted.environment_id);
    }
}

// C09/I03: private native admission is transported through the existing admin
// socket and survives reopening; the public socket cannot admit or observe it.
#[test]
fn native_runtime_admission_and_observation_are_private_and_durable() {
    use spacesuit_core::runtime_control::{RuntimeLaunchRequest, RuntimeLaunchStage};
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    let mut request = RuntimeLaunchRequest::from(publish_runtime(&mut owner));
    request.session_public_key = None;
    let admission = serde_json::json!({"kind":"launch-runtime","request":request});
    let exchange = |owner: &mut Owner,
                    connections: &Connections,
                    requests: &Receiver<Work>,
                    value: &serde_json::Value| {
        let mut client = connection(connections, true, &Arc::new(AtomicUsize::new(0)));
        write_runtime_controller_frame(&mut client, value).unwrap();
        owner
            .handle(requests.recv_timeout(Duration::from_secs(2)).unwrap())
            .unwrap();
        read_runtime_controller_frame::<DockerControllerAdminResponse>(&mut client).unwrap()
    };
    let DockerControllerAdminResponse::RuntimeLaunch { receipt: admitted } =
        exchange(&mut owner, &connections, &requests, &admission)
    else {
        panic!("private admission must return a durable receipt")
    };
    assert_eq!(admitted.stage, RuntimeLaunchStage::Admitted);
    assert!(owner.lifecycle.is_none());
    let state_path = directory.0.join("controller/controller-state.json");
    let before = std::fs::read(&state_path).unwrap();
    // Deserialize on the real public socket, not through the owner admin API.
    for value in [
        admission.clone(),
        serde_json::json!({"kind":"runtime", "request":request}),
    ] {
        let mut client = connection(&connections, false, &Arc::new(AtomicUsize::new(0)));
        write_runtime_controller_frame(&mut client, &value).unwrap();
        assert!(matches!(
            read_runtime_controller_frame::<RuntimeControllerControlResponse>(&mut client).unwrap(),
            RuntimeControllerControlResponse::Failed { .. }
        ));
        assert!(requests.try_recv().is_err());
    }
    assert!(matches!(
        runtime_exchange(
            &mut owner,
            &connections,
            &requests,
            observe_runtime(&admitted)
        ),
        RuntimeControllerControlResponse::Failed { .. }
    ));
    let status =
        serde_json::json!({"kind":"runtime-launch-status", "request":observe_runtime(&admitted)});
    assert!(
        matches!(exchange(&mut owner, &connections, &requests, &status), DockerControllerAdminResponse::RuntimeLaunch { receipt } if receipt.operation_id == admitted.operation_id)
    );
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
    drop(owner);
    let (mut owner, connections, requests) = fixture(&directory);
    assert!(
        matches!(exchange(&mut owner, &connections, &requests, &admission), DockerControllerAdminResponse::RuntimeLaunch { receipt } if receipt == admitted)
    );
    let mut changed = admission;
    changed["request"]["definitionRevision"] = serde_json::json!(2);
    assert!(matches!(
        exchange(&mut owner, &connections, &requests, &changed),
        DockerControllerAdminResponse::RuntimeLaunchFailed { .. }
    ));
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
    let cancellation = cancel_runtime(&admitted);
    assert!(matches!(
        runtime_exchange(&mut owner, &connections, &requests, cancellation.clone()),
        RuntimeControllerControlResponse::Failed { .. }
    ));
    let wrong_envelope =
        serde_json::json!({"kind":"runtime-launch-status", "request":cancellation});
    assert!(matches!(
        exchange(&mut owner, &connections, &requests, &wrong_envelope),
        DockerControllerAdminResponse::RuntimeLaunchFailed { .. }
    ));
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
    let cancel = serde_json::json!({"kind":"cancel-runtime-launch", "request":cancellation});
    assert!(
        matches!(exchange(&mut owner, &connections, &requests, &cancel), DockerControllerAdminResponse::RuntimeLaunch { receipt } if receipt.cancellation_requested && receipt.stage == RuntimeLaunchStage::FailedNoEffect)
    );
    owner.advance_lifecycle(107).unwrap();
    assert!(owner.lifecycle.is_none());
}

// TC-CON-HOST-CONTROL-003 C08/C09: the existing public frame admits a creation
// durably before engine work, then observes/replays it without changing state.
#[test]
fn runtime_public_create_observe_and_replay_preserve_exact_identity() {
    use spacesuit_core::runtime_control::{RuntimeControllerRemoteReceipt, RuntimeLaunchStage};
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    let request = RuntimeControllerRemoteRequest::CreateRuntime(publish_runtime(&mut owner));
    let RuntimeControllerControlResponse::Runtime { receipt } =
        runtime_exchange(&mut owner, &connections, &requests, request.clone())
    else {
        panic!("expected admitted creation")
    };
    let RuntimeControllerRemoteReceipt::Launch(admitted) = *receipt else {
        panic!("expected runtime receipt")
    };
    assert_eq!(admitted.stage, RuntimeLaunchStage::Admitted);
    assert!(owner.lifecycle.is_none());
    let state_path = directory.0.join("controller/controller-state.json");
    let before = std::fs::read(&state_path).unwrap();
    assert!(
        matches!(runtime_exchange(&mut owner, &connections, &requests, request.clone()), RuntimeControllerControlResponse::Runtime { receipt } if *receipt == RuntimeControllerRemoteReceipt::Launch(admitted.clone()))
    );
    let observe = observe_runtime(&admitted);
    assert!(matches!(
        runtime_exchange(&mut owner, &connections, &requests, observe.clone()),
        RuntimeControllerControlResponse::Runtime { .. }
    ));
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
    for field in ["runtimeId", "projectId", "operationId"] {
        let mut wrong = serde_json::to_value(&observe).unwrap();
        wrong[field] = serde_json::json!("other");
        assert!(matches!(
            runtime_exchange(
                &mut owner,
                &connections,
                &requests,
                serde_json::from_value(wrong).unwrap()
            ),
            RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid
            }
        ));
        assert_eq!(std::fs::read(&state_path).unwrap(), before);
    }
    let mut changed = serde_json::to_value(&request).unwrap();
    changed["definitionRevision"] = serde_json::json!(2);
    assert!(matches!(
        runtime_exchange(
            &mut owner,
            &connections,
            &requests,
            serde_json::from_value(changed).unwrap()
        ),
        RuntimeControllerControlResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid
        }
    ));
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
    drop(owner);
    let (mut owner, connections, requests) = fixture(&directory);
    assert!(
        matches!(runtime_exchange(&mut owner, &connections, &requests, request), RuntimeControllerControlResponse::Runtime { receipt } if *receipt == RuntimeControllerRemoteReceipt::Launch(admitted))
    );
    assert!(matches!(
        runtime_exchange(&mut owner, &connections, &requests, observe),
        RuntimeControllerControlResponse::Runtime { .. }
    ));
    assert_eq!(std::fs::read(&state_path).unwrap(), before);
}

// TC-INT-HOST-CONTROL-001 I03/I04: exercise actual server selection and worker
// settlement. An expired request fails before engine discovery, releases its
// reservation and cannot be silently dispatched forever after restart.
#[test]
fn runtime_worker_failure_is_durable_and_health_stays_responsive() {
    use spacesuit_core::runtime_control::{RuntimeLaunchDisposition, RuntimeLaunchStage};
    let directory = Directory::new();
    let (mut owner, connections, requests) = fixture(&directory);
    let request = admit_runtime(&mut owner);
    owner.advance_lifecycle(101).unwrap();
    assert!(owner.lifecycle.is_some());
    let deadline = Instant::now() + Duration::from_secs(2);
    while owner.lifecycle.is_some() {
        assert!(
            Instant::now() < deadline,
            "launch failure was not settled promptly"
        );
        assert!(health(&connections).environments.is_empty());
        owner.advance_lifecycle(102).unwrap();
        thread::yield_now();
    }
    let failed = owner
        .service
        .admit_runtime_launch(request.clone(), 103)
        .unwrap();
    assert_eq!(failed.stage, RuntimeLaunchStage::FailedNoEffect);
    assert_eq!(failed.disposition, RuntimeLaunchDisposition::Absent);
    assert_eq!(failed.reason, Some(RuntimeLaunchReason::RuntimeUnavailable));
    assert!(
        matches!(runtime_exchange(&mut owner, &connections, &requests, RuntimeControllerRemoteRequest::CreateRuntime(request.clone())), RuntimeControllerControlResponse::Runtime { receipt } if *receipt == spacesuit_core::runtime_control::RuntimeControllerRemoteReceipt::Launch(failed.clone()))
    );
    owner.advance_lifecycle(104).unwrap();
    assert!(owner.lifecycle.is_none());
    drop(owner);
    let (mut owner, _, _) = fixture(&directory);
    owner.advance_lifecycle(105).unwrap();
    assert!(owner.lifecycle.is_none());
    assert_eq!(
        owner.service.admit_runtime_launch(request, 106).unwrap(),
        failed
    );
}

// TC-INT-HOST-CONTROL-001 I03/I04: hold the worker after an owner-acknowledged
// intent, leaving the provider outcome unknown. Owner metadata remains usable
// and reopening preserves that uncertainty instead of claiming absence.
#[test]
fn stalled_runtime_effect_keeps_owner_responsive_and_preserves_uncertainty() {
    verify_stalled_runtime_effect(false);
}

#[test]
fn stalled_runtime_cancellation_fences_effects_and_acknowledges_before_inspection() {
    verify_stalled_runtime_effect(true);
}

fn verify_stalled_runtime_effect(cancel: bool) {
    use spacesuit_core::{
        backend::OperationJournal,
        host_control::{JournalEvent, ProviderDisposition, TerminalDisposition},
        runtime_control::{RuntimeLaunchDisposition, RuntimeLaunchStage},
    };
    let directory = Directory::new();
    let (mut owner, mut connections, mut requests) = fixture(&directory);
    let request = admit_runtime(&mut owner);
    let (job, _) = owner
        .service
        .next_runtime_launch_execution(101)
        .unwrap()
        .unwrap();
    let (mut journal, events) = RuntimeExecutionJournal::from_records(job.journal.clone());
    let (_checkpoints, received) = mpsc::sync_channel(1);
    let (entered, ready) = mpsc::sync_channel(1);
    let (release, held) = mpsc::sync_channel(1);
    let event = JournalEvent::Intent {
        operation_id: job.effect_id("ensure-workspace").unwrap(),
        idempotency_key: job.effect_id("ensure-workspace-key").unwrap(),
        intent_digest: Digest::of_text("stalled-workspace"),
    };
    let effect = job.effect_id("ensure-workspace").unwrap();
    let next_effect = JournalEvent::Intent {
        operation_id: job.effect_id("start-workspace").unwrap(),
        idempotency_key: job.effect_id("start-workspace-key").unwrap(),
        intent_digest: Digest::of_text("next-effect"),
    };
    owner.lifecycle = Some(ActiveLifecycle::Launch(ActiveLaunch {
        operation: job.receipt.operation_id.clone(),
        attempt: job.receipt.attempt,
        cancellation_inspection: false,
        journal: events,
        checkpoints: received,
        worker: thread::spawn(move || {
            journal.append("2026-09-27T00:00:00Z", event).unwrap();
            entered.send(()).unwrap();
            held.recv_timeout(Duration::from_secs(2)).unwrap();
            if cancel {
                journal
                    .append(
                        "2026-09-27T00:00:00Z",
                        JournalEvent::ProviderObserved {
                            operation_id: effect.clone(),
                            disposition: ProviderDisposition::Succeeded,
                            receipt_digest: Some(Digest::of_text("observed")),
                        },
                    )
                    .unwrap();
                journal
                    .append(
                        "2026-09-27T00:00:00Z",
                        JournalEvent::Terminal {
                            operation_id: effect,
                            disposition: TerminalDisposition::Succeeded,
                        },
                    )
                    .unwrap();
                assert!(journal.append("2026-09-27T00:00:00Z", next_effect).is_err());
            }
            Err(RuntimeLaunchReason::Uncertain)
        }),
    }));
    let deadline = Instant::now() + Duration::from_secs(2);
    while ready.try_recv().is_err() {
        assert!(
            Instant::now() < deadline,
            "worker intent was not acknowledged"
        );
        owner.advance_lifecycle(102).unwrap();
        thread::yield_now();
    }
    for _ in 0..3 {
        assert!(health(&connections).environments.is_empty());
        let started = Instant::now();
        assert!(matches!(
            runtime_exchange(
                &mut owner,
                &connections,
                &requests,
                observe_runtime(&job.receipt)
            ),
            RuntimeControllerControlResponse::Runtime { .. }
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(
            owner
                .service
                .admit_runtime_launch(request.clone(), 103)
                .unwrap()
                .stage,
            RuntimeLaunchStage::Admitted
        );
        let (reply, result) = mpsc::sync_channel(1);
        owner.handle(Work::Admin(Box::new(DockerControllerAdminRequest::ProjectStatus(
            serde_json::from_value(serde_json::json!({
                "contractVersion":"5.0.0", "operation":"project-status", "runtimeId":"runtime-1", "projectId":"project-1", "idempotencyKey":"status"
            })).unwrap(),
        )), reply)).unwrap();
        assert!(
            matches!(result.try_recv().unwrap(), AdminReply::Complete(response) if matches!(*response, DockerControllerAdminResponse::ProjectStatus(_)))
        );
    }
    if cancel {
        let started = Instant::now();
        assert!(matches!(
            runtime_exchange(
                &mut owner,
                &connections,
                &requests,
                cancel_runtime(&job.receipt)
            ),
            RuntimeControllerControlResponse::Runtime { .. }
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(
            matches!(&owner.lifecycle, Some(ActiveLifecycle::Launch(active)) if !active.worker.is_finished()),
            "acknowledged while provider is still stalled"
        );
    }
    release.send(()).unwrap();
    while owner.lifecycle.is_some() {
        assert!(Instant::now() < deadline, "worker outcome was not settled");
        owner.advance_lifecycle(104).unwrap();
        thread::yield_now();
    }
    if cancel {
        drop(owner);
        (owner, connections, requests) = fixture(&directory);
        let (cancelled, _) = owner
            .service
            .next_runtime_launch_execution(105)
            .unwrap()
            .unwrap();
        assert!(cancelled.receipt.cancellation_requested);
        let (_, journal) = mpsc::sync_channel(1);
        let (_, checkpoints) = mpsc::sync_channel(1);
        owner.lifecycle = Some(ActiveLifecycle::Launch(ActiveLaunch {
            operation: cancelled.receipt.operation_id,
            attempt: cancelled.receipt.attempt,
            journal,
            checkpoints,
            cancellation_inspection: true,
            worker: thread::spawn(|| {
                Ok(LaunchOutcome::Cancelled(
                    RuntimeLaunchDisposition::Uncertain,
                ))
            }),
        }));
        while owner.lifecycle.is_some() {
            assert!(Instant::now() < deadline);
            owner.advance_lifecycle(106).unwrap();
            thread::yield_now();
        }
    }
    let receipt = owner
        .service
        .admit_runtime_launch(request.clone(), 105)
        .unwrap();
    assert_eq!(receipt.stage, RuntimeLaunchStage::Uncertain);
    assert_eq!(receipt.disposition, RuntimeLaunchDisposition::Uncertain);
    assert!(matches!(
        runtime_exchange(
            &mut owner,
            &connections,
            &requests,
            observe_runtime(&receipt)
        ),
        RuntimeControllerControlResponse::Runtime { .. }
    ));
    drop(owner);
    let (mut owner, _, _) = fixture(&directory);
    assert_eq!(
        owner.service.admit_runtime_launch(request, 106).unwrap(),
        receipt
    );
    owner.advance_lifecycle(107).unwrap();
    assert!(owner.lifecycle.is_none());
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
        assert!(health(&connections).fresh_host.is_none());
        let mut quota = connection(&connections, true, &active);
        write_runtime_controller_frame(
            &mut quota,
            &DockerControllerAdminRequest::QueryInstallationQuota {},
        )
        .unwrap();
        assert!(
            matches!(read_runtime_controller_frame(&mut quota).unwrap(), DockerControllerAdminResponse::InstallationQuota { quota } if quota == connections.quota)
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
        DockerControllerAdminResponse::FreshHostRegistered {
            host_generation: 1,
            ..
        }
    ));
    assert_eq!(health(&connections).fresh_host.unwrap().host_generation, 1);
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
        DockerControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid
        }
    ));
    assert_eq!(health(&connections).fresh_host.unwrap().host_generation, 1);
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
    let mut oversized = connection(&connections, false, &active);
    let size = spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_REQUEST_BYTES as u32 + 1;
    // No payload follows: rejection must happen from the header rather than
    // waiting for the five-second socket timeout.
    oversized.write_all(&size.to_be_bytes()).unwrap();
    assert!(matches!(
        read_runtime_controller_frame(&mut oversized).unwrap(),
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
    assert!(health(&connections).fresh_host.is_none());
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
        register(&mut owner);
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
        }
        assert!(
            owner
                .service
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .unwrap()
                .available
        );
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
        assert!(!capability.fresh_host.unwrap().available);
        assert!(!capability.environments[0].delete_supported);
        assert!(
            !owner
                .service
                .capability_snapshot()
                .unwrap()
                .fresh_host
                .unwrap()
                .available
        );
    }
}

#[test]
fn abandoned_admission_does_not_hold_authority_or_prevent_a_new_waiter() {
    let directory = Directory::new();
    let (mut owner, connections, _requests) = fixture(&directory);
    register(&mut owner);
    let (reply, result) = mpsc::sync_channel(1);
    drop(result); // Client disconnected while this admission was queued.
    owner
        .handle(Work::Admin(Box::new(wait_request()), reply))
        .unwrap();
    assert!(owner.waiting.is_none());
    assert!(!health(&connections).fresh_host.unwrap().available);
    let admission = admitted_wait(&mut owner);
    assert!(health(&connections).fresh_host.unwrap().available);
    drop(admission);
    assert!(!health(&connections).fresh_host.unwrap().available);
}

#[test]
fn waiting_host_receives_the_durable_claim_after_admission_and_rejects_a_second_waiter() {
    let directory = Directory::new();
    let (mut owner, connections, _requests) = fixture(&directory);
    register(&mut owner);
    let first = admitted_wait(&mut owner);
    let second = admitted_wait(&mut owner);
    assert!(matches!(
        second.recv().unwrap(),
        AdminReply::Complete(response) if matches!(*response, DockerControllerAdminResponse::Failed {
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
                host_id: id("host-1"),
                host_generation: 1,
                project_id: id("project-1"),
                template_id: id("template-1"),
                template_revision: Digest::of_text("template"),
                idempotency_key: id("create-1"),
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
    let DockerControllerAdminResponse::FreshClaim { claim } = completion.recv().unwrap() else {
        panic!("expected exact durable claim")
    };
    assert_eq!(claim.host_id, id("host-1"));
    assert_eq!(claim.host_generation, 1);
    drop(lease);
    assert!(!health(&connections).fresh_host.unwrap().available);
}
