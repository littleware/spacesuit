//! TC-ACC-BACKEND-KUBERNETES-001 K11 subset: interrupted offline replacement
//! through the installed Controller, followed by discarded completion and replay.
//! Imported image selection and default mode do not qualify all of K11.
use super::super::capped_disk;
use super::*;
use spacesuit_core::{
    backend::RuntimeResources, configuration::Digest, runtime_control::FreshOutcome,
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, ObjectName, ResourceKind, ResourceScope,
};
use std::time::Instant;

const TESTS: &str = "set -eu\ntest \"$(sh /workspace/total.sh 2 3)\" = 5\ntest \"$(sh /workspace/total.sh)\" = 0\ntest \"$(sh /workspace/total.sh -4 7 1)\" = 4\n";

// Read only bounded seed diagnostics from this exact Pod, without retaining or
// printing them. A nonzero seed exit by itself is not a full-storage witness.
fn seed_reports_enospc(namespace: &str, pod_name: &str, pod_uid: &Value) -> bool {
    let config = setting("SPACESUIT_K8S_TEST_KUBECONFIG");
    let context = setting("SPACESUIT_K8S_TEST_CONTEXT");
    let output = fixture_command(
        "kubectl",
        &[
            "--kubeconfig",
            &config,
            "--context",
            &context,
            "logs",
            pod_name,
            "-n",
            namespace,
            "-c",
            "image-seed",
            "--tail=20",
            "--limit-bytes=4096",
        ],
    )
    .run_supervised_secret(
        zeroize::Zeroizing::default(),
        SupervisionLimits::new(4096, 4096, Duration::from_secs(15)).unwrap(),
        CancellationToken::default(),
    )
    .unwrap_or_else(|_| panic!("seed diagnostic read failed; output withheld"));
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
        "seed diagnostic read failed; output withheld"
    );
    assert_eq!(
        &kubectl(&["get", "pod", pod_name, "-n", namespace])["metadata"]["uid"],
        pod_uid
    );
    let error = b"No space left on device";
    output
        .stdout
        .windows(error.len())
        .any(|bytes| bytes == error)
}

