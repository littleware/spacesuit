//! K01/K27 shared installation, retained maintenance and public removal.
use super::*;
#[path = "live_tests/model/image_replacement/capped_disk.rs"]
mod capped_disk;
mod creation_failures;
mod git_remote;
#[cfg(target_os = "macos")]
mod mac;
mod model;
#[cfg(any(windows, target_os = "macos"))]
mod performance;
mod quota;
mod storage;
use crate::{ControllerAdminRequest, ControllerAdminResponse, ControllerAdministration};
use spacesuit_core::{
    backend::{ContainerImage, RuntimeTarget},
    configuration::{ConfigurationDocument, Digest},
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
};
use std::{path::Path, time::Duration};

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|error| panic!("fixture setting {name}: {error}"))
}

#[track_caller]
fn command(program: &str, arguments: &[&str], success: bool) -> Vec<u8> {
    command_with_input(program, arguments, success, zeroize::Zeroizing::default())
}

#[track_caller]
fn command_with_input(
    program: &str,
    arguments: &[&str],
    success: bool,
    input: zeroize::Zeroizing<Vec<u8>>,
) -> Vec<u8> {
    let action = if program == "kubectl" {
        "kubectl"
    } else {
        arguments
            .first()
            .copied()
            .filter(|action| matches!(*action, "launch" | "exec" | "stop" | "codex" | "remove"))
            .unwrap_or("command")
    };
    // Full uninstall performs several separately bounded graceful shutdowns,
    // including maintenance, node-file cleanup and namespace reclamation.
    let timeout = Duration::from_secs(if arguments.starts_with(&["remove", "runtime"]) {
        600
    } else {
        300
    });
    let output = fixture_command(program, arguments)
        .run_supervised_secret(
            input,
            SupervisionLimits::new(1024 * 1024, 64 * 1024, timeout).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert_eq!(
        output.termination,
        SupervisedTermination::Natural,
        "fixture {action} did not finish naturally"
    );
    assert_eq!(
        output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        success,
        "fixture {action} returned an unexpected result: {}",
        String::from_utf8_lossy(&output.stderr)
            .lines()
            .last()
            .unwrap_or("no diagnostic"),
    );
    output.stdout
}

fn fixture_command(program: &str, arguments: &[&str]) -> NativeCommand {
    let mut command = NativeCommand::new(program)
        .unwrap()
        .args(arguments.iter().copied());
    for key in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "WINDIR",
        "ProgramData",
        "USERPROFILE",
        "HOME",
        "TEMP",
        "TMP",
        "TMPDIR",
        "LOCALAPPDATA",
        "APPDATA",
        "CODEX_HOME",
        "DOCKER_CONFIG",
        "DOCKER_CONTEXT",
        "SPACESUIT_RUNTIME_CONTROLLER_IMAGE",
        "SPACESUIT_NETWORK_ENGINE_IMAGE",
        "SPACESUIT_RADIO_HUB_IMAGE",
        "SPACESUIT_BASE_IMAGE",
    ] {
        if let Some(value) = std::env::var_os(key) {
            command = command.env(key, value);
        }
    }
    command.env("KUBECONFIG", setting("SPACESUIT_K8S_TEST_KUBECONFIG"))
}

#[track_caller]
fn kubectl(arguments: &[&str]) -> serde_json::Value {
    let config = setting("SPACESUIT_K8S_TEST_KUBECONFIG");
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--kubeconfig", &config, "--context", &context];
    args.extend(arguments);
    args.extend(["-o", "json"]);
    let output = command("kubectl", &args, true);
    if output.is_empty() && arguments.contains(&"--ignore-not-found") {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&output).unwrap()
    }
}

fn assert_profiles_removed(original_inventory: &[[String; 3]]) {
    for node in original_inventory.iter().filter(|item| item[0] == "Node") {
        let node = node[1].as_str();
        assert!(node.starts_with(&format!(
            "k3d-{}-",
            std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
        )));
        command(
            "docker",
            &[
                "--context",
                &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                "exec",
                node,
                "test",
                "!",
                "-e",
                "/var/lib/kubelet/seccomp/spacesuit/codex.json",
            ],
            true,
        );
    }
}

fn object_identities(arguments: &[&str]) -> Vec<[String; 3]> {
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec!["--context", context.as_str()];
    args.extend(arguments);
    args.extend([
        "-o",
        r#"jsonpath={range .items[*]}{.kind}{"\t"}{.metadata.name}{"\t"}{.metadata.uid}{"\n"}{end}"#,
    ]);
    let output = command("kubectl", &args, true);
    let mut rows: Vec<_> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| {
            <[String; 3]>::try_from(line.split('\t').map(str::to_owned).collect::<Vec<_>>())
                .expect("expected kind, name and UID metadata")
        })
        .collect();
    rows.sort();
    rows
}

