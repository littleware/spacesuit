//! TC-CON-HOST-CONTROL-003: runtime-owned launch admission and publication.

use serde_json::{Value, json};
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest, RuntimeConfiguration, TargetAccess},
    host_control::{Id, JournalEvent, OwnershipProof, ProviderDisposition, TerminalDisposition},
    projections::{
        RuntimeInputKind, RuntimeInputReference, RuntimeLiveBinding, SecretBytes,
        configured_authentication_intent, projection_target_claims,
    },
    runtime_control::{
        AbortPublicationOperation, AbortPublicationRequest, AppliedDefinitionOwner,
        BeginPublicationOperation, BeginPublicationRequest, CommitPublicationOperation,
        CommitPublicationRequest, CreateRuntimeOperation, CreateRuntimeRequest,
        PreparedProjectDefinition, PublicationChunk, PublicationMode, PublicationObject,
        PublicationObjectKind, PublicationOutcome, PublicationReceipt,
        RegisteredEnvironmentProfile, RuntimeController, RuntimeControllerQuota,
        RuntimeControllerRemoteRequest, RuntimeEnvironmentRecord, RuntimeLaunchCheckpoint,
        RuntimeLaunchExecution, RuntimeLaunchInputSelection, RuntimeLaunchOperation,
        RuntimeLaunchReason, RuntimeLaunchRetryRequest, RuntimeLaunchStage, RuntimeOperationKind,
        RuntimeOperationRequest, RuntimeSessionEndpoint, RuntimeSessionKind,
        UnregisterProjectOperation, UnregisterProjectRequest, WritePublicationOperation,
    },
};
use std::{fs, path::PathBuf};

fn private_retry(runtime: &Id, project: &Id, operation: &Id, key: Id) -> RuntimeLaunchRetryRequest {
    RuntimeLaunchRetryRequest {
        request: RuntimeOperationRequest {
            contract_version: "5.0.0".into(),
            operation: RuntimeOperationKind::RetryRuntimeEnvironment,
            runtime_id: runtime.clone(),
            project_id: project.clone(),
            operation_id: operation.clone(),
            idempotency_key: key,
        },
        inputs: None,
    }
}

fn project_document(registration: Option<Value>) -> Value {
    let mut value = json!({
        "schema_version": "1",
        "project": {"name": "runtime-launch-contract"},
        "workspace": {"mode": "local-only"}
    });
    if let Some(registration) = registration {
        value["project"]["registration"] = registration;
    }
    value
}

fn runtime_create(key: &str, session: u8) -> CreateRuntimeRequest {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let mut bytes = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
    bytes.extend_from_slice(&[session; 32]);
    CreateRuntimeRequest {
        contract_version: "5.0.0".into(),
        operation: CreateRuntimeOperation::Create,
        runtime_id: id("runtime"),
        project_id: id("project"),
        definition_revision: 1,
        idempotency_key: id(key),
        source_ref: None,
        session_public_key: format!("ssh-ed25519 {}", STANDARD.encode(bytes)),
    }
}

// C04/C09: native owner selection can consume launch-only inputs without a Hub;
// neither omission of the public session key nor private selection crosses the
// public request boundary. Exact admission survives pointer updates and restart.
#[test]
fn c04_native_launch_selects_private_inputs_without_publishing_or_hub_authority() {
    use spacesuit_core::runtime_control::RuntimeLaunchRequest;
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (_, first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&first).unwrap();
    let (publication, mut local) =
        stage_definition(&mut controller, &definition, "local", Some(1), b"local");
    local.mode = PublicationMode::LaunchOnly;
    controller.commit_project_publication(&local).unwrap();
    let mut request = RuntimeLaunchRequest::from(runtime_create("native", 1));
    request.session_public_key = None;
    request.publication_id = Some(publication.publication_id.clone());
    request.definition_revision = 2;
    let value = serde_json::to_value(&request).unwrap();
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&json!({"kind":"launch-runtime","request":value})));
    assert!(!validator.is_valid(&json!({"kind":"runtime","request":value})));
    assert!(serde_json::from_value::<RuntimeControllerRemoteRequest>(value.clone()).is_err());
    assert!(serde_json::from_value::<CreateRuntimeRequest>(value).is_err());
    let before = fixture.state();
    for changed in ["project", "revision", "publication", "key"] {
        let mut invalid = request.clone();
        match changed {
            "project" => invalid.project_id = id("foreign"),
            "revision" => invalid.definition_revision = 1,
            "publication" => invalid.publication_id = Some(id("unknown")),
            _ => invalid.session_public_key = Some("invalid".into()),
        }
        assert!(
            controller
                .admit_native_runtime_launch(invalid, 100)
                .is_err()
        );
        assert_eq!(fixture.state(), before);
    }
    let admitted = controller
        .admit_native_runtime_launch(request.clone(), 100)
        .unwrap();
    admitted.validate_for_creation(&request).unwrap();
    let mut changed_inputs = admitted.clone();
    changed_inputs.definition_revision += 1;
    assert!(changed_inputs.validate_for_creation(&request).is_err());
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    assert!(
        controller
            .runtime_launch_status(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("public-status")
            )
            .is_err()
    );
    // Multiple native creations need no synthetic keys and remain independent.
    let mut second = request.clone();
    second.idempotency_key = id("second-native");
    let independent = controller.admit_native_runtime_launch(second, 101).unwrap();
    assert_ne!(admitted.environment_id, independent.environment_id);
    let (_, newer) = stage_definition(&mut controller, &definition, "newer", Some(1), b"newer");
    controller.commit_project_publication(&newer).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    let before = fixture.state();
    assert_eq!(
        controller
            .admit_native_runtime_launch(request.clone(), 105)
            .unwrap(),
        admitted
    );
    let execution = controller
        .runtime_launch_execution(&admitted.operation_id)
        .unwrap();
    assert_eq!(execution.request, request);
    assert!(execution.inputs.load_definition().is_ok());
    let observed = controller
        .native_runtime_launch_status(
            &id("runtime"),
            &id("project"),
            &admitted.operation_id,
            id("private-status"),
        )
        .unwrap();
    assert_eq!(observed.environment_id, admitted.environment_id);
    let observation = spacesuit_core::runtime_control::RuntimeOperationRequest {
        contract_version: "5.0.0".into(),
        operation: spacesuit_core::runtime_control::RuntimeOperationKind::ObserveOperation,
        runtime_id: request.runtime_id.clone(),
        project_id: request.project_id.clone(),
        operation_id: admitted.operation_id.clone(),
        idempotency_key: id("private-status"),
    };
    observed
        .validate_for_operation(&observation, false)
        .unwrap();
    let mut crossed = observation.clone();
    crossed.operation_id = independent.operation_id;
    assert!(observed.validate_for_operation(&crossed, false).is_err());
    assert_eq!(fixture.state(), before);
    let mut changed = request;
    changed.publication_id = None;
    assert_eq!(
        controller.admit_native_runtime_launch(changed, 106),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    assert_eq!(fixture.state(), before);
}

fn launch_checkpoint(stage: RuntimeLaunchStage) -> RuntimeLaunchCheckpoint {
    RuntimeLaunchCheckpoint {
        stage,
        backend_state_digest: Digest::of_text(&format!("checkpoint-{stage:?}")),
        session_endpoint: matches!(
            stage,
            RuntimeLaunchStage::ServicesReady | RuntimeLaunchStage::Completed
        )
        .then(|| RuntimeSessionEndpoint {
            kind: RuntimeSessionKind::DockerPrivateSession,
            container_id: id("owned-container"),
            network_id: id("owned-network"),
            port: 22,
            host_public_key: runtime_create("host-key", 90).session_public_key,
            user: "developer".into(),
            environment_generation: 1,
            app_server_instance_id: id("app-server"),
            app_server_process_generation: 1,
            plan_fingerprint: Digest::of_text("plan"),
            codex_release: "0.116.0".into(),
            codex_runtime_digest: Digest::of_text("codex"),
            architecture: spacesuit_core::operations::TargetArchitecture::Amd64,
        }),
    }
}

fn launch_effect(job: &RuntimeLaunchExecution, step: &str) -> JournalEvent {
    JournalEvent::Intent {
        operation_id: job.effect_id(step).unwrap(),
        idempotency_key: job.effect_id(&format!("{step}-key")).unwrap(),
        intent_digest: Digest::of_text(step),
    }
}

// C09: public framing and response validation bind the returned launch to its
// exact request without exposing or accepting private preparation authority.
#[test]
fn c09_runtime_wire_binds_requests_receipts_and_rejects_private_fields() {
    use spacesuit_core::runtime_control::{
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerRemoteReceipt, RuntimeOperationKind, RuntimeOperationRequest,
        read_runtime_controller_frame, write_runtime_controller_frame,
    };
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "initial",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let create = runtime_create("create", 1);
    let capability = controller.capability_snapshot().unwrap();
    capability.validate().unwrap();
    assert_eq!(capability.projects.len(), 1);
    assert!(!capability.projects[0].launchable);
    assert!(
        validator.is_valid(
            &serde_json::to_value(RuntimeControllerControlResponse::Healthy {
                capability: Box::new(capability.clone())
            })
            .unwrap()
        )
    );
    for field in [
        "runtimeId",
        "definitionRevision",
        "launchable",
        "operations",
    ] {
        let mut value = serde_json::to_value(&capability).unwrap();
        value["projects"][0][field] = match field {
            "runtimeId" => json!("another-runtime"),
            "definitionRevision" => json!(0),
            "launchable" => json!(true),
            _ => json!(["create-runtime-environment"]),
        };
        let changed: spacesuit_core::runtime_control::RuntimeControllerCapabilitySnapshot =
            serde_json::from_value(value).unwrap();
        assert!(changed.validate().is_err(), "{field}");
    }
    let admitted = controller
        .admit_runtime_launch(create.clone(), 100)
        .unwrap();
    let observe = RuntimeOperationRequest {
        contract_version: "5.0.0".into(),
        operation: RuntimeOperationKind::ObserveOperation,
        runtime_id: id("runtime"),
        project_id: id("project"),
        operation_id: admitted.operation_id.clone(),
        idempotency_key: id("observe"),
    };
    let observed = controller
        .runtime_launch_status(
            &observe.runtime_id,
            &observe.project_id,
            &observe.operation_id,
            observe.idempotency_key.clone(),
        )
        .unwrap();
    let mut ready = admitted.clone();
    ready.stage = RuntimeLaunchStage::Completed;
    ready.disposition = spacesuit_core::runtime_control::RuntimeLaunchDisposition::Retained;
    ready.session_endpoint = launch_checkpoint(RuntimeLaunchStage::Completed).session_endpoint;
    ready.validate().unwrap();
    let ready = json!({"kind":"runtime", "receipt":ready});
    assert!(validator.is_valid(&ready));
    for (field, value) in [
        ("user", json!("bad user")),
        ("environmentGeneration", json!(0)),
        ("appServerInstanceId", json!("")),
        ("appServerProcessGeneration", json!(0)),
        ("codexRelease", json!("bad\nrelease")),
        ("architecture", json!("unknown")),
    ] {
        let mut changed = ready.clone();
        changed["receipt"]["sessionEndpoint"][field] = value;
        assert!(!validator.is_valid(&changed), "{field}");
        assert!(
            serde_json::from_value::<RuntimeControllerControlResponse>(changed).map_or(
                true,
                |response| match response {
                    RuntimeControllerControlResponse::Runtime { receipt } =>
                        receipt.validate().is_err(),
                    _ => true,
                }
            ),
            "{field}"
        );
    }
    for (request, receipt) in [
        (
            RuntimeControllerRemoteRequest::CreateRuntime(create),
            admitted,
        ),
        (
            RuntimeControllerRemoteRequest::RuntimeOperation(observe),
            observed,
        ),
    ] {
        let original = RuntimeControllerRemoteReceipt::Launch(receipt.clone());
        original.validate_for_request(&request).unwrap();
        if matches!(request, RuntimeControllerRemoteRequest::CreateRuntime(_)) {
            let mut wrong_revision = receipt.clone();
            wrong_revision.definition_revision += 1;
            assert!(
                RuntimeControllerRemoteReceipt::Launch(wrong_revision)
                    .validate_for_request(&request)
                    .is_err()
            );
        }
        let envelope = RuntimeControllerControlRequest::Runtime {
            request: Box::new(request.clone()),
        };
        assert!(validator.is_valid(&serde_json::to_value(&envelope).unwrap()));
        let mut bytes = Vec::new();
        write_runtime_controller_frame(&mut bytes, &envelope).unwrap();
        let decoded: RuntimeControllerControlRequest =
            read_runtime_controller_frame(bytes.as_slice()).unwrap();
        assert_eq!(decoded, envelope);
        let response = RuntimeControllerControlResponse::Runtime {
            receipt: Box::new(original.clone()),
        };
        assert!(validator.is_valid(&serde_json::to_value(&response).unwrap()));
        let mut bytes = Vec::new();
        write_runtime_controller_frame(&mut bytes, &response).unwrap();
        let decoded: RuntimeControllerControlResponse =
            read_runtime_controller_frame(bytes.as_slice()).unwrap();
        assert_eq!(decoded, response);
        for field in [
            "runtimeId",
            "projectId",
            "idempotencyKey",
            "operation",
            "definitionRevision",
            "attempt",
            "disposition",
            "reason",
        ] {
            let mut changed = serde_json::to_value(&receipt).unwrap();
            changed[field] = match field {
                "operation" => json!("cancel-runtime-environment"),
                "definitionRevision" | "attempt" => json!(0),
                "disposition" => json!("absent"),
                "reason" => json!("uncertain"),
                _ => json!("crossed"),
            };
            let wrong: RuntimeControllerRemoteReceipt = serde_json::from_value(changed).unwrap();
            assert!(wrong.validate_for_request(&request).is_err(), "{field}");
        }
        for field in [
            "configuration",
            "image",
            "command",
            "sourcePath",
            "sessionPrivateKey",
            "prompt",
        ] {
            let mut changed = serde_json::to_value(&envelope).unwrap();
            changed["request"][field] = json!("untrusted");
            assert!(!validator.is_valid(&changed));
            assert!(serde_json::from_value::<RuntimeControllerControlRequest>(changed).is_err());
        }
        let mut changed = serde_json::to_value(&envelope).unwrap();
        changed["request"]["contractVersion"] = json!("4.0.0");
        let RuntimeControllerControlRequest::Runtime { request } =
            serde_json::from_value(changed).unwrap()
        else {
            unreachable!()
        };
        assert!(request.validate().is_err());
    }
}

// C09: broadening the wire receipt union does not broaden another lifecycle's
// private receipt registry or let it replay a runtime-owned creation.
#[test]
fn c09_runtime_receipt_cannot_be_imported_into_native_fresh_history() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "initial",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let request = runtime_create("create", 1);
    let mut receipt = controller
        .admit_runtime_launch(request.clone(), 100)
        .unwrap();
    receipt.idempotency_key = id("crossed-entry");
    let mut crossed: Value = serde_json::from_slice(&fixture.state()).unwrap();
    crossed["freshReceipts"] = json!({"crossed-entry":{
        "requestDigest":Digest::of_json(&serde_json::to_value(request).unwrap()).unwrap(), "receipt":receipt
    }});
    drop(controller);
    fs::write(
        fixture.0.join("controller-state.json"),
        serde_json::to_vec(&crossed).unwrap(),
    )
    .unwrap();
    assert!(
        RuntimeController::open(
            &fixture.0,
            id("runtime"),
            RuntimeControllerQuota {
                max_environments: 4,
                max_running_environments: 4
            }
        )
        .is_err()
    );
}

// C08 / I03 / I16: executor failures persist without automatic redispatch;
// only proven absence releases reservation and applied inputs.
#[test]
fn c08_runtime_failure_preserves_effect_uncertainty_and_releases_only_absence() {
    use spacesuit_core::runtime_control::RuntimeLaunchDisposition;
    for phase in 0..3 {
        let fixture = Fixture::new();
        let quota = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 1,
        };
        let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
        let mut controller = open();
        let mut definition = prepared_definition("project");
        definition.project_quota = quota;
        let (_, commit) = stage_definition(&mut controller, &definition, "initial", None, b"old");
        controller.commit_project_publication(&commit).unwrap();
        let request = runtime_create("create", 1);
        let receipt = controller
            .admit_runtime_launch(request.clone(), 100)
            .unwrap();
        let job = controller.next_runtime_launch_execution().unwrap().unwrap();
        if phase != 0 {
            controller
                .checkpoint_runtime_launch(
                    &receipt.operation_id,
                    1,
                    launch_checkpoint(RuntimeLaunchStage::InputsReady),
                    101,
                )
                .unwrap();
            controller
                .append_runtime_launch_event(
                    &receipt.operation_id,
                    1,
                    launch_effect(&job, "ensure"),
                    102,
                )
                .unwrap();
        }
        if phase == 2 {
            settle_effect(&mut controller, &job, "ensure", 103);
            controller
                .checkpoint_runtime_launch(
                    &receipt.operation_id,
                    1,
                    launch_checkpoint(RuntimeLaunchStage::ResourcesReady),
                    104,
                )
                .unwrap();
        }
        let (_, replacement) =
            stage_definition(&mut controller, &definition, "replacement", Some(1), b"new");
        controller.commit_project_publication(&replacement).unwrap();
        let before = fixture.state();
        assert_eq!(
            controller.fail_runtime_launch(
                &receipt.operation_id,
                2,
                RuntimeLaunchReason::RuntimeUnavailable
            ),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        assert_eq!(fixture.state(), before);
        let failed = controller
            .fail_runtime_launch(
                &receipt.operation_id,
                1,
                RuntimeLaunchReason::RuntimeUnavailable,
            )
            .unwrap();
        assert_eq!(
            failed.stage,
            [
                RuntimeLaunchStage::FailedNoEffect,
                RuntimeLaunchStage::Uncertain,
                RuntimeLaunchStage::FailedRetained
            ][phase]
        );
        assert_eq!(
            failed.disposition,
            [
                RuntimeLaunchDisposition::Absent,
                RuntimeLaunchDisposition::Uncertain,
                RuntimeLaunchDisposition::Retained
            ][phase]
        );
        assert!(
            controller
                .next_runtime_launch_execution()
                .unwrap()
                .is_none()
        );
        drop(controller);
        let mut controller = open();
        assert_eq!(
            controller.admit_runtime_launch(request, 105).unwrap(),
            failed
        );
        assert_eq!(
            controller
                .fail_runtime_launch(
                    &receipt.operation_id,
                    1,
                    RuntimeLaunchReason::RuntimeUnavailable
                )
                .unwrap(),
            failed
        );
        assert!(
            controller
                .next_runtime_launch_execution()
                .unwrap()
                .is_none()
        );
        let mut another = runtime_create("another", 2);
        another.definition_revision = 2;
        if phase == 0 {
            assert!(
                job.inputs.load_definition().is_err(),
                "superseded unreferenced input was collected"
            );
            controller.admit_runtime_launch(another, 106).unwrap();
        } else {
            assert!(
                job.inputs.load_definition().is_ok(),
                "uncertain/retained work keeps its exact input"
            );
            assert_eq!(
                controller.admit_runtime_launch(another, 106),
                Err(RuntimeLaunchReason::QuotaExceeded)
            );
        }
    }
}

