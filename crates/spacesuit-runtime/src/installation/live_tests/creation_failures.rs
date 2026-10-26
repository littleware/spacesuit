//! TC-ACC-BACKEND-KUBERNETES-002 / K18: successive installed creation failures.
//! Filesystem and network boundaries use their existing dedicated cases.
use super::*;
use crate::KubernetesControllerAdministration as Administration;
use serde_json::{Value, json};
use spacesuit_core::{
    backend::{effect_identity, launch_operation_id},
    runtime_control::{
        CreateFreshOperation, CreateFreshRequest, FreshOutcome, FreshReceipt,
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerErrorCode,
    },
};
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;
use std::{cell::Cell, time::Instant};

fn configuration(fixture: &InstalledFixture, project: &Id) -> Value {
    json!({
        "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
        "workspace":{"mode":"local-only"},
        "container":{"engine":{"host":"deny","private":{"enabled":false}}},
        "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}}
    })
}

fn register(fixture: &InstalledFixture, root: &Path, value: Value, image: Option<&str>) {
    let document =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
    let (prepared, administration) =
        crate::native_kubernetes::prepare_project_with_image_resolver::<Box<dyn std::error::Error>>(
            root, document, &fixture.runtime, false,
            |reference, _architecture| ImagePin::new(image.unwrap_or(reference)).map_err(Into::into),
        ).unwrap();
    let project = Id::new(prepared.configuration.project_id()).unwrap();
    crate::native_kubernetes::publish_sources(&administration, &prepared, false).unwrap();
    assert!(matches!(
        administration
            .controller_admin(&ControllerAdminRequest::RegisterProject {
                project: Box::new(prepared),
            })
            .unwrap(),
        ControllerAdminResponse::ProjectRegistered { .. }
    ));
    fixture
        .store
        .write_project_runtime(&fixture.runtime.bind_project(project))
        .unwrap();
}

fn kube_write(arguments: &[&str], value: &Value) -> Value {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", &context];
    args.extend_from_slice(arguments);
    let bytes = command_with_input(
        "kubectl",
        &args,
        true,
        zeroize::Zeroizing::new(serde_json::to_vec(value).unwrap()),
    );
    serde_json::from_slice(&bytes).unwrap()
}

fn remove_fixture_object(resource: &str, object: &Value) {
    let namespace = object["metadata"]["namespace"].as_str().unwrap();
    let name = object["metadata"]["name"].as_str().unwrap();
    let path = format!("/api/v1/namespaces/{namespace}/{resource}/{name}");
    kube_write(
        &["delete", "--raw", &path, "-f", "-"],
        &json!({
            "apiVersion":"v1", "kind":"DeleteOptions",
            "preconditions":{"uid":object["metadata"]["uid"]}
        }),
    );
    assert!(
        kubectl(&["get", resource, "-n", namespace])["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["metadata"]["uid"] != object["metadata"]["uid"])
    );
}

fn cleanup_attempt(label: &str, action: impl FnOnce()) -> bool {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(action));
    if result.is_err() {
        eprintln!("K18 cleanup failed: {label}; ownership records retained");
    }
    result.is_ok()
}

fn assert_owned_cell() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/wp026-local-qualification/cell-ownership.json");
    let owned: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(owned["cluster"], setting("SPACESUIT_K8S_TEST_CLUSTER"));
    assert_eq!(
        owned["dockerContext"],
        setting("SPACESUIT_K8S_DOCKER_CONTEXT")
    );
    assert!(!owned["owner"].as_str().unwrap().is_empty());
    let nodes = node_observations(&[]);
    let nodes = nodes["items"].as_array().unwrap();
    assert_eq!(nodes.len(), 3);
    assert_eq!(owned["nodeIdentities"].as_array().unwrap().len(), 3);
    assert_eq!(owned["nodes"].as_array().unwrap().len(), 3);
    for node in nodes {
        let expected = owned["nodeIdentities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["name"] == node["metadata"]["name"])
            .unwrap();
        assert_eq!(node["metadata"]["uid"], expected["uid"]);
    }
    for node in owned["nodes"].as_array().unwrap() {
        assert!(
            !owned["originalContainerIds"]
                .as_array()
                .unwrap()
                .contains(&node["id"])
        );
        let actual: Value = serde_json::from_slice(&command("docker", &[
            "--context", owned["dockerContext"].as_str().unwrap(), "inspect",
            node["id"].as_str().unwrap(), "--format",
            r#"[{{json .Id}},{{json .Name}},{{json (index .Config.Labels "spacesuit.wp026.owner")}},{{json (index .Config.Labels "k3d.cluster")}}]"#,
        ], true)).unwrap();
        assert_eq!(
            actual,
            json!([node["id"], node["name"], owned["owner"], owned["cluster"]])
        );
    }
}