// The cached-image inventory can exceed the fixture's output bound. Query only
// node identity, scheduling and readiness fields, preserving absent observations.
fn node_observations(selectors: &[&str]) -> serde_json::Value {
    let config = setting("SPACESUIT_K8S_TEST_KUBECONFIG");
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let mut args = vec![
        "--kubeconfig",
        &config,
        "--context",
        &context,
        "get",
        "nodes",
    ];
    args.extend_from_slice(selectors);
    args.extend(["-o", r#"jsonpath={range .items[*]}{.metadata.name}{"\t"}{.metadata.uid}{"\t"}{.spec}{"\t"}{.status.conditions}{"\t"}{.status.addresses}{"\t"}{.status.nodeInfo}{"\n"}{end}"#]);
    let output = String::from_utf8(command("kubectl", &args, true)).unwrap();
    let items: Vec<_> = output.lines().map(|line| {
        let fields: [&str; 6] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let field = |index: usize| -> serde_json::Value {
            if fields[index].is_empty() { serde_json::Value::Null }
            else { serde_json::from_str(fields[index]).unwrap() }
        };
        serde_json::json!({"metadata":{"name":fields[0],"uid":fields[1]},
            "spec":field(2),"status":{"conditions":field(3),"addresses":field(4),"nodeInfo":field(5)}})
    }).collect();
    serde_json::json!({"items":items})
}

fn node_observation(name: &str) -> serde_json::Value {
    let nodes = node_observations(&["--field-selector", &format!("metadata.name={name}")]);
    let nodes = nodes["items"].as_array().unwrap();
    assert!(nodes.len() <= 1);
    nodes.first().cloned().unwrap_or(serde_json::Value::Null)
}

fn claims(deployment: &Deployment) -> Vec<serde_json::Value> {
    [&deployment.system_namespace, &deployment.workload_namespace]
        .into_iter()
        .flat_map(|namespace| {
            kubectl(&["get", "pvc", "-n", namespace.name.as_str()])["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|claim| {
                    serde_json::json!({"namespace":namespace.name, "name":claim["metadata"]["name"],
                        "uid":claim["metadata"]["uid"], "volume":claim["spec"]["volumeName"]})
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn no_pods(deployment: &Deployment) {
    for namespace in [
        &deployment.system_namespace,
        &deployment.workload_namespace,
        &deployment.network_engine.namespace,
    ] {
        assert!(
            kubectl(&["get", "pods", "-n", namespace.name.as_str()])["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

fn remove_command(name: &Id, flags: &[&str]) -> serde_json::Value {
    let mut args = vec!["remove", "runtime", name.as_str(), "--format", "json"];
    args.extend(flags);
    serde_json::from_slice(&command(&setting("SPACESUIT_K8S_TEST_CLI"), &args, true)).unwrap()
}

#[test]
#[ignore = "requires an idle explicit k3d fixture, public candidate image pins and the built public CLI"]
fn public_setup_reconciles_and_reinstalls_retained_state() {
    // K01/K27: every installation mutation goes through the public commands.
    // These pins must be anonymously available; imported images are insufficient.
    for key in [
        "SPACESUIT_RUNTIME_CONTROLLER_IMAGE",
        "SPACESUIT_NETWORK_ENGINE_IMAGE",
        "SPACESUIT_RADIO_HUB_IMAGE",
        "SPACESUIT_BASE_IMAGE",
    ] {
        ImagePin::new(setting(key)).unwrap();
    }
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-public-install").unwrap();
    let project = unique_id("wp026-public-reinstall").unwrap();
    let root = std::env::temp_dir().join(project.as_str());
    let project_root = root.join("project");
    let configuration = project_root.join(".devcontainer/spacesuit.yaml");
    let compose = project_root.join(".devcontainer/spacesuit.compose.yaml");
    let source = root.join("source-original.txt");
    let cli = setting("SPACESUIT_K8S_TEST_CLI");
    let host_original = || assert_eq!(std::fs::read(&source).unwrap(), b"host-original\n");
    let project_command = |action: &str, arguments: &[&str]| {
        let mut args = vec![action, "--registered-project", project.as_str()];
        args.extend(arguments);
        command(&cli, &args, true)
    };
    let launch = || project_command("launch", &["--format", "json"]);
    let exec = |script| project_command("exec", &["--", "/bin/sh", "-c", script]);
    let environment = || {
        let inventory: serde_json::Value = serde_json::from_slice(&command(
            &cli,
            &["list", "--project", project.as_str(), "--format", "json"],
            true,
        ))
        .unwrap();
        assert_eq!(inventory["projects"].as_array().unwrap().len(), 1);
        assert_eq!(inventory["projects"][0]["projectId"], project.as_str());
        let entries = inventory["projects"][0]["environments"].as_array().unwrap();
        assert_eq!(entries.len(), 1);
        let id = entries[0]["environment"]["environmentId"].as_str().unwrap();
        Id::new(id).unwrap()
    };
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let add = || {
        let response: serde_json::Value = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "runtime",
                "add",
                name.as_str(),
                "--context",
                &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                "--radio",
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(response["ready"], true);
        serde_json::from_value::<Deployment>(response["deployment"].clone()).unwrap()
    };
    std::fs::create_dir(&root).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        std::fs::create_dir_all(configuration.parent().unwrap()).unwrap();
        std::fs::write(&source, b"host-original\n").unwrap();
        std::fs::write(
            &configuration,
            serde_json::to_vec(&serde_json::json!({
                "schema_version":"1", "project":{"name":project}, "runtime":name,
                "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
                "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}},
                "mounts":{"read_write":[{"source":source,"target":"/workspace/rw-source"}]}
            }))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            &compose,
            serde_json::to_vec(&serde_json::json!({
                "services":{"spacesuit":{"image":setting("SPACESUIT_BASE_IMAGE")}}
            }))
            .unwrap(),
        )
        .unwrap();
        let original = add();
        assert_eq!(claims(&original).len(), 3);
        let objects = |kind| {
            object_identities(&["get", kind, "-n", original.workload_namespace.name.as_str()])
        };
        let registered: serde_json::Value = serde_json::from_slice(&command(
            &cli,
            &[
                "project",
                "register",
                "--project",
                project_root.to_str().unwrap(),
                "--format",
                "json",
            ],
            true,
        ))
        .unwrap();
        assert_eq!(registered["kind"], "project-registered");
        assert_eq!(registered["project"]["projectId"], project.as_str());
        let original_project = store.read_project_runtime(&project).unwrap().unwrap();
        assert_eq!(original_project.runtime_id, original.runtime_id);
        assert_eq!(original_project.runtime_name, name);
        assert!(objects("statefulsets").is_empty());
        host_original();
        launch();
        exec(
            "test \"$(cat /workspace/rw-source)\" = host-original && printf 'workspace-retained\\n' > /workspace/reinstall-marker && printf 'source-retained\\n' > /workspace/rw-source && sync",
        );
        let retained_data = || {
            assert_eq!(
                exec("cat /workspace/reinstall-marker"),
                b"workspace-retained\n"
            );
            assert_eq!(exec("cat /workspace/rw-source"), b"source-retained\n");
            host_original();
        };
        retained_data();
        let original_environment = environment();
        let original_claims = claims(&original);
        assert_eq!(original_claims.len(), 4);
        let original_statefulsets = objects("statefulsets");
        let original_pods = objects("pods");
        assert_eq!(original_statefulsets.len(), 1);
        assert_eq!(original_pods.len(), 1);
        let source_binding = || {
            let projection = concat!(
                r#"jsonpath={.spec.template.spec.volumes[?(@.name=="live-sources")].persistentVolumeClaim.claimName}{"\t"}"#,
                r#"{range .spec.template.spec.containers[?(@.name=="environment")].volumeMounts[?(@.mountPath=="/workspace/rw-source")]}"#,
                r#"{.name}{"\t"}{.subPath}{"\t"}{.readOnly}{end}"#,
            );
            String::from_utf8(command(
                "kubectl",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                    "get",
                    "statefulset",
                    &original_statefulsets[0][1],
                    "-n",
                    original.workload_namespace.name.as_str(),
                    "-o",
                    projection,
                ],
                true,
            ))
            .unwrap()
        };
        let original_source = source_binding();
        let selected: Vec<_> = original_source.split('\t').collect();
        assert_eq!(selected.len(), 4);
        assert_eq!(selected[1], "live-sources");
        assert!(!selected[2].is_empty());
        assert!(matches!(selected[3], "" | "false"));
        assert_eq!(
            original_claims
                .iter()
                .filter(
                    |claim| claim["namespace"] == original.workload_namespace.name.as_str()
                        && claim["name"] == selected[0]
                )
                .count(),
            1
        );
        let retained_bindings = || {
            assert_eq!(claims(&original), original_claims);
            assert_eq!(objects("statefulsets"), original_statefulsets);
            assert_eq!(source_binding(), original_source);
            assert_eq!(
                store.read_project_runtime(&project).unwrap(),
                Some(original_project.clone())
            );
        };
        for retain in [false, true] {
            if retain {
                let preview = remove_command(&name, &["--retain-state", "--dry-run"]);
                assert_eq!(preview["installation"]["retainState"], true);
                assert_eq!(
                    preview["installation"]["runtimeId"],
                    serde_json::json!(original.runtime_id)
                );
                assert_eq!(objects("pods"), original_pods);
                retained_data();
                let removal = remove_command(&name, &["--retain-state", "--yes"]);
                assert_eq!(removal["complete"], true);
                assert_eq!(removal["retainState"], true);
                no_pods(&original);
                retained_bindings();
                host_original();
            }
            let restored = add();
            assert_eq!(restored.runtime_id, original.runtime_id);
            assert_eq!(restored.system_namespace, original.system_namespace);
            assert_eq!(restored.workload_namespace, original.workload_namespace);
            assert_eq!(
                restored.network_engine.namespace,
                original.network_engine.namespace
            );
            retained_bindings();
            if retain {
                assert!(objects("pods").is_empty());
                // Saved inputs must restart the same environment without republishing host data.
                launch();
                let restored_pods = objects("pods");
                assert_eq!(restored_pods.len(), 1);
                assert_ne!(restored_pods[0][2], original_pods[0][2]);
            } else {
                assert_eq!(objects("pods"), original_pods);
            }
            retained_bindings();
            assert_eq!(environment(), original_environment);
            retained_data();
            let saved = store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .unwrap();
            assert_eq!(saved.runtime_id, original.runtime_id);
            assert_eq!(saved.target.system_namespace(), &original.system_namespace);
            assert_eq!(
                saved.target.workload_namespace(),
                &original.workload_namespace
            );
            assert_eq!(
                saved.target.engine_namespace(),
                &original.network_engine.namespace
            );
        }
    }));
    let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            let preview = preview_removal(&store, &name, false).unwrap();
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
            for binding in &preview.namespaces {
                assert!(
                    kubectl(&[
                        "get",
                        "namespace",
                        binding.name.as_str(),
                        "--ignore-not-found"
                    ])
                    .is_null()
                );
            }
        }
        assert!(load(&store, &name).unwrap().is_none());
        assert!(
            store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
        );
        assert!(store.read_project_runtime(&project).unwrap().is_none());
        if result.is_ok() || source.exists() {
            host_original();
        }
    }));
    for file in [&configuration, &compose, &source] {
        if file.exists() {
            std::fs::remove_file(file).unwrap();
        }
    }
    for directory in [
        configuration.parent().unwrap(),
        project_root.as_path(),
        root.as_path(),
    ] {
        if directory.exists() {
            std::fs::remove_dir(directory).unwrap();
        }
    }
    if let Err(failure) = result.and(cleanup) {
        std::panic::resume_unwind(failure);
    }
}

struct InstalledFixture {
    store: OperationsStore,
    client: KubernetesClient,
    deployment: Deployment,
    runtime: NamedRuntime<KubernetesTarget>,
}

fn phase_diagnostic(line: &str) -> bool {
    let fields: Vec<_> = line.split(' ').collect();
    let digest = |field: &str, key| {
        field
            .strip_prefix(key)
            .is_some_and(|value| Digest::try_from(value.to_owned()).is_ok())
    };
    match fields.as_slice() {
        ["spacesuit-phase", operation, phase, start, duration] => {
            digest(operation, "operation=")
                && phase.strip_prefix("phase=").is_some_and(|value| {
                    !value.is_empty()
                        && value
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || b".-".contains(&byte))
                })
                && start
                    .strip_prefix("start_us=")
                    .and_then(|value| value.parse::<u128>().ok())
                    .zip(
                        duration
                            .strip_prefix("duration_us=")
                            .and_then(|value| value.parse::<u128>().ok()),
                    )
                    .and_then(|(start, duration)| start.checked_add(duration))
                    .is_some()
        }
        ["spacesuit-phase-link", parent, operation] => {
            digest(parent, "parent=") && digest(operation, "operation=")
        }
        _ => false,
    }
}

#[test]
fn public_diagnostics_recognize_only_valid_phase_metadata() {
    let digest = Digest::of_text("status-operation");
    let phase = format!(
        "spacesuit-phase operation={digest} phase=native.controller-selection start_us=12 duration_us=34"
    );
    assert!(phase_diagnostic(&phase));
    assert!(phase_diagnostic(&format!(
        "spacesuit-phase-link parent={digest} operation={digest}"
    )));
    for invalid in [
        phase.replace(digest.as_str(), "private-value"),
        phase.replace("native.controller-selection", "/private/path"),
        phase.replace("duration_us=34", "duration_us=unknown"),
        format!("{phase} extra=value"),
        r#"{"schema":"spacesuit.machine/v1"}"#.into(),
    ] {
        assert!(!phase_diagnostic(&invalid));
    }
}

// TC-ACC-BACKEND-KUBERNETES-001 / TC-SEC-BACKEND-KUBERNETES-001:
// K04 and K17 public refusals precede registration effects.
fn registration_refusals(
    fixture: &InstalledFixture,
    root: &Path,
    project: &Id,
    authentication: &Path,
) {
    const IMAGE: &str = "registry.invalid/spacesuit/k04-missing@sha256:0000000000000000000000000000000000000000000000000000000000000000";
    let directory = root.join(".devcontainer");
    let compose = directory.join("spacesuit.compose.yaml");
    let configuration = directory.join("spacesuit.yaml");
    assert!(!configuration.exists());
    let original_compose = std::fs::read(&compose).unwrap();
    let entries = |path: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let original_files = (entries(root), entries(&directory));
    let image_selection = serde_json::to_vec(&serde_json::json!({
        "services":{"spacesuit":{"image":IMAGE}}
    }))
    .unwrap();
    let project_configuration = serde_json::to_vec(&serde_json::json!({
        "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
        "workspace":{"mode":"local-only"}
    }))
    .unwrap();
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let unregistered = || {
        assert!(
            fixture
                .store
                .read_project_runtime(project)
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            administration.controller_admin(&ControllerAdminRequest::Inventory).unwrap(),
            ControllerAdminResponse::Inventory { projects, environments, unfinished_environment }
                if projects.is_empty() && environments.is_empty() && unfinished_environment.is_none()
        ));
    };
    let objects = || {
        object_identities(&[
            "get",
            "all,pvc,configmaps,secrets,networkpolicies",
            "-n",
            fixture.deployment.workload_namespace.name.as_str(),
        ])
    };
    unregistered();
    let original_objects = objects();
    let original_claims = claims(&fixture.deployment);
    let refused = || {
        let refused = fixture_command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "project",
                "register",
                "--project",
                root.to_str().unwrap(),
                "--format",
                "json",
            ],
        )
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(90)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(refused.termination, SupervisedTermination::Natural);
        assert_eq!(
            refused.process,
            NativeProcessTermination::Exit { exit_code: 2 }
        );
        assert!(refused.stdout.is_empty());
        refused.stderr
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        std::fs::write(&compose, &image_selection).unwrap();
        crate::runtime_control::write_new_file(&configuration, &project_configuration).unwrap();
        let refusal = refused();
        assert!(
            std::str::from_utf8(&refusal).is_ok_and(|text| {
                text.contains("OPS_BACKEND_FAILURE: K8S_IMAGE_UNAVAILABLE:") && text.contains(IMAGE)
            }),
            "unavailable project image was not identified by the public refusal"
        );
        unregistered();
        assert_eq!(objects(), original_objects);
        assert_eq!(claims(&fixture.deployment), original_claims);
        assert!(std::fs::read(&compose).unwrap() == image_selection);
        assert!(std::fs::read(&configuration).unwrap() == project_configuration);

        let strong_configuration = serde_json::to_vec(&serde_json::json!({
            "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
            "workspace":{"mode":"local-only"},
            "authentication":{"codex":{"file":authentication,"mode":"copy"}},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}},
            "network":{"mode":"default-deny"}, "agents":{"codex":{"configuration":{
                "model_provider":"internal",
                "model_providers":{"internal":{"base_url":"http://model.example.test/v1"}}
            }}}
        }))
        .unwrap();
        std::fs::write(&compose, &original_compose).unwrap();
        std::fs::write(&configuration, &strong_configuration).unwrap();
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        let namespace = fixture.deployment.system_namespace.name.as_str();
        let controller = kubectl(&["get", "statefulset", "controller", "-n", namespace]);
        assert_eq!(controller["spec"]["replicas"], 0);
        let refusal = refused();
        assert_eq!(
            std::str::from_utf8(&refusal)
                .unwrap()
                .trim()
                .lines()
                .filter(|line| !phase_diagnostic(line))
                .collect::<Vec<_>>(),
            [
                "OPS_INVALID_REQUEST: strong network control requires an exact HTTPS DNS model endpoint without embedded credentials"
            ]
        );
        let current = kubectl(&["get", "statefulset", "controller", "-n", namespace]);
        assert_eq!(current["metadata"]["uid"], controller["metadata"]["uid"]);
        assert_eq!(current["spec"], controller["spec"]);
        assert!(
            kubectl(&["get", "pods", "-n", namespace])["items"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(objects(), original_objects);
        assert_eq!(claims(&fixture.deployment), original_claims);
        assert!(std::fs::read(&compose).unwrap() == original_compose);
        assert!(std::fs::read(&configuration).unwrap() == strong_configuration);
    }));
    // Restore the owned inputs and Controller before propagating any failed assertion.
    let restored = std::fs::write(&compose, &original_compose);
    let removed = match std::fs::remove_file(&configuration) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result,
    };
    let restarted = fixture
        .client
        .start_controller(&fixture.deployment)
        .map_err(HostControlError::from)
        .and_then(|()| wait_ready(&fixture.client, &fixture.deployment));
    assert!(
        restored.is_ok() && removed.is_ok() && restarted.is_ok(),
        "K04/K17 input or Controller restoration failed"
    );
    assert!(std::fs::read(&compose).unwrap() == original_compose);
    assert_eq!((entries(root), entries(&directory)), original_files);
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    unregistered();
    eprintln!(
        "K04/K17: precise public image and endpoint refusals left no registration effects; the rejected strong request kept its Controller stopped"
    );
}