fn assert_seed_completed(pod: &Value, workload: &Value, image: &str, roots: &[String]) {
    assert!(workload["spec"]["template"]["spec"]["initContainers"].is_null());
    if let Some(containers) = pod["spec"]["initContainers"].as_array() {
        let seed = containers
            .iter()
            .find(|container| container["name"] == "image-seed")
            .unwrap();
        assert_eq!(seed["image"], image);
        let status = pod["status"]["initContainerStatuses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|status| status["name"] == "image-seed")
            .unwrap();
        assert_eq!(status["state"]["terminated"]["exitCode"], 0);
        assert_eq!(
            serde_json::from_str::<Vec<String>>(
                status["state"]["terminated"]["message"].as_str().unwrap()
            )
            .unwrap(),
            roots
        );
    }
}

#[test]
#[ignore = "requires the retained owned K11 fixture and explicit old/new Controller pins; leaves its capped disk for guarded public cleanup"]
fn resume_interrupted_image_replacement_with_updated_controller() {
    let name = Id::new("wp026-image-replacement").unwrap();
    let project = Id::new("wp026-image-replacement-selection").unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    let mut state = load(&store, &name)
        .unwrap()
        .expect("retained K11 installation");
    assert!(state.ready && state.removal.is_none());
    assert_eq!(
        state.connection.context,
        setting("SPACESUIT_K8S_TEST_CONTEXT")
    );
    assert_eq!(
        state.connection.kubeconfig_file,
        setting("SPACESUIT_K8S_TEST_KUBECONFIG")
    );
    let mut deployment = state.deployment.clone().unwrap();
    assert_eq!(
        deployment.images.controller.as_str(),
        setting("SPACESUIT_K8S_PREVIOUS_CONTROLLER_IMAGE")
    );
    let next = ImagePin::new(setting("SPACESUIT_K8S_CONTROLLER_IMAGE")).unwrap();
    assert_ne!(deployment.images.controller, next);
    let client = KubernetesClient::connect(&state.connection).unwrap();
    client.check_installation(&deployment).unwrap();
    let namespace = deployment.workload_namespace.name.as_str();
    let pods = kubectl(&["get", "pods", "-n", namespace]);
    let pods = pods["items"].as_array().unwrap();
    assert_eq!(pods.len(), 1);
    let before = pods[0].clone();
    let pod_name = before["metadata"]["name"].as_str().unwrap();
    let seed = before["status"]["initContainerStatuses"]
        .as_array()
        .unwrap()
        .iter()
        .find(|status| status["name"] == "image-seed")
        .unwrap();
    assert_eq!(seed["state"]["terminated"]["exitCode"], 0);
    let before_claims = claims(&deployment);
    deployment.images.controller = next;
    state.ready = false;
    state.deployment = Some(deployment.clone());
    state.save(&store).unwrap();
    client.install_controller_workload(&deployment).unwrap();
    client.start_controller(&deployment).unwrap();
    wait_ready(&client, &deployment).unwrap();
    state.ready = true;
    state.save(&store).unwrap();
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "launch",
            "--registered-project",
            project.as_str(),
            "--wait-ready",
            "--format",
            "json",
        ],
        true,
    );
    let after = kubectl(&["get", "pod", pod_name, "-n", namespace]);
    assert_eq!(after["metadata"]["uid"], before["metadata"]["uid"]);
    assert_eq!(
        after["spec"]["initContainers"],
        before["spec"]["initContainers"]
    );
    assert_eq!(
        after["status"]["initContainerStatuses"],
        before["status"]["initContainerStatuses"]
    );
    assert_eq!(claims(&deployment), before_claims);
    exec(&project, &["sh", "/workspace/test_total.sh"], true);
    assert_eq!(
        exec(&project, &["sha256sum", "/workspace/test_total.sh"], true),
        format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes()
    );
    assert_eq!(
        exec(&project, &["cat", "/workspace/acknowledged"], true),
        b"acknowledged workspace\0\xff\n"
    );
    assert_eq!(
        exec(
            &project,
            &["cat", "/home/developer/.codex/wp026-acknowledged"],
            true
        ),
        b"acknowledged Codex state\0\xff\n"
    );
    eprintln!(
        "retained K11 recovery: ordinary launch completed with original seed Pod/operation, claims, immutable tests and acknowledged bytes; capped-disk cleanup remains explicit"
    );
}

