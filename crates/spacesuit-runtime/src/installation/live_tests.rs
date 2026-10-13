//! K01/K27 installation, retained maintenance and cleanup through public commands.
use super::*;
mod git_remote;
mod model;
#[cfg(windows)]
mod performance;
use crate::{ControllerAdminRequest, ControllerAdminResponse, ControllerAdministration};
use spacesuit_core::{
    backend::{ContainerImage, DevContainerAttachIdentity, RuntimeDiscovery, RuntimeTarget},
    configuration::{
        CompilationInputs, ConfigurationDocument, OperationalSelector, compile_resolved_plan,
    },
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    projections::{compile_projection_manifest, prepare_projection_set, projection_target_claims},
};
use std::{path::Path, time::Duration};

fn setting(name: &str) -> String {
    std::env::var(name).expect("explicit local installation fixture setting")
}

fn command(program: &str, arguments: &[&str], success: bool) -> Vec<u8> {
    command_with_input(program, arguments, success, zeroize::Zeroizing::default())
}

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
        "fixture {action} timed out"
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
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let original = add();
        let original_claims = claims(&original);
        assert_eq!(original_claims.len(), 3);
        for retain in [false, true] {
            if retain {
                let removal = remove_command(&name, &["--retain-state", "--yes"]);
                assert_eq!(removal["complete"], true);
                assert_eq!(removal["retainState"], true);
                no_pods(&original);
                assert_eq!(claims(&original), original_claims);
            }
            let restored = add();
            assert_eq!(restored.runtime_id, original.runtime_id);
            assert_eq!(restored.system_namespace, original.system_namespace);
            assert_eq!(restored.workload_namespace, original.workload_namespace);
            assert_eq!(
                restored.network_engine.namespace,
                original.network_engine.namespace
            );
            assert_eq!(claims(&restored), original_claims);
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
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

struct InstalledFixture {
    store: OperationsStore,
    client: KubernetesClient,
    deployment: Deployment,
    runtime: NamedRuntime<KubernetesTarget>,
}

fn installed_fixture(name: &str, radio: bool) -> InstalledFixture {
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
fn public_removal_retains_exact_bindings_and_resumes_complete_uninstall() {
    let InstalledFixture {
        store,
        client,
        deployment,
        runtime,
    } = installed_fixture("wp026-removal-command", true);
    let name = runtime.name.clone();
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
    let mut remote = git_remote::GitRemote::start();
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
    .unwrap()
    .with_kubernetes_backend(&deployment.backend_configuration().unwrap())
    .unwrap();
    let discovery = client.discover_runtime(&deployment).unwrap();
    let sources = client.prepare_source_bindings(&deployment, &[]).unwrap();
    let binding = discovery.plan_binding(&deployment, &sources).unwrap();
    let now = jiff::Timestamp::now();
    let observed_at = now.to_string();
    let backend = discovery
        .capabilities(
            &configuration,
            &observed_at,
            &(now + std::time::Duration::from_secs(300)).to_string(),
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
    // Only synthetic prepared inputs cross this fixture's owner-admin boundary.
    // No native credentials or checkout contents are captured.
    let prepared = crate::PreparedProject {
        runtime_id: runtime.runtime_id.clone(),
        target_fingerprint: runtime.target.fingerprint().clone(),
        workspace: spacesuit_core::workspace::prepare_workspace(&configuration, &plan).unwrap(),
        projections: prepare_projection_set(
            compile_projection_manifest(&configuration, &plan).unwrap(),
            &remote.root,
        )
        .unwrap(),
        configuration,
        plan_fingerprint: plan.fingerprint().clone(),
        plan,
        image: ContainerImage::new(setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")).unwrap(),
        codex_image_refresh_allowed: false,
        authentication: None,
        codex_egress: None,
        dev_container_attach: DevContainerAttachIdentity::for_project_root(
            &std::env::current_dir().unwrap(),
        )
        .unwrap(),
        project_quota: deployment.quotas,
    };
    prepared
        .validate(&runtime.runtime_id, &runtime.target)
        .unwrap();
    let administration = crate::KubernetesControllerAdministration::for_runtime(&runtime).unwrap();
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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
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
            assert!(node.as_str().starts_with("k3d-spacesuit-wp026-impl-"));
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
}