fn provisioner_pods(original: &Value) -> Vec<Value> {
    assert_eq!(
        original["spec"]["selector"]["matchLabels"],
        json!({"app":"local-path-provisioner"})
    );
    let observed = kubectl(&[
        "get",
        "pods",
        "-n",
        "kube-system",
        "-l",
        "app=local-path-provisioner",
    ]);
    let pods = observed["items"].as_array().unwrap();
    for pod in pods {
        let owner = pod["metadata"]["ownerReferences"]
            .as_array()
            .unwrap()
            .iter()
            .find(|owner| owner["controller"] == true && owner["kind"] == "ReplicaSet")
            .unwrap();
        let set = kubectl(&[
            "get",
            "replicaset",
            owner["name"].as_str().unwrap(),
            "-n",
            "kube-system",
        ]);
        assert_eq!(set["metadata"]["uid"], owner["uid"]);
        assert!(
            set["metadata"]["ownerReferences"]
                .as_array()
                .unwrap()
                .iter()
                .any(|owner| owner["controller"] == true
                    && owner["uid"] == original["metadata"]["uid"])
        );
    }
    pods.clone()
}

fn provisioner_scale(original: &Value, replicas: u64) {
    assert_owned_cell();
    let read = || {
        kubectl(&[
            "get",
            "deployment",
            "local-path-provisioner",
            "-n",
            "kube-system",
        ])
    };
    let current = read();
    assert_eq!(current["metadata"]["uid"], original["metadata"]["uid"]);
    let mut stopped = original["spec"].clone();
    stopped["replicas"] = json!(0);
    assert!(current["spec"] == original["spec"] || current["spec"] == stopped);
    let mut desired = original["spec"].clone();
    desired["replicas"] = json!(replicas);
    let prior_pods = provisioner_pods(original);
    if current["spec"] != desired {
        let patch = json!([
            {"op":"test","path":"/metadata/uid","value":current["metadata"]["uid"]},
            {"op":"test","path":"/metadata/resourceVersion","value":current["metadata"]["resourceVersion"]},
            {"op":"test","path":"/spec","value":current["spec"]},
            {"op":"replace","path":"/spec/replicas","value":replicas}
        ]).to_string();
        kubectl(&[
            "patch",
            "deployment",
            "local-path-provisioner",
            "-n",
            "kube-system",
            "--type=json",
            "-p",
            &patch,
        ]);
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let current = read();
        assert_eq!(current["metadata"]["uid"], original["metadata"]["uid"]);
        assert_eq!(current["spec"], desired);
        let pods = provisioner_pods(original);
        let observed = current["status"]["observedGeneration"]
            .as_u64()
            .unwrap_or(0)
            >= current["metadata"]["generation"].as_u64().unwrap();
        if observed
            && pods.len() == replicas as usize
            && pods.iter().all(|pod| {
                pod["status"]["conditions"]
                    .as_array()
                    .is_some_and(|conditions| {
                        conditions
                            .iter()
                            .any(|item| item["type"] == "Ready" && item["status"] == "True")
                    })
            })
        {
            if replicas == 0 {
                for pod in &prior_pods {
                    assert!(
                        kubectl(&[
                            "get",
                            "pod",
                            pod["metadata"]["name"].as_str().unwrap(),
                            "-n",
                            "kube-system",
                            "--ignore-not-found"
                        ])
                        .is_null(),
                        "original provisioner Pod remains"
                    );
                }
            }
            break;
        }
        assert!(
            Instant::now() < deadline,
            "provisioner scale did not converge"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn pending_claims(fixture: &InstalledFixture, receipt: &FreshReceipt) -> Vec<Value> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut pending = Vec::new();
        for object in workload_objects(fixture) {
            let Some(owner) =
                object["metadata"]["annotations"]["spacesuit.dev/resource-owner"].as_str()
            else {
                continue;
            };
            let owner: Value = serde_json::from_str(owner).unwrap();
            if owner["environmentId"] != receipt.environment_id.as_ref().unwrap().as_str() {
                continue;
            }
            assert_eq!(owner["projectId"], receipt.project_id.as_str());
            if object["kind"] == "PersistentVolumeClaim" {
                assert_eq!(object["status"]["phase"], "Pending");
                assert!(
                    object["spec"]["volumeName"]
                        .as_str()
                        .is_none_or(str::is_empty)
                );
                pending.push(json!([
                    object["metadata"]["name"],
                    object["metadata"]["uid"]
                ]));
            } else if object["kind"] == "Pod" {
                assert_ne!(object["status"]["phase"], "Running");
                assert!(
                    object["status"]["containerStatuses"]
                        .as_array()
                        .is_none_or(|statuses| statuses
                            .iter()
                            .all(|status| status["state"].get("running").is_none()))
                );
            }
        }
        if !pending.is_empty() {
            pending.sort_by_key(Value::to_string);
            return pending;
        }
        assert!(
            Instant::now() < deadline,
            "original creation did not create an unbound claim"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn restore_faults(
    quota_object: &mut Option<Value>,
    cordoned: &mut Vec<Value>,
    remote: &git_remote::GitRemote,
    git_rejected: &mut bool,
    provisioner: &mut Option<Value>,
) -> bool {
    let mut restored = true;
    if let Some(original) = provisioner.as_ref() {
        if cleanup_attempt("owned provisioner replicas", || {
            provisioner_scale(original, original["spec"]["replicas"].as_u64().unwrap())
        }) {
            *provisioner = None;
        } else {
            restored = false;
        }
    }
    if let Some(object) = quota_object.as_ref() {
        if cleanup_attempt("ResourceQuota", || {
            remove_fixture_object("resourcequotas", object)
        }) {
            *quota_object = None;
        } else {
            restored = false;
        }
    }
    for index in (0..cordoned.len()).rev() {
        if cleanup_attempt("node scheduling", || {
            model::controller_loss::worker::schedulable_until(
                &cordoned[index],
                false,
                Some(Instant::now() + Duration::from_secs(15)),
                None,
            );
        }) {
            cordoned.remove(index);
        } else {
            restored = false;
        }
    }
    if *git_rejected {
        if cleanup_attempt("synthetic Git authorization", || {
            remote.allow_authentication(true)
        }) {
            *git_rejected = false;
        } else {
            restored = false;
        }
    }
    restored
}

fn quota(
    fixture: &InstalledFixture,
    resource: &str,
    maximum: usize,
    quota_object: &mut Option<Value>,
) {
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let maximum = maximum.to_string();
    *quota_object = Some(kube_write(
        &["create", "-f", "-", "-o", "json"],
        &json!({
            "apiVersion":"v1", "kind":"ResourceQuota",
            "metadata":{"name":"creation-boundary", "namespace":namespace},
            "spec":{"hard":{resource:maximum}}
        }),
    ));
    let object = quota_object.as_ref().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let observed = kubectl(&["get", "resourcequota", "creation-boundary", "-n", namespace]);
        assert_eq!(observed["metadata"]["uid"], object["metadata"]["uid"]);
        if observed["status"]["hard"][resource].as_str() == Some(maximum.as_str()) {
            break;
        }
        assert!(Instant::now() < deadline, "creation quota did not converge");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn lifecycle(project: &Id, session: &str, operation: &str) {
    let mut args = vec![
        operation,
        "--project",
        project.as_str(),
        "--session",
        session,
        "--format",
        "json",
    ];
    if operation == "remove" {
        args.push("--yes");
    }
    command(&setting("SPACESUIT_K8S_TEST_CLI"), &args, true);
}

fn keeper_bytes(project: &Id, initialize: bool) {
    let script = if initialize {
        "set -eu; printf retained-workspace > /workspace/k18-retained; printf retained-codex > /home/developer/.codex/k18-retained; sync"
    } else {
        "set -eu; test \"$(cat /workspace/k18-retained)\" = retained-workspace; test \"$(cat /home/developer/.codex/k18-retained)\" = retained-codex"
    };
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "exec",
            "--registered-project",
            project.as_str(),
            "--",
            "/bin/sh",
            "-c",
            script,
        ],
        true,
    );
}

fn workload_objects(fixture: &InstalledFixture) -> Vec<Value> {
    // Capture only fields used below. Full Pod templates and mounted inputs
    // exceed the fixture's 64-KiB retained-output limit.
    let output = command(
        "kubectl",
        &[
            "--context",
            &setting("SPACESUIT_K8S_TEST_CONTEXT"),
            "get",
            "statefulsets,pods,pvc,configmaps,secrets,services,networkpolicies",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
            "-o",
            r#"jsonpath={range .items[*]}{"[\""}{.kind}{"\",\""}{.metadata.name}{"\",\""}{.metadata.uid}{"\",["}{.metadata.annotations}{"],["}{.spec.hostUsers}{"],["}{.spec.automountServiceAccountToken}{"],["}{.spec.hostNetwork}{"],["}{.spec.hostPID}{"],["}{.spec.hostIPC}{"],\""}{.spec.volumeName}{"\",\""}{.status.phase}{"\",["}{.status.containerStatuses}{"]]\n"}{end}"#,
        ],
        true,
    );
    output
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            let [
                kind,
                name,
                uid,
                annotations,
                host_users,
                automount,
                host_network,
                host_pid,
                host_ipc,
                volume_name,
                phase,
                statuses,
            ]: [Value; 12] = serde_json::from_slice(line).unwrap();
            json!({
                "kind":kind,
                "metadata":{"name":name,"uid":uid,"annotations":annotations[0]},
                "spec":{
                    "hostUsers":host_users[0],"automountServiceAccountToken":automount[0],
                    "hostNetwork":host_network[0],"hostPID":host_pid[0],"hostIPC":host_ipc[0],
                    "volumeName":volume_name
                },
                "status":{"phase":phase,"containerStatuses":statuses[0]}
            })
        })
        .collect()
}

fn missing_authentication(fixture: &InstalledFixture, root: &Path, project: &Id) {
    let mut value = configuration(fixture, project);
    value["network"]["mode"] = json!("default-deny");
    let configuration =
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .unwrap()
            .with_kubernetes_backend(&fixture.deployment.backend_configuration().unwrap())
            .unwrap();
    let sources = fixture
        .client
        .prepare_source_bindings(&fixture.deployment, &[])
        .unwrap();
    let discovery = fixture
        .client
        .discover_runtime(&fixture.deployment)
        .unwrap();
    let binding = discovery
        .plan_binding(&fixture.deployment, &sources)
        .unwrap();
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    let before = workload_objects(fixture);
    let image_called = Cell::new(false);
    let controller_called = Cell::new(false);
    let result = crate::preparation::prepare_project::<_, (), Box<dyn std::error::Error>>(
        root,
        configuration,
        &fixture.runtime,
        &mut provider,
        Some(&binding),
        |_| {
            image_called.set(true);
            panic!("K17 invoked image preparation");
        },
        || {
            controller_called.set(true);
            panic!("K17 invoked Controller connection");
        },
    );
    let error = match result {
        Err(error) => error,
        Ok(_) => panic!("K17 accepted missing authentication"),
    };
    assert_eq!(
        error.to_string(),
        "OPS_INVALID_REQUEST: strong network registration is missing its captured Codex endpoint"
    );
    assert!(!image_called.get() && !controller_called.get());
    assert_eq!(workload_objects(fixture), before);
    assert!(
        fixture
            .store
            .read_project_runtime(project)
            .unwrap()
            .is_none()
    );
    eprintln!(
        "K17: actual Kubernetes preparation rejected missing captured authentication before image or Controller callbacks"
    );
}

fn failed_creation(
    fixture: &InstalledFixture,
    administration: &Administration,
    request: &ControllerAdminRequest<spacesuit_provider_kubernetes::KubernetesResourceSet>,
    initial: FreshReceipt,
    expected: &[&str],
) -> FreshReceipt {
    let settled = quota::settled(administration, initial.clone());
    assert!(
        matches!(
            settled.outcome,
            FreshOutcome::Failed | FreshOutcome::Uncertain
        ),
        "creation boundary unexpectedly became {:?}",
        settled.outcome
    );
    let diagnostic = settled
        .diagnostic
        .as_deref()
        .expect("creation failure lost its phase");
    for expected in expected {
        assert!(
            diagnostic.contains(expected),
            "missing {expected}: {diagnostic}"
        );
    }
    assert_eq!(settled.operation_id, initial.operation_id);
    assert_eq!(settled.environment_id, initial.environment_id);
    assert_eq!(
        settled.creation_idempotency_key,
        initial.creation_idempotency_key
    );
    assert!(settled.connection.is_none() && settled.profile_id.is_none());
    // Querying and replay retain the same receipt and journal identity. The
    // existing interrupted-creation case separately exercises a lost response.
    assert_eq!(quota::receipt(administration, request), settled);
    let ControllerAdminResponse::Inventory {
        environments,
        unfinished_environment,
        ..
    } = administration
        .controller_admin(&ControllerAdminRequest::Inventory)
        .unwrap()
    else {
        panic!("creation inventory unavailable")
    };
    assert!(
        environments
            .iter()
            .all(|item| Some(&item.environment.environment_id) != settled.environment_id.as_ref())
    );
    let unfinished = unfinished_environment.expect("creation journal vanished before cleanup");
    assert_eq!(unfinished.launch, settled);
    let environment = settled.environment_id.as_ref().unwrap();
    let ControllerAdminResponse::Projects { projects } = administration
        .controller_admin(&ControllerAdminRequest::ListProjects)
        .unwrap()
    else {
        panic!("creation project capability unavailable")
    };
    let capability = projects
        .iter()
        .find(|item| item.project_id == settled.project_id)
        .unwrap();
    let admitted = CreateFreshRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.into(),
        operation: CreateFreshOperation::CreateFreshEnvironment,
        runtime_id: fixture.deployment.runtime_id.clone(),
        project_id: settled.project_id.clone(),
        template_id: capability.template_id.clone(),
        template_revision: capability.template_revision.clone(),
        idempotency_key: settled.creation_idempotency_key.clone(),
        session_name: None,
        source_ref: None,
    };
    let owner_key = effect_identity(&launch_operation_id(&admitted).unwrap(), "ensure-workspace")
        .unwrap()
        .1;
    let mut owned = 0;
    for object in workload_objects(fixture) {
        let Some(raw) = object["metadata"]["annotations"]["spacesuit.dev/resource-owner"].as_str()
        else {
            continue;
        };
        let owner: Value = serde_json::from_str(raw).unwrap();
        if owner["environmentId"] != environment.as_str() {
            continue;
        }
        owned += 1;
        assert_eq!(owner["projectId"], settled.project_id.as_str());
        assert_eq!(owner["creationIdempotencyKey"], owner_key.as_str());
        if object["kind"] == "Pod" {
            assert_eq!(object["spec"]["hostUsers"], false);
            assert_eq!(object["spec"]["automountServiceAccountToken"], false);
            for flag in ["hostNetwork", "hostPID", "hostIPC"] {
                assert_ne!(object["spec"][flag], true);
            }
        }
    }
    assert!(
        owned > 0,
        "creation fault did not reach the installed resource boundary"
    );
    settled
}