// TC-CON-HOST-CONTROL-003 C03/C08, TC-INT-HOST-CONTROL-001 I05:
// retries retain allocation and all realized intent, including unfinished and
// completed effects. A proven no-effect retry may consume the latest publication.
#[test]
fn c08_retry_preserves_environment_work_and_request_identity() {
    for phase in 0..3 {
        let fixture = Fixture::new();
        let quota = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 1,
        };
        let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
        let mut controller = open();
        let mut definition = prepared_definition("project");
        definition.project_quota = quota;
        let (_, commit) = stage_definition(&mut controller, &definition, "first", None, b"old");
        controller.commit_project_publication(&commit).unwrap();
        let create = runtime_create("create", 1);
        let admitted = controller
            .admit_runtime_launch(create.clone(), 100)
            .unwrap();
        let initial = controller
            .runtime_launch_execution(&admitted.operation_id)
            .unwrap();
        let original_definition =
            serde_json::to_value(initial.inputs.load_definition().unwrap()).unwrap();
        if phase != 0 {
            controller
                .checkpoint_runtime_launch(
                    &admitted.operation_id,
                    1,
                    launch_checkpoint(RuntimeLaunchStage::InputsReady),
                    101,
                )
                .unwrap();
            controller
                .append_runtime_launch_event(
                    &admitted.operation_id,
                    1,
                    launch_effect(&initial, "ensure"),
                    102,
                )
                .unwrap();
        }
        if phase == 2 {
            settle_effect(&mut controller, &initial, "ensure", 103);
            controller
                .checkpoint_runtime_launch(
                    &admitted.operation_id,
                    1,
                    launch_checkpoint(RuntimeLaunchStage::ResourcesReady),
                    104,
                )
                .unwrap();
        }
        let prior = controller
            .runtime_launch_execution(&admitted.operation_id)
            .unwrap();
        let failed = controller
            .fail_runtime_launch(
                &admitted.operation_id,
                1,
                RuntimeLaunchReason::RuntimeUnavailable,
            )
            .unwrap();
        assert!(failed.retryable);
        definition.image_identity = Digest::of_text("updated-prepared-image");
        let (_, next) = stage_definition(&mut controller, &definition, "latest", Some(1), b"new");
        controller.commit_project_publication(&next).unwrap();
        let retry = controller
            .retry_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("retry-2"),
                105,
            )
            .unwrap();
        assert_eq!(retry.attempt, 2);
        assert_eq!(retry.environment_id, admitted.environment_id);
        assert_eq!(retry.operation_id, admitted.operation_id);
        assert_eq!(retry.definition_revision, if phase == 0 { 2 } else { 1 });
        let job = controller
            .runtime_launch_execution(&admitted.operation_id)
            .unwrap();
        assert_eq!(job.deadline_ms, initial.deadline_ms + 5);
        assert_eq!(job.environment_instance_id, initial.environment_instance_id);
        assert_eq!(job.request.definition_revision, retry.definition_revision);
        assert_eq!(job.journal, prior.journal);
        if phase == 0 {
            assert_ne!(
                serde_json::to_value(job.inputs.load_definition().unwrap()).unwrap(),
                original_definition
            );
            assert_ne!(
                job.effect_id("ensure").unwrap(),
                initial.effect_id("ensure").unwrap()
            );
        } else {
            assert_eq!(
                serde_json::to_value(job.inputs.load_definition().unwrap()).unwrap(),
                original_definition
            );
            assert_eq!(job.checkpoint, prior.checkpoint);
            assert_eq!(
                job.effect_id("ensure").unwrap(),
                initial.effect_id("ensure").unwrap()
            );
        }
        let before = fixture.state();
        assert_eq!(
            controller.append_runtime_launch_event(
                &admitted.operation_id,
                1,
                launch_effect(&initial, "late-worker"),
                106
            ),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        assert_eq!(fixture.state(), before);
        if phase == 1 {
            settle_effect(&mut controller, &job, "ensure", 107);
        }
        let mut conflicting = create.clone();
        conflicting.definition_revision = 2;
        assert_eq!(
            controller.admit_runtime_launch(conflicting, 107),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        let replay = controller
            .admit_runtime_launch(create.clone(), 107)
            .unwrap();
        assert_eq!(replay.attempt, 2);
        assert_eq!(replay.operation_id, admitted.operation_id);
        assert_eq!(replay.environment_id, admitted.environment_id);
        let replay =
            spacesuit_core::runtime_control::RuntimeControllerRemoteReceipt::Launch(replay);
        replay
            .validate_for_request(&RuntimeControllerRemoteRequest::CreateRuntime(
                create.clone(),
            ))
            .unwrap();
        let mut newer_request = create.clone();
        newer_request.definition_revision = 3;
        assert!(
            replay
                .validate_for_request(&RuntimeControllerRemoteRequest::CreateRuntime(
                    newer_request
                ))
                .is_err()
        );
        controller
            .fail_runtime_launch(
                &admitted.operation_id,
                2,
                RuntimeLaunchReason::RuntimeUnavailable,
            )
            .unwrap();
        drop(controller);
        let mut controller = open();
        assert_eq!(
            controller
                .retry_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("retry-2"),
                    108
                )
                .unwrap(),
            retry
        );
        let mut failed = failed;
        for attempt in 3..=6 {
            let now = initial.deadline_ms + u64::from(attempt) * 100;
            let retried = controller
                .retry_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id(&format!("retry-{attempt}")),
                    now,
                )
                .unwrap();
            assert_eq!(retried.attempt, attempt);
            assert_eq!(retried.environment_id, admitted.environment_id);
            let execution = controller
                .runtime_launch_execution(&admitted.operation_id)
                .unwrap();
            assert_eq!(execution.deadline_ms - now, initial.deadline_ms - 100);
            failed = controller
                .fail_runtime_launch(
                    &admitted.operation_id,
                    attempt,
                    RuntimeLaunchReason::RuntimeUnavailable,
                )
                .unwrap();
            assert!(failed.retryable);
        }
        let before = fixture.state();
        assert_eq!(
            controller.cancel_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("retry-2")
            ),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        assert_eq!(fixture.state(), before);
        drop(controller);
        let mut controller = open();
        assert_eq!(
            controller
                .retry_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("retry-2"),
                    111
                )
                .unwrap(),
            retry
        );
        assert_eq!(
            controller.admit_runtime_launch(create, 111).unwrap(),
            failed
        );
    }
}

// C05/C08/C09: retry acknowledgement is atomic, keeps private/public scope,
// and gives each explicit attempt a bounded execution window.
#[test]
fn c08_retry_is_atomic_scoped_and_bounds_each_execution() {
    for has_session in [true, false] {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let definition = prepared_definition("project");
        let (_, commit) = stage_definition(&mut controller, &definition, "initial", None, b"input");
        controller.commit_project_publication(&commit).unwrap();
        let mut create = spacesuit_core::runtime_control::RuntimeLaunchRequest::from(
            runtime_create("create", 1),
        );
        if !has_session {
            create.session_public_key = None;
        }
        let admitted = controller
            .admit_native_runtime_launch(create.clone(), 100)
            .unwrap();
        let deadline = controller
            .runtime_launch_execution(&admitted.operation_id)
            .unwrap()
            .deadline_ms;
        let failed = controller
            .fail_runtime_launch(
                &admitted.operation_id,
                1,
                RuntimeLaunchReason::RuntimeUnavailable,
            )
            .unwrap();
        let before = fixture.state();
        for (runtime, project, operation, key, now) in [
            (
                id("foreign"),
                id("project"),
                admitted.operation_id.clone(),
                id("retry"),
                101,
            ),
            (
                id("runtime"),
                id("foreign"),
                admitted.operation_id.clone(),
                id("retry"),
                101,
            ),
            (
                id("runtime"),
                id("project"),
                id("foreign"),
                id("retry"),
                101,
            ),
            (
                id("runtime"),
                id("project"),
                admitted.operation_id.clone(),
                id("create"),
                101,
            ),
            (
                id("runtime"),
                id("project"),
                admitted.operation_id.clone(),
                commit.idempotency_key.clone(),
                101,
            ),
            (
                id("runtime"),
                id("project"),
                admitted.operation_id.clone(),
                id("retry"),
                99,
            ),
        ] {
            assert!(
                controller
                    .retry_native_runtime_launch(
                        &private_retry(&runtime, &project, &operation, key),
                        now
                    )
                    .is_err()
            );
            assert_eq!(fixture.state(), before);
        }
        if !has_session {
            assert_eq!(
                controller.retry_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("retry"),
                    101
                ),
                Err(RuntimeLaunchReason::OwnershipMismatch)
            );
            assert_eq!(fixture.state(), before);
        }
        let fault = fixture.0.join("controller-state.json.new");
        fs::create_dir(&fault).unwrap();
        assert_eq!(
            controller.retry_native_runtime_launch(
                &private_retry(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("retry")
                ),
                101
            ),
            Err(RuntimeLaunchReason::RuntimeUnavailable)
        );
        assert_eq!(fixture.state(), before);
        fs::remove_dir(fault).unwrap();
        drop(controller);
        let mut controller = fixture.open();
        assert_eq!(
            controller
                .admit_native_runtime_launch(create.clone(), 102)
                .unwrap(),
            failed
        );
        let retried = controller
            .retry_native_runtime_launch(
                &private_retry(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("retry"),
                ),
                deadline + 103,
            )
            .unwrap();
        assert_eq!(retried.attempt, 2);
        assert_eq!(
            controller
                .runtime_launch_execution(&admitted.operation_id)
                .unwrap()
                .deadline_ms,
            deadline + 103 + (deadline - 100)
        );
        controller
            .cancel_native_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("cancel"),
            )
            .unwrap();
        let third = controller
            .retry_native_runtime_launch(
                &private_retry(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("after-cancel"),
                ),
                deadline + 104,
            )
            .unwrap();
        assert_eq!(third.attempt, 3);
        assert_eq!(third.environment_id, admitted.environment_id);
        let cancelled = controller
            .cancel_native_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("cancel-third"),
            )
            .unwrap();
        assert!(cancelled.retryable);
        drop(controller);
        let mut controller = fixture.open();
        assert_eq!(
            controller
                .retry_native_runtime_launch(
                    &private_retry(
                        &id("runtime"),
                        &id("project"),
                        &admitted.operation_id,
                        id("retry")
                    ),
                    deadline
                )
                .unwrap(),
            retried
        );
        assert!(
            controller
                .next_runtime_launch_execution()
                .unwrap()
                .is_none()
        );
    }
}

