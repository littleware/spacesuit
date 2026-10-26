//! Bounded K20 admission/release and K06 native named-session reuse/concurrency.
//! Implements the quota and native-launch subsets of TC-ACC-BACKEND-KUBERNETES-001/002.
//! Remote Fresh, uncertain effects, OOM and full storage are separate cases.
use super::*;
use crate::KubernetesControllerAdministration as Administration;
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{DevContainerAttachIdentity, RuntimeDiscovery},
    configuration::{CompilationInputs, OperationalSelector, compile_resolved_plan},
    environment::{EnvironmentInstanceId, derive_environment_id},
    projections::{compile_projection_manifest, prepare_projection_set, projection_target_claims},
    runtime_control::{FreshOutcome, FreshReceipt, RuntimeControllerErrorCode as ErrorCode},
};
use std::{sync::Barrier, time::Instant};

const PUBLIC_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH";

fn register(fixture: &InstalledFixture, project: &Id, administration: &Administration) {
    let configuration = ConfigurationDocument::from_yaml_bytes(
        &serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
            "workspace":{"mode":"local-only"},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}},
            "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}}
        }))
        .unwrap(),
    )
    .unwrap()
    .with_kubernetes_backend(&fixture.deployment.backend_configuration().unwrap())
    .unwrap();
    let discovery = fixture
        .client
        .discover_runtime(&fixture.deployment)
        .unwrap();
    let sources = fixture
        .client
        .prepare_source_bindings(&fixture.deployment, &[])
        .unwrap();
    let binding = discovery
        .plan_binding(&fixture.deployment, &sources)
        .unwrap();
    let now = jiff::Timestamp::now();
    let observed_at = now.to_string();
    let backend = discovery
        .capabilities(
            &configuration,
            &observed_at,
            &(now + Duration::from_secs(3600)).to_string(),
        )
        .unwrap();
    let selector = OperationalSelector::policy_for_project(configuration.project_id()).unwrap();
    let target_claims = projection_target_claims(&configuration).unwrap();
    let plan = compile_resolved_plan(
        &configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            provider_binding: Some(&binding),
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )
    .unwrap();
    let root = std::env::current_dir().unwrap();
    // Only synthetic inputs cross this boundary; no sign-in or checkout is read.
    let prepared = crate::PreparedProject {
        runtime_id: fixture.runtime.runtime_id.clone(),
        target_fingerprint: fixture.runtime.target.fingerprint().clone(),
        workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
        projections: prepare_projection_set(
            compile_projection_manifest(&configuration, &plan).unwrap(),
            &root,
        )
        .unwrap(),
        configuration,
        plan_fingerprint: plan.fingerprint().clone(),
        plan,
        image: ContainerImage::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap(),
        codex_image_refresh_allowed: false,
        authentication: None,
        codex_egress: None,
        dev_container_attach: DevContainerAttachIdentity::for_project_root(&root).unwrap(),
        project_quota: fixture.deployment.quotas,
    };
    prepared
        .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
        .unwrap();
    assert!(matches!(
        administration
            .controller_admin(&ControllerAdminRequest::RegisterProject {
                project: Box::new(prepared),
            })
            .unwrap(),
        ControllerAdminResponse::ProjectRegistered { .. }
    ));
}

fn request(
    project: &Id,
    session: &str,
    key: &str,
) -> ControllerAdminRequest<spacesuit_provider_kubernetes::KubernetesResourceSet> {
    ControllerAdminRequest::LaunchRegistered {
        project_id: project.clone(),
        environment_instance: EnvironmentInstanceId::new(session).unwrap(),
        idempotency_key: Id::new(key).unwrap(),
        desktop_public_key: Some(PUBLIC_KEY.to_owned()),
    }
}

fn receipt(
    administration: &Administration,
    request: &ControllerAdminRequest<spacesuit_provider_kubernetes::KubernetesResourceSet>,
) -> FreshReceipt {
    let ControllerAdminResponse::Launch { receipt, .. } =
        administration.controller_admin(request).unwrap()
    else {
        panic!("native quota launch did not return a semantic receipt")
    };
    receipt
}

fn settled(administration: &Administration, mut current: FreshReceipt) -> FreshReceipt {
    let deadline = Instant::now() + Duration::from_secs(300);
    while current.outcome == FreshOutcome::Pending {
        assert!(Instant::now() < deadline, "quota launch did not settle");
        std::thread::sleep(Duration::from_millis(250));
        current = receipt(
            administration,
            &ControllerAdminRequest::QueryLaunch {
                idempotency_key: current.idempotency_key,
            },
        );
    }
    current
}