#[expect(
    clippy::too_many_arguments,
    reason = "The arguments identify distinct fixture ownership and recovery boundaries."
)]
fn preserve_and_remove(
    fixture: &InstalledFixture,
    administration: &Administration,
    project: &Id,
    session: &str,
    failed: &FreshReceipt,
    keeper_claims: &[Value],
    foreign: &Value,
    recovery: &Id,
) {
    let refused = quota::settled(
        administration,
        quota::receipt(
            administration,
            &quota::request(project, "quota-probe", &format!("{session}-quota")),
        ),
    );
    assert_eq!(refused.outcome, FreshOutcome::Failed);
    // The single pending creation rejects a competing session before quota
    // admission. The explicit total/running limit is covered by K20.
    assert_eq!(
        refused.error_code,
        Some(RuntimeControllerErrorCode::Conflict)
    );
    assert!(refused.operation_id.is_none() && refused.environment_id.is_none());
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let before = workload_objects(fixture);
    lifecycle(project, session, "remove");
    let after = workload_objects(fixture);
    for object in &before {
        if let Some(raw) =
            object["metadata"]["annotations"]["spacesuit.dev/resource-owner"].as_str()
        {
            let owner: Value = serde_json::from_str(raw).unwrap();
            if owner["environmentId"] == failed.environment_id.as_ref().unwrap().as_str() {
                assert!(
                    after
                        .iter()
                        .all(|current| current["metadata"]["uid"] != object["metadata"]["uid"])
                );
            }
        }
    }
    assert_eq!(
        kubectl(&[
            "get",
            "configmap",
            "foreign-creation-check",
            "-n",
            namespace
        ]),
        *foreign
    );
    assert_eq!(claims(&fixture.deployment), keeper_claims);
    assert!(after.iter().all(|item| item["kind"] != "Pod"));
    // A real useful-work launch proves the released reservation is reusable.
    let current = quota::settled(
        administration,
        quota::receipt(
            administration,
            &quota::request(recovery, "default", &format!("{session}-after")),
        ),
    );
    assert_eq!(current.outcome, FreshOutcome::Created);
    assert_eq!(
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "exec",
                "--registered-project",
                recovery.as_str(),
                "--",
                "/bin/sh",
                "-c",
                "set -eu; printf recovered > /workspace/k18-recovery; test \"$(cat /workspace/k18-recovery)\" = recovered; test \"$((19 + 23))\" -eq 42; printf '42\\n'",
            ],
            true
        ),
        b"42\n"
    );
    lifecycle(recovery, "default", "remove");
    assert_eq!(claims(&fixture.deployment), keeper_claims);
}