// C04/C08/I05: a released reservation must win quota again. A private
// launch-only input must never silently become the registered latest input.
#[test]
fn c08_retry_readmits_quota_and_preserves_private_selection() {
    let fixture = Fixture::new();
    let quota = RuntimeControllerQuota {
        max_environments: 1,
        max_running_environments: 1,
    };
    let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
    let mut controller = open();
    let mut definition = prepared_definition("project");
    definition.project_quota = quota;
    let (_, commit) =
        stage_definition(&mut controller, &definition, "initial", None, b"registered");
    controller.commit_project_publication(&commit).unwrap();
    let first = controller
        .admit_runtime_launch(runtime_create("first", 1), 100)
        .unwrap();
    controller
        .fail_runtime_launch(
            &first.operation_id,
            1,
            RuntimeLaunchReason::RuntimeUnavailable,
        )
        .unwrap();
    let occupant = controller
        .admit_runtime_launch(runtime_create("occupant", 2), 101)
        .unwrap();
    let before = fixture.state();
    assert_eq!(
        controller.retry_runtime_launch(
            &id("runtime"),
            &id("project"),
            &first.operation_id,
            id("retry"),
            102
        ),
        Err(RuntimeLaunchReason::QuotaExceeded)
    );
    assert_eq!(fixture.state(), before);
    controller
        .cancel_runtime_launch(
            &id("runtime"),
            &id("project"),
            &occupant.operation_id,
            id("cancel-occupant"),
        )
        .unwrap();
    let retried = controller
        .retry_runtime_launch(
            &id("runtime"),
            &id("project"),
            &first.operation_id,
            id("retry"),
            103,
        )
        .unwrap();
    assert_eq!(retried.environment_id, first.environment_id);
    controller
        .cancel_runtime_launch(
            &id("runtime"),
            &id("project"),
            &first.operation_id,
            id("cancel-first"),
        )
        .unwrap();

    let (staged, mut local) =
        stage_definition(&mut controller, &definition, "local", Some(1), b"private");
    local.mode = PublicationMode::LaunchOnly;
    controller.commit_project_publication(&local).unwrap();
    let mut create =
        spacesuit_core::runtime_control::RuntimeLaunchRequest::from(runtime_create("native", 3));
    create.session_public_key = None;
    create.definition_revision = 2;
    create.publication_id = Some(staged.publication_id.clone());
    let native = controller
        .admit_native_runtime_launch(create.clone(), 104)
        .unwrap();
    controller
        .fail_runtime_launch(
            &native.operation_id,
            1,
            RuntimeLaunchReason::RuntimeUnavailable,
        )
        .unwrap();
    assert!(
        fixture.directory(&staged).exists(),
        "failure queues collection"
    );
    let before = fixture.state();
    assert_eq!(
        controller.retry_native_runtime_launch(
            &private_retry(
                &id("runtime"),
                &id("project"),
                &native.operation_id,
                id("retry-native")
            ),
            105
        ),
        Err(RuntimeLaunchReason::InputUnavailable)
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    assert_eq!(fixture.state(), before);

    let (_, mut replacement) = stage_definition(
        &mut controller,
        &definition,
        "corrected",
        Some(1),
        b"corrected",
    );
    replacement.mode = PublicationMode::LaunchOnly;
    let published = controller.commit_project_publication(&replacement).unwrap();
    let mut request = private_retry(
        &id("runtime"),
        &id("project"),
        &native.operation_id,
        id("retry-native"),
    );
    request.inputs = Some(RuntimeLaunchInputSelection {
        publication_id: published.publication_id.clone(),
        definition_revision: published.definition_revision.unwrap(),
    });
    let retried = controller
        .retry_native_runtime_launch(&request, 106)
        .unwrap();
    assert_eq!(retried.operation_id, native.operation_id);
    assert_eq!(retried.environment_id, native.environment_id);
    assert_eq!(
        retried.definition_revision,
        published.definition_revision.unwrap()
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    drop(controller);
    let mut controller = open();
    assert_eq!(
        controller
            .retry_native_runtime_launch(&request, 107)
            .unwrap(),
        retried
    );
    controller
        .admit_native_runtime_launch(create.clone(), 108)
        .unwrap()
        .validate_for_creation(&create)
        .unwrap();
    let execution = controller
        .runtime_launch_execution(&native.operation_id)
        .unwrap();
    assert_eq!(
        execution.request.publication_id.as_ref(),
        Some(&published.publication_id)
    );
    let before = fixture.state();
    request.inputs = None;
    assert_eq!(
        controller.retry_native_runtime_launch(&request, 109),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    assert_eq!(fixture.state(), before);
}

fn settle_effect(
    controller: &mut RuntimeController,
    job: &RuntimeLaunchExecution,
    step: &str,
    now: u64,
) {
    for event in [
        JournalEvent::ProviderObserved {
            operation_id: job.effect_id(step).unwrap(),
            disposition: ProviderDisposition::Succeeded,
            receipt_digest: Some(Digest::of_text(step)),
        },
        JournalEvent::Terminal {
            operation_id: job.effect_id(step).unwrap(),
            disposition: TerminalDisposition::Succeeded,
        },
    ] {
        controller
            .append_runtime_launch_event(&job.receipt.operation_id, job.receipt.attempt, event, now)
            .unwrap();
    }
}

// C08/I05/I16: cancellation fences intent immediately, but only a stopped
// executor's resource observation can release a possibly realized environment.
#[test]
fn c08_cancellation_preserves_identity_and_requires_resource_observation() {
    use spacesuit_core::runtime_control::RuntimeLaunchDisposition as Disposition;
    for has_session in [true, false] {
        for retained in [false, true] {
            for observed in [
                Disposition::Absent,
                Disposition::Retained,
                Disposition::Uncertain,
            ] {
                let fixture = Fixture::new();
                let mut controller = fixture.open();
                let definition = prepared_definition("project");
                let (_, commit) =
                    stage_definition(&mut controller, &definition, "initial", None, b"old");
                controller.commit_project_publication(&commit).unwrap();
                let mut request: spacesuit_core::runtime_control::RuntimeLaunchRequest =
                    runtime_create("create", 1).into();
                if !has_session {
                    request.session_public_key = None;
                }
                let admitted = controller
                    .admit_native_runtime_launch(request.clone(), 100)
                    .unwrap();
                let job = controller.next_runtime_launch_execution().unwrap().unwrap();
                controller
                    .checkpoint_runtime_launch(
                        &admitted.operation_id,
                        1,
                        launch_checkpoint(RuntimeLaunchStage::InputsReady),
                        101,
                    )
                    .unwrap();
                controller
                    .append_runtime_launch_event(
                        &admitted.operation_id,
                        1,
                        launch_effect(&job, "ensure"),
                        102,
                    )
                    .unwrap();
                if retained {
                    settle_effect(&mut controller, &job, "ensure", 103);
                    controller
                        .checkpoint_runtime_launch(
                            &admitted.operation_id,
                            1,
                            launch_checkpoint(RuntimeLaunchStage::ResourcesReady),
                            104,
                        )
                        .unwrap();
                    controller
                        .append_runtime_launch_event(
                            &admitted.operation_id,
                            1,
                            launch_effect(&job, "materialize"),
                            105,
                        )
                        .unwrap();
                }
                let (_, replacement) =
                    stage_definition(&mut controller, &definition, "replacement", Some(1), b"new");
                controller.commit_project_publication(&replacement).unwrap();
                if observed == Disposition::Uncertain {
                    controller
                        .fail_runtime_launch(
                            &admitted.operation_id,
                            1,
                            RuntimeLaunchReason::RuntimeUnavailable,
                        )
                        .unwrap();
                    assert!(
                        controller
                            .next_runtime_launch_execution()
                            .unwrap()
                            .is_none()
                    );
                }
                let before = fixture.state();
                let public = controller.cancel_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("cancel"),
                );
                if !has_session {
                    assert_eq!(public, Err(RuntimeLaunchReason::OwnershipMismatch));
                    assert_eq!(fixture.state(), before);
                }
                let cancelled = controller
                    .cancel_native_runtime_launch(
                        &id("runtime"),
                        &id("project"),
                        &admitted.operation_id,
                        id("cancel"),
                    )
                    .unwrap();
                assert!(cancelled.cancellation_requested);
                assert!(!cancelled.retryable);
                let before = fixture.state();
                assert_eq!(
                    controller.retry_native_runtime_launch(
                        &private_retry(
                            &id("runtime"),
                            &id("project"),
                            &admitted.operation_id,
                            id("retry-before-inspection")
                        ),
                        106
                    ),
                    Err(RuntimeLaunchReason::OperationConflict)
                );
                assert_eq!(fixture.state(), before);
                assert_eq!(
                    cancelled.operation,
                    RuntimeLaunchOperation::CancelRuntimeEnvironment
                );
                assert_eq!(cancelled.environment_id, admitted.environment_id);
                assert_ne!(cancelled.disposition, Disposition::Absent);
                assert!(job.inputs.load_definition().is_ok());
                drop(controller);
                let mut controller = fixture.open();
                assert_eq!(
                    controller
                        .cancel_native_runtime_launch(
                            &id("runtime"),
                            &id("project"),
                            &admitted.operation_id,
                            id("cancel")
                        )
                        .unwrap(),
                    cancelled
                );
                assert!(
                    controller
                        .next_runtime_launch_execution()
                        .unwrap()
                        .unwrap()
                        .receipt
                        .cancellation_requested
                );
                assert_eq!(
                    controller.append_runtime_launch_event(
                        &admitted.operation_id,
                        1,
                        launch_effect(&job, "another-effect"),
                        106
                    ),
                    Err(RuntimeLaunchReason::OperationConflict)
                );
                assert_eq!(
                    controller.fail_runtime_launch(
                        &admitted.operation_id,
                        1,
                        RuntimeLaunchReason::RuntimeUnavailable
                    ),
                    Err(RuntimeLaunchReason::OperationConflict)
                );
                // The in-flight effect can still report what actually happened.
                settle_effect(
                    &mut controller,
                    &job,
                    if retained { "materialize" } else { "ensure" },
                    107,
                );
                let next_stage = if retained {
                    RuntimeLaunchStage::ServicesReady
                } else {
                    RuntimeLaunchStage::ResourcesReady
                };
                assert!(
                    controller
                        .checkpoint_runtime_launch(
                            &admitted.operation_id,
                            1,
                            launch_checkpoint(next_stage),
                            108
                        )
                        .is_err()
                );
                let before = fixture.state();
                assert_eq!(
                    controller.settle_runtime_launch_cancellation(
                        &admitted.operation_id,
                        2,
                        observed
                    ),
                    Err(RuntimeLaunchReason::OperationConflict)
                );
                assert_eq!(
                    controller.settle_runtime_launch_cancellation(
                        &admitted.operation_id,
                        1,
                        Disposition::Reserved
                    ),
                    Err(RuntimeLaunchReason::OperationConflict)
                );
                assert_eq!(fixture.state(), before);
                if observed == Disposition::Retained && !retained {
                    assert_eq!(
                        controller.settle_runtime_launch_cancellation(
                            &admitted.operation_id,
                            1,
                            observed
                        ),
                        Err(RuntimeLaunchReason::OperationConflict)
                    );
                    assert_eq!(fixture.state(), before);
                    continue;
                }
                let fault = fixture.0.join("controller-state.json.new");
                fs::create_dir(&fault).unwrap();
                assert_eq!(
                    controller.settle_runtime_launch_cancellation(
                        &admitted.operation_id,
                        1,
                        observed
                    ),
                    Err(RuntimeLaunchReason::RuntimeUnavailable)
                );
                assert_eq!(fixture.state(), before);
                assert!(job.inputs.load_definition().is_ok());
                fs::remove_dir(&fault).unwrap();
                drop(controller);
                let mut controller = fixture.open();
                assert!(
                    controller
                        .next_runtime_launch_execution()
                        .unwrap()
                        .unwrap()
                        .receipt
                        .cancellation_requested
                );
                let settled = controller
                    .settle_runtime_launch_cancellation(&admitted.operation_id, 1, observed)
                    .unwrap();
                assert_eq!(settled.disposition, observed);
                assert!(settled.retryable);
                assert_eq!(settled.environment_id, admitted.environment_id);
                assert_eq!(settled.definition_revision, 1);
                assert!(
                    job.inputs.load_definition().is_ok(),
                    "acknowledgement does no payload I/O"
                );
                assert!(
                    controller
                        .next_runtime_launch_execution()
                        .unwrap()
                        .is_none()
                );
                drop(controller);
                let mut controller = fixture.open();
                assert_eq!(
                    job.inputs.load_definition().is_err(),
                    observed == Disposition::Absent
                );
                assert_eq!(
                    controller
                        .admit_native_runtime_launch(request, 110)
                        .unwrap(),
                    settled
                );
                assert_eq!(
                    controller
                        .settle_runtime_launch_cancellation(&admitted.operation_id, 1, observed)
                        .unwrap(),
                    settled
                );
                let replay = controller
                    .cancel_native_runtime_launch(
                        &id("runtime"),
                        &id("project"),
                        &admitted.operation_id,
                        id("cancel"),
                    )
                    .unwrap();
                assert_eq!(replay.disposition, settled.disposition);
                assert_eq!(replay.idempotency_key, id("cancel"));
                assert!(
                    controller
                        .next_runtime_launch_execution()
                        .unwrap()
                        .is_none()
                );
                let before = fixture.state();
                fs::create_dir(&fault).unwrap();
                assert_eq!(
                    controller.retry_native_runtime_launch(
                        &private_retry(
                            &id("runtime"),
                            &id("project"),
                            &admitted.operation_id,
                            id("retry-after-cancel")
                        ),
                        111
                    ),
                    Err(RuntimeLaunchReason::RuntimeUnavailable)
                );
                assert_eq!(fixture.state(), before);
                fs::remove_dir(&fault).unwrap();
                drop(controller);
                let mut controller = fixture.open();
                let retried = controller
                    .retry_native_runtime_launch(
                        &private_retry(
                            &id("runtime"),
                            &id("project"),
                            &admitted.operation_id,
                            id("retry-after-cancel"),
                        ),
                        112,
                    )
                    .unwrap();
                assert_eq!(retried.attempt, 2);
                assert_eq!(retried.environment_id, admitted.environment_id);
                assert_eq!(retried.operation_id, admitted.operation_id);
                assert!(!retried.cancellation_requested);
                retried.validate_for_session(has_session).unwrap();
                let resumed = controller
                    .runtime_launch_execution(&admitted.operation_id)
                    .unwrap();
                assert_eq!(resumed.environment_instance_id, job.environment_instance_id);
                assert_eq!(resumed.deadline_ms, job.deadline_ms + 12);
                assert_eq!(
                    resumed.effect_id("ensure").unwrap() == job.effect_id("ensure").unwrap(),
                    observed != Disposition::Absent
                );
                assert_eq!(
                    retried.definition_revision,
                    if observed == Disposition::Absent {
                        2
                    } else {
                        1
                    }
                );
                drop(controller);
                let mut controller = fixture.open();
                assert_eq!(
                    controller
                        .retry_native_runtime_launch(
                            &private_retry(
                                &id("runtime"),
                                &id("project"),
                                &admitted.operation_id,
                                id("retry-after-cancel")
                            ),
                            113
                        )
                        .unwrap(),
                    retried
                );
                let before = fixture.state();
                let stale_cancel = controller
                    .cancel_native_runtime_launch(
                        &id("runtime"),
                        &id("project"),
                        &admitted.operation_id,
                        id("cancel"),
                    )
                    .unwrap();
                assert!(!stale_cancel.cancellation_requested);
                assert_eq!(
                    fixture.state(),
                    before,
                    "old cancellation must not stop the retry"
                );
                assert!(
                    !controller
                        .next_runtime_launch_execution()
                        .unwrap()
                        .unwrap()
                        .receipt
                        .cancellation_requested
                );
                // A new cancel request still applies to the current attempt.
                assert!(
                    controller
                        .cancel_native_runtime_launch(
                            &id("runtime"),
                            &id("project"),
                            &admitted.operation_id,
                            id("cancel-retry"),
                        )
                        .unwrap()
                        .cancellation_requested
                );
            }
        }
    }
}

// C05/C08/I05: failed acknowledgement cannot become a cancellation; after
// reopen a proven pre-effect cancellation releases quota and exact inputs.
#[test]
fn c08_pre_effect_cancellation_is_atomic_scoped_and_releases_quota() {
    for inputs_ready in [false, true] {
        let fixture = Fixture::new();
        let quota = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 1,
        };
        let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
        let mut controller = open();
        let mut definition = prepared_definition("project");
        definition.project_quota = quota;
        let (_, commit) = stage_definition(&mut controller, &definition, "publish", None, b"old");
        controller.commit_project_publication(&commit).unwrap();
        let admitted = controller
            .admit_runtime_launch(runtime_create("create", 1), 100)
            .unwrap();
        let job = controller.next_runtime_launch_execution().unwrap().unwrap();
        if inputs_ready {
            controller
                .checkpoint_runtime_launch(
                    &admitted.operation_id,
                    1,
                    launch_checkpoint(RuntimeLaunchStage::InputsReady),
                    101,
                )
                .unwrap();
        }
        let (_, replacement) =
            stage_definition(&mut controller, &definition, "replacement", Some(1), b"new");
        controller.commit_project_publication(&replacement).unwrap();
        let mut second = runtime_create("second", 2);
        second.definition_revision = 2;
        assert_eq!(
            controller.admit_runtime_launch(second.clone(), 102),
            Err(RuntimeLaunchReason::QuotaExceeded)
        );
        let before = fixture.state();
        for (runtime, project, operation, key) in [
            (
                id("other"),
                id("project"),
                admitted.operation_id.clone(),
                id("cancel"),
            ),
            (
                id("runtime"),
                id("other"),
                admitted.operation_id.clone(),
                id("cancel"),
            ),
            (id("runtime"), id("project"), id("other"), id("cancel")),
            (
                id("runtime"),
                id("project"),
                admitted.operation_id.clone(),
                id("create"),
            ),
            (
                id("runtime"),
                id("project"),
                admitted.operation_id.clone(),
                commit.idempotency_key.clone(),
            ),
        ] {
            assert!(
                controller
                    .cancel_runtime_launch(&runtime, &project, &operation, key)
                    .is_err()
            );
            assert_eq!(fixture.state(), before);
        }
        let fault = fixture.0.join("controller-state.json.new");
        fs::create_dir(&fault).unwrap();
        assert_eq!(
            controller.cancel_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("cancel")
            ),
            Err(RuntimeLaunchReason::RuntimeUnavailable)
        );
        assert_eq!(fixture.state(), before);
        assert!(job.inputs.load_definition().is_ok());
        fs::remove_dir(fault).unwrap();
        drop(controller);
        let mut controller = open();
        let cancelled = controller
            .cancel_runtime_launch(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("cancel"),
            )
            .unwrap();
        assert_eq!(cancelled.stage, RuntimeLaunchStage::FailedNoEffect);
        assert!(cancelled.cancellation_requested);
        assert!(
            job.inputs.load_definition().is_ok(),
            "collection is durably queued"
        );
        assert!(
            controller
                .next_runtime_launch_execution()
                .unwrap()
                .is_none()
        );
        let another = controller.admit_runtime_launch(second, 104).unwrap();
        let before = fixture.state();
        assert_eq!(
            controller.cancel_runtime_launch(
                &id("runtime"),
                &id("project"),
                &another.operation_id,
                id("cancel")
            ),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        let mut crossed = runtime_create("cancel", 3);
        crossed.definition_revision = 2;
        assert_eq!(
            controller.admit_runtime_launch(crossed, 105),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        assert_eq!(fixture.state(), before);
        drop(controller);
        let mut controller = open();
        assert!(
            job.inputs.load_definition().is_err(),
            "reopen completes exact queued collection"
        );
        let before = fixture.state();
        assert_eq!(
            controller
                .cancel_runtime_launch(
                    &id("runtime"),
                    &id("project"),
                    &admitted.operation_id,
                    id("cancel")
                )
                .unwrap(),
            cancelled
        );
        assert_eq!(fixture.state(), before);
    }
}

// TC-INT-HOST-CONTROL-001 I16: released copied inputs are collected without
// restarting the owner; filesystem and acknowledgement faults keep exact scope.
#[test]
fn i16_executor_collects_released_inputs_and_recovers_failed_acknowledgement() {
    for fault in ["none", "unexpected-file", "state-save", "lost-ack"] {
        let fixture = Fixture::new();
        let mut controller = fixture.open();
        let definition = prepared_definition("project");
        let (old, commit) = stage_definition(&mut controller, &definition, "old", None, b"old");
        controller.commit_project_publication(&commit).unwrap();
        let launch = controller
            .admit_runtime_launch(runtime_create("create", 1), 100)
            .unwrap();
        let (latest, replace) =
            stage_definition(&mut controller, &definition, "new", Some(1), b"new");
        controller.commit_project_publication(&replace).unwrap();
        assert!(controller.next_project_input_cleanup().unwrap().is_none());
        controller
            .cancel_runtime_launch(
                &id("runtime"),
                &id("project"),
                &launch.operation_id,
                id("cancel"),
            )
            .unwrap();
        let before = fixture.state();
        let cleanup = controller.next_project_input_cleanup().unwrap().unwrap();
        assert_eq!(
            format!("{cleanup:?}"),
            "PreparedProjectInputCleanup([PRIVATE])"
        );
        assert_eq!(fixture.state(), before);
        let unexpected = fixture.directory(&old).join("unexpected-file");
        if fault == "unexpected-file" {
            fs::write(&unexpected, b"preserve").unwrap();
        }
        let result = cleanup.execute();
        assert_eq!(result.is_err(), fault == "unexpected-file");
        assert!(fixture.directory(&latest).exists());
        controller
            .load_published_project_definition(&id("runtime"), &id("project"))
            .unwrap();
        assert_eq!(fixture.state(), before, "executor cannot save metadata");
        let state_stage = fixture.0.join("controller-state.json.new");
        if fault == "state-save" {
            fs::create_dir(&state_stage).unwrap();
        }
        if fault != "lost-ack" {
            let acknowledged = controller.complete_project_input_cleanup(&cleanup, result);
            if fault == "none" {
                acknowledged.unwrap();
                assert!(!fixture.directory(&old).exists());
                let completed = fixture.state();
                cleanup.execute().unwrap();
                controller
                    .complete_project_input_cleanup(&cleanup, Ok(()))
                    .unwrap();
                assert_eq!(
                    fixture.state(),
                    completed,
                    "completed acknowledgement is idempotent"
                );
            } else {
                assert!(acknowledged.is_err());
                assert_eq!(fixture.state(), before);
                assert!(
                    controller
                        .publication_recovery_failures()
                        .contains_key(&old.publication_id)
                );
            }
            assert!(controller.next_project_input_cleanup().unwrap().is_none());
        }
        if fault == "unexpected-file" {
            assert_eq!(fs::read(&unexpected).unwrap(), b"preserve");
            fs::remove_file(unexpected).unwrap();
        }
        if fault == "state-save" {
            fs::remove_dir(state_stage).unwrap();
        }
        drop(controller);
        let mut controller = fixture.open();
        assert!(!fixture.directory(&old).exists());
        assert!(fixture.directory(&latest).exists());
        controller
            .load_published_project_definition(&id("runtime"), &id("project"))
            .unwrap();
        assert!(controller.next_project_input_cleanup().unwrap().is_none());
        controller
            .complete_project_input_cleanup(&cleanup, Ok(()))
            .unwrap();
        let other = Fixture::new();
        let mut other_controller = other.open();
        let other_state = other.0.join("controller-state.json");
        let untouched = fs::read(&other_state).ok();
        assert!(
            other_controller
                .complete_project_input_cleanup(&cleanup, Ok(()))
                .is_err()
        );
        assert_eq!(fs::read(other_state).ok(), untouched);
    }
}

// TC-CON-HOST-CONTROL-003 C08; TC-INT-HOST-CONTROL-001 I03/I16:
// checkpoints survive restart and hand input ownership to the exact environment.
// Backend observations here are synthetic; live provider execution remains separate.
#[test]
fn c08_runtime_checkpoints_reopen_and_handoff_exact_applied_inputs() {
    for has_session in [true, false] {
        verify_launch_checkpoint_recovery(has_session, false);
    }
}

#[test]
fn i08_runtime_deletion_admission_recovery_and_input_release_are_atomic() {
    for has_session in [false, true] {
        verify_launch_checkpoint_recovery(has_session, true);
    }
}

fn verify_launch_checkpoint_recovery(has_session: bool, runtime_delete: bool) {
    let launch_checkpoint = |stage| {
        let mut checkpoint = launch_checkpoint(stage);
        if !has_session {
            checkpoint.session_endpoint = None;
        }
        checkpoint
    };
    let fixture = Fixture::new();
    let quota = RuntimeControllerQuota {
        max_environments: 1,
        max_running_environments: 1,
    };
    let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
    let mut controller = open();
    let mut definition = prepared_definition("project");
    definition.project_quota = quota;
    let (publication, commit) =
        stage_definition(&mut controller, &definition, "publish", None, b"old");
    controller.commit_project_publication(&commit).unwrap();
    let mut request =
        spacesuit_core::runtime_control::RuntimeLaunchRequest::from(runtime_create("create", 1));
    if !has_session {
        request.session_public_key = None;
    }
    let admitted = controller
        .admit_native_runtime_launch(request.clone(), 1_000)
        .unwrap();
    let job = controller.next_runtime_launch_execution().unwrap().unwrap();
    assert_eq!(job.receipt, admitted);
    assert!(!job.effects_started);
    assert!(job.journal.is_empty());
    assert_eq!(
        controller.checkpoint_runtime_launch(
            &admitted.operation_id,
            1,
            launch_checkpoint(RuntimeLaunchStage::ResourcesReady),
            2_000
        ),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    for (stage, step) in [
        (RuntimeLaunchStage::InputsReady, "inputs"),
        (RuntimeLaunchStage::ResourcesReady, "resources"),
        (RuntimeLaunchStage::ServicesReady, "services"),
    ] {
        controller
            .append_runtime_launch_event(
                &admitted.operation_id,
                1,
                launch_effect(&job, step),
                2_000,
            )
            .unwrap();
        assert_eq!(
            controller.checkpoint_runtime_launch(
                &admitted.operation_id,
                1,
                launch_checkpoint(stage),
                2_000
            ),
            Err(RuntimeLaunchReason::OperationConflict)
        );
        settle_effect(&mut controller, &job, step, 2_000);
        let checkpoint = launch_checkpoint(stage);
        let receipt = controller
            .checkpoint_runtime_launch(&admitted.operation_id, 1, checkpoint.clone(), 2_000)
            .unwrap();
        drop(controller);
        controller = open();
        let resumed = controller.next_runtime_launch_execution().unwrap().unwrap();
        assert_eq!(resumed.receipt, receipt);
        assert_eq!(resumed.checkpoint, Some(checkpoint.clone()));
        assert!(resumed.effects_started);
        let before = fixture.state();
        assert_eq!(
            controller
                .checkpoint_runtime_launch(&admitted.operation_id, 1, checkpoint, 2_001)
                .unwrap(),
            receipt
        );
        assert_eq!(fixture.state(), before);
    }
    assert_eq!(
        controller.checkpoint_runtime_launch(
            &admitted.operation_id,
            1,
            launch_checkpoint(RuntimeLaunchStage::Completed),
            2_000
        ),
        Err(RuntimeLaunchReason::OwnershipMismatch)
    );
    controller
        .register_imported_environment(
            RegisteredEnvironmentProfile {
                contract_version: "3.0.0".into(),
                profile_id: id("launch-profile"),
                runtime_id: id("runtime"),
                project_id: id("project"),
                generation: 1,
                backend_kind: id("fixture"),
                realization_digest: Digest::of_text("fixture"),
                project_quota: definition.project_quota,
            },
            RuntimeEnvironmentRecord {
                runtime_id: id("runtime"),
                project_id: id("project"),
                environment_id: admitted.environment_id.clone(),
                profile_id: id("launch-profile"),
                profile_generation: 1,
                environment_generation: 1,
                app_server_process_generation: 1,
                running: true,
                restart_supported: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: OwnershipProof {
                    owner_id: id("project"),
                    resource_id: id("owned-container"),
                    provider_id: id("fixture"),
                    creation_nonce: admitted.operation_id.clone(),
                    receipt_digest: Digest::of_text("fixture"),
                },
            },
        )
        .unwrap();
    let mut crossed = launch_checkpoint(RuntimeLaunchStage::Completed);
    crossed.session_endpoint =
        self::launch_checkpoint(RuntimeLaunchStage::Completed).session_endpoint;
    crossed.session_endpoint.as_mut().unwrap().container_id = id("foreign-container");
    assert_eq!(
        controller.checkpoint_runtime_launch(&admitted.operation_id, 1, crossed, 2_000),
        Err(if has_session {
            RuntimeLaunchReason::OwnershipMismatch
        } else {
            RuntimeLaunchReason::OperationConflict
        })
    );
    assert_eq!(
        controller.checkpoint_runtime_launch(
            &admitted.operation_id,
            1,
            launch_checkpoint(RuntimeLaunchStage::Completed),
            job.deadline_ms
        ),
        Err(RuntimeLaunchReason::RuntimeUnavailable)
    );
    let completed = controller
        .checkpoint_runtime_launch(
            &admitted.operation_id,
            1,
            launch_checkpoint(RuntimeLaunchStage::Completed),
            3_000,
        )
        .unwrap();
    assert_eq!(completed.stage, RuntimeLaunchStage::Completed);
    completed.validate_for_session(has_session).unwrap();
    assert_eq!(completed.validate().is_ok(), has_session);
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&json!({"kind":"runtime-launch","receipt":completed})));
    assert_eq!(
        validator.is_valid(&json!({"kind":"runtime","receipt":completed})),
        has_session
    );
    assert!(
        controller
            .next_runtime_launch_execution()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        controller
            .admit_native_runtime_launch(request, 3_000)
            .unwrap(),
        completed
    );
    let cancelled = controller
        .cancel_native_runtime_launch(
            &id("runtime"),
            &id("project"),
            &admitted.operation_id,
            id("cancel-completed"),
        )
        .unwrap();
    assert_eq!(cancelled.stage, RuntimeLaunchStage::Completed);
    assert!(!cancelled.cancellation_requested);
    assert_eq!(cancelled.session_endpoint, completed.session_endpoint);
    assert!(
        controller
            .next_runtime_launch_execution()
            .unwrap()
            .is_none()
    );
    let (_, replacement) =
        stage_definition(&mut controller, &definition, "replacement", Some(1), b"new");
    controller.commit_project_publication(&replacement).unwrap();
    assert!(fixture.directory(&publication).exists());
    assert!(
        controller
            .release_project_publication(
                &id("runtime"),
                &id("project"),
                &publication.publication_id,
                &AppliedDefinitionOwner::Environment(admitted.environment_id.clone())
            )
            .is_err()
    );
    if runtime_delete {
        controller = verify_runtime_deletion(
            &fixture,
            controller,
            &admitted.environment_id,
            quota,
            has_session,
        );
    } else {
        controller
            .unregister_imported_environment(
                &id("runtime"),
                &id("project"),
                &admitted.environment_id,
                &id("launch-profile"),
                1,
                1,
            )
            .unwrap();
    }
    assert!(!fixture.directory(&publication).exists());
    drop(controller);
    let mut controller = open();
    assert_eq!(
        controller
            .native_runtime_launch_status(
                &id("runtime"),
                &id("project"),
                &admitted.operation_id,
                id("observe")
            )
            .unwrap()
            .stage,
        RuntimeLaunchStage::Completed
    );
    let mut next = runtime_create("again", 2);
    next.definition_revision = 2;
    assert!(controller.admit_runtime_launch(next, 4_000).is_ok());
}

fn verify_runtime_deletion(
    fixture: &Fixture,
    mut controller: RuntimeController,
    environment: &Id,
    quota: RuntimeControllerQuota,
    expire_while_deferred: bool,
) -> RuntimeController {
    use spacesuit_core::runtime_control::{
        RuntimeBackend, RuntimeBackendFailure, RuntimeControllerOperation,
        RuntimeControllerOutcome, RuntimeControllerRequest, RuntimeEnvironmentObservation,
    };
    struct MetadataBackend;
    impl RuntimeBackend for MetadataBackend {
        fn registered_resource_set_fingerprint(
            &self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
        ) -> Result<Digest, RuntimeBackendFailure> {
            Ok(Digest::of_text("exact-resources"))
        }
        fn observe(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            _: &Id,
            _: Option<&RuntimeEnvironmentRecord>,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            panic!("owner cannot inspect Docker")
        }
        fn stop_retained(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
            _: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            panic!("owner cannot stop Docker")
        }
        fn restart(
            &mut self,
            _: &RegisteredEnvironmentProfile,
            _: &RuntimeEnvironmentRecord,
            _: &RuntimeControllerRequest,
        ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
            panic!("owner cannot restart Docker")
        }
    }
    let open = || RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
    let mut backend = MetadataBackend;
    let mut request = RuntimeControllerRequest {
        contract_version: "3.0.0".into(),
        operation: RuntimeControllerOperation::DeleteEnvironment,
        runtime_id: id("runtime"),
        project_id: Some(id("project")),
        environment_id: environment.clone(),
        profile_generation: Some(1),
        expected_environment_generation: Some(1),
        idempotency_key: id("delete-runtime"),
        retain_state: Some(false),
    };
    for field in ["runtime", "project", "generation"] {
        let mut crossed = request.clone();
        match field {
            "runtime" => crossed.runtime_id = id("foreign"),
            "project" => crossed.project_id = Some(id("foreign")),
            _ => crossed.expected_environment_generation = Some(2),
        }
        let before = fixture.state();
        assert_eq!(
            controller.handle(crossed, &mut backend).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        assert_eq!(fixture.state(), before);
    }
    let fault = fixture.0.join("controller-state.json.new");
    let before = fixture.state();
    fs::create_dir(&fault).unwrap();
    assert!(controller.handle(request.clone(), &mut backend).is_err());
    assert_eq!(fixture.state(), before);
    fs::remove_dir(&fault).unwrap();
    drop(controller);
    controller = open();
    let admitted = controller.handle(request.clone(), &mut backend).unwrap();
    assert_eq!(admitted.outcome, RuntimeControllerOutcome::Pending);
    let before = fixture.state();
    assert_eq!(
        controller.handle(request.clone(), &mut backend).unwrap(),
        admitted
    );
    assert_eq!(fixture.state(), before);
    let job = controller.next_runtime_delete_execution().unwrap().unwrap();
    assert_eq!(&job.environment.environment_id, environment);
    assert_eq!(
        job.resource_set_fingerprint,
        Digest::of_text("exact-resources")
    );
    assert!(
        controller
            .complete_runtime_delete(&job, &Digest::of_text("removed"))
            .is_err()
    );
    let intent = |step: &str| JournalEvent::Intent {
        operation_id: id(&format!("{}-{step}", job.operation_id)),
        idempotency_key: id(&format!("{}-{step}-key", job.operation_id)),
        intent_digest: Digest::of_text("removal-intent"),
    };
    assert!(
        controller
            .append_runtime_delete_event(&job.operation_id, intent("foreign"), 0)
            .is_err()
    );
    assert!(
        controller
            .append_runtime_delete_event(&job.operation_id, intent("stop"), job.deadline_ms)
            .is_err()
    );
    controller
        .append_runtime_delete_event(&job.operation_id, intent("stop"), job.deadline_ms - 1)
        .unwrap();
    assert!(
        controller
            .append_runtime_delete_event(&job.operation_id, intent("remove"), job.deadline_ms - 1)
            .is_err()
    );
    drop(controller);
    controller = open();
    for event in [
        JournalEvent::ProviderObserved {
            operation_id: id(&format!("{}-stop", job.operation_id)),
            disposition: ProviderDisposition::Succeeded,
            receipt_digest: Some(Digest::of_text("stopped")),
        },
        JournalEvent::Terminal {
            operation_id: id(&format!("{}-stop", job.operation_id)),
            disposition: TerminalDisposition::Succeeded,
        },
    ] {
        controller
            .append_runtime_delete_event(&job.operation_id, event, job.deadline_ms + 1)
            .unwrap();
    }
    controller
        .defer_runtime_delete(&job.operation_id, job.deadline_ms - 1)
        .unwrap();
    assert!(
        controller
            .next_runtime_delete_execution()
            .unwrap()
            .is_none()
    );
    drop(controller);
    controller = open();
    assert!(
        controller
            .next_runtime_delete_execution()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        controller
            .handle(request.clone(), &mut backend)
            .unwrap()
            .outcome,
        RuntimeControllerOutcome::Uncertain
    );
    assert_eq!(
        controller
            .next_runtime_delete_execution()
            .unwrap()
            .unwrap()
            .operation_id,
        job.operation_id
    );
    // Expiry closes only this request, never releases the environment or its
    // inputs. A separately confirmed deletion can settle remaining resources.
    if expire_while_deferred {
        controller
            .defer_runtime_delete(&job.operation_id, job.deadline_ms - 1)
            .unwrap();
        drop(controller);
        let path = fixture.0.join("controller-state.json");
        let mut saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        saved["pending"]["runtimeDelete"]["deadlineMs"] = json!(1);
        fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        controller = open();
        // The next command settles a deferred attempt that expired offline.
        assert_eq!(
            controller
                .handle(request.clone(), &mut backend)
                .unwrap()
                .outcome,
            RuntimeControllerOutcome::Uncertain
        );
    } else {
        controller
            .defer_runtime_delete(&job.operation_id, job.deadline_ms)
            .unwrap();
    }
    assert!(
        controller
            .next_runtime_delete_execution()
            .unwrap()
            .is_none()
    );
    assert!(controller.environment(environment).is_some());
    assert!(controller.completed_runtime_deletion(environment).is_none());
    let expired = controller.handle(request.clone(), &mut backend).unwrap();
    assert_eq!(expired.outcome, RuntimeControllerOutcome::Uncertain);
    drop(controller);
    controller = open();
    assert_eq!(
        controller.handle(request.clone(), &mut backend).unwrap(),
        expired
    );
    request.idempotency_key = id("confirmed-delete-after-expiry");
    assert_eq!(
        controller
            .handle(request.clone(), &mut backend)
            .unwrap()
            .outcome,
        RuntimeControllerOutcome::Pending
    );
    let replacement = controller.next_runtime_delete_execution().unwrap().unwrap();
    assert_ne!(replacement.operation_id, job.operation_id);
    assert_eq!(replacement.environment, job.environment);
    let job = replacement;
    let remove = id(&format!("{}-remove", job.operation_id));
    controller
        .append_runtime_delete_event(
            &job.operation_id,
            JournalEvent::Intent {
                operation_id: remove.clone(),
                idempotency_key: id(&format!("{remove}-key")),
                intent_digest: Digest::of_text("confirmed-removal"),
            },
            job.deadline_ms - 1,
        )
        .unwrap();
    drop(controller);
    controller = open();
    let removed = Digest::of_text("removed");
    for event in [
        JournalEvent::ProviderObserved {
            operation_id: id(&format!("{}-remove", job.operation_id)),
            disposition: ProviderDisposition::Succeeded,
            receipt_digest: Some(removed.clone()),
        },
        JournalEvent::Terminal {
            operation_id: id(&format!("{}-remove", job.operation_id)),
            disposition: TerminalDisposition::Succeeded,
        },
    ] {
        controller
            .append_runtime_delete_event(&job.operation_id, event, job.deadline_ms + 1)
            .unwrap();
    }
    let before = fixture.state();
    fs::create_dir(&fault).unwrap();
    assert!(controller.complete_runtime_delete(&job, &removed).is_err());
    assert_eq!(fixture.state(), before);
    fs::remove_dir(&fault).unwrap();
    drop(controller);
    controller = open();
    let deleted = controller.complete_runtime_delete(&job, &removed).unwrap();
    assert_eq!(deleted.outcome, RuntimeControllerOutcome::Deleted);
    assert!(
        controller
            .capability_snapshot()
            .unwrap()
            .environments
            .is_empty()
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(2)
    );
    assert!(
        controller
            .next_runtime_delete_execution()
            .unwrap()
            .is_none()
    );
    assert_eq!(
        controller
            .completed_runtime_deletion(environment)
            .unwrap()
            .1,
        &Digest::of_text("exact-resources")
    );
    assert!(controller.next_project_input_cleanup().unwrap().is_some());
    drop(controller);
    // Simulate the final state replacement succeeding before the terminal append.
    let journal = fixture.0.join("controller-journal.jsonl");
    let contents = fs::read_to_string(&journal).unwrap();
    let mut lines = contents.lines().collect::<Vec<_>>();
    let last: spacesuit_core::host_control::JournalRecord =
        serde_json::from_str(lines.pop().unwrap()).unwrap();
    assert_eq!(
        last.event,
        JournalEvent::Terminal {
            operation_id: job.operation_id,
            disposition: TerminalDisposition::Succeeded,
        }
    );
    fs::write(&journal, format!("{}\n", lines.join("\n"))).unwrap();
    controller = open();
    assert!(controller.next_project_input_cleanup().unwrap().is_none());
    let before = fixture.state();
    assert_eq!(controller.handle(request, &mut backend).unwrap(), deleted);
    assert_eq!(fixture.state(), before);
    controller
}

// C08/I03/I04: stale/crossed executor events, pending effects and deadlines do
// not authorize new work; completed observations still persist after a deadline.
#[test]
fn c08_runtime_effect_admission_fences_scope_deadline_and_preserves_recovery() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "publish",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let receipt = controller
        .admit_runtime_launch(runtime_create("create", 1), 1_000)
        .unwrap();
    let job = controller
        .runtime_launch_execution(&receipt.operation_id)
        .unwrap();
    let before = fixture.state();
    let intent = launch_effect(&job, "create");
    assert_eq!(
        controller.append_runtime_launch_event(&receipt.operation_id, 2, intent.clone(), 1_000),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    assert_eq!(
        controller.append_runtime_launch_event(
            &receipt.operation_id,
            1,
            JournalEvent::Intent {
                operation_id: id("foreign"),
                idempotency_key: id("foreign-key"),
                intent_digest: Digest::of_text("foreign")
            },
            1_000
        ),
        Err(RuntimeLaunchReason::OwnershipMismatch)
    );
    assert_eq!(
        controller.append_runtime_launch_event(
            &receipt.operation_id,
            1,
            intent.clone(),
            job.deadline_ms
        ),
        Err(RuntimeLaunchReason::RuntimeUnavailable)
    );
    assert_eq!(fixture.state(), before);
    controller
        .append_runtime_launch_event(&receipt.operation_id, 1, intent.clone(), 2_000)
        .unwrap();
    // Recovery may need to stop owned compute before an uncertain creation
    // can be settled. Both intents retain their own identity and outcome.
    controller
        .append_runtime_launch_event(&receipt.operation_id, 1, launch_effect(&job, "stop"), 2_000)
        .unwrap();
    let mut changed = intent;
    if let JournalEvent::Intent { intent_digest, .. } = &mut changed {
        *intent_digest = Digest::of_text("changed");
    }
    assert_eq!(
        controller.append_runtime_launch_event(&receipt.operation_id, 1, changed, 2_000),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    drop(controller);
    let mut controller = fixture.open();
    let resumed = controller
        .runtime_launch_execution(&receipt.operation_id)
        .unwrap();
    assert!(resumed.effects_started);
    assert_eq!(resumed.journal.len(), 2);
    settle_effect(&mut controller, &job, "stop", 2_100);
    settle_effect(&mut controller, &job, "create", job.deadline_ms);
    assert_eq!(
        controller.append_runtime_launch_event(
            &receipt.operation_id,
            1,
            launch_effect(&job, "start"),
            job.deadline_ms
        ),
        Err(RuntimeLaunchReason::RuntimeUnavailable)
    );
    let resumed = controller
        .runtime_launch_execution(&receipt.operation_id)
        .unwrap();
    assert_eq!(resumed.journal.len(), 6);
    let last = resumed.journal.last().unwrap();
    assert_eq!(
        controller
            .append_runtime_launch_event(
                &receipt.operation_id,
                1,
                last.event.clone(),
                job.deadline_ms
            )
            .unwrap(),
        *last
    );
    assert_eq!(
        controller
            .runtime_launch_execution(&receipt.operation_id)
            .unwrap()
            .journal
            .len(),
        6
    );
}

// C08/I03: failure to persist the pre-effect reservation never writes an intent.
#[test]
fn c08_failed_effect_reservation_does_not_authorize_or_journal_work() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "publish",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let receipt = controller
        .admit_runtime_launch(runtime_create("create", 1), 1_000)
        .unwrap();
    let job = controller
        .runtime_launch_execution(&receipt.operation_id)
        .unwrap();
    let before = fixture.state();
    let fault = fixture.0.join("controller-state.json.new");
    fs::create_dir(&fault).unwrap();
    assert_eq!(
        controller.append_runtime_launch_event(
            &receipt.operation_id,
            1,
            launch_effect(&job, "create"),
            2_000
        ),
        Err(RuntimeLaunchReason::RuntimeUnavailable)
    );
    assert_eq!(fixture.state(), before);
    let snapshot = controller
        .runtime_launch_execution(&receipt.operation_id)
        .unwrap();
    assert!(!snapshot.effects_started);
    assert!(snapshot.journal.is_empty());
    fs::remove_dir(fault).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    controller
        .append_runtime_launch_event(
            &receipt.operation_id,
            1,
            launch_effect(&job, "create"),
            2_000,
        )
        .unwrap();
    assert!(
        controller
            .runtime_launch_execution(&receipt.operation_id)
            .unwrap()
            .effects_started
    );
}

// TC-CON-HOST-CONTROL-003 C03/C08/C09 and TC-SEC-HOST-CONTROL-001 S09:
// one saved reservation owns one applied definition and session public key.
#[test]
fn c08_runtime_admission_is_idempotent_durable_and_pins_its_applied_inputs() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (published, commit) =
        stage_definition(&mut controller, &definition, "publish", None, b"old");
    controller.commit_project_publication(&commit).unwrap();
    let request = runtime_create("create", 1);
    let receipt = controller
        .admit_runtime_launch(request.clone(), 1_000)
        .unwrap();
    assert_eq!(receipt.stage, RuntimeLaunchStage::Admitted);
    assert_eq!(
        controller
            .admit_runtime_launch(request.clone(), 9_000)
            .unwrap(),
        receipt
    );
    assert_eq!(
        controller.capability_snapshot().unwrap().environments.len(),
        0
    );
    let state = fixture.state();
    let mut changed = request.clone();
    changed.definition_revision = 2;
    assert_eq!(
        controller.admit_runtime_launch(changed, 1_000),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    let mut duplicate_session = request.clone();
    duplicate_session.idempotency_key = id("another-create");
    assert_eq!(
        controller.admit_runtime_launch(duplicate_session, 1_000),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    assert_eq!(fixture.state(), state);

    let (_, replacement) =
        stage_definition(&mut controller, &definition, "replacement", Some(1), b"new");
    controller.commit_project_publication(&replacement).unwrap();
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(2)
    );
    assert!(
        controller
            .load_committed_project_definition(
                &id("runtime"),
                &id("project"),
                &published.publication_id
            )
            .is_ok()
    );
    assert!(
        controller
            .release_project_publication(
                &id("runtime"),
                &id("project"),
                &published.publication_id,
                &AppliedDefinitionOwner::Operation(receipt.operation_id.clone())
            )
            .is_err()
    );
    assert!(
        controller
            .unregister_project(&unregister("project", "unregister"))
            .is_err()
    );
    drop(controller);

    let mut controller = fixture.open();
    assert_eq!(
        controller.admit_runtime_launch(request, 50_000).unwrap(),
        receipt
    );
    let before_observe = fixture.state();
    let observed = controller
        .runtime_launch_status(
            &id("runtime"),
            &id("project"),
            &receipt.operation_id,
            id("observe"),
        )
        .unwrap();
    assert_eq!(observed.operation, RuntimeLaunchOperation::ObserveOperation);
    assert_eq!(observed.environment_id, receipt.environment_id);
    assert_eq!(observed.definition_revision, 1);
    assert_eq!(fixture.state(), before_observe);
    assert_eq!(
        controller.runtime_launch_status(
            &id("runtime"),
            &id("other"),
            &receipt.operation_id,
            id("observe")
        ),
        Err(RuntimeLaunchReason::OwnershipMismatch)
    );

    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::to_value(runtime_create("schema", 2)).unwrap()));
    assert!(validator.is_valid(&serde_json::to_value(receipt).unwrap()));
    assert!(validator.is_valid(&serde_json::to_value(observed).unwrap()));
}

