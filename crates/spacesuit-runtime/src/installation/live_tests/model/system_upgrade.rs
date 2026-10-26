//! K24: private Controller and Hub artifacts preserve one registered environment
//! and useful same-thread work across upgrade and compatible rollback.
//! Unsupported retained state is refused unchanged, then restored for continuation.
//! Signed/public delivery remains separate acceptance.
use super::*;
use spacesuit_core::{
    backend::{RuntimeProvider, RuntimeResources},
    configuration::Digest,
};
use spacesuit_provider_kubernetes::{Deployment, KubernetesRuntimeProvider};
use spacesuit_radio::{HubAdminResponse, HubAdminResult};
use std::time::Instant;
use zeroize::Zeroizing;

fn node_state(node: &str, arguments: &[&str], input: Zeroizing<Vec<u8>>) -> Zeroizing<Vec<u8>> {
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let mut args = vec!["--context", &context, "exec", "--interactive", node];
    args.extend_from_slice(arguments);
    let output = fixture_command("docker", &args)
        .run_supervised_secret(
            input,
            SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, Duration::from_secs(30))
                .unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    let bytes = Zeroizing::new(output.stdout);
    let _diagnostic = Zeroizing::new(output.stderr);
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "private system state operation failed"
    );
    bytes
}

fn replace_state(
    node: &str,
    path: &str,
    metadata: &str,
    expected: &Digest,
    bytes: &Zeroizing<Vec<u8>>,
) {
    let next = Digest::of_bytes(bytes);
    assert!(node_state(node, &["sh", "-c", r#"
set -eu
umask 077
stage="$1.spacesuit-k24-stage"
check() {
    test -f "$1"; test ! -L "$1"
    test "$(stat -c '%u:%g:%a' "$1")" = "$3"
    test "$(sha256sum "$1" | cut -d' ' -f1)" = "$2"
    for side in "$1.new" "$1.previous"; do test ! -e "$side"; test ! -L "$side"; done
}
check "$1" "$2" "$3"
test ! -e "$stage"; test ! -L "$stage"
(set -C; : > "$stage")
owned=$(stat -c '%d:%i' "$stage")
trap 'if test -n "$owned" && test ! -L "$stage" && test "$(stat -c "%d:%i" "$stage")" = "$owned"; then rm -- "$stage"; fi' EXIT
cat > "$stage"
test "$(sha256sum "$stage" | cut -d' ' -f1)" = "$4"
chown "${3%:*}" "$stage"
chmod "${3##*:}" "$stage"
test "$(stat -c '%u:%g:%a' "$stage")" = "$3"
sync "$stage"
check "$1" "$2" "$3"
mv -T -- "$stage" "$1"
owned=''
sync "$(dirname "$1")"
"#, "system-state-fixture", path, &expected.as_str()[7..], metadata, &next.as_str()[7..]], bytes.clone()).is_empty());
}

#[derive(Clone, Copy, PartialEq)]
enum Component {
    Controller,
    Hub,
}

fn system_identity(deployment: &Deployment, component: &str) -> Value {
    let namespace = deployment.system_namespace.name.as_str();
    let workload = kubectl(&["get", "statefulset", component, "-n", namespace]);
    let pods = kubectl(&[
        "get",
        "pods",
        "-n",
        namespace,
        "-l",
        &format!("spacesuit.dev/component={component}"),
    ]);
    assert!(workload["spec"]["replicas"] == 1);
    let pods = pods["items"].as_array().unwrap();
    assert_eq!(
        pods.len(),
        1,
        "system workload has multiple or absent writers"
    );
    let pod = &pods[0];
    assert!(pod["metadata"]["ownerReferences"].as_array().unwrap().iter().any(
        |owner| owner["uid"] == workload["metadata"]["uid"] && owner["controller"] == true
    ));
    let expected_image = if component == "hub" {
        deployment.images.hub.as_ref().unwrap()
    } else {
        &deployment.images.controller
    };
    assert!(pod["spec"]["containers"][0]["image"] == expected_image.as_str());
    let status = &pod["status"]["containerStatuses"][0];
    assert!(status["name"] == component && status["ready"] == true);
    assert!(status["state"]["running"]["startedAt"].is_string());
    assert!(status["containerID"].is_string() && status["imageID"].is_string());
    json!({
        "workload":workload["metadata"]["uid"], "pod":pod["metadata"]["uid"],
        "container":status["containerID"], "restarts":status["restartCount"],
        "started":status["state"]["running"]["startedAt"], "image":status["imageID"],
    })
}

fn hub_credential(fixture: &InstalledFixture, deployment: &Deployment, retained: bool) -> Digest {
    let reply = fixture
        .client
        .exchange_hub_admin(
            deployment,
            "ensure-environment-credential",
            Zeroizing::new(
                serde_json::to_vec(&json!({
                    "credentialRef":"wp026-upgrade-environment", "retained":retained,
                }))
                .unwrap(),
            ),
            CancellationToken::default(),
        )
        .unwrap();
    let output = Zeroizing::new(reply.stdout);
    let diagnostic = Zeroizing::new(reply.stderr);
    assert!(reply.exit_code == Some(0) && diagnostic.is_empty());
    let response: HubAdminResponse = serde_json::from_slice(&output).unwrap();
    assert!(response.ok);
    let Some(HubAdminResult::EnvironmentCredential {
        credential_ref,
        public_key,
    }) = response.result
    else {
        panic!("Hub credential readback has no credential");
    };
    assert!(credential_ref.as_str() == "wp026-upgrade-environment");
    Digest::of_text(&public_key)
}

#[test]
#[ignore = "requires idle local k3d, distinct imported Controller pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_work_continues_through_controller_upgrade_and_rollback() {
    run(Component::Controller);
}

#[test]
#[ignore = "requires idle local k3d, distinct imported Hub pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_work_continues_through_hub_upgrade_and_rollback() {
    run(Component::Hub);
}

fn run(component: Component) {
    let (service, fixture_name, image_setting, successor_setting) = match component {
        Component::Controller => (
            "controller",
            "wp026-system-upgrade",
            "SPACESUIT_K8S_CONTROLLER_IMAGE",
            "SPACESUIT_K8S_UPGRADE_CONTROLLER_IMAGE",
        ),
        Component::Hub => (
            "hub",
            "wp026-hub-upgrade",
            "SPACESUIT_K8S_HUB_IMAGE",
            "SPACESUIT_K8S_UPGRADE_HUB_IMAGE",
        ),
    };
    let original_image = ImagePin::new(setting(image_setting)).unwrap();
    let successor = ImagePin::new(setting(successor_setting)).unwrap();
    assert_ne!(
        original_image, successor,
        "upgrade requires a distinct artifact"
    );
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new(fixture_name).unwrap();
    let project = Id::new(format!("{fixture_name}-selection")).unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());

    let mut saved_state: Option<Zeroizing<Vec<u8>>> = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), component == Component::Hub);
        let system = system_identity(&fixture.deployment, service);
        let controller = (component == Component::Hub)
            .then(|| system_identity(&fixture.deployment, "controller"));
        let control_service = (component == Component::Hub).then(|| {
            let value = kubectl(&[
                "get",
                "service",
                "runtime-control",
                "-n",
                fixture.deployment.system_namespace.name.as_str(),
            ]);
            assert!(
                value["metadata"]["annotations"]["spacesuit.dev/runtime-id"]
                    == fixture.deployment.runtime_id.as_str()
                    && value["metadata"]["annotations"]["spacesuit.dev/namespace-uid"]
                        == fixture.deployment.system_namespace.uid.as_str()
                    && value["metadata"]["deletionTimestamp"].is_null()
                    && value["metadata"]["ownerReferences"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|owner| owner["kind"] == "Namespace"
                            && owner["uid"] == fixture.deployment.system_namespace.uid.as_str())
            );
            assert!(
                value["spec"]["ports"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(
                        |port| port["port"] == spacesuit_provider_kubernetes::CONTROL_PORT
                            && port["protocol"] == "TCP"
                    )
            );
            value
        });
        let control_address = control_service.as_ref().map(|service| {
            std::net::SocketAddr::from((
                service["spec"]["clusterIP"]
                    .as_str()
                    .unwrap()
                    .parse::<std::net::Ipv4Addr>()
                    .unwrap(),
                spacesuit_provider_kubernetes::CONTROL_PORT,
            ))
        });
        let credential = (component == Component::Hub)
            .then(|| hub_credential(&fixture, &fixture.deployment, false));
        let registration = fixture.runtime.bind_project(project.clone());
        fixture.store.write_project_runtime(&registration).unwrap();
        register_model_project(&fixture, &project, "default-allow", None);
        command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; sudo apk add --no-cache python3; printf '%s\n' 'def total(values):' '    return sum(values[:-1])' > /workspace/total.py; printf '%s' \"$1\" > /workspace/test_total.py; git -C /workspace add total.py test_total.py; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "create-fixture",
                TEST_SOURCE,
            ],
            true,
        );
        exec(&project, &["python3", "-m", "unittest", "-v"], false);
        let thread = model_command(
            &project,
            None,
            "Fix total.py so total returns the sum of all supplied values. Keep the change minimal, do not edit test_total.py, and run python3 -m unittest -v.",
        );
        let tests_digest = Digest::of_text(TEST_SOURCE);
        let verify = |assertions: &str| {
            exec(
                &project,
                &[
                    "python3",
                    "-c",
                    "import hashlib,pathlib,sys,unittest; assert hashlib.sha256(pathlib.Path('test_total.py').read_bytes()).hexdigest() == sys.argv[1]; assert unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.discover('.')).wasSuccessful(); exec(sys.argv[2]); print(hashlib.sha256(pathlib.Path('total.py').read_bytes()).hexdigest())",
                    &tests_digest.as_str()[7..],
                    assertions,
                ],
                true,
            )
        };
        let mut previous_assertions = "pass";
        let mut previous_code = verify(previous_assertions);
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let identity = || {
            if let Some(expected) = &controller {
                assert!(
                    system_identity(&fixture.deployment, "controller") == *expected,
                    "Hub transition changed the Controller process"
                );
                let current = kubectl(&[
                    "get",
                    "service",
                    "runtime-control",
                    "-n",
                    fixture.deployment.system_namespace.name.as_str(),
                ]);
                let expected = control_service.as_ref().unwrap();
                assert!(
                    current["metadata"]["uid"] == expected["metadata"]["uid"]
                        && current["spec"] == expected["spec"],
                    "Hub transition changed the Controller Service"
                );
            }
            let administration =
                crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
            let current = update::connection(&administration, &project, &environment);
            let mut provider = KubernetesRuntimeProvider::new(
                fixture.client.clone(),
                administration.deployment().clone(),
            )
            .unwrap();
            let lifetime = provider
                .process_lifetime(&current.resources, &current.process)
                .unwrap();
            let physical = current
                .resources
                .physical()
                .expect("observed healthy environment");
            assert!(current.process.running && current.resources.application_ready());
            json!({
                "resources": current.resources.identity_fingerprint().unwrap(),
                "pod": physical.pod_uid, "container": physical.container_id,
                "restarts": physical.restart_count, "process": current.process,
                "lifetime": lifetime, "runtime": current.runtime,
                "generation": current.environment_generation,
            })
        };
        let before = identity();
        let before_claims = claims(&fixture.deployment);
        assert!(!before_claims.is_empty());
        eprintln!("{service} upgrade: initial public model edit passed independent tests");

        for (stage, image, prompt, assertions) in [
            (
                "upgrade",
                successor,
                "Extend total.py with an optional keyword-only start argument defaulting to zero, added to the total. Do not edit test_total.py. Run the existing tests and check total([2, 3], start=7) == 12.",
                "from total import total; assert total([2,3], start=7)==12; assert total([], start=4)==4",
            ),
            (
                "rollback",
                original_image,
                "Extend total.py with an optional keyword-only factor argument defaulting to one. Return start plus factor times the sum of values. Keep the change minimal, preserve test_total.py, and run python3 -m unittest -v. Also verify total([2,3], start=7, factor=2) == 17.",
                "from total import total; assert total([2,3], start=7,factor=2)==17; assert total([],start=4,factor=3)==4; assert total([2,3],start=7)==12",
            ),
        ] {
            // Reuse the selected service's installation effect, preserving the
            // original registration, environment image and accepted plan.
            let mut state = load(&fixture.store, &name).unwrap().unwrap();
            assert!(state.ready && state.removal.is_none());
            let mut deployment = state.deployment.clone().unwrap();
            let previous_system = system_identity(&deployment, service);
            let selected_image = match component {
                Component::Controller => &mut deployment.images.controller,
                Component::Hub => deployment.images.hub.as_mut().unwrap(),
            };
            assert_ne!(*selected_image, image);
            *selected_image = image;
            state.ready = false;
            state.deployment = Some(deployment.clone());
            state.save(&fixture.store).unwrap();
            match component {
                Component::Controller => {
                    fixture
                        .client
                        .install_controller_workload(&deployment)
                        .unwrap();
                    fixture.client.start_controller(&deployment).unwrap();
                }
                Component::Hub => {
                    fixture
                        .client
                        .install_hub_workload(&deployment, control_address.unwrap())
                        .unwrap();
                    fixture.client.set_hub_running(&deployment, true).unwrap();
                }
            }
            wait_ready(&fixture.client, &deployment).unwrap();
            state.ready = true;
            state.save(&fixture.store).unwrap();
            let current_system = system_identity(&deployment, service);
            assert!(
                current_system["workload"] == system["workload"]
                    && current_system["pod"] != previous_system["pod"]
                    && current_system["image"] != previous_system["image"]
            );
            if stage == "rollback" {
                assert!(current_system["image"] == system["image"]);
            }
            if let Some(expected) = &credential {
                assert!(
                    hub_credential(&fixture, &deployment, true) == *expected,
                    "Hub transition replaced its retained credential"
                );
            }
            assert_eq!(
                identity(),
                before,
                "healthy identity changed during {stage}"
            );

            // Public exec ensures launch from the unchanged saved registration.
            assert_eq!(verify(previous_assertions), previous_code);
            assert!(
                model_command(&project, Some(&thread), prompt) == thread,
                "upstream thread changed during {stage}",
            );
            let changed_code = verify(assertions);
            assert_ne!(
                changed_code, previous_code,
                "model made no new edit after {stage}"
            );
            previous_code = changed_code;
            previous_assertions = assertions;
            assert_eq!(identity(), before, "healthy identity changed after {stage}");
            assert_eq!(claims(&deployment), before_claims);
            assert_eq!(
                fixture
                    .store
                    .read_runtime::<KubernetesTarget>(&name)
                    .unwrap(),
                Some(fixture.runtime.clone())
            );
            assert_eq!(
                fixture.store.read_project_runtime(&project).unwrap(),
                Some(registration.clone())
            );
            eprintln!(
                "{service} {stage}: public exec and same-thread model edit passed independent tests; healthy Pod, managed process, runtime and exact claims preserved"
            );
        }

        // K24: a future version must be refused before rewriting retained state.
        let deployment = &fixture.deployment;
        let client = &fixture.client;
        let ns = deployment.system_namespace.name.as_str();
        let pod_name = format!("{service}-0");
        let claim_name = format!("{service}-state");
        let workload = kubectl(&["get", "statefulset", service, "-n", ns]);
        let pod = kubectl(&["get", "pod", &pod_name, "-n", ns]);
        let stop = || {
            match component {
                Component::Controller => client.stop_controller(deployment),
                Component::Hub => client.stop_hub(deployment),
            }
            .unwrap()
        };
        let start = || {
            match component {
                Component::Controller => client.start_controller(deployment),
                Component::Hub => client.set_hub_running(deployment, true),
            }
            .unwrap()
        };
        assert!(
            pod["metadata"]["ownerReferences"]
                .as_array()
                .unwrap()
                .iter()
                .any(|owner| owner["uid"] == workload["metadata"]["uid"]
                    && owner["controller"] == true)
        );
        assert!(
            pod["spec"]["volumes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|volume| volume["name"] == "state"
                    && volume["persistentVolumeClaim"]["claimName"] == claim_name)
        );
        let claim = kubectl(&["get", "pvc", &claim_name, "-n", ns]);
        let volume_name = claim["spec"]["volumeName"].as_str().unwrap();
        let volume = kubectl(&["get", "pv", volume_name]);
        assert!(
            volume["spec"]["claimRef"]["uid"] == claim["metadata"]["uid"]
                && volume["spec"]["claimRef"]["namespace"] == ns
                && volume["spec"]["claimRef"]["name"] == claim_name
        );
        let disk = volume["spec"]["hostPath"]["path"].as_str().unwrap();
        assert!(
            disk.starts_with(&format!(
                "/var/lib/spacesuit-shared/{}/",
                &Digest::of_text(fixture.runtime.runtime_id.as_str()).as_str()[7..39]
            )) && !disk.split('/').any(|part| matches!(part, "." | ".."))
        );
        let state_path = match component {
            Component::Controller => "runtime-controller/kubernetes/kubernetes-runtime-state.json",
            Component::Hub => "state/hub-state.json",
        };
        let path = format!("{disk}/{state_path}");
        let node = pod["spec"]["nodeName"].as_str().unwrap();
        assert!(node.starts_with(&format!("k3d-{}-", std::env::var("SPACESUIT_K8S_TEST_CLUSTER").unwrap())));
        let node_uid = kubectl(&["get", "node", node])["metadata"]["uid"].clone();
        let bindings = || {
            client.check_installation(deployment).unwrap();
            assert!(
                kubectl(&["get", "statefulset", service, "-n", ns])["metadata"]["uid"]
                    == workload["metadata"]["uid"]
            );
            let current_claim = kubectl(&["get", "pvc", &claim_name, "-n", ns]);
            let current_volume = kubectl(&["get", "pv", volume_name]);
            assert!(
                current_claim["metadata"]["uid"] == claim["metadata"]["uid"]
                    && current_claim["spec"]["volumeName"] == volume_name
                    && current_volume["metadata"]["uid"] == volume["metadata"]["uid"]
                    && current_volume["spec"] == volume["spec"]
                    && kubectl(&["get", "node", node])["metadata"]["uid"] == node_uid,
                "{service} state storage binding changed"
            );
        };
        let read = || {
            node_state(
                node,
                &[
                    "sh",
                    "-c",
                    "set -eu; test -f \"$1\"; test ! -L \"$1\"; for side in \"$1.new\" \"$1.previous\"; do test ! -e \"$side\"; test ! -L \"$side\"; done; cat \"$1\"",
                    "system-state-fixture",
                    &path,
                ],
                Zeroizing::default(),
            )
        };
        let metadata = || {
            node_state(
                node,
                &["stat", "-c", "%u:%g:%a", &path],
                Zeroizing::default(),
            )
        };
        stop();
        bindings();
        let original_metadata = String::from_utf8(metadata().to_vec()).unwrap();
        let original_metadata = original_metadata.trim();
        let original = read();
        let original_digest = Digest::of_bytes(&original);
        let mut state: Value = serde_json::from_slice(&original).unwrap();
        let (version_field, version) = match component {
            Component::Controller => {
                let target = KubernetesTarget::new(deployment, None).unwrap();
                assert!(state["target"] == serde_json::to_value(target).unwrap());
                ("contractVersion", "2.0.0")
            }
            Component::Hub => ("version", spacesuit_radio::HUB_STATE_VERSION),
        };
        assert!(state[version_field] == version);
        state[version_field] = json!("999.0.0");
        let injected = Zeroizing::new(serde_json::to_vec(&state).unwrap());
        drop(state);
        let injected_digest = Digest::of_bytes(&injected);
        saved_state = Some(original);
        let original = saved_state.as_ref().unwrap();
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            replace_state(node, &path, original_metadata, &original_digest, &injected);
            start();
            let deadline = Instant::now() + Duration::from_secs(90);
            let mut failed_uid = None;
            loop {
                let current = kubectl(&["get", "pod", &pod_name, "-n", ns, "--ignore-not-found"]);
                if !current.is_null() {
                    let uid = current["metadata"]["uid"].clone();
                    assert!(uid != pod["metadata"]["uid"]);
                    assert!(
                        failed_uid.get_or_insert_with(|| uid.clone()) == &uid,
                        "failed {service} Pod was replaced"
                    );
                    assert!(
                        current["metadata"]["ownerReferences"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|owner| owner["uid"] == workload["metadata"]["uid"]
                                && owner["controller"] == true)
                    );
                    if current["spec"]["nodeName"].is_string() {
                        assert!(current["spec"]["nodeName"] == node);
                    }
                    let status = &current["status"]["containerStatuses"][0];
                    if !status.is_null() {
                        assert!(status["name"] == service && status["ready"] != true);
                        if status["lastState"]["terminated"]["exitCode"] == 1 {
                            break;
                        }
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "unsupported state did not produce {service} exit 1"
                );
                std::thread::sleep(Duration::from_millis(250));
            }
            let logs = Zeroizing::new(command(
                "kubectl",
                &[
                    "--context",
                    &setting("SPACESUIT_K8S_TEST_CONTEXT"),
                    "--request-timeout=10s",
                    "logs",
                    &pod_name,
                    "-n",
                    ns,
                    "-c",
                    service,
                    "--previous",
                    "--limit-bytes=4096",
                ],
                true,
            ));
            let expected: &[u8] = match component {
                Component::Controller => b"spacesuit-runtime-controller: OPS_INVALID_REQUEST: runtime backend state is invalid or exceeds its bound",
                Component::Hub => b"RAD_INTEGRITY: Hub state is inconsistent",
            };
            let lines = logs
                .split(|byte| *byte == b'\n')
                .map(<[u8]>::trim_ascii)
                .filter(|line| !line.is_empty());
            let diagnostic = match logs.trim_ascii() {
                b"" => "empty",
                line if line == expected => "unsupported-state",
                b"spacesuit-runtime-controller: OPS_INVALID_REQUEST: runtime state is corrupt" => "corrupt-state",
                b"spacesuit-runtime-controller: OPS_INVALID_REQUEST: runtime state is not a bounded regular file" => "irregular-state",
                b"spacesuit-runtime-controller: OPS_INVALID_REQUEST: runtime state changed while being read" => "changed-state",
                _ => "other",
            };
            assert!(
                logs.trim_ascii() == expected,
                "unsupported state diagnostic did not match: bytes={}, nonempty_lines={}, expected_lines={}, class={diagnostic}",
                logs.len(),
                lines.clone().count(),
                lines.filter(|line| *line == expected).count()
            );
            assert!(
                Digest::of_bytes(&read()) == injected_digest,
                "refused state bytes changed"
            );
            assert!(
                metadata().trim_ascii() == original_metadata.as_bytes(),
                "state metadata changed"
            );
            assert_eq!(claims(deployment), before_claims);
        }));
        // Restoration is outside the fault catch; a failed restore leaves saved_state
        // armed outside both catches and prevents the public uninstall below.
        stop();
        bindings();
        let current = Digest::of_bytes(&read());
        if current != original_digest {
            assert!(
                current == injected_digest,
                "unexpected state preserved; restoration refused"
            );
            replace_state(node, &path, original_metadata, &injected_digest, original);
        }
        assert!(Digest::of_bytes(&read()) == original_digest);
        assert!(metadata().trim_ascii() == original_metadata.as_bytes());
        saved_state = None;
        start();
        wait_ready(client, deployment).unwrap();
        if let Some(expected) = &credential {
            assert!(
                hub_credential(&fixture, deployment, true) == *expected,
                "Hub state restoration replaced its retained credential"
            );
        }
        if let Err(failure) = refused {
            std::panic::resume_unwind(failure);
        }
        assert_eq!(verify(previous_assertions), previous_code);
        assert!(
            model_command(
                &project,
                Some(&thread),
                "Add the docstring \"Return the scaled sum plus start.\" to total. Keep behavior unchanged, preserve test_total.py, and run python3 -m unittest -v."
            ) == thread
        );
        let assertions = format!(
            "{previous_assertions}; assert total.__doc__ == 'Return the scaled sum plus start.'"
        );
        assert_ne!(verify(&assertions), previous_code);
        assert_eq!(identity(), before);
        assert_eq!(claims(deployment), before_claims);
        eprintln!(
            "{service} incompatible state: startup exit and diagnostic, exact state preservation, restoration and same-thread useful work passed"
        );
    }));
    // Public uninstall runs after either success or panic, including a partial
    // image transition whose ready flag has not yet been restored.
    assert!(
        saved_state.is_none(),
        "{service} state restoration failed; installation retained"
    );
    if load(&store, &name).unwrap().is_some() {
        assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
    }
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}