fn refused(receipt: &FreshReceipt, concurrent: bool) {
    assert_eq!(receipt.outcome, FreshOutcome::Failed);
    assert!(
        receipt.error_code == Some(ErrorCode::Quota)
            || (concurrent && receipt.error_code == Some(ErrorCode::Conflict))
    );
    assert_eq!(
        receipt.retryable,
        Some(receipt.error_code == Some(ErrorCode::Quota))
    );
    assert!(
        receipt.operation_id.is_none()
            && receipt.environment_id.is_none()
            && receipt.profile_id.is_none()
            && receipt.connection.is_none()
    );
}

fn state(
    fixture: &InstalledFixture,
    administration: &Administration,
    total: usize,
    running: usize,
) {
    let ControllerAdminResponse::Inventory {
        environments,
        unfinished_environment,
        ..
    } = administration
        .controller_admin(&ControllerAdminRequest::Inventory)
        .unwrap()
    else {
        panic!("quota inventory unavailable")
    };
    assert!(unfinished_environment.is_none());
    assert_eq!(environments.len(), total);
    assert_eq!(
        environments
            .iter()
            .filter(|item| item.environment.running)
            .count(),
        running
    );
    let workloads = kubectl(&[
        "get",
        "statefulsets",
        "-n",
        fixture.deployment.workload_namespace.name.as_str(),
    ]);
    assert_eq!(workloads["items"].as_array().unwrap().len(), total);
    assert_eq!(
        workloads["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["spec"]["replicas"].as_u64().unwrap())
            .sum::<u64>(),
        running as u64
    );
    assert_eq!(
        object_identities(&[
            "get",
            "pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str()
        ])
        .len(),
        running
    );
}

fn claim_snapshot(fixture: &InstalledFixture) -> Vec<Value> {
    let mut snapshot = claims(&fixture.deployment);
    snapshot.sort_by_key(|claim| {
        (
            claim["namespace"].as_str().unwrap().to_owned(),
            claim["name"].as_str().unwrap().to_owned(),
        )
    });
    snapshot
}

fn lifecycle(project: &Id, session: &str, remove: bool) {
    let mut arguments = vec![
        if remove { "remove" } else { "stop" },
        "--project",
        project.as_str(),
        "--session",
        session,
        "--format",
        "json",
    ];
    if remove {
        arguments.push("--yes");
    }
    command(&setting("SPACESUIT_K8S_TEST_CLI"), &arguments, true);
}

#[test]
#[ignore = "requires idle explicit k3d, imported candidate images and the built public CLI"]
fn native_launch_race_and_retained_quota_release() {
    let name = Id::new("wp026-quota").unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    let projects = [
        Id::new("wp026-quota-a").unwrap(),
        Id::new("wp026-quota-b").unwrap(),
    ];
    let sessions = ["quota-a", "quota-b"];
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    let original_inventory = object_identities(&["get", "nodes,namespaces,pv"]);
    assert_profiles_removed(&original_inventory);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture_with_quota(
            name.as_str(),
            false,
            Some(RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 1,
            }),
        );
        let administration = Administration::for_runtime(&fixture.runtime).unwrap();
        for project in &projects {
            fixture
                .store
                .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
                .unwrap();
            register(&fixture, project, &administration);
        }
        assert!(
            matches!(administration.controller_admin(&ControllerAdminRequest::QueryInstallationQuota).unwrap(),
            ControllerAdminResponse::InstallationQuota { quota } if quota == fixture.deployment.quotas)
        );
        let baseline = claim_snapshot(&fixture);
        let requests = [
            request(&projects[0], sessions[0], "quota-race-a"),
            request(&projects[1], sessions[1], "quota-race-b"),
        ];
        let administrations = requests
            .each_ref()
            .map(|_| Administration::for_runtime(&fixture.runtime).unwrap());
        let barrier = Barrier::new(2);
        let raced = std::thread::scope(|scope| {
            let handles: Vec<_> = requests
                .iter()
                .zip(administrations)
                .map(|(request, administration)| {
                    let barrier = &barrier;
                    scope.spawn(move || {
                        barrier.wait();
                        receipt(&administration, request)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect::<Vec<_>>()
        });
        let admitted: Vec<_> = raced
            .iter()
            .enumerate()
            .filter(|(_, receipt)| {
                matches!(
                    receipt.outcome,
                    FreshOutcome::Pending | FreshOutcome::Created
                )
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            admitted.len(),
            1,
            "concurrent launch exceeded or failed admission"
        );
        let winner = admitted[0];
        let loser = 1 - winner;
        refused(&raced[loser], true);
        let first = settled(&administration, raced[winner].clone());
        assert_eq!(first.outcome, FreshOutcome::Created);
        assert!(first.connection.is_some());
        state(&fixture, &administration, 1, 1);
        let first_claims = claim_snapshot(&fixture);
        // The default embedded workspace and Codex home share one environment disk.
        assert_eq!(first_claims.len(), baseline.len() + 1);
        let identity_args = [
            "get",
            "statefulsets,pods",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ];
        let first_resources = object_identities(&identity_args);
        let reused: Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                projects[winner].as_str(),
                "--session",
                sessions[winner],
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(reused["state"], "ready");
        assert_eq!(reused["environmentInstance"], sessions[winner]);
        assert_eq!(
            reused["environmentId"],
            first.environment_id.as_ref().unwrap().as_str()
        );
        assert_eq!(object_identities(&identity_args), first_resources);
        assert_eq!(claim_snapshot(&fixture), first_claims);
        assert_eq!(receipt(&administration, &requests[winner]), first);
        assert_eq!(receipt(&administration, &requests[loser]), raced[loser]);
        state(&fixture, &administration, 1, 1);
        assert_eq!(claim_snapshot(&fixture), first_claims);
        let running_request = request(
            &projects[loser],
            "running-boundary",
            "quota-running-refused",
        );
        let running_refusal = receipt(&administration, &running_request);
        refused(&running_refusal, false);
        state(&fixture, &administration, 1, 1);
        assert_eq!(claim_snapshot(&fixture), first_claims);

        lifecycle(&projects[winner], sessions[winner], false);
        state(&fixture, &administration, 1, 0);
        assert_eq!(claim_snapshot(&fixture), first_claims);
        assert_eq!(receipt(&administration, &running_request), running_refusal);
        let second_request = request(&projects[loser], sessions[loser], "quota-after-stop");
        let second = settled(&administration, receipt(&administration, &second_request));
        assert_eq!(second.outcome, FreshOutcome::Created);
        assert_ne!(first.environment_id, second.environment_id);
        state(&fixture, &administration, 2, 1);
        let both_claims = claim_snapshot(&fixture);
        assert_eq!(both_claims.len(), baseline.len() + 2);
        assert!(first_claims.iter().all(|claim| both_claims.contains(claim)));
        lifecycle(&projects[loser], sessions[loser], false);
        state(&fixture, &administration, 2, 0);
        assert_eq!(claim_snapshot(&fixture), both_claims);
        let total_request = request(&projects[winner], "total-boundary", "quota-total-refused");
        let total_refusal = receipt(&administration, &total_request);
        refused(&total_refusal, false);
        state(&fixture, &administration, 2, 0);
        assert_eq!(claim_snapshot(&fixture), both_claims);

        lifecycle(&projects[winner], sessions[winner], true);
        state(&fixture, &administration, 1, 0);
        let remaining = claim_snapshot(&fixture);
        let expected: Vec<_> = both_claims
            .iter()
            .filter(|claim| baseline.contains(claim) || !first_claims.contains(claim))
            .cloned()
            .collect();
        assert_eq!(
            remaining, expected,
            "full removal changed another environment's claims"
        );
        assert_eq!(receipt(&administration, &total_request), total_refusal);
        let third_session = EnvironmentInstanceId::new("total-boundary").unwrap();
        let third_environment =
            derive_environment_id(projects[winner].as_str(), &third_session).unwrap();
        let arguments = [
            "launch",
            "--registered-project",
            projects[winner].as_str(),
            "--session",
            third_session.as_str(),
            "--format",
            "json",
        ];
        let barrier = Barrier::new(2);
        let launched = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..2)
                .map(|_| {
                    let barrier = &barrier;
                    let arguments = &arguments;
                    scope.spawn(move || {
                        barrier.wait();
                        serde_json::from_slice::<Value>(&command(
                            &setting("SPACESUIT_K8S_TEST_CLI"),
                            arguments,
                            true,
                        ))
                        .unwrap()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect::<Vec<_>>()
        });
        for launch in launched {
            assert_eq!(launch["state"], "ready");
            assert_eq!(launch["environmentInstance"], third_session.as_str());
            assert_eq!(launch["environmentId"], third_environment);
        }
        state(&fixture, &administration, 2, 1);
        let final_claims = claim_snapshot(&fixture);
        assert_eq!(final_claims.len(), baseline.len() + 2);
        assert!(remaining.iter().all(|claim| final_claims.contains(claim)));
        eprintln!(
            "quota check: one concurrent admission, public named-session reuse and race, exact keyed replay, stable 2/1 refusal, stop and full-remove release, unrelated claims retained"
        );
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
    }));
    assert_eq!(
        object_identities(&["get", "nodes,namespaces,pv"]),
        original_inventory
    );
    assert_profiles_removed(&original_inventory);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    removed.expect("quota fixture owned runtime removal failed");
    result.expect("quota fixture failed; owned runtime was removed");
}