// TC-CON-HOST-CONTROL-003 C03/C08; TC-INT-HOST-CONTROL-001 I03/I04:
// slow input reads use retained authority, never the Controller's mutable store.
#[test]
fn c08_executor_reads_exact_applied_inputs_without_holding_the_owner() {
    use std::{sync::mpsc, thread, time::Duration};
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut definition = prepared_definition("project");
    let (publication, commit) = stage_definition(&mut controller, &definition, "old", None, b"old");
    controller.commit_project_publication(&commit).unwrap();
    let receipt = controller
        .admit_runtime_launch(runtime_create("create", 1), 1_000)
        .unwrap();
    let reader = controller
        .runtime_launch_input_reader(&receipt.operation_id)
        .unwrap();
    assert_eq!(
        format!("{reader:?}"),
        "PreparedProjectInputReader([PRIVATE])"
    );
    assert!(matches!(
        controller.runtime_launch_input_reader(&id("unowned")),
        Err(RuntimeLaunchReason::OwnershipMismatch)
    ));
    let expected = definition.image_identity.clone();
    let (release, ready) = mpsc::sync_channel(1);
    let executor = thread::spawn(move || {
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(reader.load_definition().unwrap().image_identity, expected);
        reader
    });
    // Publication and status remain independently usable while the input job
    // waits; the old definition stays pinned by its durable operation reference.
    definition.image_identity = Digest::of_text("replacement-image");
    let (_, replacement) = stage_definition(&mut controller, &definition, "new", Some(1), b"new");
    controller.commit_project_publication(&replacement).unwrap();
    assert_eq!(
        controller
            .runtime_launch_status(
                &id("runtime"),
                &id("project"),
                &receipt.operation_id,
                id("observe")
            )
            .unwrap()
            .definition_revision,
        1
    );
    release.send(()).unwrap();
    let reader = executor.join().unwrap();
    let state = fixture.state();
    let payload = fixture.object(&publication, "input", "object");
    // An executor rechecks the original payload, even after it loaded it once.
    // Obtaining its metadata-only handle does not hash the payload on the owner.
    fs::write(&payload, b"bad").unwrap();
    assert!(
        controller
            .runtime_launch_input_reader(&receipt.operation_id)
            .is_ok()
    );
    assert!(reader.load_definition().is_err());
    assert_eq!(fixture.state(), state);
    fs::write(payload, b"old").unwrap();
    assert!(reader.load_definition().is_ok());
}

