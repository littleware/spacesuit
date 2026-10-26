//! K19: independent model and package failures, retained task, and real recovery.
use super::*;
use controller_loss::{Client, TESTS, api::Partition, identity};
use spacesuit_core::configuration::Digest;
use spacesuit_provider_kubernetes::{KubernetesRuntimeProvider, ObjectName};
use std::time::Instant;

#[derive(Clone, Copy, Eq, PartialEq)]
enum Upstream {
    Model,
    Package,
}

#[test]
#[ignore = "requires the owned k3d reference cell, imported candidate, and selected Codex authentication"]
fn model_outage_preserves_process_and_resumes_same_task_without_replay() {
    run(Upstream::Model);
}

#[test]
#[ignore = "requires the owned k3d reference cell, imported candidate, and selected Codex authentication"]
fn package_outage_preserves_verified_runtime_and_recovers_real_preparation() {
    run(Upstream::Package);
}

fn run(upstream: Upstream) {
    let name = Id::new(match upstream {
        Upstream::Model => "wp026-k19-model-outage",
        Upstream::Package => "wp026-k19-package-outage",
    })
    .unwrap();
    let project = Id::new(format!("{name}-selection")).unwrap();
    let store = OperationsStore::for_current_user().unwrap();
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    let mut installed = None;
    let mut partition = None;
    let mut fault_active = false;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        installed = Some(installed_fixture(name.as_str(), false));
        let fixture = installed.as_ref().unwrap();
        store
            .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
            .unwrap();
        register_model_project(fixture, &project, "default-allow", None);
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
                "sh",
                "-c",
                "set -eu; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$1\" > /workspace/test_total.sh; git -C /workspace add total.sh test_total.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture",
                "fixture",
                TESTS,
            ],
            true,
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], false);
        let immutable = format!(
            "{}  /workspace/test_total.sh\n",
            &Digest::of_text(TESTS).as_str()[7..]
        )
        .into_bytes();
        let thread = model_command(
            &project,
            None,
            "Fix total.sh to print the sum of all integer arguments, or zero with no arguments. Keep it a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        assert!(exec(&project, &["sha256sum", "/workspace/test_total.sh"], true) == immutable);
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
        let current = update::connection(&administration, &project, &environment);
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let before = identity(&mut provider, &current);
        let before_claims = claims(&fixture.deployment);
        let controller = fixture
            .client
            .select_pod(
                &fixture.deployment,
                &fixture.deployment.system_namespace,
                &ObjectName::new("controller-0").unwrap(),
                &ObjectName::new("controller").unwrap(),
            )
            .unwrap();
        let selected = match upstream {
            Upstream::Model => live_inputs::selected(fixture, &current),
            Upstream::Package => controller.clone(),
        };
        let tunnel = crate::RemoteTunnel::start(
            provider.clone(),
            current.resources.clone(),
            current.process.clone(),
            std::env::current_dir().unwrap(),
        )
        .unwrap();
        let mut client = Client::connect(&tunnel, &thread);
        client.resume(&thread);
        let mut expected_turns = client.turns(&thread);
        assert!(!expected_turns.is_empty());
        partition = Some(Partition::external_https(fixture, selected));
        let fault = partition.as_ref().unwrap();
        // The helper owns and pins the exact original Pod network namespace.
        // Arm cleanup before installation because installation may partially fail.
        fault_active = true;
        fault.block(fixture);
        let mut pending_model_turn = None;
        match upstream {
            Upstream::Model => {
                let turn = client.turn(&thread, "Run sh test_total.sh. If it succeeds, append exactly one line resumed to /workspace/outage-work. Do not edit any other files.");
                // Establish the actual network fault, rather than requiring the
                // official client's retry policy to expire before restoration.
                let deadline = Instant::now() + Duration::from_secs(30);
                while !fault.traffic_observed(fixture) {
                    assert!(Instant::now() < deadline, "model outage matched no traffic");
                    std::thread::sleep(Duration::from_millis(100));
                }
                let pending = client.turns(&thread);
                assert_eq!(pending.len(), expected_turns.len() + 1);
                assert_eq!(&pending[..expected_turns.len()], expected_turns.as_slice());
                assert_eq!(pending.last().unwrap()[0], turn);
                let state = client.request(
                    "thread/read",
                    json!({"threadId":thread,"includeTurns":false}),
                );
                assert_eq!(
                    state.pointer("/thread/status/type").and_then(Value::as_str),
                    Some("active")
                );
                exec(
                    &project,
                    &["sh", "-c", "test ! -e /workspace/outage-work"],
                    true,
                );
                pending_model_turn = Some(turn);
                eprintln!(
                    "K19 model outage: denied HTTPS traffic observed; exact turn remains active with no work marker"
                );
            }
            Upstream::Package => {
                request_update(&project);
                let deadline = Instant::now() + Duration::from_secs(150);
                loop {
                    let status = update_status(&administration, &project, &environment);
                    if status.phase == crate::CodexUpdatePhase::Failed {
                        assert_eq!(
                            status.reason.as_deref(),
                            Some("the official Codex release channel is unavailable")
                        );
                        assert_eq!(
                            status.current_release.as_deref(),
                            Some(current.runtime.release.as_str())
                        );
                        break;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "package outage did not produce a bounded dependency failure"
                    );
                    std::thread::sleep(Duration::from_secs(1));
                }
                // A different dependency remains useful while release retrieval
                // fails: execute real model work on the exact existing thread.
                let turn = client.turn(&thread, "Run sh test_total.sh. If it succeeds, append exactly one line protected to /workspace/outage-work. Do not edit any other files.");
                client.finish(&turn, "completed");
                expected_turns.push(json!([turn, "completed"]));
                assert_eq!(client.turns(&thread), expected_turns);
                assert_eq!(
                    exec(&project, &["cat", "/workspace/outage-work"], true),
                    b"protected\n"
                );
                assert_eq!(
                    update_status(&administration, &project, &environment).phase,
                    crate::CodexUpdatePhase::Failed
                );
            }
        }
        fault.check(fixture);
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        assert_eq!(
            identity(&mut provider, &current),
            before,
            "upstream outage replaced a retained process or boot"
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        fault.restore(fixture);
        fault_active = false;
        if let Some(turn) = pending_model_turn {
            // The selected Codex 0.157.0 allows five stream retries, a 300 s
            // stream idle timeout and 15 s connection attempts. This is a hang
            // guard for that policy, not a recovery latency requirement.
            client.finish_with_timeout(&turn, "completed", Duration::from_secs(6 * (300 + 15)));
            expected_turns.push(json!([turn, "completed"]));
            assert_eq!(
                exec(&project, &["cat", "/workspace/outage-work"], true),
                b"resumed\n"
            );
        }
        assert_eq!(
            client.turns(&thread),
            expected_turns,
            "restoration replayed a previous turn"
        );
        if upstream == Upstream::Package {
            // Keep this same official thread busy during the real retry. Package
            // preparation must succeed without activating over retained work.
            client.request("thread/shellCommand", json!({"threadId":thread,"command":"while ! test -f /workspace/outage-release; do sleep 1; done","timeoutMs":600000}));
            let held_turns = client.turns(&thread);
            assert_eq!(held_turns.len(), expected_turns.len() + 1);
            assert_eq!(
                &held_turns[..expected_turns.len()],
                expected_turns.as_slice()
            );
            let held_turn = held_turns.last().unwrap()[0].clone();
            let busy = client.request(
                "thread/read",
                json!({"threadId":thread,"includeTurns":false}),
            );
            assert_eq!(
                busy.pointer("/thread/status/type").and_then(Value::as_str),
                Some("active")
            );
            request_update(&project);
            let deadline = Instant::now() + Duration::from_secs(270);
            let mut retry_started = false;
            loop {
                let status = update_status(&administration, &project, &environment);
                if status.phase != crate::CodexUpdatePhase::Failed {
                    retry_started = true;
                } else {
                    assert!(!retry_started, "restored package preparation failed");
                }
                assert_ne!(
                    status.phase,
                    crate::CodexUpdatePhase::Applied,
                    "package activated over protected work"
                );
                if status.phase == crate::CodexUpdatePhase::Deferred {
                    assert_eq!(
                        status.available_release.as_deref(),
                        Some(setting("SPACESUIT_K8S_CODEX_RELEASE").as_str())
                    );
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "real package preparation did not recover"
                );
                std::thread::sleep(Duration::from_secs(1));
            }
            // Verify the actual downloaded, staged artifact selected by the
            // Controller, not only an available-release status.
            let digest = setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST");
            let staged = format!(
                "/opt/spacesuit/codex-package-runtime-{:.24}/.spacesuit-runtime.json",
                &digest[7..]
            );
            exec(
                &project,
                &[
                    "sh",
                    "-c",
                    "set -eu; for i in $(seq 1 60); do if test -f \"$1\"; then jq -e --arg digest \"$2\" '.packageDigest == $digest' \"$1\" >/dev/null; exit 0; fi; sleep 1; done; exit 1",
                    "fixture",
                    &staged,
                    &digest,
                ],
                true,
            );
            exec(&project, &["touch", "/workspace/outage-release"], true);
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let state = client.request(
                    "thread/read",
                    json!({"threadId":thread,"includeTurns":false}),
                );
                if state.pointer("/thread/status/type").and_then(Value::as_str) == Some("idle") {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "protected package witness did not finish"
                );
                std::thread::sleep(Duration::from_millis(100));
            }
            expected_turns.push(json!([held_turn, "completed"]));
            assert_eq!(
                client.turns(&thread),
                expected_turns,
                "package retry replayed retained task work"
            );
        }
        let turn = client.turn(&thread, "Run sh test_total.sh. If it succeeds, append exactly one line recovered to /workspace/outage-work. Do not edit any other files.");
        client.finish(&turn, "completed");
        expected_turns.push(json!([turn, "completed"]));
        assert_eq!(
            client.turns(&thread),
            expected_turns,
            "upstream recovery replayed task work"
        );
        let expected: &[u8] = if upstream == Upstream::Model {
            b"resumed\nrecovered\n"
        } else {
            b"protected\nrecovered\n"
        };
        assert_eq!(
            exec(&project, &["cat", "/workspace/outage-work"], true),
            expected
        );
        exec(&project, &["sh", "/workspace/test_total.sh"], true);
        assert!(exec(&project, &["sha256sum", "/workspace/test_total.sh"], true) == immutable);
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        assert_eq!(
            identity(&mut provider, &current),
            before,
            "recovery replaced the retained process or boot"
        );
        assert_eq!(claims(&fixture.deployment), before_claims);
        eprintln!(
            "K19 {} outage: verified dependency outage; unchanged Controller/environment/process/claims; same-thread real useful work recovered with no replay",
            if upstream == Upstream::Model {
                "model"
            } else {
                "package"
            }
        );
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if fault_active {
            partition
                .as_ref()
                .unwrap()
                .restore(installed.as_ref().unwrap());
        }
    }));
    if restored.is_err() {
        partition.as_ref().unwrap().report_cleanup_failure();
    }
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert_eq!(remove_command(&name, &["--yes"])["complete"], true);
        }
    }));
    assert_eq!(object_identities(&["get", "nodes,namespaces,pv"]), original);
    assert!(load(&store, &name).unwrap().is_none());
    assert!(store.read_project_runtime(&project).unwrap().is_none());
    assert_profiles_removed(&original);
    assert!(removed.is_ok(), "K19 owned installation cleanup failed");
    if let Err(failure) = result {
        std::panic::resume_unwind(failure);
    }
}

fn request_update(project: &Id) {
    command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "codex",
            "--registered-project",
            project.as_str(),
            "--format",
            "json",
            "update",
        ],
        true,
    );
}

fn update_status(
    administration: &crate::KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
) -> crate::CodexUpdateStatus {
    let ControllerAdminResponse::CodexUpdateStatus { status } = administration
        .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
            project_id: project.clone(),
            environment_id: environment.clone(),
        })
        .unwrap()
    else {
        panic!("Controller update status unavailable")
    };
    status
}
