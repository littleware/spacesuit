//! TC-ACC-BACKEND-KUBERNETES-001 K11 subset: interrupted offline replacement
//! through the installed Controller, followed by discarded completion and replay.
//! Imported image selection and default mode do not qualify all of K11.
use super::*;
use spacesuit_core::{
    backend::RuntimeResources, configuration::Digest, runtime_control::FreshOutcome,
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, ObjectName, ResourceKind, ResourceScope,
};
use std::time::Instant;

const TESTS: &str = "set -eu\ntest \"$(sh /workspace/total.sh 2 3)\" = 5\ntest \"$(sh /workspace/total.sh)\" = 0\ntest \"$(sh /workspace/total.sh -4 7 1)\" = 4\n";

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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let fixture = installed_fixture(name.as_str(), false);
        fixture
            .store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        let mut prepared = register_model_project(&fixture, &project, "default-allow", None);
        assert_ne!(prepared.image, successor);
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
        // Native public selection requires an anonymously available image.
        // Only this prepared registration boundary uses the private imported pin.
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
            project_id: project.clone(),
            environment_instance: Default::default(),
            idempotency_key: key.clone(),
            desktop_public_key: Some(desktop_public_key),
        };
        let query = ControllerAdminRequest::QueryLaunch {
            idempotency_key: key.clone(),
        };
        let receipt = |request| match administration.controller_admin(request).unwrap() {
            ControllerAdminResponse::Launch { receipt, .. } => receipt,
            _ => panic!("registered replacement did not return a launch receipt"),
        };
        let admitted = receipt(&launch);
        assert_eq!(admitted.outcome, FreshOutcome::Pending);
        assert!(admitted.operation_id.is_some());
        let deadline = Instant::now() + Duration::from_secs(300);
        let mut interrupted_pod = None;
        let completed_digest = loop {
            let pod = kubectl(&[
                "get",
                "pod",
                &pod_name,
                "-n",
                namespace,
                "--ignore-not-found",
            ]);
            if interrupted_pod.is_none()
                && let Some(seed) = pod["status"]["initContainerStatuses"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|status| status["name"] == "image-seed")
                && seed["lastState"]["terminated"]["exitCode"] == 73
                && seed["restartCount"]
                    .as_u64()
                    .is_some_and(|count| count >= 1)
                && seed["state"]["terminated"].is_null()
            {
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
                assert!(primary["state"]["waiting"].is_object() && primary["started"] != true);
                interrupted_pod = Some(pod["metadata"]["uid"].clone());
            }
            let response = receipt(&query);
            assert_eq!(response.idempotency_key, key);
            assert_eq!(response.operation_id, admitted.operation_id);
            match response.outcome {
                FreshOutcome::Pending => {}
                FreshOutcome::Created => {
                    assert!(
                        interrupted_pod.is_some(),
                        "seed interruption was not witnessed"
                    );
                    // Simulate losing completion at the native admin boundary:
                    // hash only for comparison, discard without importing/publishing.
                    break Digest::of_bytes(&serde_json::to_vec(&response).unwrap());
                }
                outcome => panic!("replacement ended {outcome:?}; do not replay under a new key"),
            }
            assert!(
                Instant::now() < deadline,
                "original replacement operation did not complete"
            );
            std::thread::sleep(Duration::from_millis(250));
        };
        let completed = update::connection(&administration, &project, &environment);
        assert_eq!(completed.resources.image(), &successor);
        assert!(
            completed.ssh.host_public_key == before.ssh.host_public_key,
            "SSH host identity changed"
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        let primary = kubectl(&["get", "pod", &pod_name, "-n", namespace]);
        assert_ne!(Some(primary["metadata"]["uid"].clone()), interrupted_pod);
        assert!(primary["spec"]["initContainers"].is_null());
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
        for request in [&launch, &query] {
            let replay = receipt(request);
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
        verify();
        let replayed_pod = kubectl(&["get", "pod", &pod_name, "-n", namespace]);
        assert_eq!(replayed_pod["metadata"]["uid"], primary["metadata"]["uid"]);
        assert!(replayed_pod["spec"]["initContainers"].is_null());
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
            "image replacement: interrupted seed recovered closed; exact-key replay after discarded completion and Controller restart preserved disk, StatefulSet, admitted boot, acknowledged state and same-thread verified work"
        );
    }));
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