// TC-CON-HOST-CONTROL-003 C08/C09: invalid authority has no reservation/effect.
#[test]
fn c09_runtime_creation_rejects_crossed_invalid_and_conflicting_requests() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "publish",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let request = runtime_create("create", 1);
    let before = fixture.state();
    let mut invalids = Vec::new();
    let mut invalid = request.clone();
    invalid.contract_version = "3.0.0".into();
    invalids.push((invalid, RuntimeLaunchReason::UnsupportedVersion));
    let mut invalid = request.clone();
    invalid.runtime_id = id("other");
    invalids.push((invalid, RuntimeLaunchReason::OwnershipMismatch));
    let mut invalid = request.clone();
    invalid.project_id = id("unknown");
    invalids.push((invalid, RuntimeLaunchReason::ProjectUnregistered));
    let mut invalid = request.clone();
    invalid.definition_revision = 2;
    invalids.push((invalid, RuntimeLaunchReason::DefinitionConflict));
    let mut invalid = request.clone();
    invalid.idempotency_key = id("publish");
    invalids.push((invalid, RuntimeLaunchReason::OperationConflict));
    for key in [
        "ssh-ed25519 invalid".into(),
        format!("{} comment", request.session_public_key),
    ] {
        let mut invalid = request.clone();
        invalid.session_public_key = key;
        invalids.push((invalid, RuntimeLaunchReason::OperationConflict));
    }
    let mut invalid = serde_json::to_value(&request).unwrap();
    invalid["idempotencyKey"] = json!("../../unsafe");
    invalids.push((
        serde_json::from_value(invalid).unwrap(),
        RuntimeLaunchReason::OperationConflict,
    ));
    for (invalid, reason) in invalids {
        assert_eq!(controller.admit_runtime_launch(invalid, 1_000), Err(reason));
        assert_eq!(fixture.state(), before);
    }
    for field in [
        "prompt",
        "image",
        "mounts",
        "configuration",
        "environmentId",
        "publicationId",
    ] {
        let mut unknown = serde_json::to_value(&request).unwrap();
        unknown[field] = json!("untrusted");
        assert!(serde_json::from_value::<CreateRuntimeRequest>(unknown).is_err());
    }
    assert_eq!(
        controller.admit_runtime_launch(request, u64::MAX),
        Err(RuntimeLaunchReason::OperationConflict)
    );
    assert_eq!(fixture.state(), before);
}

// TC-CON-HOST-CONTROL-003 C05/C08: admission and input retention commit together.
#[test]
fn c08_failed_admission_reserves_nothing_and_retries_after_reopen() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (_, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "publish",
        None,
        b"input",
    );
    controller.commit_project_publication(&commit).unwrap();
    let before = fixture.state();
    let fault = fixture.0.join("controller-state.json.new");
    fs::create_dir(&fault).unwrap();
    assert_eq!(
        controller.admit_runtime_launch(runtime_create("create", 1), 1_000),
        Err(RuntimeLaunchReason::RuntimeUnavailable)
    );
    assert_eq!(fixture.state(), before);
    fs::remove_dir(fault).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        controller
            .admit_runtime_launch(runtime_create("create", 1), 1_000)
            .unwrap()
            .attempt,
        1
    );
}

// TC-CON-HOST-CONTROL-003 C08: Starting reservations consume real quotas;
// the queue remains bounded even when installation/project quotas are larger.
#[test]
fn c08_runtime_admission_enforces_starting_quota_and_queue_bound() {
    for limit in [2, 32] {
        let fixture = Fixture::new();
        let quota = RuntimeControllerQuota {
            max_environments: limit,
            max_running_environments: limit,
        };
        let mut controller = RuntimeController::open(&fixture.0, id("runtime"), quota).unwrap();
        let mut definition = prepared_definition("project");
        definition.project_quota = quota;
        let (_, commit) = stage_definition(&mut controller, &definition, "publish", None, b"input");
        controller.commit_project_publication(&commit).unwrap();
        for index in 0..limit.min(16) {
            controller
                .admit_runtime_launch(
                    runtime_create(&format!("create-{index}"), index as u8),
                    1_000,
                )
                .unwrap();
        }
        let before = fixture.state();
        assert_eq!(
            controller.admit_runtime_launch(runtime_create("overflow", 99), 1_000),
            Err(RuntimeLaunchReason::QuotaExceeded)
        );
        assert_eq!(fixture.state(), before);
        drop(controller);
        assert!(RuntimeController::open(&fixture.0, id("runtime"), quota).is_ok());
    }
}

// TC-CON-HOST-CONTROL-003 C01: public defaults do not rewrite retained policy.
#[test]
fn c01_auth_delivery_defaults_live_and_retained_copy_stays_copy() {
    for (selection, expected) in [
        (json!("host"), "live"),
        (json!({}), "live"),
        (json!({"file": "~/selected-auth.json"}), "live"),
        (json!({"mode": "live"}), "live"),
        (json!({"mode": "copy"}), "copy"),
        (
            json!({"file": "~/selected-auth.json", "mode": "copy"}),
            "copy",
        ),
    ] {
        let mut value = project_document(None);
        value["authentication"] = json!({"codex": selection});
        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let mut normalized =
            serde_json::to_value(document.runtime_configuration().unwrap()).unwrap();
        let auth = &mut normalized["capabilities"]["credentials"]["authentication"]["items"][0];
        assert_eq!(auth["mode"], expected);
        assert_eq!(
            auth["target"]["direction"],
            if expected == "live" {
                "bidirectional"
            } else {
                "host-to-environment"
            }
        );
        let access = |document: &ConfigurationDocument| {
            projection_target_claims(document)
                .unwrap()
                .into_iter()
                .find(|claim| claim.normalized_target == "/home/developer/.codex/auth.json")
                .unwrap()
                .access
        };
        assert_eq!(
            access(&document),
            if expected == "live" {
                TargetAccess::ReadWrite
            } else {
                TargetAccess::Create
            }
        );
        // A pre-mode normalized snapshot is unambiguously the old copy grant.
        auth.as_object_mut().unwrap().remove("mode");
        auth["target"]["direction"] = json!("host-to-environment");
        let retained = serde_json::from_value::<RuntimeConfiguration>(normalized)
            .unwrap()
            .into_document()
            .unwrap();
        assert_eq!(access(&retained), TargetAccess::Create);
    }
    for invalid in [
        json!("invalid"),
        json!(true),
        json!({"mode": "invalid"}),
        json!({"mode": false}),
        json!({"mode": null}),
    ] {
        let mut value = project_document(None);
        value["authentication"] = json!({"codex": invalid});
        assert!(
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).is_err()
        );
    }
    let disabled = ConfigurationDocument::from_yaml_bytes(
        &serde_json::to_vec(&project_document(None)).unwrap(),
    )
    .unwrap();
    assert!(
        !projection_target_claims(&disabled)
            .unwrap()
            .iter()
            .any(|claim| claim.normalized_target.ends_with("/auth.json"))
    );
}

fn prepared_definition(project: &str) -> PreparedProjectDefinition {
    let mut public = project_document(None);
    public["project"]["name"] = json!(project);
    let document =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&public).unwrap()).unwrap();
    let claim = projection_target_claims(&document).unwrap().remove(0);
    serde_json::from_value(json!({
        "runtimeId": "runtime", "projectId": project,
        "configuration": document.runtime_configuration().unwrap(),
        "imageIdentity": Digest::of_text("fixture-image"), "platform": "linux/amd64",
        "projectQuota": {"maxEnvironments": 4, "maxRunningEnvironments": 4},
        "liveBindings": [],
        "projections": [{"projectionId": "codex-configuration", "mechanism": "context",
            "outputs": [{"delivery": "file", "target": claim.normalized_target,
                "permissions": 384, "sourceVersion": "auth-source-00000000000000000000000000000000",
                "reference": {"runtimeId": "runtime", "projectId": project, "objectId": "input",
                    "consumer": "workspace", "targetClaimId": claim.claim_id, "kind": "copied"}}]}]
    }))
    .unwrap()
}

fn stage_definition(
    controller: &mut RuntimeController,
    definition: &PreparedProjectDefinition,
    key: &str,
    expected: Option<u64>,
    content: &[u8],
) -> (PublicationReceipt, CommitPublicationRequest) {
    stage_definition_object(
        controller,
        definition,
        key,
        expected,
        content,
        PublicationObjectKind::Input,
    )
}

fn stage_definition_object(
    controller: &mut RuntimeController,
    definition: &PreparedProjectDefinition,
    key: &str,
    expected: Option<u64>,
    content: &[u8],
    kind: PublicationObjectKind,
) -> (PublicationReceipt, CommitPublicationRequest) {
    let bytes = serde_json::to_vec(definition).unwrap();
    let mut request = begin(definition.project_id.as_str(), key, content);
    request.expected_revision = expected;
    request.objects[1].kind = kind;
    if kind == PublicationObjectKind::Credential {
        request.objects[1].digest = None;
    }
    request.objects[0].byte_length = bytes.len() as u64;
    request.objects[0].digest = Some(Digest::of_bytes(&bytes));
    request.declared_bytes = bytes.len() as u64 + content.len() as u64;
    let receipt = controller.begin_project_publication(request).unwrap();
    for (object, bytes) in [("definition", bytes.as_slice()), ("input", content)] {
        for (index, part) in bytes.chunks(65536).enumerate() {
            controller
                .write_project_publication(&chunk(&receipt, object, (index * 65536) as u64, part))
                .unwrap();
        }
    }
    let commit = CommitPublicationRequest {
        contract_version: "5.0.0".into(),
        operation: CommitPublicationOperation::Commit,
        runtime_id: id("runtime"),
        project_id: definition.project_id.clone(),
        publication_id: receipt.publication_id.clone(),
        idempotency_key: id(&format!("commit-{key}")),
        expected_revision: expected,
        mode: PublicationMode::PublishLatest,
        definition_object_id: id("definition"),
    };
    (receipt, commit)
}

#[test]
fn c02_complete_publication_is_atomic_idempotent_and_survives_controller_restart() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (staged, request) = stage_definition(&mut controller, &definition, "first", None, b"first");
    assert_eq!(controller.published_project_revision(&id("project")), None);
    let receipt = controller.commit_project_publication(&request).unwrap();
    assert_eq!(receipt.definition_revision, Some(1));
    assert_eq!(receipt.outcome, PublicationOutcome::Committed);
    let state = fixture.state();
    assert_eq!(
        controller.commit_project_publication(&request).unwrap(),
        receipt
    );
    assert_eq!(fixture.state(), state);
    assert!(
        controller
            .abort_project_publication(&abort(&staged, "abort-committed"))
            .is_err()
    );
    let decoded = controller
        .load_published_project_definition(&id("runtime"), &id("project"))
        .unwrap();
    assert_eq!(
        serde_json::to_value(decoded).unwrap(),
        serde_json::to_value(&definition).unwrap()
    );
    assert!(
        controller
            .load_published_project_definition(&id("other-runtime"), &id("project"))
            .is_err()
    );
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    assert_eq!(
        controller.commit_project_publication(&request).unwrap(),
        receipt
    );
    let (_, repeated) = stage_definition(&mut controller, &definition, "identical", None, b"first");
    assert_eq!(
        controller
            .commit_project_publication(&repeated)
            .unwrap()
            .definition_revision,
        Some(1)
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    let mut conflict = request;
    conflict.mode = PublicationMode::LaunchOnly;
    assert!(controller.commit_project_publication(&conflict).is_err());
}

// C09: status is private, scoped and read-only, and registration does not
// imply that a runtime executor has established launch availability.
#[test]
fn c09_project_status_preserves_state_and_reports_the_registered_revision() {
    use spacesuit_core::runtime_control::{
        ProjectStatus, ProjectStatusOperation, ProjectStatusRequest, ProjectUnavailableReason,
        RuntimeControllerControlRequest,
    };
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let request = ProjectStatusRequest {
        contract_version: "5.0.0".into(),
        operation: ProjectStatusOperation::Status,
        runtime_id: id("runtime"),
        project_id: id("project"),
        idempotency_key: id("status"),
    };
    let initial = fs::read(fixture.0.join("controller-state.json")).ok();
    assert!(
        controller
            .project_status(&request)
            .unwrap()
            .capability
            .is_none()
    );
    assert_eq!(
        fs::read(fixture.0.join("controller-state.json")).ok(),
        initial
    );
    let (staged, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "first",
        None,
        b"private-input",
    );
    assert!(
        controller
            .project_status(&request)
            .unwrap()
            .capability
            .is_none()
    );
    controller.commit_project_publication(&commit).unwrap();
    let saved = fixture.state();
    let observed = controller.project_status(&request).unwrap();
    let capability = observed.capability.as_ref().unwrap();
    assert_eq!(capability.definition_revision, 1);
    assert!(!capability.launchable);
    assert_eq!(
        capability.reason,
        Some(ProjectUnavailableReason::RuntimeUnavailable)
    );
    assert!(capability.operations.is_empty());
    assert_eq!(fixture.state(), saved);
    // A missing payload must not hide the revision needed for explicit repair.
    fs::remove_file(fixture.object(&staged, "input", "object")).unwrap();
    drop(controller);
    let controller = fixture.open();
    assert_eq!(controller.project_status(&request).unwrap(), observed);
    assert_eq!(fixture.state(), saved);
    let mut crossed = request.clone();
    crossed.runtime_id = id("other");
    assert!(controller.project_status(&crossed).is_err());
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let value = serde_json::to_value(&request).unwrap();
    let reply = serde_json::to_value(&observed).unwrap();
    assert!(validator.is_valid(&value));
    assert!(validator.is_valid(&reply));
    assert!(serde_json::from_value::<RuntimeControllerRemoteRequest>(value.clone()).is_err());
    assert!(serde_json::from_value::<RuntimeControllerControlRequest>(value.clone()).is_err());
    let text = serde_json::to_string(&reply).unwrap();
    assert!(!text.contains("private-input"));
    assert!(!text.contains("configuration"));
    let mut missing = reply;
    missing.as_object_mut().unwrap().remove("capability");
    assert!(serde_json::from_value::<ProjectStatus>(missing.clone()).is_err());
    assert!(!validator.is_valid(&missing));
    let mut extra = value;
    extra["captureInputs"] = json!(true);
    assert!(serde_json::from_value::<ProjectStatusRequest>(extra).is_err());
}

fn unregister(project: &str, key: &str) -> UnregisterProjectRequest {
    UnregisterProjectRequest {
        contract_version: "5.0.0".into(),
        operation: UnregisterProjectOperation::Unregister,
        runtime_id: id("runtime"),
        project_id: id(project),
        idempotency_key: id(key),
    }
}