fn installed_fixture(name: &str, radio: bool) -> InstalledFixture {
    installed_fixture_with_quota(name, radio, None)
}

#[test]
#[ignore = "requires the explicitly named incomplete owned fixture and its original imported image pins"]
fn resume_incomplete_fixture_setup_and_remove() {
    let name = Id::new(setting("SPACESUIT_WP026_INCOMPLETE_FIXTURE")).unwrap();
    assert!(name.as_str().starts_with("wp026-"));
    let store = OperationsStore::for_current_user().unwrap();
    let before = load(&store, &name)
        .unwrap()
        .expect("existing setup required");
    assert!(!before.ready && before.removal.is_none());
    assert_eq!(
        before.connection.context,
        setting("SPACESUIT_K8S_TEST_CONTEXT")
    );
    assert_eq!(
        before.connection.kubeconfig_file,
        setting("SPACESUIT_K8S_TEST_KUBECONFIG")
    );
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    let selected = before.deployment.as_ref().unwrap();
    assert_eq!(
        selected.images.controller.as_str(),
        setting("SPACESUIT_K8S_CONTROLLER_IMAGE")
    );
    assert_eq!(
        selected.network_engine.image.as_str(),
        setting("SPACESUIT_K8S_ENGINE_IMAGE")
    );
    if let Some(hub) = &selected.images.hub {
        assert_eq!(hub.as_str(), setting("SPACESUIT_K8S_HUB_IMAGE"));
    }
    // Reuse the production setup/resumption owner. Only anonymous registry
    // discovery is supplied by the already verified private candidate pins.
    let resumed = add_with_image_resolver(
        &store,
        RuntimeAdd {
            name: name.clone(),
            kubeconfig: PathBuf::from(&before.connection.kubeconfig_file),
            context: Some(before.connection.context.clone()),
            radio: selected.radio_enabled,
            controller_image: setting("SPACESUIT_K8S_CONTROLLER_IMAGE"),
            engine_image: setting("SPACESUIT_K8S_ENGINE_IMAGE"),
            hub_image: setting("SPACESUIT_K8S_HUB_IMAGE"),
            qualification_image: setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE"),
        },
        |stage| eprintln!("incomplete fixture recovery: {stage:?}"),
        |reference, _architecture| ImagePin::new(reference).map_err(Into::into),
    )
    .unwrap();
    assert!(resumed.ready);
    assert_eq!(resumed.connection.runtime_id, before.connection.runtime_id);
    assert_eq!(resumed.system, before.system);
    assert_eq!(resumed.workload, before.workload);
    assert_eq!(resumed.engine, before.engine);
    assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
}

