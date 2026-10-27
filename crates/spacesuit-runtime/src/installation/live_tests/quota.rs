//! Bounded K20 admission/release and K06 native named-session reuse/concurrency.
//! Implements the quota and native-launch subsets of TC-ACC-BACKEND-KUBERNETES-001/002.
//! Remote Fresh, OOM and full storage are separate cases.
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

pub(super) fn register(fixture: &InstalledFixture, project: &Id, administration: &Administration) {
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
    let image = ContainerImage::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap();
    let image_root_layout = (!configuration.network_control_enabled()).then(|| {
        crate::installation::inspect_image_root_layout(&image, fixture.deployment.architecture())
            .unwrap()
    });
    // Only synthetic inputs cross this boundary; no sign-in or checkout is read.
    let prepared = crate::PreparedProject {
        prepared_input_reference: Some(crate::PreparedProject::new_input_reference().unwrap()),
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
        image,
        image_root_layout,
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

pub(super) fn request(
    project: &Id,
    session: &str,
    key: &str,
) -> ControllerAdminRequest<spacesuit_provider_kubernetes::KubernetesResourceSet> {
    ControllerAdminRequest::LaunchRegistered {
        observe_progress: false,
        wait_for_services: true,
        project_id: project.clone(),
        environment_instance: EnvironmentInstanceId::new(session).unwrap(),
        idempotency_key: Id::new(key).unwrap(),
        desktop_public_key: Some(PUBLIC_KEY.to_owned()),
        prepared_input_reference: None,
    }
}

pub(super) fn receipt(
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

pub(super) fn settled(administration: &Administration, mut current: FreshReceipt) -> FreshReceipt {
    let deadline = Instant::now() + Duration::from_secs(300);
    while current.outcome == FreshOutcome::Pending {
        assert!(Instant::now() < deadline, "quota launch did not settle");
        std::thread::sleep(Duration::from_millis(250));
        current = receipt(
            administration,
            &ControllerAdminRequest::QueryLaunch {
                observe_progress: false,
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

fn workload_role(deployment: &Deployment) -> Value {
    let namespace = &deployment.workload_namespace;
    let role = kubectl(&["get", "role", "controller", "-n", namespace.name.as_str()]);
    let metadata = &role["metadata"];
    assert_eq!(
        metadata["annotations"]["spacesuit.dev/runtime-id"],
        deployment.runtime_id.as_str()
    );
    assert_eq!(
        metadata["annotations"]["spacesuit.dev/namespace-uid"],
        namespace.uid.as_str()
    );
    assert!(
        metadata["ownerReferences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|owner| {
                owner["apiVersion"] == "v1"
                    && owner["kind"] == "Namespace"
                    && owner["name"] == namespace.name.as_str()
                    && owner["uid"] == namespace.uid.as_str()
            })
    );
    assert!(metadata["deletionTimestamp"].is_null());
    assert!(metadata["uid"].is_string() && metadata["resourceVersion"].is_string());
    role
}

fn replace_role_rules(deployment: &Deployment, current: &Value, rules: &Value) -> Value {
    // Compare the exact object and old rules atomically; a replacement or an
    // unrelated policy edit must never be overwritten by fault injection/undo.
    let patch = json!([
        {"op":"test", "path":"/metadata/uid", "value":current["metadata"]["uid"]},
        {"op":"test", "path":"/metadata/resourceVersion", "value":current["metadata"]["resourceVersion"]},
        {"op":"test", "path":"/rules", "value":current["rules"]},
        {"op":"replace", "path":"/rules", "value":rules}
    ]).to_string();
    kubectl(&[
        "patch",
        "role",
        "controller",
        "-n",
        deployment.workload_namespace.name.as_str(),
        "--type=json",
        "-p",
        &patch,
    ])
}

fn role_permission(deployment: &Deployment, verb: &str, resource: &str, allowed: bool) {
    let principal = format!(
        "system:serviceaccount:{}:controller",
        deployment.system_namespace.name.as_str()
    );
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let result = fixture_command(
            "kubectl",
            &[
                "--context",
                &context,
                "auth",
                "can-i",
                verb,
                resource,
                "--as",
                &principal,
                "-n",
                deployment.workload_namespace.name.as_str(),
            ],
        )
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(4096, 4096, Duration::from_secs(10)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(result.termination, SupervisedTermination::Natural);
        let answer = std::str::from_utf8(&result.stdout).unwrap().trim();
        assert!(matches!(
            (answer, result.process),
            ("yes", NativeProcessTermination::Exit { exit_code: 0 })
                | ("no", NativeProcessTermination::Exit { exit_code: 1 })
        ));
        if (answer == "yes") == allowed {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "quota fault authority did not converge"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore = "requires idle explicit k3d, imported candidate images and the built public CLI"]
fn partial_creation_keeps_quota_until_observed_exact_removal() {
    use spacesuit_core::runtime_control::{
        CreateFreshOperation, CreateFreshRequest, RUNTIME_CONTROLLER_CONTRACT_VERSION,
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerRemoteReceipt,
        RuntimeControllerRemoteRequest, RuntimeControllerRequest,
    };
    let name = Id::new("wp026-quota-partial").unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    let projects = [
        Id::new("wp026-partial-a").unwrap(),
        Id::new("wp026-partial-b").unwrap(),
    ];
    let sessions = ["partial-a", "partial-b"];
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
    let mut restoration: Option<(Deployment, Value, Vec<Value>)> = None;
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
        let ControllerAdminResponse::Projects {
            projects: registered,
        } = administration
            .controller_admin(&ControllerAdminRequest::ListProjects)
            .unwrap()
        else {
            panic!("quota project registration unavailable")
        };
        assert_eq!(registered.len(), 2);
        let original_role = workload_role(&fixture.deployment);
        let mut denied = original_role["rules"].as_array().unwrap().clone();
        let index = denied
            .iter()
            .position(|rule| {
                rule["apiGroups"] == json!([""])
                    && rule["resources"]
                        .as_array()
                        .unwrap()
                        .contains(&json!("configmaps"))
            })
            .unwrap();
        let mut configmaps = denied[index].clone();
        configmaps["resources"] = json!(["configmaps"]);
        configmaps["verbs"]
            .as_array_mut()
            .unwrap()
            .retain(|verb| verb != "create");
        denied[index]["resources"]
            .as_array_mut()
            .unwrap()
            .retain(|resource| resource != "configmaps");
        denied.push(configmaps);
        let denied = json!(denied);
        let mut unreadable = denied.clone();
        let rule = unreadable
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|rule| {
                rule["apiGroups"] == json!(["apps"]) && rule["resources"] == json!(["statefulsets"])
            })
            .unwrap();
        rule["verbs"]
            .as_array_mut()
            .unwrap()
            .retain(|verb| verb != "list");
        restoration = Some((
            fixture.deployment.clone(),
            original_role.clone(),
            vec![denied.clone(), unreadable.clone()],
        ));
        let mut role = replace_role_rules(&fixture.deployment, &original_role, &denied);
        role_permission(&fixture.deployment, "create", "configmaps", false);
        for resource in ["statefulsets.apps", "persistentvolumeclaims", "services"] {
            role_permission(&fixture.deployment, "create", resource, true);
        }
        let namespace = fixture.deployment.workload_namespace.name.as_str();
        let objects = || {
            object_identities(&[
                "get",
                "statefulsets,pods,pvc,services,configmaps",
                "-n",
                namespace,
            ])
        };
        let baseline = objects();
        assert!(
            baseline
                .iter()
                .all(|item| !matches!(item[0].as_str(), "Pod" | "StatefulSet"))
        );
        let baseline_claims = claim_snapshot(&fixture);
        let requests = [
            request(&projects[0], sessions[0], "partial-race-a"),
            request(&projects[1], sessions[1], "partial-race-b"),
        ];
        let barrier = Barrier::new(2);
        let raced = std::thread::scope(|scope| {
            let handles: Vec<_> = requests
                .iter()
                .map(|request| {
                    let administration = Administration::for_runtime(&fixture.runtime).unwrap();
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
                    FreshOutcome::Pending | FreshOutcome::Uncertain
                )
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            admitted.len(),
            1,
            "partial creation must reserve the single running slot atomically"
        );
        let winner = admitted[0];
        let loser = 1 - winner;
        refused(&raced[loser], true);
        let uncertain = settled(&administration, raced[winner].clone());
        assert_eq!(uncertain.outcome, FreshOutcome::Uncertain);
        assert_eq!(uncertain.error_code, Some(ErrorCode::Uncertain));
        assert_eq!(uncertain.retryable, Some(true));
        assert!(uncertain.connection.is_none() && uncertain.profile_id.is_none());
        assert!(
            uncertain
                .diagnostic
                .as_ref()
                .is_some_and(|diagnostic| diagnostic.contains("K8S_PERMISSION_DENIED")
                    && diagnostic.len() <= 512)
        );
        let partial = objects();
        let created: Vec<_> = partial
            .iter()
            .filter(|item| !baseline.contains(item))
            .collect();
        assert_eq!(created.len(), 3);
        for kind in ["StatefulSet", "PersistentVolumeClaim", "Service"] {
            assert_eq!(created.iter().filter(|item| item[0] == kind).count(), 1);
        }
        let mut partial_claims = claim_snapshot(&fixture);
        assert_eq!(partial_claims.len(), baseline_claims.len() + 1);
        // Provisioning can assign a volume after the denied creation settles.
        // Freeze the durable binding only after that ordinary transition, while
        // preserving every original claim and any already assigned volume.
        let binding_deadline = Instant::now() + Duration::from_secs(90);
        while partial_claims.iter().any(|claim| {
            claim["volume"]
                .as_str()
                .is_none_or(|volume| volume.is_empty())
        }) {
            assert!(
                Instant::now() < binding_deadline,
                "partial PVC volume assignment did not settle"
            );
            std::thread::sleep(Duration::from_millis(250));
            let observed = claim_snapshot(&fixture);
            assert_eq!(observed.len(), partial_claims.len());
            for (current, previous) in observed.iter().zip(&partial_claims) {
                for key in ["namespace", "name", "uid"] {
                    assert_eq!(current[key], previous[key]);
                }
                if !previous["volume"].is_null() {
                    assert_eq!(current["volume"], previous["volume"]);
                }
            }
            partial_claims = observed;
        }
        let workloads = kubectl(&["get", "statefulsets", "-n", namespace]);
        assert_eq!(workloads["items"].as_array().unwrap().len(), 1);
        assert_eq!(workloads["items"][0]["spec"]["replicas"], 0);
        let expected_environment = derive_environment_id(
            projects[winner].as_str(),
            &EnvironmentInstanceId::new(sessions[winner]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            uncertain.environment_id.as_ref().unwrap().as_str(),
            expected_environment
        );
        let capability = registered
            .iter()
            .find(|item| item.project_id == projects[winner])
            .unwrap();
        let admitted_request = CreateFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation: CreateFreshOperation::CreateFreshEnvironment,
            runtime_id: fixture.deployment.runtime_id.clone(),
            project_id: projects[winner].clone(),
            template_id: capability.template_id.clone(),
            template_revision: capability.template_revision.clone(),
            idempotency_key: uncertain.creation_idempotency_key.clone(),
            session_name: None,
            source_ref: None,
        };
        // Kubernetes resources carry the physical ensure-workspace effect key,
        // while the unfinished reservation and Delete carry its public launch key.
        let (_, effect_key) = spacesuit_core::backend::effect_identity(
            &spacesuit_core::backend::launch_operation_id(&admitted_request).unwrap(),
            "ensure-workspace",
        )
        .unwrap();
        for item in &created {
            let object = kubectl(&["get", &item[0], &item[1], "-n", namespace]);
            assert_eq!(object["metadata"]["uid"], item[2]);
            let annotations = &object["metadata"]["annotations"];
            assert_eq!(
                annotations["spacesuit.dev/runtime-id"],
                fixture.deployment.runtime_id.as_str()
            );
            assert_eq!(
                annotations["spacesuit.dev/namespace-uid"],
                fixture.deployment.workload_namespace.uid.as_str()
            );
            let owner: Value = serde_json::from_str(
                annotations["spacesuit.dev/resource-owner"]
                    .as_str()
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(owner["projectId"], projects[winner].as_str());
            assert_eq!(owner["environmentId"], expected_environment);
            assert_eq!(owner["creationIdempotencyKey"], effect_key.as_str());
        }
        let retained = || {
            assert_eq!(objects(), partial);
            assert_eq!(claim_snapshot(&fixture), partial_claims);
            assert_eq!(receipt(&administration, &requests[winner]), uncertain);
            assert_eq!(receipt(&administration, &requests[loser]), raced[loser]);
            let ControllerAdminResponse::Inventory {
                environments,
                unfinished_environment,
                ..
            } = administration
                .controller_admin(&ControllerAdminRequest::Inventory)
                .unwrap()
            else {
                panic!("partial quota inventory unavailable")
            };
            assert!(environments.is_empty());
            let unfinished = unfinished_environment.expect("partial creation lost its reservation");
            assert_eq!(unfinished.launch, uncertain);
            assert_eq!(unfinished.environment_instance.as_str(), sessions[winner]);
            unfinished.removal
        };
        assert!(retained().is_none());
        let system = fixture.deployment.system_namespace.name.as_str();
        let before = object_identities(&["get", "pods", "-n", system]);
        assert_eq!(before.len(), 1);
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        administration.ensure_controller().unwrap();
        let after = object_identities(&["get", "pods", "-n", system]);
        assert_eq!(after.len(), 1);
        assert_ne!(before[0][2], after[0][2]);
        assert!(retained().is_none());
        refused(
            &receipt(
                &administration,
                &request(&projects[loser], "after-reopen", "partial-reopen-refused"),
            ),
            true,
        );

        role = replace_role_rules(&fixture.deployment, &role, &unreadable);
        role_permission(&fixture.deployment, "list", "statefulsets.apps", false);
        let removal = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
            operation: RuntimeControllerOperation::DeleteEnvironment,
            runtime_id: fixture.deployment.runtime_id.clone(),
            project_id: Some(projects[winner].clone()),
            environment_id: uncertain.environment_id.clone().unwrap(),
            profile_generation: None,
            expected_environment_generation: None,
            creation_idempotency_key: Some(uncertain.creation_idempotency_key.clone()),
            idempotency_key: Id::new("partial-observation-refused").unwrap(),
            retain_state: Some(false),
        };
        removal.validate().unwrap();
        let response = administration
            .controller_request(&RuntimeControllerControlRequest::Runtime {
                request: Box::new(RuntimeControllerRemoteRequest::Retained(removal.clone())),
            })
            .unwrap();
        let RuntimeControllerControlResponse::Runtime { receipt: deletion } = response else {
            panic!("unobservable deletion returned no semantic receipt")
        };
        let RuntimeControllerRemoteReceipt::Retained(deletion) = *deletion else {
            panic!("unobservable deletion returned a launch receipt")
        };
        deletion.validate_for_request(&removal).unwrap();
        assert_eq!(deletion.outcome, RuntimeControllerOutcome::Failed);
        assert_eq!(deletion.error_code, Some(ErrorCode::Runtime));
        assert_eq!(retained(), Some(removal));
        refused(
            &receipt(
                &administration,
                &request(
                    &projects[loser],
                    "unobservable",
                    "partial-unobservable-refused",
                ),
            ),
            true,
        );
        role = replace_role_rules(&fixture.deployment, &role, &original_role["rules"]);
        assert_eq!(role["rules"], original_role["rules"]);
        role_permission(&fixture.deployment, "create", "configmaps", true);
        role_permission(&fixture.deployment, "list", "statefulsets.apps", true);
        lifecycle(&projects[winner], sessions[winner], true);
        assert_eq!(
            objects(),
            baseline,
            "exact removal left partial resources or changed unrelated objects"
        );
        assert_eq!(claim_snapshot(&fixture), baseline_claims);
        state(&fixture, &administration, 0, 0);
        let recovered = settled(
            &administration,
            receipt(
                &administration,
                &request(&projects[loser], sessions[loser], "partial-after-removal"),
            ),
        );
        assert_eq!(recovered.outcome, FreshOutcome::Created);
        state(&fixture, &administration, 1, 1);
        assert_eq!(
            command(
                &setting("SPACESUIT_K8S_TEST_CLI"),
                &[
                    "exec",
                    "--registered-project",
                    projects[loser].as_str(),
                    "--session",
                    sessions[loser],
                    "--",
                    "/bin/sh",
                    "-c",
                    "printf 'quota-recovered\\n' > /workspace/quota-recovered && sync && cat /workspace/quota-recovered",
                ],
                true
            ),
            b"quota-recovered\n"
        );
        eprintln!(
            "K20 partial quota: one raced reservation; exact uncertain replay and partial resources survived reopen/failed observation; public exact removal released admission and subsequent useful durable work passed"
        );
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some((deployment, original, injected)) = restoration {
            let current = workload_role(&deployment);
            assert_eq!(current["metadata"]["uid"], original["metadata"]["uid"]);
            if current["rules"] != original["rules"] {
                assert!(
                    injected.contains(&current["rules"]),
                    "refuse to overwrite unowned Role changes"
                );
                let restored = replace_role_rules(&deployment, &current, &original["rules"]);
                assert_eq!(restored["rules"], original["rules"]);
            }
            role_permission(&deployment, "create", "configmaps", true);
            role_permission(&deployment, "list", "statefulsets.apps", true);
        }
    }));
    // A failed restore leaves the exact fixture visible for recovery; do not
    // erase its policy or ownership evidence through an unconditional uninstall.
    restored.expect("partial quota Role restoration failed; owned fixture retained");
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
    removed.expect("partial quota owned runtime removal failed");
    result.expect("partial quota assertions failed; owned runtime was removed");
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
                "--wait-ready",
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
            "--wait-ready",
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