// TC-INT-HOST-CONTROL-001 I16, TC-SEC-HOST-CONTROL-001 S03/S05.
#[test]
fn i16_unregister_collects_exact_inputs_and_replay_preserves_new_registration() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (other, other_commit) = stage_definition(
        &mut controller,
        &prepared_definition("other"),
        "other",
        None,
        b"other-project",
    );
    controller
        .commit_project_publication(&other_commit)
        .unwrap();
    let source = fixture.0.join("live-source");
    fs::write(&source, b"live-host-canary").unwrap();
    let source_text = source.to_str().unwrap().replace('\\', "/");
    let mut public = project_document(None);
    public["project"]["name"] = json!("project");
    public["mounts"] =
        json!({"read_write": [{"source": source_text, "target": "/workspace/shared"}]});
    let document =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&public).unwrap()).unwrap();
    let claim = projection_target_claims(&document)
        .unwrap()
        .into_iter()
        .find(|claim| claim.access == TargetAccess::ReadWrite)
        .unwrap();
    let projection_id = claim
        .claim_id
        .strip_prefix("projection:live-read-write:")
        .unwrap();
    let mut definition = serde_json::to_value(prepared_definition("project")).unwrap();
    definition["configuration"] =
        serde_json::to_value(document.runtime_configuration().unwrap()).unwrap();
    definition["projections"][0]["outputs"][0]["reference"]["kind"] = json!("credential");
    definition["projections"].as_array_mut().unwrap().push(json!({
        "projectionId": projection_id, "mechanism": "live-read-write", "outputs": [{
            "delivery": "live", "reference": {"runtimeId": "runtime", "projectId": "project",
                "objectId": "binding", "consumer": "workspace", "targetClaimId": claim.claim_id, "kind": "live-binding"}}]
    }));
    definition["liveBindings"] = json!([{"runtimeId": "runtime", "projectId": "project", "bindingId": "binding",
        "source": source_text, "target": "/workspace/shared", "access": "read-write"}]);
    let definition = serde_json::from_value(definition).unwrap();
    let mut previous = None;
    for cycle in 1..=3 {
        let (staged, commit) = stage_definition_object(
            &mut controller,
            &definition,
            &format!("cycle-{cycle}"),
            None,
            b"synthetic-copied-credential",
            PublicationObjectKind::Credential,
        );
        let committed = controller.commit_project_publication(&commit).unwrap();
        assert_eq!(committed.definition_revision, Some(cycle));
        if let Some((request, receipt)) = &previous {
            assert_eq!(controller.unregister_project(request).unwrap(), *receipt);
            assert_eq!(
                controller.published_project_revision(&id("project")),
                Some(cycle)
            );
            assert!(fixture.object(&staged, "input", "object").exists());
        }
        let request = unregister("project", &format!("unregister-{cycle}"));
        let receipt = controller.unregister_project(&request).unwrap();
        assert_eq!(controller.published_project_revision(&id("project")), None);
        assert!(!fixture.directory(&staged).exists());
        assert_eq!(fs::read(&source).unwrap(), b"live-host-canary");
        assert_eq!(
            fs::read(fixture.object(&other, "input", "object")).unwrap(),
            b"other-project"
        );
        assert!(
            controller
                .load_committed_project_definition(
                    &id("runtime"),
                    &id("project"),
                    &staged.publication_id
                )
                .is_err()
        );
        // The commit remains historical evidence; replay cannot republish it.
        assert_eq!(
            controller.commit_project_publication(&commit).unwrap(),
            committed
        );
        assert_eq!(controller.published_project_revision(&id("project")), None);
        drop(controller);
        controller = fixture.open();
        let state = fixture.state();
        assert_eq!(controller.unregister_project(&request).unwrap(), receipt);
        assert_eq!(fixture.state(), state);
        assert_eq!(
            fs::read_dir(fixture.0.join("publication-inputs"))
                .unwrap()
                .count(),
            1
        );
        previous = Some((request, receipt));
    }
    assert!(
        !String::from_utf8(fixture.state())
            .unwrap()
            .contains("synthetic-copied-credential")
    );
}

// TC-INT-HOST-CONTROL-001 I16: intent precedes removal and recovery stays scoped.
#[test]
fn i16_unregister_recovers_exact_cleanup_and_preserves_unexpected_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (staged, commit) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&commit).unwrap();
    let request = unregister("project", "unregister");
    let before = fixture.state();
    let failed_write = fixture.0.join("controller-state.json.new");
    fs::create_dir(&failed_write).unwrap();
    assert!(controller.unregister_project(&request).is_err());
    assert_eq!(fixture.state(), before);
    assert_eq!(
        fs::read(fixture.object(&staged, "input", "object")).unwrap(),
        b"first"
    );
    fs::remove_dir(&failed_write).unwrap();
    let unexpected = fixture.directory(&staged).join("unexpected-owner-file");
    fs::write(&unexpected, b"preserve").unwrap();
    assert!(controller.unregister_project(&request).is_err());
    assert_eq!(controller.published_project_revision(&id("project")), None);
    assert_eq!(fs::read(&unexpected).unwrap(), b"preserve");
    assert!(
        controller
            .begin_project_publication(begin("project", "too-early", b"new"))
            .is_err()
    );
    assert!(
        controller
            .unregister_project(&unregister("project", "different-key"))
            .is_err()
    );
    drop(controller);
    let mut controller = fixture.open();
    assert!(
        controller
            .publication_recovery_failures()
            .contains_key(&staged.publication_id)
    );
    assert!(controller.unregister_project(&request).is_err());
    let (_, other_commit) = stage_definition(
        &mut controller,
        &prepared_definition("other"),
        "other",
        None,
        b"other",
    );
    controller
        .commit_project_publication(&other_commit)
        .unwrap();
    assert_eq!(fs::read(&unexpected).unwrap(), b"preserve");
    // Only the fixture owner resolves the unexpected entry. Recovery then resumes.
    fs::remove_file(&unexpected).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert!(controller.publication_recovery_failures().is_empty());
    controller.unregister_project(&request).unwrap();
    assert!(!fixture.directory(&staged).exists());
    assert_eq!(controller.published_project_revision(&id("other")), Some(1));
}

#[test]
fn c09_unregister_is_private_scoped_idempotent_and_rejects_active_publications() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let (staged, commit) = stage_definition(
        &mut controller,
        &prepared_definition("project"),
        "first",
        None,
        b"first",
    );
    let request = unregister("project", "unregister");
    let state = fixture.state();
    assert!(controller.unregister_project(&request).is_err());
    assert_eq!(fixture.state(), state);
    controller.commit_project_publication(&commit).unwrap();
    for mut bad in [
        unregister("project", "first"),
        unregister("project", "commit-first"),
        unregister("project", "wrong-runtime"),
    ] {
        if bad.idempotency_key == id("wrong-runtime") {
            bad.runtime_id = id("different");
        }
        let state = fixture.state();
        assert!(controller.unregister_project(&bad).is_err());
        assert_eq!(fixture.state(), state);
        assert!(fixture.object(&staged, "input", "object").exists());
    }
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let value = serde_json::to_value(&request).unwrap();
    assert!(validator.is_valid(&value));
    assert!(serde_json::from_value::<RuntimeControllerRemoteRequest>(value.clone()).is_err());
    for (field, addition) in [
        ("contractVersion", json!("4.0.0")),
        ("purge", json!(true)),
        ("source", json!("C:/private")),
    ] {
        let mut bad = value.clone();
        bad[field] = addition;
        assert!(!validator.is_valid(&bad));
        if let Ok(bad) = serde_json::from_value::<UnregisterProjectRequest>(bad) {
            assert!(controller.unregister_project(&bad).is_err());
        }
    }
    let receipt = controller.unregister_project(&request).unwrap();
    assert!(validator.is_valid(&serde_json::to_value(&receipt).unwrap()));
    assert!(
        controller
            .unregister_project(&unregister("other", "unregister"))
            .is_err()
    );
    assert_eq!(controller.unregister_project(&request).unwrap(), receipt);
}

#[test]
fn c03_c05_concurrent_changed_publication_conflicts_and_preserves_previous_inputs() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (first, initial) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&initial).unwrap();
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            AppliedDefinitionOwner::Operation(id("active-launch")),
        )
        .unwrap();
    let (_, left) = stage_definition(&mut controller, &definition, "left", Some(1), b"left");
    let (_, right) = stage_definition(&mut controller, &definition, "right", Some(1), b"right");
    assert_eq!(
        controller
            .commit_project_publication(&left)
            .unwrap()
            .definition_revision,
        Some(2)
    );
    let state = fixture.state();
    assert!(controller.commit_project_publication(&right).is_err());
    assert_eq!(fixture.state(), state);
    assert_eq!(
        fs::read(fixture.object(&first, "input", "object")).unwrap(),
        b"first"
    );
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(2)
    );
    assert!(controller.commit_project_publication(&right).is_err());
    assert_eq!(
        controller
            .commit_project_publication(&initial)
            .unwrap()
            .definition_revision,
        Some(1)
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(2)
    );
}

#[test]
fn c04_launch_only_preserves_latest_and_initial_registration_still_occurs() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (_, mut first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    first.mode = PublicationMode::LaunchOnly;
    controller.commit_project_publication(&first).unwrap();
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    let (_, mut local) = stage_definition(&mut controller, &definition, "local", Some(1), b"local");
    local.mode = PublicationMode::LaunchOnly;
    assert_eq!(
        controller
            .commit_project_publication(&local)
            .unwrap()
            .definition_revision,
        Some(2)
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    let (_, explicit) = stage_definition(
        &mut controller,
        &definition,
        "explicit",
        Some(1),
        b"explicit",
    );
    assert_eq!(
        controller
            .commit_project_publication(&explicit)
            .unwrap()
            .definition_revision,
        Some(3)
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(3)
    );
}

// C03/I16: latest and applied definitions have independent lifetimes. Handoff
// retains the environment before releasing the operation, including on restart.
#[test]
fn i16_applied_inputs_survive_until_the_exact_last_owner_releases_them() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (first, first_commit) =
        stage_definition(&mut controller, &definition, "first", None, b"first");
    let first_receipt = controller
        .commit_project_publication(&first_commit)
        .unwrap();
    let operation = AppliedDefinitionOwner::Operation(id("launch"));
    let environment = AppliedDefinitionOwner::Environment(id("environment"));
    controller
        .register_imported_environment(
            RegisteredEnvironmentProfile {
                contract_version:
                    spacesuit_core::runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
                profile_id: id("profile"),
                runtime_id: id("runtime"),
                project_id: id("project"),
                generation: 1,
                backend_kind: id("fixture"),
                realization_digest: Digest::of_text("fixture"),
                project_quota: RuntimeControllerQuota {
                    max_environments: 4,
                    max_running_environments: 4,
                },
            },
            RuntimeEnvironmentRecord {
                runtime_id: id("runtime"),
                project_id: id("project"),
                environment_id: id("environment"),
                profile_id: id("profile"),
                profile_generation: 1,
                environment_generation: 1,
                app_server_process_generation: 1,
                running: false,
                restart_supported: true,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: OwnershipProof {
                    owner_id: id("project"),
                    resource_id: id("environment"),
                    provider_id: id("fixture"),
                    creation_nonce: id("nonce"),
                    receipt_digest: Digest::of_text("fixture"),
                },
            },
        )
        .unwrap();
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            operation.clone(),
        )
        .unwrap();
    let (_, next) = stage_definition(&mut controller, &definition, "next", Some(1), b"next");
    let latest = controller.commit_project_publication(&next).unwrap();
    assert!(
        controller
            .retain_project_publication(
                &id("runtime"),
                &id("project"),
                &latest.publication_id,
                operation.clone()
            )
            .is_err()
    );
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            environment.clone(),
        )
        .unwrap();
    controller
        .release_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            &operation,
        )
        .unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        fs::read(fixture.object(&first, "input", "object")).unwrap(),
        b"first"
    );
    assert!(
        controller
            .unregister_project(&unregister("project", "unregister"))
            .is_err()
    );
    assert!(
        controller
            .release_project_publication(
                &id("runtime"),
                &id("other"),
                &first.publication_id,
                &environment
            )
            .is_err()
    );
    assert!(
        controller
            .release_project_publication(
                &id("runtime"),
                &id("project"),
                &first.publication_id,
                &environment,
            )
            .is_err()
    );
    assert!(
        controller
            .unregister_imported_environment(
                &id("runtime"),
                &id("project"),
                &id("environment"),
                &id("profile"),
                1,
                1,
            )
            .unwrap()
    );
    assert!(!fixture.directory(&first).exists());
    assert_eq!(
        fs::read(fixture.object(&latest, "input", "object")).unwrap(),
        b"next"
    );
    assert_eq!(
        controller
            .commit_project_publication(&first_commit)
            .unwrap(),
        first_receipt
    );
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(2)
    );

    // An old release is harmless even after the same owner selected newer inputs.
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &latest.publication_id,
            environment.clone(),
        )
        .unwrap();
    controller
        .release_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            &environment,
        )
        .unwrap();
    assert!(
        controller
            .unregister_project(&unregister("project", "unregister"))
            .is_err()
    );
    controller
        .release_project_publication(
            &id("runtime"),
            &id("project"),
            &latest.publication_id,
            &environment,
        )
        .unwrap();
    // The latest definition remains useful with zero environments.
    assert!(fixture.directory(&latest).exists());
    let (identical, identical_commit) =
        stage_definition(&mut controller, &definition, "identical", Some(2), b"next");
    assert_eq!(
        controller
            .commit_project_publication(&identical_commit)
            .unwrap()
            .definition_revision,
        Some(2)
    );
    assert!(!fixture.directory(&latest).exists());
    assert!(fixture.directory(&identical).exists());
    controller
        .unregister_project(&unregister("project", "unregister"))
        .unwrap();
    assert!(!fixture.directory(&identical).exists());
}

// C05/I16: collection errors cannot undo a successful publication or turn a
// retry into a different operation. Only the exact manifest is deleted.
#[test]
fn i16_replacement_cleanup_recovers_without_reverting_the_committed_definition() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (first, first_commit) =
        stage_definition(&mut controller, &definition, "first", None, b"first");
    controller
        .commit_project_publication(&first_commit)
        .unwrap();
    let foreign = fixture.directory(&first).join("unexpected");
    fs::write(&foreign, b"preserve").unwrap();
    let (next, next_commit) =
        stage_definition(&mut controller, &definition, "next", Some(1), b"next");
    let receipt = controller.commit_project_publication(&next_commit).unwrap();
    assert_eq!(receipt.definition_revision, Some(2));
    assert!(
        controller
            .publication_recovery_failures()
            .contains_key(&first.publication_id)
    );
    assert_eq!(fs::read(&foreign).unwrap(), b"preserve");
    assert!(!fixture.object(&first, "input", "object").exists());
    drop(controller);
    let mut controller = fixture.open();
    assert!(
        controller
            .publication_recovery_failures()
            .contains_key(&first.publication_id)
    );
    assert_eq!(
        controller.commit_project_publication(&next_commit).unwrap(),
        receipt
    );
    assert!(
        controller
            .load_published_project_definition(&id("runtime"), &id("project"))
            .is_ok()
    );
    fs::remove_file(&foreign).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert!(controller.publication_recovery_failures().is_empty());
    assert!(!fixture.directory(&first).exists());
    assert_eq!(
        fs::read(fixture.object(&next, "input", "object")).unwrap(),
        b"next"
    );
    assert_eq!(
        controller.commit_project_publication(&next_commit).unwrap(),
        receipt
    );
}

// C04/I16: an operation-scoped upload is not garbage merely because its create
// request has not yet arrived. Once claimed it follows exact applied owners.
#[test]
fn c04_launch_only_inputs_survive_until_claim_and_are_collected_after_release() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (_, first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&first).unwrap();
    let (local, mut local_commit) =
        stage_definition(&mut controller, &definition, "local", Some(1), b"local");
    local_commit.mode = PublicationMode::LaunchOnly;
    controller
        .commit_project_publication(&local_commit)
        .unwrap();
    let (next, next_commit) =
        stage_definition(&mut controller, &definition, "next", Some(1), b"next");
    controller.commit_project_publication(&next_commit).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        fs::read(fixture.object(&local, "input", "object")).unwrap(),
        b"local"
    );
    let owner = AppliedDefinitionOwner::Operation(id("local-launch"));
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &local.publication_id,
            owner.clone(),
        )
        .unwrap();
    controller
        .release_project_publication(
            &id("runtime"),
            &id("project"),
            &local.publication_id,
            &owner,
        )
        .unwrap();
    assert!(!fixture.directory(&local).exists());
    assert!(fixture.directory(&next).exists());
}

// C05/S05: failed state writes, crossed scope and reference limits cannot
// release retained bytes or admit a partial set of owners.
#[test]
fn c05_applied_reference_writes_are_atomic_scoped_and_bounded() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (first, commit) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&commit).unwrap();
    let owner = AppliedDefinitionOwner::Operation(id("launch"));
    let before = fixture.state();
    let fault = fixture.0.join("controller-state.json.new");
    fs::create_dir(&fault).unwrap();
    assert!(
        controller
            .retain_project_publication(
                &id("runtime"),
                &id("project"),
                &first.publication_id,
                owner.clone()
            )
            .is_err()
    );
    assert_eq!(fixture.state(), before);
    fs::remove_dir(&fault).unwrap();
    assert!(
        controller
            .retain_project_publication(
                &id("other-runtime"),
                &id("project"),
                &first.publication_id,
                owner.clone()
            )
            .is_err()
    );
    assert!(
        controller
            .retain_project_publication(
                &id("runtime"),
                &id("other-project"),
                &first.publication_id,
                owner.clone()
            )
            .is_err()
    );
    controller
        .retain_project_publication(
            &id("runtime"),
            &id("project"),
            &first.publication_id,
            owner.clone(),
        )
        .unwrap();
    let (_, next) = stage_definition(&mut controller, &definition, "next", Some(1), b"next");
    controller.commit_project_publication(&next).unwrap();
    let before = fixture.state();
    fs::create_dir(&fault).unwrap();
    assert!(
        controller
            .release_project_publication(
                &id("runtime"),
                &id("project"),
                &first.publication_id,
                &owner
            )
            .is_err()
    );
    assert_eq!(fixture.state(), before);
    assert_eq!(
        fs::read(fixture.object(&first, "input", "object")).unwrap(),
        b"first"
    );
    fs::remove_dir(&fault).unwrap();
    for index in 1..16 {
        controller
            .retain_project_publication(
                &id("runtime"),
                &id("project"),
                &first.publication_id,
                AppliedDefinitionOwner::Operation(id(&format!("launch-{index}"))),
            )
            .unwrap();
    }
    let before = fixture.state();
    assert!(
        controller
            .retain_project_publication(
                &id("runtime"),
                &id("project"),
                &first.publication_id,
                AppliedDefinitionOwner::Operation(id("over-limit"))
            )
            .is_err()
    );
    assert_eq!(fixture.state(), before);
    drop(controller);
    let controller = fixture.open();
    assert!(
        controller
            .load_committed_project_definition(
                &id("runtime"),
                &id("project"),
                &first.publication_id
            )
            .is_ok()
    );
}