fn installed_fixture_with_quota(
    name: &str,
    radio: bool,
    quota: Option<RuntimeControllerQuota>,
) -> InstalledFixture {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new(name).unwrap();
    assert!(
        load(&store, &name).unwrap().is_none(),
        "resume the existing fixture removal before creating another"
    );
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    let connection = RuntimeConnection::new(
        unique_id("command-check").unwrap(),
        Path::new(&setting("SPACESUIT_K8S_TEST_KUBECONFIG")),
        setting("SPACESUIT_K8S_TEST_CONTEXT"),
    )
    .unwrap();
    let client = KubernetesClient::connect(&connection).unwrap();
    let facts = client.discover_cluster().unwrap();
    let namespaces = client.prepare_namespaces(&name, None).unwrap();
    let mut state = RuntimeInstallation {
        name: name.clone(),
        connection,
        system: Some(namespaces.system),
        workload: Some(namespaces.workload),
        engine: Some(namespaces.engine),
        deployment: None,
        qualification_operation: None,
        removal: None,
        ready: false,
    };
    let mut deployment = super::deployment(
        &state,
        &facts,
        ImagePin::new(setting("SPACESUIT_K8S_CONTROLLER_IMAGE")).unwrap(),
        ImagePin::new(setting("SPACESUIT_K8S_ENGINE_IMAGE")).unwrap(),
        radio.then(|| ImagePin::new(setting("SPACESUIT_K8S_HUB_IMAGE")).unwrap()),
    )
    .unwrap();
    if let Some(quota) = quota {
        quota.validate().unwrap();
        deployment.quotas = quota;
    }
    // Fixture arrangement uses imported candidates. Public runtime-add and
    // anonymous registry delivery are separate acceptance assertions.
    state.deployment = Some(deployment.clone());
    state.save(&store).unwrap();
    client.prepare_storage(&deployment).unwrap();
    client.install_authority(&deployment).unwrap();
    client.prepare_control_secrets(&deployment).unwrap();
    client
        .install_node_engine(&deployment, facts.profile.clone())
        .unwrap();
    deployment.default_runtime.qualification_digest = client
        .qualify_installation(
            &deployment,
            &facts,
            &ImagePin::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap(),
            &Id::new("command-qualification").unwrap(),
        )
        .unwrap();
    state.deployment = Some(deployment.clone());
    state.save(&store).unwrap();
    let address = client.install_controller_workload(&deployment).unwrap();
    assert_eq!(address.is_some(), radio);
    client.start_controller(&deployment).unwrap();
    if let Some(address) = address {
        client.install_hub_workload(&deployment, address).unwrap();
    }
    wait_ready(&client, &deployment).unwrap();
    state.ready = true;
    state.save(&store).unwrap();
    let runtime = NamedRuntime {
        name: name.clone(),
        runtime_id: deployment.runtime_id.clone(),
        target: KubernetesTarget::new(&deployment, Some(state.connection.clone())).unwrap(),
    };
    store.write_runtime(&runtime).unwrap();
    InstalledFixture {
        store,
        client,
        deployment,
        runtime,
    }
}

