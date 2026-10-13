//! K24 subset: private imported Controller artifacts preserve one registered
//! environment and useful same-thread work across upgrade and compatible rollback.
//! Unsupported retained state is refused unchanged, then restored for continuation.
//! Signed/public delivery and Hub upgrades remain separate acceptance assertions.
use super::*;
use spacesuit_core::{
    backend::{RuntimeProvider, RuntimeResources},
    configuration::Digest,
};
use spacesuit_provider_kubernetes::KubernetesRuntimeProvider;
use std::time::Instant;
use zeroize::Zeroizing;

fn node_state(node: &str, arguments: &[&str], input: Zeroizing<Vec<u8>>) -> Zeroizing<Vec<u8>> {
    let context = setting("SPACESUIT_K8S_DOCKER_CONTEXT");
    let mut args = vec!["--context", &context, "exec", "--interactive", node];
    args.extend_from_slice(arguments);
    let output = fixture_command("docker", &args)
        .run_supervised_secret(
            input,
            SupervisionLimits::new(8 * 1024 * 1024, 8 * 1024 * 1024, Duration::from_secs(30))
                .unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    let bytes = Zeroizing::new(output.stdout);
    let _diagnostic = Zeroizing::new(output.stderr);
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "private Controller state operation failed"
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
"#, "controller-state-fixture", path, &expected.as_str()[7..], metadata, &next.as_str()[7..]], bytes.clone()).is_empty());
}

#[test]
#[ignore = "requires idle local k3d, distinct imported Controller pins, public CLI and selected signed-in Codex authentication"]
fn registered_model_work_continues_through_controller_upgrade_and_rollback() {
    let original_image = ImagePin::new(setting("SPACESUIT_K8S_CONTROLLER_IMAGE")).unwrap();
    let successor = ImagePin::new(setting("SPACESUIT_K8S_UPGRADE_CONTROLLER_IMAGE")).unwrap();
    assert_ne!(
        original_image, successor,
        "upgrade requires a distinct artifact"
    );
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-system-upgrade").unwrap();
    let project = Id::new("wp026-system-upgrade-selection").unwrap();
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
        let fixture = installed_fixture(name.as_str(), false);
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
        eprintln!("Controller upgrade: initial public model edit passed independent tests");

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
            // Reuse installation setup's Controller replacement, preserving
            // the original registration, environment image and accepted plan.
            let mut state = load(&fixture.store, &name).unwrap().unwrap();
            assert!(state.ready && state.removal.is_none());
            let mut deployment = state.deployment.clone().unwrap();
            assert_ne!(deployment.images.controller, image);
            deployment.images.controller = image;
            state.ready = false;
            state.deployment = Some(deployment.clone());
            state.save(&fixture.store).unwrap();
            fixture
                .client
                .install_controller_workload(&deployment)
                .unwrap();
            fixture.client.start_controller(&deployment).unwrap();
            wait_ready(&fixture.client, &deployment).unwrap();
            state.ready = true;
            state.save(&fixture.store).unwrap();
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
                "Controller {stage}: public exec and same-thread model edit passed independent tests; healthy Pod, managed process, runtime and exact claims preserved"
            );
        }

        // K24: a future version must be refused before rewriting retained state.
        let deployment = &fixture.deployment;
        let client = &fixture.client;
        let ns = deployment.system_namespace.name.as_str();
        let controller = kubectl(&["get", "statefulset", "controller", "-n", ns]);
        let pod = kubectl(&["get", "pod", "controller-0", "-n", ns]);
        assert!(
            pod["metadata"]["ownerReferences"]
                .as_array()
                .unwrap()
                .iter()
                .any(|owner| owner["uid"] == controller["metadata"]["uid"]
                    && owner["controller"] == true)
        );
        assert!(
            pod["spec"]["volumes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|volume| volume["name"] == "state"
                    && volume["persistentVolumeClaim"]["claimName"] == "controller-state")
        );
        let claim = kubectl(&["get", "pvc", "controller-state", "-n", ns]);
        let volume_name = claim["spec"]["volumeName"].as_str().unwrap();
        let volume = kubectl(&["get", "pv", volume_name]);
        assert!(
            volume["spec"]["claimRef"]["uid"] == claim["metadata"]["uid"]
                && volume["spec"]["claimRef"]["namespace"] == ns
                && volume["spec"]["claimRef"]["name"] == "controller-state"
        );
        let disk = volume["spec"]["hostPath"]["path"].as_str().unwrap();
        assert!(
            disk.starts_with(&format!(
                "/var/lib/spacesuit-shared/{}/",
                &Digest::of_text(fixture.runtime.runtime_id.as_str()).as_str()[7..39]
            )) && !disk.split('/').any(|part| matches!(part, "." | ".."))
        );
        let path = format!("{disk}/runtime-controller/kubernetes/kubernetes-runtime-state.json");
        let node = pod["spec"]["nodeName"].as_str().unwrap();
        assert!(node.starts_with("k3d-spacesuit-wp026-impl-"));
        let node_uid = kubectl(&["get", "node", node])["metadata"]["uid"].clone();
        let bindings = || {
            client.check_installation(deployment).unwrap();
            assert!(
                kubectl(&["get", "statefulset", "controller", "-n", ns])["metadata"]["uid"]
                    == controller["metadata"]["uid"]
            );
            let current_claim = kubectl(&["get", "pvc", "controller-state", "-n", ns]);
            let current_volume = kubectl(&["get", "pv", volume_name]);
            assert!(
                current_claim["metadata"]["uid"] == claim["metadata"]["uid"]
                    && current_claim["spec"]["volumeName"] == volume_name
                    && current_volume["metadata"]["uid"] == volume["metadata"]["uid"]
                    && current_volume["spec"] == volume["spec"]
                    && kubectl(&["get", "node", node])["metadata"]["uid"] == node_uid,
                "Controller state storage binding changed"
            );
        };
        let read = || {
            node_state(
                node,
                &[
                    "sh",
                    "-c",
                    "set -eu; test -f \"$1\"; test ! -L \"$1\"; for side in \"$1.new\" \"$1.previous\"; do test ! -e \"$side\"; test ! -L \"$side\"; done; cat \"$1\"",
                    "controller-state-fixture",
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
        client.stop_controller(deployment).unwrap();
        bindings();
        let original_metadata = String::from_utf8(metadata().to_vec()).unwrap();
        let original_metadata = original_metadata.trim();
        let original = read();
        let original_digest = Digest::of_bytes(&original);
        let mut state: Value = serde_json::from_slice(&original).unwrap();
        let target = KubernetesTarget::new(deployment, None).unwrap();
        assert!(state["target"] == serde_json::to_value(target).unwrap());
        assert!(state["contractVersion"] == "2.0.0");
        state["contractVersion"] = json!("999.0.0");
        let injected = Zeroizing::new(serde_json::to_vec(&state).unwrap());
        drop(state);
        let injected_digest = Digest::of_bytes(&injected);
        saved_state = Some(original);
        let original = saved_state.as_ref().unwrap();
        let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            replace_state(node, &path, original_metadata, &original_digest, &injected);
            client.start_controller(deployment).unwrap();
            let deadline = Instant::now() + Duration::from_secs(90);
            let mut failed_uid = None;
            loop {
                let current =
                    kubectl(&["get", "pod", "controller-0", "-n", ns, "--ignore-not-found"]);
                if !current.is_null() {
                    let uid = current["metadata"]["uid"].clone();
                    assert!(uid != pod["metadata"]["uid"]);
                    assert!(
                        failed_uid.get_or_insert_with(|| uid.clone()) == &uid,
                        "failed Controller Pod was replaced"
                    );
                    assert!(
                        current["metadata"]["ownerReferences"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|owner| owner["uid"] == controller["metadata"]["uid"]
                                && owner["controller"] == true)
                    );
                    if current["spec"]["nodeName"].is_string() {
                        assert!(current["spec"]["nodeName"] == node);
                    }
                    let status = &current["status"]["containerStatuses"][0];
                    if !status.is_null() {
                        assert!(status["name"] == "controller" && status["ready"] != true);
                        if status["lastState"]["terminated"]["exitCode"] == 1 {
                            break;
                        }
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "unsupported state did not produce Controller exit 1"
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
                    "controller-0",
                    "-n",
                    ns,
                    "-c",
                    "controller",
                    "--previous",
                    "--limit-bytes=4096",
                ],
                true,
            ));
            assert!(logs.trim_ascii() == b"spacesuit-runtime-controller: OPS_INVALID_REQUEST: runtime backend state is invalid or exceeds its bound",
                "unsupported state diagnostic did not match");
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
        client.stop_controller(deployment).unwrap();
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
        client.start_controller(deployment).unwrap();
        wait_ready(client, deployment).unwrap();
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
            "Controller incompatible state: startup exit and diagnostic, exact state preservation, restoration and same-thread useful work passed"
        );
    }));
    // Public uninstall runs after either success or panic, including a partial
    // image transition whose ready flag has not yet been restored.
    assert!(
        saved_state.is_none(),
        "Controller state restoration failed; installation retained"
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