fn clone_authentication_refused(
    fixture: &InstalledFixture,
    failed: &FreshReceipt,
    remote: &git_remote::GitRemote,
) {
    remote.assert_authentication_refused();
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let pods = kubectl(&["get", "pods", "-n", namespace]);
    let pods = pods["items"].as_array().unwrap();
    assert_eq!(pods.len(), 1);
    let pod = &pods[0];
    let owner: Value = serde_json::from_str(
        pod["metadata"]["annotations"]["spacesuit.dev/resource-owner"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        owner["environmentId"],
        failed.environment_id.as_ref().unwrap().as_str()
    );
    let name = pod["metadata"]["name"].as_str().unwrap();
    command(
        "kubectl",
        &[
            "--context",
            &setting("SPACESUIT_K8S_TEST_CONTEXT"),
            "exec",
            "-n",
            namespace,
            name,
            "--container",
            "environment",
            "--",
            "/bin/sh",
            "-c",
            "set -eu; test ! -e /workspace/tracked; ! git -C /workspace rev-parse --verify HEAD >/dev/null 2>&1",
            "verify-private-clone",
        ],
        true,
    );
    assert_eq!(
        kubectl(&["get", "pod", name, "-n", namespace])["metadata"]["uid"],
        pod["metadata"]["uid"]
    );
}

#[test]
#[ignore = "requires idle explicit k3d, imported candidate images, synthetic Git source and the public CLI"]
fn installed_creation_failures_keep_original_ownership_and_release_after_absence() {
    let boundaries = [
        "pull",
        "claim",
        "provisioning",
        "scheduling",
        "shared-setup",
        "private-clone",
    ];
    let selected =
        std::env::var("SPACESUIT_K18_BOUNDARIES").unwrap_or_else(|_| boundaries.join(","));
    let selected: Vec<_> = selected.split(',').collect();
    assert!(!selected.is_empty() && selected.iter().all(|value| boundaries.contains(value)));
    let _ = setting("SPACESUIT_K8S_GIT_IMAGE");
    let pull_image = selected
        .contains(&"pull")
        .then(|| setting("SPACESUIT_K8S_PULL_FAILURE_IMAGE"));
    let shared_setup_image = selected
        .contains(&"shared-setup")
        .then(|| setting("SPACESUIT_K8S_SHARED_SETUP_FAILURE_IMAGE"));
    let fixture = installed_fixture_with_quota(
        "wp026-creation-failures",
        false,
        Some(RuntimeControllerQuota {
            max_environments: 2,
            max_running_environments: 1,
        }),
    );
    let administration = Administration::for_runtime(&fixture.runtime).unwrap();
    let mut remote = git_remote::GitRemote::start();
    let keeper = Id::new("wp026-k18-keeper").unwrap();
    let project = Id::new("wp026-k18-failure").unwrap();
    let recovery = Id::new("wp026-k18-recovery").unwrap();
    let namespace = fixture.deployment.workload_namespace.name.as_str();
    let mut quota_object: Option<Value> = None;
    let mut cordoned: Vec<Value> = Vec::new();
    let mut git_rejected = false;
    let mut provisioner = None;
    let mut foreign: Option<Value> = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        missing_authentication(&fixture, &remote.root, &project);
        register(
            &fixture,
            &remote.root,
            configuration(&fixture, &recovery),
            None,
        );
        let mut keeper_configuration = configuration(&fixture, &keeper);
        keeper_configuration["storage"] = json!({"workspace":"volume","codex_home":"volume"});
        register(&fixture, &remote.root, keeper_configuration, None);
        assert_eq!(
            quota::settled(
                &administration,
                quota::receipt(
                    &administration,
                    &quota::request(&keeper, "default", "k18-keeper")
                )
            )
            .outcome,
            FreshOutcome::Created
        );
        keeper_bytes(&keeper, true);
        lifecycle(&keeper, "default", "stop");
        let keeper_claims = claims(&fixture.deployment);
        foreign = Some(kube_write(
            &["create", "-f", "-", "-o", "json"],
            &json!({
                "apiVersion":"v1", "kind":"ConfigMap",
                "metadata":{"name":"foreign-creation-check", "namespace":namespace},
                "data":{"kept":"foreign original"}
            }),
        ));
        for boundary in selected {
            let mut value = configuration(&fixture, &project);
            if boundary == "private-clone" {
                value["workspace"] = json!({"mode":"remote", "repository":{"url":remote.url(),
                    "ref":format!("commit:{}", remote.commit)}});
                value["authentication"] = json!({"hosts":{remote.host:{
                    "private_key_file":remote.root.join("identity"),
                    "known_hosts_file":remote.root.join("known_hosts")
                }}});
            }
            register(
                &fixture,
                &remote.root,
                value,
                match boundary {
                    "pull" => pull_image.as_deref(),
                    "shared-setup" => shared_setup_image.as_deref(),
                    _ => None,
                },
            );
            let request = quota::request(&project, boundary, &format!("k18-{boundary}"));
            if boundary == "claim" {
                let count = kubectl(&["get", "pvc", "-n", namespace])["items"]
                    .as_array()
                    .unwrap()
                    .len();
                quota(
                    &fixture,
                    "count/persistentvolumeclaims",
                    count,
                    &mut quota_object,
                );
            } else if boundary == "scheduling" {
                quota(&fixture, "count/pods", 0, &mut quota_object);
            } else if boundary == "provisioning" {
                assert_owned_cell();
                let original = kubectl(&[
                    "get",
                    "deployment",
                    "local-path-provisioner",
                    "-n",
                    "kube-system",
                ]);
                assert!(original["spec"]["replicas"].as_u64().unwrap() > 0);
                provisioner = Some(original);
                provisioner_scale(provisioner.as_ref().unwrap(), 0);
            } else if boundary == "private-clone" {
                remote.allow_authentication(false);
                git_rejected = true;
            }
            let initial = quota::receipt(&administration, &request);
            let unbound = (boundary == "provisioning").then(|| pending_claims(&fixture, &initial));
            if boundary == "scheduling" {
                let deadline = Instant::now() + Duration::from_secs(90);
                loop {
                    let pending_claims = kubectl(&["get", "pvc", "-n", namespace]);
                    let pending_claims = pending_claims["items"].as_array().unwrap();
                    if pending_claims.len()
                        > keeper_claims
                            .iter()
                            .filter(|claim| claim["namespace"] == namespace)
                            .count()
                        && pending_claims
                            .iter()
                            .all(|claim| claim["status"]["phase"] == "Bound")
                    {
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "scheduling fault could not pass provisioning"
                    );
                    std::thread::sleep(Duration::from_millis(250));
                }
                let nodes = node_observations(&[]);
                let nodes = nodes["items"].as_array().unwrap();
                assert_eq!(nodes.len(), 3);
                let prefix = format!("k3d-{}-", setting("SPACESUIT_K8S_TEST_CLUSTER"));
                for node in nodes {
                    assert!(
                        node["metadata"]["name"]
                            .as_str()
                            .unwrap()
                            .starts_with(&prefix)
                    );
                    model::controller_loss::worker::schedulable_until(
                        node,
                        true,
                        Some(Instant::now() + Duration::from_secs(15)),
                        Some(&mut cordoned),
                    );
                }
                remove_fixture_object("resourcequotas", quota_object.as_ref().unwrap());
                quota_object = None;
            }
            let expected: &[&str] = match boundary {
                "pull" => &["K8S_IMAGE_UNAVAILABLE", "workload image pull failed"],
                "claim" => &["K8S_PERMISSION_DENIED", "create exact environment object"],
                "provisioning" => &["K8S_STORAGE_UNAVAILABLE"],
                "scheduling" => &[
                    "K8S_SCHEDULING_BLOCKED",
                    "environment Pod did not become available",
                ],
                "shared-setup" => &[
                    "start-ssh",
                    "K8S_ADMISSION_FAILED",
                    "current environment SSH identity is not ready",
                ],
                "private-clone" => &[
                    "WSP_REF_NOT_FOUND",
                    "workspace differs from its recorded acquisition",
                ],
                _ => unreachable!(),
            };
            let failed = failed_creation(&fixture, &administration, &request, initial, expected);
            if let Some(unbound) = unbound {
                assert_eq!(pending_claims(&fixture, &failed), unbound);
            }
            if boundary == "private-clone" {
                clone_authentication_refused(&fixture, &failed, &remote);
            }
            assert!(restore_faults(
                &mut quota_object,
                &mut cordoned,
                &remote,
                &mut git_rejected,
                &mut provisioner
            ));
            preserve_and_remove(
                &fixture,
                &administration,
                &project,
                boundary,
                &failed,
                &keeper_claims,
                foreign.as_ref().unwrap(),
                &recovery,
            );
            eprintln!(
                "K18 {boundary}: exact failure, original receipt and ownership, retained claims and foreign object preserved; quota released after observed cleanup"
            );
        }
        keeper_bytes(&keeper, false);
        lifecycle(&keeper, "default", "stop");
    }));
    // Restore every installed fault before public cleanup, including assertion failure.
    let mut cleaned = restore_faults(
        &mut quota_object,
        &mut cordoned,
        &remote,
        &mut git_rejected,
        &mut provisioner,
    );
    assert!(
        provisioner.is_none(),
        "owned provisioner restoration uncertain; installation retained"
    );
    if let Some(object) = foreign.as_ref() {
        cleaned &= cleanup_attempt("foreign fixture object", || {
            remove_fixture_object("configmaps", object)
        });
    }
    cleaned &= cleanup_attempt("synthetic Git container", || remote.stop());
    cleaned &= cleanup_attempt("runtime installation", || {
        assert_eq!(
            remove_command(&fixture.runtime.name, &["--yes"])["complete"],
            true
        );
    });
    assert!(cleaned, "K18 fixture restoration or removal incomplete");
    assert!(
        load(&fixture.store, &fixture.runtime.name)
            .unwrap()
            .is_none()
    );
    for selected in [&keeper, &project, &recovery] {
        assert!(
            fixture
                .store
                .read_project_runtime(selected)
                .unwrap()
                .is_none()
        );
    }
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}