#[test]
fn c05_failed_commit_write_keeps_previous_definition_and_can_retry_after_reopen() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (_, first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&first).unwrap();
    let (_, next) = stage_definition(&mut controller, &definition, "next", Some(1), b"next");
    let prior = fixture.state();
    let fault = fixture.0.join("controller-state.json.new");
    fs::create_dir(&fault).unwrap();
    assert!(controller.commit_project_publication(&next).is_err());
    assert_eq!(fixture.state(), prior);
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    fs::remove_dir(fault).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
    assert_eq!(
        controller
            .commit_project_publication(&next)
            .unwrap()
            .definition_revision,
        Some(2)
    );
}

#[test]
fn c05_explicit_republication_repairs_missing_old_inputs_without_using_stale_revision() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (old, first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&first).unwrap();
    fs::remove_file(fixture.object(&old, "input", "object")).unwrap();
    assert!(
        controller
            .load_published_project_definition(&id("runtime"), &id("project"))
            .is_err()
    );
    let (_, stale) = stage_definition(&mut controller, &definition, "stale", None, b"first");
    assert!(controller.commit_project_publication(&stale).is_err());
    let (_, repair) = stage_definition(&mut controller, &definition, "repair", Some(1), b"first");
    assert_eq!(
        controller
            .commit_project_publication(&repair)
            .unwrap()
            .definition_revision,
        Some(2)
    );
    controller
        .load_published_project_definition(&id("runtime"), &id("project"))
        .unwrap();
    assert!(!fixture.object(&old, "input", "object").exists());
}

#[test]
fn c06_c07_definition_rejects_missing_corrupted_crossed_and_unclaimed_inputs_before_commit() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    let (_, first) = stage_definition(&mut controller, &definition, "first", None, b"first");
    controller.commit_project_publication(&first).unwrap();
    for (index, mutation) in [
        "project",
        "consumer",
        "claim",
        "target",
        "traversal",
        "duplicate",
        "missing",
    ]
    .iter()
    .enumerate()
    {
        let mut value = serde_json::to_value(&definition).unwrap();
        let output = &mut value["projections"][0]["outputs"][0];
        match *mutation {
            "project" => output["reference"]["projectId"] = json!("other"),
            "consumer" => output["reference"]["consumer"] = json!("hub"),
            "claim" => output["reference"]["targetClaimId"] = json!("undeclared"),
            "target" => output["target"] = json!("/outside"),
            "traversal" => {
                output["target"] = json!("/home/developer/.codex/config.toml/../outside")
            }
            "duplicate" => {
                let copy = output.clone();
                value["projections"][0]["outputs"]
                    .as_array_mut()
                    .unwrap()
                    .push(copy);
            }
            "missing" => value["projections"] = json!([]),
            _ => unreachable!(),
        }
        let bad: PreparedProjectDefinition = serde_json::from_value(value).unwrap();
        let (_, request) = stage_definition(
            &mut controller,
            &bad,
            &format!("bad-{index}"),
            Some(1),
            b"new",
        );
        let state = fixture.state();
        assert!(
            controller.commit_project_publication(&request).is_err(),
            "{mutation}"
        );
        assert_eq!(fixture.state(), state);
        assert_eq!(
            controller.published_project_revision(&id("project")),
            Some(1)
        );
    }
    let (staged, request) = stage_definition(
        &mut controller,
        &definition,
        "missing-object",
        Some(1),
        b"new",
    );
    let path = fixture.object(&staged, "input", "object");
    fs::rename(&path, fixture.object(&staged, "input", "part")).unwrap();
    assert!(controller.commit_project_publication(&request).is_err());
    fs::rename(fixture.object(&staged, "input", "part"), &path).unwrap();
    fs::write(&path, b"bad").unwrap();
    assert!(controller.commit_project_publication(&request).is_err());
    assert_eq!(
        controller.published_project_revision(&id("project")),
        Some(1)
    );
}

#[test]
fn c09_commit_messages_and_receipts_match_private_schema_and_redact_definition() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let definition = prepared_definition("project");
    assert_eq!(
        format!("{definition:?}"),
        "PreparedProjectDefinition([PRIVATE])"
    );
    let (_, request) = stage_definition(&mut controller, &definition, "first", None, b"first");
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let request_value = serde_json::to_value(&request).unwrap();
    assert!(validator.is_valid(&request_value));
    assert!(
        serde_json::from_value::<RuntimeControllerRemoteRequest>(request_value.clone()).is_err()
    );
    let receipt = controller.commit_project_publication(&request).unwrap();
    assert!(validator.is_valid(&serde_json::to_value(receipt).unwrap()));
    let mut missing = request_value;
    missing.as_object_mut().unwrap().remove("expectedRevision");
    assert!(serde_json::from_value::<CommitPublicationRequest>(missing).is_err());
}

#[test]
fn c02_credential_rotation_compares_private_bytes_without_persisting_a_digest() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut value = serde_json::to_value(prepared_definition("project")).unwrap();
    value["projections"][0]["outputs"][0]["reference"]["kind"] = json!("credential");
    let definition: PreparedProjectDefinition = serde_json::from_value(value).unwrap();
    let secret = b"synthetic-credential-one";
    let (_, first) = stage_definition_object(
        &mut controller,
        &definition,
        "first",
        None,
        secret,
        PublicationObjectKind::Credential,
    );
    assert_eq!(
        controller
            .commit_project_publication(&first)
            .unwrap()
            .definition_revision,
        Some(1)
    );
    let (_, identical) = stage_definition_object(
        &mut controller,
        &definition,
        "same",
        None,
        secret,
        PublicationObjectKind::Credential,
    );
    assert_eq!(
        controller
            .commit_project_publication(&identical)
            .unwrap()
            .definition_revision,
        Some(1)
    );
    let (_, changed) = stage_definition_object(
        &mut controller,
        &definition,
        "changed",
        Some(1),
        b"synthetic-credential-two",
        PublicationObjectKind::Credential,
    );
    assert_eq!(
        controller
            .commit_project_publication(&changed)
            .unwrap()
            .definition_revision,
        Some(2)
    );
    let state = String::from_utf8(fixture.state()).unwrap();
    assert!(!state.contains("synthetic-credential"));
    assert!(!state.contains(Digest::of_bytes(secret).as_str()));
}

#[test]
fn c07_committed_live_bindings_preserve_engine_paths_and_cannot_widen_access() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut public = project_document(None);
    public["project"]["name"] = json!("project");
    public["mounts"] = json!({"read_only": [{"source": "C:/synthetic-engine/input", "target": "/workspace/shared"}]});
    let document =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&public).unwrap()).unwrap();
    let claim = projection_target_claims(&document)
        .unwrap()
        .into_iter()
        .find(|claim| claim.access == TargetAccess::ReadOnly)
        .unwrap();
    let mut definition = serde_json::to_value(prepared_definition("project")).unwrap();
    definition["configuration"] =
        serde_json::to_value(document.runtime_configuration().unwrap()).unwrap();
    // Use the exact compiler-owned descriptor ID, rather than guessing a
    // target or granting a new mount based on the submitted binding alone.
    let projection_id = claim
        .claim_id
        .strip_prefix("projection:live-read-only:")
        .unwrap();
    definition["projections"].as_array_mut().unwrap().push(json!({
        "projectionId": projection_id, "mechanism": "live-read-only", "outputs": [{
            "delivery": "live", "reference": {"runtimeId": "runtime", "projectId": "project",
                "objectId": "binding", "consumer": "workspace", "targetClaimId": claim.claim_id, "kind": "live-binding"}}]
    }));
    definition["liveBindings"] = json!([{"runtimeId": "runtime", "projectId": "project", "bindingId": "binding",
        "source": "C:/synthetic-engine/input", "target": "/workspace/shared", "access": "read-only"}]);
    let prepared: PreparedProjectDefinition = serde_json::from_value(definition.clone()).unwrap();
    let (_, commit) = stage_definition(&mut controller, &prepared, "first", None, b"config");
    controller.commit_project_publication(&commit).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    let loaded = controller
        .load_published_project_definition(&id("runtime"), &id("project"))
        .unwrap();
    assert_eq!(
        loaded.live_bindings[0].source(),
        "C:/synthetic-engine/input"
    );
    assert_eq!(loaded.live_bindings[0].access(), TargetAccess::ReadOnly);
    for (index, (field, bad)) in [
        ("access", json!("read-write")),
        ("projectId", json!("other")),
        ("target", json!("/workspace")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut changed = definition.clone();
        changed["liveBindings"][0][field] = bad;
        let changed = serde_json::from_value(changed).unwrap();
        let (_, commit) = stage_definition(
            &mut controller,
            &changed,
            &format!("bad-{index}"),
            Some(1),
            b"config",
        );
        assert!(controller.commit_project_publication(&commit).is_err());
        assert_eq!(
            controller.published_project_revision(&id("project")),
            Some(1)
        );
    }
}

#[test]
fn c01_registration_defaults_true_without_enabling_runtime_or_authentication() {
    for (registration, expected) in [
        (None, true),
        (Some(json!({})), true),
        (Some(json!({"autoUpdate": true})), true),
        (Some(json!({"autoUpdate": false})), false),
    ] {
        let document = ConfigurationDocument::from_yaml_bytes(
            &serde_json::to_vec(&project_document(registration)).unwrap(),
        )
        .unwrap();
        assert_eq!(document.project_registration_auto_update(), expected);
        assert_eq!(document.project_id(), "runtime-launch-contract");
        assert!(!document.radio_enabled());
        assert!(document.radio_slack_credentials().is_none());
        assert!(
            configured_authentication_intent(&document, Digest::of_text("fixture-plan"))
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn c01_registration_rejects_wrong_types_and_undeclared_authority() {
    for registration in [
        json!(null),
        json!(false),
        json!([]),
        json!({"autoUpdate": "false"}),
        json!({"autoUpdate": 1}),
        json!({"autoUpdate": null}),
        json!({"autoUpdate": {}}),
        json!({"autoUpdate": []}),
        json!({"autoUpdate": true, "enabled": true}),
    ] {
        assert!(
            ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&project_document(Some(registration))).unwrap()
            )
            .is_err()
        );
    }
}

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let mut random = [0_u8; 16];
        getrandom::getrandom(&mut random).unwrap();
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
            "spacesuit-wp024-publication-{}",
            &Digest::of_bytes(&random).as_str()[7..]
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn open(&self) -> RuntimeController {
        RuntimeController::open(
            &self.0,
            id("runtime"),
            RuntimeControllerQuota {
                max_environments: 4,
                max_running_environments: 4,
            },
        )
        .unwrap()
    }

    fn state(&self) -> Vec<u8> {
        fs::read(self.0.join("controller-state.json")).unwrap()
    }

    fn directory(&self, receipt: &PublicationReceipt) -> PathBuf {
        self.0
            .join("publication-inputs")
            .join(&Digest::of_text(receipt.publication_id.as_str()).as_str()[7..])
    }

    fn object(&self, receipt: &PublicationReceipt, object: &str, extension: &str) -> PathBuf {
        self.directory(receipt).join(format!(
            "{}.{}",
            &Digest::of_text(object).as_str()[7..],
            extension
        ))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Only the unique test-created root; no installation or external paths.
        let parent = std::env::temp_dir().canonicalize().unwrap();
        assert_eq!(self.0.parent(), Some(parent.as_path()));
        assert!(
            self.0
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("spacesuit-wp024-publication-")
        );
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn id(value: &str) -> Id {
    Id::new(value).unwrap()
}

fn begin(project: &str, key: &str, input: &[u8]) -> BeginPublicationRequest {
    BeginPublicationRequest {
        contract_version: "5.0.0".into(),
        operation: BeginPublicationOperation::Begin,
        runtime_id: id("runtime"),
        project_id: id(project),
        idempotency_key: id(key),
        expected_revision: None,
        objects: vec![
            PublicationObject {
                object_id: id("definition"),
                kind: PublicationObjectKind::Definition,
                byte_length: 2,
                consumer: id("controller"),
                digest: Some(Digest::of_bytes(b"{}")),
            },
            PublicationObject {
                object_id: id("input"),
                kind: PublicationObjectKind::Input,
                byte_length: input.len() as u64,
                consumer: id("workspace"),
                digest: Some(Digest::of_bytes(input)),
            },
        ],
        declared_bytes: input.len() as u64 + 2,
    }
}

fn chunk(
    receipt: &PublicationReceipt,
    object: &str,
    offset: u64,
    bytes: &[u8],
) -> PublicationChunk {
    PublicationChunk {
        contract_version: "5.0.0".into(),
        operation: WritePublicationOperation::Write,
        runtime_id: receipt.runtime_id.clone(),
        project_id: receipt.project_id.clone(),
        publication_id: receipt.publication_id.clone(),
        object_id: id(object),
        offset,
        bytes: SecretBytes::new(bytes.to_vec()).unwrap(),
    }
}

fn abort(receipt: &PublicationReceipt, key: &str) -> AbortPublicationRequest {
    AbortPublicationRequest {
        contract_version: "5.0.0".into(),
        operation: AbortPublicationOperation::Abort,
        runtime_id: receipt.runtime_id.clone(),
        project_id: receipt.project_id.clone(),
        publication_id: receipt.publication_id.clone(),
        idempotency_key: id(key),
    }
}

#[test]
fn c06_upload_recovery_retains_complete_objects_and_discards_only_partial_bytes() {
    let fixture = Fixture::new();
    let request = begin("project-a", "begin-a", b"abcdef");
    let receipt;
    {
        let mut controller = fixture.open();
        receipt = controller
            .begin_project_publication(request.clone())
            .unwrap();
        assert_eq!(
            receipt,
            controller
                .begin_project_publication(request.clone())
                .unwrap()
        );
        controller
            .write_project_publication(&chunk(&receipt, "definition", 0, b"{}"))
            .unwrap();
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"abc"))
            .unwrap();
        assert_eq!(
            fs::read(fixture.object(&receipt, "input", "part")).unwrap(),
            b"abc"
        );
        assert!(!fixture.object(&receipt, "input", "object").exists());
    }
    let mut controller = fixture.open();
    assert_eq!(
        receipt,
        controller.begin_project_publication(request).unwrap()
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
    assert_eq!(
        fs::read(fixture.object(&receipt, "definition", "object")).unwrap(),
        b"{}"
    );
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 3, b"def"))
            .is_err()
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
    controller
        .write_project_publication(&chunk(&receipt, "input", 0, b"abcdef"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        b"abcdef"
    );
    assert!(!fixture.object(&receipt, "input", "part").exists());
}

#[test]
fn c06_chunks_are_bounded_idempotent_and_conflicting_bytes_have_no_effect() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let bytes = vec![b'x'; 65_537];
    let receipt = controller
        .begin_project_publication(begin("project-a", "begin-a", &bytes))
        .unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, &bytes))
            .is_err()
    );
    assert!(!fixture.directory(&receipt).exists());
    let first = chunk(&receipt, "input", 0, &bytes[..65_536]);
    assert_eq!(
        controller
            .write_project_publication(&first)
            .unwrap()
            .outcome,
        PublicationOutcome::Written
    );
    controller.write_project_publication(&first).unwrap();
    let original = fs::read(fixture.object(&receipt, "input", "part")).unwrap();
    for invalid in [
        chunk(&receipt, "input", 65_537, b"x"),
        chunk(&receipt, "input", u64::MAX, b"x"),
        chunk(&receipt, "input", 0, b"y"),
    ] {
        assert!(controller.write_project_publication(&invalid).is_err());
        assert_eq!(
            fs::read(fixture.object(&receipt, "input", "part")).unwrap(),
            original
        );
    }
    // An acknowledged prefix plus a new suffix supports a lost partial write.
    controller
        .write_project_publication(&chunk(&receipt, "input", 65_535, b"xx"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        bytes
    );
    controller.write_project_publication(&first).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"y"))
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.object(&receipt, "input", "object")).unwrap(),
        bytes
    );
}

#[test]
fn c06_manifest_limits_and_failed_digest_never_publish_an_object() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let valid = begin("project-a", "begin-a", b"canary");
    let receipt = controller.begin_project_publication(valid.clone()).unwrap();
    let original = fixture.state();
    let mut invalids = Vec::new();
    let mut wrong = valid.clone();
    wrong.objects[0].byte_length = 1_048_577;
    wrong.declared_bytes = 1_048_583;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].byte_length = 0;
    wrong.declared_bytes = 2;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.declared_bytes += 1;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].object_id = id("definition");
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].digest = None;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].kind = PublicationObjectKind::Credential;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.objects[1].kind = PublicationObjectKind::Credential;
    wrong.objects[1].digest = None;
    wrong.objects[1].byte_length = 16_777_217;
    wrong.declared_bytes = 16_777_219;
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.expected_revision = Some(0);
    invalids.push(wrong);
    let mut wrong = valid.clone();
    wrong.expected_revision = Some(9_007_199_254_741_000);
    invalids.push(wrong);
    for wrong in invalids {
        assert!(controller.begin_project_publication(wrong).is_err());
        assert_eq!(fixture.state(), original);
    }
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"wrong!"))
            .is_err()
    );
    assert!(!fixture.object(&receipt, "input", "object").exists());
    controller
        .abort_project_publication(&abort(&receipt, "abort-a"))
        .unwrap();
    assert!(!fixture.directory(&receipt).exists());
}

#[test]
fn c06_storage_reservations_enforce_aggregate_and_project_limits_without_large_files() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut large = begin("project", "begin-0", b"x");
    large.objects[1].byte_length = 268_435_454;
    large.declared_bytes = 268_435_456;
    large.validate().unwrap();
    let mut oversized = large.clone();
    oversized.declared_bytes += 1;
    oversized.objects[1].byte_length += 1;
    assert!(oversized.validate().is_err());
    let mut receipts = Vec::new();
    for i in 0..8 {
        large.project_id = id(&format!("project-{i}"));
        large.idempotency_key = id(&format!("begin-{i}"));
        receipts.push(controller.begin_project_publication(large.clone()).unwrap());
    }
    let mut same_project = large.clone();
    same_project.idempotency_key = id("project-over-quota");
    assert!(controller.begin_project_publication(same_project).is_err());
    let original = fixture.state();
    large.project_id = id("project-8");
    large.idempotency_key = id("over-quota");
    assert!(controller.begin_project_publication(large.clone()).is_err());
    assert_eq!(fixture.state(), original);
    controller
        .abort_project_publication(&abort(&receipts[0], "abort-0"))
        .unwrap();
    controller.begin_project_publication(large).unwrap();
    assert!(!fixture.0.join("publication-inputs").exists());

    let fixture = Fixture::new();
    let mut controller = fixture.open();
    for i in 0..64 {
        controller
            .begin_project_publication(begin(&format!("project-{i}"), &format!("begin-{i}"), b"x"))
            .unwrap();
    }
    let original = fixture.state();
    assert!(
        controller
            .begin_project_publication(begin("project-65", "begin-65", b"x"))
            .is_err()
    );
    assert_eq!(fixture.state(), original);
}