#[test]
#[ignore = "requires an idle explicit k3d fixture, imported image pins and the built public CLI"]
// Implements TC-SEC-BACKEND-KUBERNETES-001's private Git source boundary.
fn public_removal_retains_exact_bindings_and_resumes_complete_uninstall() {
    use std::io::Read;

    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-removal-command").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    let mut remote = git_remote::GitRemote::start();
    let export_destination = remote.root.join("workspace-export.tar");
    let stopped_destination = remote.root.join("workspace-stopped.tar");
    // Only registry lookup is supplied by the private, imported candidate pins.
    // Initial setup, reconciliation and retained reinstall use the same product sequence.
    let setup = || {
        add_with_image_resolver(
            &store,
            RuntimeAdd {
                name: name.clone(),
                kubeconfig: PathBuf::from(setting("SPACESUIT_K8S_TEST_KUBECONFIG")),
                context: Some(setting("SPACESUIT_K8S_TEST_CONTEXT")),
                radio: true,
                controller_image: setting("SPACESUIT_K8S_CONTROLLER_IMAGE"),
                engine_image: setting("SPACESUIT_K8S_ENGINE_IMAGE"),
                hub_image: setting("SPACESUIT_K8S_HUB_IMAGE"),
                qualification_image: setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE"),
            },
            |stage| eprintln!("installation setup: {stage:?}"),
            |reference, _architecture| ImagePin::new(reference).map_err(Into::into),
        )
        .unwrap()
    };
    let installed = setup();
    let client = KubernetesClient::connect(&installed.connection).unwrap();
    let deployment = installed.deployment.unwrap();
    let runtime = store
        .read_runtime::<KubernetesTarget>(&name)
        .unwrap()
        .unwrap();
    let node_identities = || {
        object_identities(&["get", "nodes"])
            .into_iter()
            .map(|[kind, name, uid]| {
                assert_eq!(kind, "Node");
                (name, uid)
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let original_nodes = node_identities();
    let project = runtime.bind_project(Id::new("wp026-removal-selection").unwrap());
    assert!(
        store
            .read_project_runtime(&project.project_id)
            .unwrap()
            .is_none()
    );
    store.write_project_runtime(&project).unwrap();
    let source_root = remote.root.clone();
    let source_digests = || {
        ["identity", "known_hosts"].map(|name| {
            let content = zeroize::Zeroizing::new(std::fs::read(source_root.join(name)).unwrap());
            Digest::of_bytes(&content)
        })
    };
    let original_source_digests = source_digests();
    let configuration = ConfigurationDocument::from_yaml_bytes(
        &serde_json::to_vec(&serde_json::json!({
            "schema_version":"1", "project":{"name":project.project_id},
            "runtime":name, "workspace":{"mode":"remote", "repository":{"url":remote.url()}},
            "authentication":{"hosts":{remote.host:{"private_key_file":remote.root.join("identity"),"known_hosts_file":remote.root.join("known_hosts")}}},
            "container":{"engine":{"host":"deny","private":{"enabled":false}}},
            "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}}
        }))
        .unwrap(),
    )
    .unwrap();
    // Only registry lookup uses the imported private image; native preparation
    // captures this fixture's selected SSH inputs and remote-workspace intent.
    let (prepared, administration) =
        crate::native_kubernetes::prepare_project_with_image_resolver::<Box<dyn std::error::Error>>(
            &remote.root,
            configuration,
            &runtime,
            false,
            |reference, _architecture| ImagePin::new(reference).map_err(Into::into),
        )
        .unwrap();
    crate::native_kubernetes::publish_sources(&administration, &prepared, false).unwrap();
    assert!(matches!(
        administration
            .controller_admin(&ControllerAdminRequest::RegisterProject {
                project: Box::new(prepared),
            })
            .unwrap(),
        ControllerAdminResponse::ProjectRegistered { .. }
    ));
    assert!(
        kubectl(&[
            "get",
            "statefulsets",
            "-n",
            deployment.workload_namespace.name.as_str()
        ])["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let installation_claims = claims(&deployment);
    assert_eq!(installation_claims.len(), 3);
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "launch",
            "--registered-project",
            project.project_id.as_str(),
            "--format",
            "json",
        ],
        true,
    );
    let output = command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "exec",
            "--registered-project",
            project.project_id.as_str(),
            "--",
            "/bin/sh",
            "-c",
            "test \"$(git -C /workspace symbolic-ref --short HEAD)\" = main && test \"$(git -C /workspace remote get-url origin)\" = \"$1\" && test \"$(git -C /workspace rev-parse HEAD)\" = \"$2\" && test \"$(cat /workspace/tracked)\" = 'synthetic remote workspace' && ! ( : >> /spacesuit/keys/authorized_keys ) 2>/dev/null && ! sudo /bin/sh -c ': >> /spacesuit/keys/authorized_keys' 2>/dev/null && printf 'retained-environment-data\\n' > /workspace/removal-check && sync && cat /workspace/removal-check",
            "workspace-check",
            &remote.url(),
            &remote.commit,
        ],
        true,
    );
    assert_eq!(output, b"retained-environment-data\n");
    remote.stop();
    assert_eq!(
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "exec",
                "--registered-project",
                project.project_id.as_str(),
                "--",
                "cat",
                "/workspace/removal-check"
            ],
            true,
        ),
        b"retained-environment-data\n"
    );
    eprintln!(
        "public launch and exec: Controller acquired the registered SSH workspace; exact commit, files and reuse without the remote passed"
    );
    let original_claims = claims(&deployment);
    assert_eq!(original_claims.len(), 4);
    let environment_statefulsets = || {
        kubectl(&[
            "get",
            "statefulsets",
            "-n",
            deployment.workload_namespace.name.as_str(),
        ])["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|workload| {
                (
                    workload["metadata"]["name"].clone(),
                    workload["metadata"]["uid"].clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let original_statefulsets = environment_statefulsets();
    assert_eq!(original_statefulsets.len(), 1);
    let controller = client
        .select_pod(
            &deployment,
            &deployment.system_namespace,
            &ObjectName::new("controller-0").unwrap(),
            &ObjectName::new("controller").unwrap(),
        )
        .unwrap();
    let kube_input = |arguments: &[&str], input: serde_json::Value| {
        let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
        let mut args = vec!["--context", context.as_str()];
        args.extend(arguments);
        command_with_input(
            "kubectl",
            &args,
            true,
            zeroize::Zeroizing::new(serde_json::to_vec(&input).unwrap()),
        )
    };
    let canary_name = unique_id("wp026-removal-canary").unwrap();
    let canary: serde_json::Value = serde_json::from_slice(&kube_input(
        &["create", "-f", "-", "-o", "json"],
        serde_json::json!({"apiVersion":"v1", "kind":"ConfigMap",
            "metadata":{"name":canary_name,"namespace":"default"},
            "data":{"value":"preserved"}}),
    ))
    .unwrap();
    let canary_uid = canary["metadata"]["uid"].as_str().unwrap();
    let preserved_inputs = || {
        let observed = kubectl(&["get", "configmap", canary_name.as_str(), "-n", "default"]);
        assert_eq!(observed["metadata"]["uid"], canary_uid);
        assert_eq!(observed["data"], canary["data"]);
        assert_eq!(source_digests(), original_source_digests);
    };
    let workload_pods = || {
        object_identities(&[
            "get",
            "pods",
            "-n",
            deployment.workload_namespace.name.as_str(),
        ])
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let running_pods = workload_pods();
        assert_eq!(running_pods.len(), 1);
        let export_pod = client
            .select_pod(
                &deployment,
                &deployment.workload_namespace,
                &ObjectName::new(running_pods[0][1].clone()).unwrap(),
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
        assert_eq!(export_pod.uid.as_str(), running_pods[0][2]);
        let receipt: spacesuit_core::operations::ExportReceipt = serde_json::from_slice(&command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "export",
                "--project",
                project.project_id.as_str(),
                "--session",
                "default",
                "--destination",
                export_destination.to_str().unwrap(),
            ],
            true,
        ))
        .unwrap();
        let archive_file = std::fs::File::open(&export_destination).unwrap();
        assert!(archive_file.metadata().unwrap().len() <= 4 * 1024 * 1024);
        let mut archive = Vec::new();
        archive_file
            .take(4 * 1024 * 1024)
            .read_to_end(&mut archive)
            .unwrap();
        assert_eq!(receipt.schema, "spacesuit.export-receipt/v1");
        assert_eq!(receipt.export.content_digest, Digest::of_bytes(&archive));
        let marker = client
            .exec_captured(
                &deployment,
                &export_pod,
                &["/usr/bin/tar", "-xOf", "-", "./removal-check"].map(String::from),
                zeroize::Zeroizing::new(archive),
                4096,
                Duration::from_secs(30),
                CancellationToken::default(),
            )
            .unwrap();
        assert_eq!(marker.exit_code, Some(0));
        assert_eq!(marker.stdout, b"retained-environment-data\n");
        client.check_pod(&deployment, &export_pod).unwrap();
        assert_eq!(workload_pods(), running_pods);
        assert_eq!(claims(&deployment), original_claims);
        let preview = remove_command(&name, &["--retain-state", "--dry-run"]);
        assert_eq!(preview["installation"]["retainState"], true);
        assert_eq!(
            preview["installation"]["runtimeId"],
            serde_json::json!(deployment.runtime_id)
        );
        client.check_pod(&deployment, &controller).unwrap();
        assert_eq!(claims(&deployment), original_claims);
        assert_eq!(environment_statefulsets(), original_statefulsets);
        let retained = remove_command(&name, &["--retain-state", "--yes"]);
        assert_eq!(retained["complete"], true);
        assert_eq!(retained["retainState"], true);
        no_pods(&deployment);
        assert_eq!(claims(&deployment), original_claims);
        assert_eq!(environment_statefulsets(), original_statefulsets);
        preserved_inputs();
        assert!(
            store
                .read_project_runtime(&project.project_id)
                .unwrap()
                .is_some()
        );
        assert_eq!(
            load(&store, &name).unwrap().unwrap().removal.unwrap().stage,
            RemovalStage::Retained
        );
        eprintln!(
            "public removal: dry-run had no effect; retained removal stopped Controller, Hub and engines with exact claims preserved"
        );

        let restored = setup();
        assert!(restored.ready);
        assert!(restored.removal.is_none());
        let restored_deployment = restored.deployment.unwrap();
        assert_eq!(restored_deployment.runtime_id, deployment.runtime_id);
        assert_eq!(
            restored_deployment.system_namespace,
            deployment.system_namespace
        );
        assert_eq!(
            restored_deployment.workload_namespace,
            deployment.workload_namespace
        );
        assert_eq!(
            restored_deployment.network_engine.namespace,
            deployment.network_engine.namespace
        );
        assert_eq!(claims(&deployment), original_claims);
        assert_eq!(environment_statefulsets(), original_statefulsets);
        assert!(
            object_identities(&[
                "get",
                "pods",
                "-n",
                deployment.workload_namespace.name.as_str()
            ])
            .is_empty()
        );
        let refused = fixture_command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "export",
                "--project",
                project.project_id.as_str(),
                "--session",
                "default",
                "--destination",
                stopped_destination.to_str().unwrap(),
            ],
        )
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(64 * 1024, 64 * 1024, Duration::from_secs(300)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
        assert_eq!(refused.termination, SupervisedTermination::Natural);
        assert!(
            matches!(refused.process, NativeProcessTermination::Exit { exit_code } if exit_code != 0)
        );
        assert!(
            std::str::from_utf8(&refused.stderr).is_ok_and(|stderr| {
                stderr
                    .lines()
                    .filter(|line| !line.starts_with("spacesuit-phase "))
                    .eq(["OPS_INVALID_REQUEST: Kubernetes workspace export requires a running environment"])
            }),
            "stopped export returned an unexpected diagnostic"
        );
        assert!(refused.stdout.is_empty() && !stopped_destination.exists());
        assert_eq!(claims(&deployment), original_claims);
        assert!(workload_pods().is_empty());
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.project_id.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        let installation_pods = || {
            [
                &deployment.system_namespace,
                &deployment.workload_namespace,
                &deployment.network_engine.namespace,
            ]
            .map(|namespace| object_identities(&["get", "pods", "-n", namespace.name.as_str()]))
        };
        let running_pods = installation_pods();
        assert!(setup().ready);
        assert_eq!(installation_pods(), running_pods);
        assert_eq!(claims(&deployment), original_claims);
        assert_eq!(environment_statefulsets(), original_statefulsets);
        assert_eq!(
            command(
                &setting("SPACESUIT_K8S_TEST_CLI"),
                &[
                    "exec",
                    "--registered-project",
                    project.project_id.as_str(),
                    "--",
                    "cat",
                    "/workspace/removal-check"
                ],
                true,
            ),
            b"retained-environment-data\n"
        );
        preserved_inputs();
        assert_eq!(
            remove_command(&name, &["--retain-state", "--yes"])["complete"],
            true
        );
        no_pods(&deployment);
        assert_eq!(claims(&deployment), original_claims);
        eprintln!(
            "retained reinstall: shared setup preserved bindings and data; repeat setup preserved running Pods; public retained removal stopped all writers again"
        );

        let full = remove_command(&name, &["--dry-run"]);
        assert_eq!(full["installation"]["retainState"], false);
        no_pods(&deployment);
        assert_eq!(environment_statefulsets(), original_statefulsets);
        let preview = preview_removal(&store, &name, false).unwrap();
        // Interrupt after the Controller removes the environment and system writers
        // stop, before installation claims are deleted. Resume through the public CLI.
        let interrupted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            remove(&store, &preview, |stage| {
                if stage == RemovalStage::Claims {
                    std::panic::resume_unwind(Box::new("injected removal interruption"));
                }
                Ok(())
            })
            .unwrap();
        }));
        assert!(interrupted.is_err());
        let pending = load(&store, &name).unwrap().unwrap();
        assert_eq!(
            pending.removal.as_ref().unwrap().stage,
            RemovalStage::Claims
        );
        assert_eq!(pending.removal.as_ref().unwrap().preview, preview);
        assert_eq!(claims(&deployment), installation_claims);
        assert!(environment_statefulsets().is_empty());
        assert!(preview_removal(&store, &name, true).is_err());
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "runtime",
                "add",
                name.as_str(),
                "--context",
                &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                "--format",
                "json",
            ],
            false,
        );
        assert_eq!(claims(&deployment), installation_claims);
        // Native cleanup can fail after cluster cleanup. Keep the exact original
        // selection and local bindings until it succeeds through the public retry.
        let cleanup_error =
            HostControlError::backend_rejected("injected native registration cleanup failure");
        assert_eq!(
            remove(&store, &preview, |stage| {
                if stage == RemovalStage::Complete {
                    return Err(cleanup_error.clone());
                }
                Ok(())
            }),
            Err(cleanup_error)
        );
        let pending = load(&store, &name).unwrap().unwrap();
        assert_eq!(
            pending.removal.as_ref().unwrap().stage,
            RemovalStage::Complete
        );
        assert_eq!(pending.removal.as_ref().unwrap().preview, preview);
        assert_eq!(preview_removal(&store, &name, false).unwrap(), preview);
        assert_eq!(
            store.read_runtime::<KubernetesTarget>(&name).unwrap(),
            Some(runtime)
        );
        assert_eq!(
            store.read_project_runtime(&project.project_id).unwrap(),
            Some(project.clone())
        );
        let removed = remove_command(&name, &["--yes"]);
        assert_eq!(removed["complete"], true);
        assert_eq!(removed["retainState"], false);
        assert!(load(&store, &name).unwrap().is_none());
        assert!(
            store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .read_project_runtime(&project.project_id)
                .unwrap()
                .is_none()
        );
        for binding in &preview.namespaces {
            assert!(
                kubectl(&[
                    "get",
                    "namespace",
                    binding.name.as_str(),
                    "--ignore-not-found"
                ])
                .is_null()
            );
        }
        for kind in ["StorageClass", "ClusterRole", "ClusterRoleBinding"] {
            let object = preview
                .installation
                .objects
                .iter()
                .find(|object| object.namespace.is_none() && object.resource.kind == kind)
                .expect("installation preview binds each generated cluster resource");
            let resource = format!("{}.{}", object.resource.plural, object.resource.group);
            assert!(
                kubectl(&["get", &resource, object.name.as_str(), "--ignore-not-found",]).is_null()
            );
        }
        let volumes = kubectl(&["get", "pv"]);
        assert!(
            !volumes["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|volume| volume["spec"]["storageClassName"]
                    == serde_json::json!(deployment.storage.class_name))
        );
        for node in preview.nodes.nodes.keys() {
            assert!(node.as_str().starts_with(&format!(
                "k3d-{}-",
                std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap()
            )));
            command(
                "docker",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_DOCKER_CONTEXT"),
                    "exec",
                    node.as_str(),
                    "test",
                    "!",
                    "-e",
                    "/var/lib/kubelet/seccomp/spacesuit/codex.json",
                ],
                true,
            );
        }
        assert_eq!(node_identities(), original_nodes);
        preserved_inputs();
        eprintln!(
            "public removal: interrupted cleanup resumed; owned namespaces, storage, node profiles and native selections were removed; cluster retained"
        );
    }));
    let archive_cleanup = [&export_destination, &stopped_destination].map(std::fs::remove_file);
    // Cleanup still runs after an assertion failure and cannot delete a replacement.
    let remaining = kubectl(&[
        "get",
        "configmap",
        canary_name.as_str(),
        "-n",
        "default",
        "--ignore-not-found",
    ]);
    if !remaining.is_null() {
        kube_input(
            &[
                "delete",
                "--raw",
                &format!("/api/v1/namespaces/default/configmaps/{canary_name}"),
                "-f",
                "-",
            ],
            serde_json::json!({"apiVersion":"v1", "kind":"DeleteOptions",
                "preconditions":{"uid":canary_uid,
                    "resourceVersion":remaining["metadata"]["resourceVersion"]}}),
        );
        assert!(
            kubectl(&[
                "get",
                "configmap",
                canary_name.as_str(),
                "-n",
                "default",
                "--ignore-not-found",
            ])
            .is_null()
        );
    }
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
    assert!(
        archive_cleanup.iter().all(|result| match result {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }),
        "fixture archive cleanup is incomplete"
    );
}