#[test]
#[ignore = "requires idle local k3d, imported base and image-replacement fixture pins, public CLI and selected signed-in Codex authentication"]
fn registered_image_replacement_recovers_seed_interruption_and_discarded_completion() {
    let successor = ContainerImage::new(setting("SPACESUIT_K8S_REPLACEMENT_TEST_IMAGE")).unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-image-replacement").unwrap();
    let project = Id::new("wp026-image-replacement-selection").unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(
        store
            .read_runtime::<KubernetesTarget>(&name)
            .unwrap()
            .is_none()
    );
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let mut cap = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        let mut prepared = register_model_project(&fixture, &project, "default-allow", None);
        assert_ne!(prepared.image, successor);
        let original_image = prepared.image.clone();
        let configuration = prepared.configuration.clone();
        let cli = setting("SPACESUIT_K8S_TEST_CLI");
        command(
            &cli,
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &Default::default(),
            )
            .unwrap(),
        )
        .unwrap();
        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let bootstrap = update::connection(&administration, &project, &environment);
        // Retain ownership before the first node mutation. Copying precedes all
        // acknowledged-state/inode baselines and does not add a model turn.
        cap = Some(capped_disk::CappedDisk::discover(&fixture, &bootstrap));
        let cap = cap.as_mut().unwrap();
        cap.remember_tasks();
        command(
            &cli,
            &[
                "stop",
                "--project",
                project.as_str(),
                "--session",
                "default",
                "--format",
                "json",
            ],
            true,
        );
        cap.prepare();
        command(
            &cli,
            &[
                "launch",
                "--registered-project",
                project.as_str(),
                "--format",
                "json",
            ],
            true,
        );
        cap.verify(&project);
        let original_files = exec(&project, &["sha256sum", "/etc/os-release"], true);
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                r#"set -eu
printf 'echo 0\n' > /workspace/total.sh
printf '%s' "$1" > /workspace/test_total.sh
printf 'acknowledged workspace\000\377\n' > /workspace/acknowledged
printf 'acknowledged Codex state\000\377\n' > /home/developer/.codex/wp026-acknowledged
chmod 0640 /workspace/acknowledged /home/developer/.codex/wp026-acknowledged
git -C /workspace add total.sh test_total.sh acknowledged
git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture
sync -f /workspace
sync -f /home/developer/.codex
"#,
                "create-fixture",
                TESTS,
            ],
            true,
        );
        let verify = || {
            exec(&project, &["/bin/sh", "/workspace/test_total.sh"], true);
            assert_eq!(
                exec(&project, &["sha256sum", "/workspace/test_total.sh"], true),
                format!(
                    "{}  /workspace/test_total.sh\n",
                    &Digest::of_text(TESTS).as_str()[7..]
                )
                .into_bytes()
            );
        };
        exec(&project, &["/bin/sh", "/workspace/test_total.sh"], false);
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to print the sum of all its integer arguments, including zero for no arguments. Keep the change minimal, do not edit test_total.sh, and run sh /workspace/test_total.sh.",
        );
        verify();
        let first_change = exec(&project, &["sha256sum", "/workspace/total.sh"], true);
        let data = || {
            exec(
                &project,
                &[
                    "/bin/sh",
                    "-c",
                    "set -eu; sync -f /workspace; sync -f /home/developer/.codex; sha256sum /workspace/total.sh /workspace/acknowledged /workspace/.git/HEAD /home/developer/.codex/wp026-acknowledged; stat -c '%i:%a:%u:%g' /workspace /workspace/acknowledged /home/developer/.codex /home/developer/.codex/wp026-acknowledged",
                ],
                true,
            )
        };
        let acknowledged = data();
        let before = update::connection(&administration, &project, &environment);
        assert!(!before.resources.handles().iter().any(|handle| matches!(
            handle.scope,
            ResourceScope::Workspace | ResourceScope::CodexHome
        )));
        let workload = before
            .resources
            .handles()
            .iter()
            .find(|handle| handle.kind == ResourceKind::StatefulSet)
            .unwrap();
        let before_claims = claims(&fixture.deployment);
        assert!(!before_claims.is_empty() && !before.ssh.host_public_key.is_empty());
        let namespace = fixture.deployment.workload_namespace.name.as_str();
        let pod_name = format!("{}-0", workload.name.as_str());
        let desktop_public_key = spacesuit_core::backend::normalize_ed25519_public_key(&exec(
            &project,
            &["cat", "/spacesuit/keys/authorized_keys"],
            true,
        ))
        .expect("the original native client public key");
        command(
            &cli,
            &[
                "stop",
                "--project",
                project.as_str(),
                "--session",
                "default",
                "--format",
                "json",
            ],
            true,
        );
        cap.fill();
        // Native public selection requires an anonymously available image.
        // Only this prepared registration boundary uses the private imported pin.
        prepared.image_root_layout = Some(
            crate::installation::inspect_image_root_layout(
                &successor,
                fixture.deployment.architecture(),
            )
            .unwrap(),
        );
        let expected_roots = prepared
            .image_root_layout
            .as_ref()
            .unwrap()
            .roots()
            .to_vec();
        prepared.image = successor.clone();
        prepared
            .validate(&fixture.runtime.runtime_id, &fixture.runtime.target)
            .unwrap();
        assert!(matches!(
            administration
                .controller_admin(&ControllerAdminRequest::RegisterProject {
                    project: Box::new(prepared)
                })
                .unwrap(),
            ControllerAdminResponse::ProjectRegistered { .. }
        ));
        let key = Id::new("wp026-interrupted-image-replacement").unwrap();
        let launch = ControllerAdminRequest::LaunchRegistered {
            observe_progress: false,
            wait_for_services: true,
            project_id: project.clone(),
            environment_instance: Default::default(),
            idempotency_key: key.clone(),
            desktop_public_key: Some(desktop_public_key),
            prepared_input_reference: None,
        };
        let query = ControllerAdminRequest::QueryLaunch {
            observe_progress: false,
            idempotency_key: key.clone(),
        };
        let receipt = |request| match administration.controller_admin(request).unwrap() {
            ControllerAdminResponse::Launch { receipt, .. } => receipt,
            _ => panic!("registered replacement did not return a launch receipt"),
        };
        // Launch waits for workspace/services (or its 90-second response bound).
        // Observe and release ENOSPC concurrently so fault injection does not
        // silently turn that wait into repeated kubelet failures and backoff.
        let (admitted, completed_digest, interrupted_pod) = std::thread::scope(|scope| {
            let launcher =
                crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
            let launch_request = &launch;
            let submitted = scope.spawn(move || launcher.controller_admin(launch_request).unwrap());
            let started = Instant::now();
            let deadline = Instant::now() + Duration::from_secs(300);
            let full_deadline = Instant::now() + Duration::from_secs(90);
            let mut admitted = None;
            let mut full_storage_seen = false;
            let mut interrupted_pod = None;
            let mut last_seed = Value::Null;
            let completed_digest = loop {
                let pod = kubectl(&[
                    "get",
                    "pod",
                    &pod_name,
                    "-n",
                    namespace,
                    "--ignore-not-found",
                ]);
                if let Some(seed) = pod["status"]["initContainerStatuses"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|status| status["name"] == "image-seed")
                {
                    let observed = json!({"restarts":seed["restartCount"],
                    "exit":seed["state"]["terminated"]["exitCode"],
                    "previousExit":seed["lastState"]["terminated"]["exitCode"],
                    "waiting":seed["state"]["waiting"]["reason"]});
                    if observed != last_seed {
                        eprintln!(
                            "K11 seed at {} ms: {observed}",
                            started.elapsed().as_millis()
                        );
                        last_seed = observed;
                    }
                    let interrupted = interrupted_pod.is_none()
                        && seed["lastState"]["terminated"]["exitCode"] == 73
                        && seed["restartCount"]
                            .as_u64()
                            .is_some_and(|count| count >= 1)
                        && seed["state"]["terminated"].is_null();
                    let failed = !full_storage_seen
                        && (seed["state"]["terminated"].is_object()
                            || seed["state"]["waiting"]["reason"] == "CrashLoopBackOff")
                        && [&seed["state"], &seed["lastState"]].iter().any(|state| {
                            state["terminated"]["exitCode"]
                                .as_i64()
                                .is_some_and(|exit| exit != 0)
                        });
                    if failed || interrupted {
                        assert_eq!(pod["spec"]["nodeName"], cap.pinned_node());
                        assert!(
                            pod["spec"]["initContainers"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|container| container["name"] == "image-seed"
                                    && container["image"] == successor.as_str())
                        );
                        assert!(
                            pod["metadata"]["ownerReferences"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .any(|owner| owner["uid"] == workload.uid.as_str()
                                    && owner["controller"] == true)
                        );
                        let primary = pod["status"]["containerStatuses"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .find(|status| status["name"] == "environment")
                            .unwrap();
                        assert!(
                            primary["state"]["waiting"].is_object()
                                && primary["started"] != true
                                && primary["containerID"].is_null()
                                && primary["lastState"]["terminated"].is_null()
                                && primary["restartCount"] == 0
                        );
                        if failed
                            && seed_reports_enospc(namespace, &pod_name, &pod["metadata"]["uid"])
                        {
                            cap.free_filler();
                            full_storage_seen = true;
                            eprintln!(
                                "K11 real ENOSPC witnessed and exact filler released at {} ms",
                                started.elapsed().as_millis()
                            );
                        }
                        if interrupted {
                            assert!(
                                full_storage_seen,
                                "seed interruption preceded the required ENOSPC witness"
                            );
                            interrupted_pod = Some(pod["metadata"]["uid"].clone());
                        }
                    }
                }
                assert!(
                    full_storage_seen || Instant::now() < full_deadline,
                    "real seed ENOSPC was not observed before the launch deadline"
                );
                let response = match administration.controller_admin(&query).unwrap() {
                    ControllerAdminResponse::Launch { receipt, .. } => receipt,
                    ControllerAdminResponse::Failed { .. }
                        if admitted.is_none() && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(250));
                        continue;
                    }
                    _ => panic!("replacement query did not return the admitted launch"),
                };
                assert_eq!(response.idempotency_key, key);
                if admitted.is_none() {
                    assert_eq!(response.outcome, FreshOutcome::Pending);
                    assert!(response.operation_id.is_some());
                    admitted = Some(response.clone());
                }
                assert_eq!(
                    response.operation_id,
                    admitted.as_ref().unwrap().operation_id
                );
                match response.outcome {
                    FreshOutcome::Pending => {}
                    FreshOutcome::Created => {
                        assert!(
                            full_storage_seen,
                            "replacement never demonstrated real full storage"
                        );
                        assert!(
                            interrupted_pod.is_some(),
                            "seed interruption was not witnessed"
                        );
                        // Simulate losing completion at the native admin boundary:
                        // hash only for comparison, discard without importing/publishing.
                        break Digest::of_bytes(&serde_json::to_vec(&response).unwrap());
                    }
                    outcome => {
                        panic!("replacement ended {outcome:?}; do not replay under a new key")
                    }
                }
                assert!(
                    Instant::now() < deadline,
                    "original replacement operation did not complete"
                );
                std::thread::sleep(Duration::from_millis(250));
            };
            let admitted = admitted.unwrap();
            let ControllerAdminResponse::Launch {
                receipt: submitted, ..
            } = submitted.join().unwrap()
            else {
                panic!("replacement submission did not return its launch receipt");
            };
            assert_eq!(submitted.idempotency_key, admitted.idempotency_key);
            assert_eq!(submitted.operation_id, admitted.operation_id);
            assert!(matches!(
                submitted.outcome,
                FreshOutcome::Pending | FreshOutcome::Created
            ));
            (admitted, completed_digest, interrupted_pod)
        });
        let completed = update::connection(&administration, &project, &environment);
        assert_eq!(completed.resources.image(), &successor);
        assert!(
            completed.ssh.host_public_key == before.ssh.host_public_key,
            "SSH host identity changed"
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        let primary = kubectl(&["get", "pod", &pod_name, "-n", namespace]);
        assert_eq!(Some(primary["metadata"]["uid"].clone()), interrupted_pod);
        assert!(primary["spec"]["initContainers"].is_array());
        assert_seed_completed(
            &primary,
            &kubectl(&[
                "get",
                "statefulset",
                workload.name.as_str(),
                "-n",
                namespace,
            ]),
            successor.as_str(),
            &expected_roots,
        );
        assert_eq!(
            kubectl(&[
                "get",
                "statefulset",
                workload.name.as_str(),
                "-n",
                namespace
            ])["metadata"]["uid"],
            workload.uid.as_str()
        );
        // Public exec would launch/import under another key. Write this marker
        // directly to the completed boot before replaying the lost original reply.
        let selected = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.workload_namespace,
                &ObjectName::new(&pod_name).unwrap(),
                &ObjectName::new("environment").unwrap(),
            )
            .unwrap();
        let physical = completed.resources.physical().unwrap();
        assert_eq!(selected.uid, physical.pod_uid);
        assert_eq!(selected.container_id, physical.container_id);
        assert_eq!(
            u32::try_from(selected.restart_count).unwrap(),
            physical.restart_count
        );
        let marker = fixture.client.exec_captured(
            &fixture.deployment, &selected,
            &["/bin/sh".into(), "-c".into(), "set -eu; test \"$(cat /etc/spacesuit-image-selection)\" = interrupted-replacement; sudo sh -c 'printf acknowledged > /etc/spacesuit-k11-after-completion; sync -f /etc/spacesuit-k11-after-completion'".into()],
            zeroize::Zeroizing::default(), 1024, Duration::from_secs(20), CancellationToken::default(),
        ).unwrap();
        assert!(
            marker.exit_code == Some(0) && marker.stdout.is_empty() && marker.stderr.is_empty()
        );
        let identity = |connection: &crate::LaunchedEnvironment<KubernetesResourceSet>| {
            let physical = connection.resources.physical().unwrap();
            json!({"pod":physical.pod_uid,"container":physical.container_id,"restarts":physical.restart_count,
                "compute":connection.resources.compute_instance_id(),"resources":connection.resources.identity_fingerprint().unwrap(),
                "generation":connection.environment_generation,"process":connection.process,"runtime":connection.runtime})
        };
        fixture.client.stop_controller(&fixture.deployment).unwrap();
        fixture
            .client
            .start_controller(&fixture.deployment)
            .unwrap();
        wait_ready(&fixture.client, &fixture.deployment).unwrap();
        for replay_ready_launch in [false, true] {
            if replay_ready_launch {
                let ControllerAdminResponse::EnvironmentConnection { connection } =
                    administration.controller_admin(&launch).unwrap()
                else {
                    panic!("matching already-ready launch did not reuse its verified connection");
                };
                assert_eq!(identity(&connection), identity(&completed));
            }
            // Ready launch deliberately returns a connection without another
            // admission. The original operation still owns its exact receipt.
            let replay = receipt(&query);
            assert_eq!(replay.outcome, FreshOutcome::Created);
            assert_eq!(replay.idempotency_key, key);
            assert_eq!(replay.operation_id, admitted.operation_id);
            assert_eq!(
                Digest::of_bytes(&serde_json::to_vec(&replay).unwrap()),
                completed_digest
            );
        }
        let recovered = update::connection(&administration, &project, &environment);
        assert_eq!(identity(&recovered), identity(&completed));
        assert!(
            recovered.ssh.host_public_key == before.ssh.host_public_key,
            "SSH host identity changed after replay"
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        assert_eq!(data(), acknowledged);
        cap.verify(&project);
        verify();
        let replayed_pod = kubectl(&["get", "pod", &pod_name, "-n", namespace]);
        assert_eq!(replayed_pod["metadata"]["uid"], primary["metadata"]["uid"]);
        assert_eq!(
            replayed_pod["status"]["initContainerStatuses"],
            primary["status"]["initContainerStatuses"]
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "test \"$(cat /etc/spacesuit-k11-after-completion)\" = acknowledged",
            ],
            true,
        );
        assert_eq!(
            model_command(
                &project,
                Some(&thread),
                "Extend total.sh to accept an optional leading --start INTEGER and add that starting value to the sum. Preserve ordinary arguments and zero for no arguments. Do not edit test_total.sh. Run the existing tests and check sh total.sh --start 7 2 3 prints 12."
            ),
            thread
        );
        verify();
        assert_ne!(
            exec(&project, &["sha256sum", "/workspace/total.sh"], true),
            first_change,
            "resumed model made no new source change"
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; test \"$(sh /workspace/total.sh --start 7 2 3)\" = 12; test \"$(sh /workspace/total.sh --start 4)\" = 4",
            ],
            true,
        );
        eprintln!(
            "image replacement: real ENOSPC and interrupted seed recovered closed; exact-key replay after discarded completion and Controller restart preserved disk, StatefulSet, admitted boot, acknowledged state and same-thread verified work"
        );

        // Both transitions select the same split-storage configuration.
        let mut configuration: Value =
            serde_json::from_slice(&configuration.canonical_bytes().unwrap()).unwrap();
        configuration["storage"] = json!({"workspace":"volume","codex_home":"volume"});
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&configuration).unwrap())
                .unwrap();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .unwrap();
        let environment_claim = before
            .resources
            .handles()
            .iter()
            .find(|handle| {
                handle.kind == ResourceKind::PersistentVolumeClaim
                    && handle.scope == ResourceScope::Environment
            })
            .unwrap();
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let mut history = || {
            let connection = update::connection(&administration, &project, &environment);
            let response = update::rpc(
                &mut provider,
                &connection,
                "thread/read",
                json!({"threadId":thread,"includeTurns":true}),
            );
            assert!(response["thread"]["id"] == thread);
            let turns = response["thread"]["turns"].as_array().unwrap();
            assert!(turns.iter().all(|turn| {
                turn["id"].as_str().is_some_and(|id| !id.is_empty())
                    && turn["status"] == "completed"
                    && turn["completedAt"].as_i64().is_some()
                    && turn["error"].is_null()
            }));
            turns
                .iter()
                .map(|turn| turn["id"].clone())
                .collect::<Vec<_>>()
        };
        let retained_turns = history();
        assert!(retained_turns.len() == 2 && retained_turns[0] != retained_turns[1]);
        let before_migration = data();
        let mut prior_pod = replayed_pod["metadata"]["uid"].clone();
        let mut retained_volumes = None;
        for image in [&successor, &original_image] {
            command(
                &cli,
                &[
                    "stop",
                    "--project",
                    project.as_str(),
                    "--session",
                    "default",
                ],
                true,
            );
            let (selected, _) = crate::native_kubernetes::prepare_project_with_image_resolver::<
                Box<dyn std::error::Error>,
            >(
                root,
                configuration.clone(),
                &fixture.runtime,
                false,
                |_, _architecture| ImagePin::new(image.as_str()).map_err(Into::into),
            )
            .unwrap();
            let selected_roots = selected
                .image_root_layout
                .as_ref()
                .unwrap()
                .roots()
                .to_vec();
            assert!(
                selected.authentication.is_some(),
                "selected Codex sign-in is unavailable"
            );
            crate::native_kubernetes::publish_sources(&administration, &selected, false).unwrap();
            assert!(matches!(
                administration
                    .controller_admin(&ControllerAdminRequest::RegisterProject {
                        project: Box::new(selected),
                    })
                    .unwrap(),
                ControllerAdminResponse::ProjectRegistered { .. }
            ));
            command(
                &cli,
                &["launch", "--registered-project", project.as_str()],
                true,
            );
            cap.remember_tasks();
            let current_claims = claims(&fixture.deployment);
            assert!(
                kubectl(&[
                    "get",
                    "statefulset",
                    workload.name.as_str(),
                    "-n",
                    namespace
                ])["metadata"]["uid"]
                    == workload.uid.as_str()
            );
            let pod = kubectl(&["get", "pod", &pod_name, "-n", namespace]);
            assert!(pod["metadata"]["uid"] != prior_pod);
            prior_pod = pod["metadata"]["uid"].clone();
            assert!(pod["spec"]["nodeName"] == cap.pinned_node());
            assert_seed_completed(
                &pod,
                &kubectl(&[
                    "get",
                    "statefulset",
                    workload.name.as_str(),
                    "-n",
                    namespace,
                ]),
                image.as_str(),
                &selected_roots,
            );
            let container = pod["spec"]["containers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|container| container["name"] == "environment")
                .unwrap();
            assert_eq!(container["image"], image.as_str());
            let mounts = container["volumeMounts"].as_array().unwrap();
            let volumes = pod["spec"]["volumes"].as_array().unwrap();
            let mut mounted = json!({});
            for (path, subpath) in [
                ("/etc", "data/etc"),
                ("/workspace", "data"),
                ("/home/developer/.codex", "data"),
            ] {
                let mount = mounts
                    .iter()
                    .find(|mount| mount["mountPath"] == path)
                    .unwrap();
                assert!(mount["subPath"] == subpath && mount["readOnly"] != true);
                let volume = volumes
                    .iter()
                    .find(|volume| volume["name"] == mount["name"])
                    .unwrap();
                let claim = current_claims
                    .iter()
                    .find(|claim| {
                        claim["namespace"] == namespace
                            && claim["name"] == volume["persistentVolumeClaim"]["claimName"]
                    })
                    .unwrap();
                mounted[path] = json!({"mount":mount,"volume":volume,"claim":claim});
            }
            assert!(mounted["/etc"]["claim"]["uid"] == environment_claim.uid.as_str());
            assert!(
                mounted["/workspace"]["claim"]["uid"]
                    != mounted["/home/developer/.codex"]["claim"]["uid"]
            );
            let current_data = data();
            if let Some((claims, mounts, data)) = &retained_volumes {
                assert!(&current_claims == claims);
                assert!(&mounted == mounts);
                assert!(&current_data == data);
            } else {
                assert!(
                    current_claims.len() == before_claims.len() + 2
                        && before_claims
                            .iter()
                            .all(|claim| current_claims.contains(claim))
                );
                for path in ["/workspace", "/home/developer/.codex"] {
                    assert!(!before_claims.contains(&mounted[path]["claim"]));
                }
                // Migration can change inodes; acknowledged bytes must already survive it.
                assert!(
                    before_migration
                        .split(|byte| *byte == b'\n')
                        .take(4)
                        .eq(current_data.split(|byte| *byte == b'\n').take(4))
                );
                exec(
                    &project,
                    &[
                        "/bin/sh",
                        "-c",
                        "set -eu; test \"$(cat /etc/spacesuit-image-selection)\" = interrupted-replacement; test \"$(cat /etc/spacesuit-k11-after-completion)\" = acknowledged",
                    ],
                    true,
                );
            }
            retained_volumes = Some((current_claims, mounted, current_data));
            verify();
            assert!(history() == retained_turns);
        }
        assert_eq!(
            exec(
                &project,
                &[
                    "/bin/sh",
                    "-c",
                    "set -eu; test ! -e /etc/spacesuit-image-selection; test ! -e /etc/spacesuit-k11-after-completion; sha256sum /etc/os-release"
                ],
                true
            ),
            original_files
        );
        let second_change = exec(&project, &["sha256sum", "/workspace/total.sh"], true);
        assert!(
            model_command(
                &project,
                Some(&thread),
                "Extend total.sh to accept an optional leading --double flag that doubles the final sum, including any --start value. Preserve all existing behavior when --double is absent. Do not edit test_total.sh. Run the existing tests and check sh total.sh --double --start 7 2 3 prints 24."
            ) == thread
        );
        verify();
        assert_ne!(
            exec(&project, &["sha256sum", "/workspace/total.sh"], true),
            second_change,
            "resumed model made no new source change after volume-backed image replacement"
        );
        exec(
            &project,
            &[
                "/bin/sh",
                "-c",
                "set -eu; test \"$(sh /workspace/total.sh --start 7 2 3)\" = 12; test \"$(sh /workspace/total.sh --start 4)\" = 4; test \"$(sh /workspace/total.sh --double 2 3)\" = 10; test \"$(sh /workspace/total.sh --double)\" = 0; test \"$(sh /workspace/total.sh --double --start 7 2 3)\" = 24; test \"$(sh /workspace/total.sh --double --start 4)\" = 8",
            ],
            true,
        );
        let continued_turns = history();
        assert!(
            continued_turns.len() == retained_turns.len() + 1
                && continued_turns[..retained_turns.len()] == retained_turns
                && !retained_turns.contains(continued_turns.last().unwrap())
        );
        eprintln!(
            "image replacement: separate workspace and Codex-home claims, mounts and acknowledged state survived offline image replacement; original thread retained history and made another verified edit"
        );
    }));
    let cleanup = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(cap) = &mut cap {
            cap.assert_certain();
            // Retained removal stops all writers without deleting the mounted
            // claim. An unfinished replacement may refuse it: preserve the cap.
            assert_eq!(
                remove_command(&name, &["--retain-state", "--yes"])["complete"],
                true
            );
            cap.detach();
        }
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
        if let Some(cap) = &mut cap {
            cap.delete_image();
        }
    }));
    if let Err(failure) = cleanup {
        if let Some(cap) = &cap {
            cap.recovery();
        }
        std::panic::resume_unwind(failure);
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