#[test]
fn c07_scope_and_abort_preserve_unrelated_projects_and_replay_after_restart() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let a = controller
        .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
        .unwrap();
    let b = controller
        .begin_project_publication(begin("project-b", "begin-b", b"bbb"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&a, "input", 0, b"aaa"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&b, "input", 0, b"bbb"))
        .unwrap();
    let state = fixture.state();
    let mut crossed = chunk(&a, "input", 0, b"aaa");
    crossed.project_id = b.project_id.clone();
    assert!(controller.write_project_publication(&crossed).is_err());
    crossed.project_id = a.project_id.clone();
    crossed.runtime_id = id("other-runtime");
    assert!(controller.write_project_publication(&crossed).is_err());
    assert!(
        controller
            .write_project_publication(&chunk(&a, "undeclared", 0, b"a"))
            .is_err()
    );
    let mut crossed = abort(&a, "abort-a");
    crossed.project_id = b.project_id.clone();
    assert!(controller.abort_project_publication(&crossed).is_err());
    let changed = begin("project-a", "begin-a", b"different");
    assert!(controller.begin_project_publication(changed).is_err());
    assert!(
        controller
            .abort_project_publication(&abort(&a, "begin-b"))
            .is_err()
    );
    assert_eq!(fixture.state(), state);
    let aborted = controller
        .abort_project_publication(&abort(&a, "abort-a"))
        .unwrap();
    assert_eq!(aborted.outcome, PublicationOutcome::Aborted);
    assert!(!fixture.directory(&a).exists());
    assert_eq!(
        fs::read(fixture.object(&b, "input", "object")).unwrap(),
        b"bbb"
    );
    drop(controller);
    let mut controller = fixture.open();
    assert_eq!(
        aborted,
        controller
            .abort_project_publication(&abort(&a, "abort-a"))
            .unwrap()
    );
    assert!(
        controller
            .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
            .is_err()
    );
    assert!(
        controller
            .write_project_publication(&chunk(&a, "input", 0, b"aaa"))
            .is_err()
    );
    assert_eq!(
        fs::read(fixture.object(&b, "input", "object")).unwrap(),
        b"bbb"
    );
}

#[test]
fn c09_private_wire_rejects_unknown_fields_and_redacts_credential_chunks() {
    let request = begin("project-a", "begin-a", b"x");
    let value = serde_json::to_value(&request).unwrap();
    assert!(serde_json::from_value::<RuntimeControllerRemoteRequest>(value.clone()).is_err());
    let mut missing = value.clone();
    missing.as_object_mut().unwrap().remove("expectedRevision");
    assert!(serde_json::from_value::<BeginPublicationRequest>(missing).is_err());
    for (field, value) in [
        ("image", json!("arbitrary")),
        ("path", json!("../escape")),
        ("prompt", json!("do work")),
    ] {
        let mut malformed = serde_json::to_value(&request).unwrap();
        malformed[field] = value;
        assert!(serde_json::from_value::<BeginPublicationRequest>(malformed).is_err());
    }
    let mut malformed = value;
    malformed["projectId"] = json!("../escape");
    assert!(
        serde_json::from_value::<BeginPublicationRequest>(malformed)
            .unwrap()
            .validate()
            .is_err()
    );
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let mut secret_request = request;
    secret_request.objects[1].kind = PublicationObjectKind::Credential;
    secret_request.objects[1].digest = None;
    let secret = b"opaque-credential-canary";
    secret_request.objects[1].byte_length = secret.len() as u64;
    secret_request.declared_bytes = secret.len() as u64 + 2;
    let mut wrong = serde_json::to_value(&secret_request).unwrap();
    wrong["objects"][1]["digest"] = Value::Null;
    assert!(serde_json::from_value::<BeginPublicationRequest>(wrong).is_err());
    let receipt = controller
        .begin_project_publication(secret_request)
        .unwrap();
    let upload = chunk(&receipt, "input", 0, secret);
    assert!(!format!("{upload:?}").contains("opaque-credential-canary"));
    let encoded = serde_json::to_vec(&upload).unwrap();
    let decoded: PublicationChunk = serde_json::from_slice(&encoded).unwrap();
    assert!(decoded.bytes.expose(|bytes| bytes == secret));
    controller.write_project_publication(&decoded).unwrap();
    let state = String::from_utf8(fixture.state()).unwrap();
    assert!(!state.contains("opaque-credential-canary"));
    assert!(!state.contains(Digest::of_bytes(secret).as_str()));
    for bytes in [
        json!("!!!!"),
        json!(""),
        json!("YQ"),
        json!("x".repeat(87_385)),
    ] {
        let mut value = serde_json::to_value(&upload).unwrap();
        value["bytes"] = bytes;
        assert!(serde_json::from_value::<PublicationChunk>(value).is_err());
    }
}

#[test]
fn c06_unsafe_objects_are_rejected_and_interrupted_abort_recovers_exact_scope() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let receipt = controller
        .begin_project_publication(begin("project-a", "begin-a", b"aaa"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&receipt, "input", 0, b"aaa"))
        .unwrap();
    let unexpected = fixture.directory(&receipt).join("unowned-canary");
    fs::write(&unexpected, b"preserve").unwrap();
    // Removal cannot recurse into an unknown object. Its durable abort intent
    // prevents further writes and is finished on reopen after exact cleanup.
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-a"))
            .is_err()
    );
    assert_eq!(fs::read(&unexpected).unwrap(), b"preserve");
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"aaa"))
            .is_err()
    );
    drop(controller);
    let mut controller = fixture.open();
    assert!(
        controller
            .publication_recovery_failures()
            .contains_key(&receipt.publication_id)
    );
    let independent = controller
        .begin_project_publication(begin("independent", "begin-independent", b"safe"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&independent, "input", 0, b"safe"))
        .unwrap();
    assert_eq!(
        fs::read(fixture.object(&independent, "input", "object")).unwrap(),
        b"safe"
    );
    fs::remove_file(unexpected).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort-a"))
        .unwrap();
    assert!(controller.publication_recovery_failures().is_empty());
    assert!(!fixture.directory(&receipt).exists());
    assert_eq!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-a"))
            .unwrap()
            .outcome,
        PublicationOutcome::Aborted
    );

    let receipt = controller
        .begin_project_publication(begin("project-b", "begin-b", b"bbb"))
        .unwrap();
    fs::create_dir_all(fixture.object(&receipt, "input", "part")).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"bbb"))
            .is_err()
    );
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort-b"))
            .is_err()
    );
    fs::remove_dir(fixture.object(&receipt, "input", "part")).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort-b"))
        .unwrap();
}

#[test]
fn c05_failed_staging_admission_preserves_prior_state_and_can_retry_after_reopen() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let prior = controller
        .begin_project_publication(begin("prior", "begin-prior", b"prior"))
        .unwrap();
    controller
        .write_project_publication(&chunk(&prior, "input", 0, b"prior"))
        .unwrap();
    let original = fixture.state();
    let stage = fixture.0.join("controller-state.json.new");
    fs::create_dir(&stage).unwrap();
    let request = begin("next", "begin-next", b"next");
    assert!(
        controller
            .begin_project_publication(request.clone())
            .is_err()
    );
    assert_eq!(fixture.state(), original);
    assert_eq!(
        fs::read(fixture.object(&prior, "input", "object")).unwrap(),
        b"prior"
    );
    assert_eq!(
        fs::read_dir(fixture.0.join("publication-inputs"))
            .unwrap()
            .count(),
        1
    );
    fs::remove_dir(stage).unwrap();
    drop(controller);
    let mut controller = fixture.open();
    let next = controller
        .begin_project_publication(request.clone())
        .unwrap();
    assert_eq!(controller.begin_project_publication(request).unwrap(), next);
    assert_ne!(next.publication_id, prior.publication_id);
}

#[test]
fn c06_manifest_count_metadata_and_secret_boundaries_are_checked_without_payload_allocation() {
    let mut request = begin("project", "begin", b"x");
    request.objects[0].byte_length = 1_048_576;
    request.declared_bytes = 1_048_577;
    request.validate().unwrap();
    request.objects[0].byte_length += 1;
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request = begin("project", "begin", b"x");
    request.objects[1].kind = PublicationObjectKind::Credential;
    request.objects[1].digest = None;
    request.objects[1].byte_length = 16_777_216;
    request.declared_bytes = 16_777_218;
    request.validate().unwrap();
    request.objects[1].byte_length += 1;
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request = begin("project", "begin", b"x");
    for i in 1..4096 {
        let mut object = request.objects[1].clone();
        object.object_id = id(&format!("input-{i}"));
        request.objects.push(object);
        request.declared_bytes += 1;
    }
    request.validate().unwrap();
    let mut extra = request.objects[1].clone();
    extra.object_id = id("extra");
    request.objects.push(extra);
    request.declared_bytes += 1;
    assert!(request.validate().is_err());
    request.objects.pop();
    request.declared_bytes -= 1;
    for (i, object) in request.objects.iter_mut().enumerate() {
        object.object_id = id(&format!("{i:04}{}", "x".repeat(124)));
        object.consumer = id(&"y".repeat(128));
    }
    assert!(serde_json::to_vec(&request).unwrap().len() > 1_048_576);
    assert!(request.validate().is_err());
}

#[test]
fn c06_links_and_reparse_points_cannot_redirect_upload_or_cleanup() {
    let fixture = Fixture::new();
    let mut controller = fixture.open();
    let receipt = controller
        .begin_project_publication(begin("project", "begin", b"value"))
        .unwrap();
    let target = fixture.0.join("unrelated-canary");
    fs::write(&target, b"preserve").unwrap();
    fs::create_dir_all(fixture.directory(&receipt)).unwrap();
    let link = fixture.object(&receipt, "input", "part");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(&target, &link).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(
        controller
            .write_project_publication(&chunk(&receipt, "input", 0, b"value"))
            .is_err()
    );
    assert!(
        controller
            .abort_project_publication(&abort(&receipt, "abort"))
            .is_err()
    );
    assert_eq!(fs::read(&target).unwrap(), b"preserve");
    fs::remove_file(&link).unwrap();
    controller
        .abort_project_publication(&abort(&receipt, "abort"))
        .unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"preserve");
}

#[test]
fn c09_publication_rust_validation_matches_canonical_admin_schema() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/host-control/runtime-controller.schema.json"
    ))
    .unwrap();
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": schema["$defs"], "$ref": "#/$defs/beginPublication"
    });
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = serde_json::to_value(begin("project", "begin", b"x")).unwrap();
    assert!(validator.is_valid(&valid));
    for (pointer, value) in [
        ("/contractVersion", json!("3.0.0")),
        ("/operation", json!("create-fresh-environment")),
        ("/projectId", json!("../escape")),
        ("/declaredBytes", json!(268_435_457_u64)),
        ("/expectedRevision", json!(0)),
        ("/objects/0/digest", Value::Null),
    ] {
        let mut candidate = valid.clone();
        *candidate.pointer_mut(pointer).unwrap() = value;
        assert!(!validator.is_valid(&candidate), "{pointer}");
        let accepted = serde_json::from_value::<BeginPublicationRequest>(candidate)
            .is_ok_and(|request| request.validate().is_ok());
        assert!(!accepted, "{pointer}");
    }
}

#[test]
fn c02_runtime_configuration_roundtrip_preserves_policy_without_reading_host_inputs() {
    let fixture = Fixture::new();
    let configuration_root = fixture.0.join(".devcontainer");
    fs::create_dir(&configuration_root).unwrap();
    let path = configuration_root.join("spacesuit.yaml");
    let env_path = fixture.0.join("selected.env");
    fs::write(&env_path, b"PRIVATE_CANARY=runtime-secret-canary\n").unwrap();
    let mut value = project_document(Some(json!({"autoUpdate": false})));
    value["environment"] = json!({"include": ["selected.env"]});
    value["radio"] = json!({"enabled": true, "slack": {
        "app_token": "xapp-private-runtime-canary", "bot_token": "xoxb-private-runtime-canary"
    }});
    value["authentication"] =
        json!({"hosts": {"github.com": {"token": "private-git-runtime-canary"}}});
    fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    let configuration = ConfigurationDocument::from_path(&path).unwrap();
    let claims = projection_target_claims(&configuration).unwrap();
    let prepared = configuration.runtime_configuration().unwrap();
    let bytes = serde_json::to_vec(&prepared).unwrap();
    let encoded = std::str::from_utf8(&bytes).unwrap();
    for secret in [
        "runtime-secret-canary",
        "xapp-private-runtime-canary",
        "xoxb-private-runtime-canary",
        "private-git-runtime-canary",
    ] {
        assert!(!encoded.contains(secret));
        assert!(!format!("{prepared:?}").contains(secret));
    }
    // The private normalized boundary does not turn the public parser into
    // another configuration language or reopen the original host input files.
    assert!(ConfigurationDocument::from_yaml_bytes(&bytes).is_err());
    fs::remove_file(&env_path).unwrap();
    fs::remove_file(&path).unwrap();
    let decoded: RuntimeConfiguration = serde_json::from_slice(&bytes).unwrap();
    let restored = decoded.into_document().unwrap();
    assert_eq!(restored.project_id(), configuration.project_id());
    assert_eq!(restored.storage(), configuration.storage());
    assert_eq!(
        restored.runtime_security(),
        configuration.runtime_security()
    );
    assert!(!restored.project_registration_auto_update());
    assert!(restored.radio_enabled());
    assert!(restored.radio_slack_credentials().is_none());
    assert_eq!(projection_target_claims(&restored).unwrap(), claims);
    let roundtrip = serde_json::to_vec(&restored.runtime_configuration().unwrap()).unwrap();
    assert_eq!(roundtrip, bytes);
    let resolved: Value = serde_json::from_slice(&bytes).unwrap();
    for secret in resolved
        .pointer("/capabilities/credentials/secrets/items")
        .unwrap()
        .as_array()
        .unwrap()
    {
        if let Some(entry) = secret.pointer("/source/entryId").and_then(Value::as_str) {
            assert!(restored.configured_secret(entry).is_none());
        }
    }
}

#[test]
fn c09_runtime_configuration_uses_existing_schema_semantics_and_rejects_hub_secrets() {
    let value = project_document(None);
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
    let normalized = serde_json::to_value(configuration.runtime_configuration().unwrap()).unwrap();
    assert!(serde_json::from_value::<RuntimeConfiguration>(value).is_err());
    for (pointer, bad) in [
        ("/schemaVersion", json!("999.0.0")),
        ("/project/id", json!(null)),
        ("/project/registration/autoUpdate", json!("false")),
    ] {
        let mut candidate = normalized.clone();
        *candidate.pointer_mut(pointer).unwrap() = bad;
        assert!(serde_json::from_value::<RuntimeConfiguration>(candidate).is_err());
    }
    let mut candidate = normalized.clone();
    candidate["hostPath"] = json!("private-host-canary");
    assert!(serde_json::from_value::<RuntimeConfiguration>(candidate).is_err());
    let mut candidate = normalized;
    candidate["capabilities"]["radio"] = json!({"enabled":true,"slack":{
        "appToken":"xapp-private-runtime-canary", "botToken":"xoxb-private-runtime-canary"
    }});
    let error = serde_json::from_value::<RuntimeConfiguration>(candidate)
        .unwrap_err()
        .to_string();
    assert!(!error.contains("canary"));
}

#[test]
fn c07_live_bindings_preserve_exact_engine_paths_access_and_claim_scope() {
    let schema: Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/projections/schema.json"
    ))
    .unwrap();
    let binding_schema = json!({"$schema":"https://json-schema.org/draft/2020-12/schema", "$defs":schema["$defs"], "$ref":"#/$defs/RuntimeLiveBinding"});
    let binding_validator = jsonschema::validator_for(&binding_schema).unwrap();
    for (mode, access) in [
        ("read_only", TargetAccess::ReadOnly),
        ("read_write", TargetAccess::ReadWrite),
    ] {
        let mut value = project_document(None);
        value["mounts"] =
            json!({mode:[{"source":"~/runtime-canary", "target":"/workspace/runtime-canary"}]});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let claims = projection_target_claims(&configuration).unwrap();
        let claim = claims
            .iter()
            .find(|claim| claim.normalized_target == "/workspace/runtime-canary")
            .unwrap();
        let reference = RuntimeInputReference {
            runtime_id: id("runtime"),
            project_id: id("project"),
            object_id: id("binding"),
            consumer: id("primary"),
            target_claim_id: id(&claim.claim_id),
            kind: RuntimeInputKind::LiveBinding,
        };
        for (source, identity) in [
            ("/runtime/owner/live", "/runtime/owner/live"),
            (r"R:\Selected Host\live", r"r:\Selected Host\live"),
            (
                r"\\engine-host\selected\live",
                r"\\engine-host\selected\live",
            ),
            (r"\\?\R:\Selected Host\live", r"r:\Selected Host\live"),
            (
                r"\\?\UNC\engine-host\selected\live",
                r"\\engine-host\selected\live",
            ),
        ] {
            let binding = RuntimeLiveBinding::new(
                id("runtime"),
                id("project"),
                id("binding"),
                source.into(),
                claim.normalized_target.clone(),
                access,
            )
            .unwrap();
            assert_eq!(binding.source(), source);
            assert_eq!(binding.source_path_digest(), Digest::of_text(identity));
            binding
                .validate_reference(&reference, claim, &id("primary"))
                .unwrap();
            assert!(!format!("{binding:?}").contains(source));
            let bytes = serde_json::to_vec(&binding).unwrap();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            assert!(binding_validator.is_valid(&value));
            for (field, invalid) in [
                ("access", json!("create")),
                ("target", json!("/workspace/../outside")),
                ("source", json!("relative")),
            ] {
                let mut invalid_binding = value.clone();
                invalid_binding[field] = invalid;
                assert!(serde_json::from_value::<RuntimeLiveBinding>(invalid_binding).is_err());
            }
            let decoded: RuntimeLiveBinding = serde_json::from_slice(&bytes).unwrap();
            decoded
                .validate_reference(&reference, claim, &id("primary"))
                .unwrap();
            assert_eq!(decoded.source(), source);
            let mut crossed = reference.clone();
            crossed.project_id = id("other-project");
            assert!(
                binding
                    .validate_reference(&crossed, claim, &id("primary"))
                    .is_err()
            );
            assert!(
                binding
                    .validate_reference(&reference, claim, &id("other-consumer"))
                    .is_err()
            );
            let mut widened = claim.clone();
            widened.access = if access == TargetAccess::ReadOnly {
                TargetAccess::ReadWrite
            } else {
                TargetAccess::ReadOnly
            };
            assert!(
                binding
                    .validate_reference(&reference, &widened, &id("primary"))
                    .is_err()
            );
            let mut widened = claim.clone();
            widened.normalized_target = "/workspace".into();
            assert!(
                binding
                    .validate_reference(&reference, &widened, &id("primary"))
                    .is_err()
            );
        }
    }
    for source in ["relative", "~/.codex/auth.json", "C:relative", "bad\npath"] {
        assert!(
            RuntimeLiveBinding::new(
                id("runtime"),
                id("project"),
                id("binding"),
                source.into(),
                "/workspace/input".into(),
                TargetAccess::ReadWrite
            )
            .is_err()
        );
    }
}
