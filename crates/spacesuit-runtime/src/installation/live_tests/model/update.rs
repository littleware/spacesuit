//! TC-ACC-BACKEND-KUBERNETES-001 K23: Controller updates with a real retained thread.
use super::*;
use spacesuit_core::{backend::RuntimeResources, configuration::Digest};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, ResourceKind, ResourceScope,
};
use std::time::Instant;

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;

pub(super) fn connection(
    administration: &crate::KubernetesControllerAdministration,
    project: &Id,
    environment: &Id,
) -> Connection {
    match administration
        .controller_admin(&ControllerAdminRequest::EnvironmentConnection {
            project_id: project.clone(),
            environment_id: environment.clone(),
        })
        .unwrap()
    {
        ControllerAdminResponse::EnvironmentConnection { connection } => *connection,
        _ => panic!("registered managed app-server connection is unavailable"),
    }
}

pub(super) fn rpc(
    provider: &mut KubernetesRuntimeProvider,
    connection: &Connection,
    method: &str,
    params: Value,
) -> Value {
    // Official responses may contain private history. Consume in memory only;
    // app_server_requests returns bounded, redacted errors on failure.
    crate::tunnel::app_server_requests_bounded(
        provider,
        &connection.resources,
        &connection.process,
        &[(method, params)],
        usize::try_from(MODEL_OUTPUT_BYTES).unwrap(),
    )
    .unwrap_or_else(|error| panic!("official {method} failed: {error}"))
    .pop()
    .expect("one official response")
}

pub(super) fn continue_after_idle_update(fixture: &InstalledFixture, project: &Id, thread: &str) {
    let expected_release = setting("SPACESUIT_K8S_CODEX_RELEASE");
    let expected_digest = Digest::try_from(setting("SPACESUIT_K8S_CODEX_PACKAGE_DIGEST")).unwrap();
    let administration =
        crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
    let environment = Id::new(
        spacesuit_core::environment::derive_environment_id(project.as_str(), &Default::default())
            .unwrap(),
    )
    .unwrap();
    let before = connection(&administration, project, &environment);
    let pod_uid = before
        .resources
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute)
        .expect("current primary Pod")
        .uid
        .clone();
    assert_eq!(
        spacesuit_core::codex::is_newer(&expected_release, &before.runtime.release),
        Some(true)
    );
    let before_claims = claims(&fixture.deployment);
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    let resumed = rpc(
        &mut provider,
        &before,
        "thread/resume",
        json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
    );
    assert_eq!(
        resumed.pointer("/thread/id").and_then(Value::as_str),
        Some(thread)
    );
    // A bounded user-shell turn supplies deterministic busy work while the
    // actual Controller downloads and prepares its selected official package.
    rpc(
        &mut provider,
        &before,
        "thread/shellCommand",
        json!({"threadId":thread,"command":"while ! test -f /workspace/release-update-hold; do sleep 1; done","timeoutMs":300000}),
    );
    let busy = rpc(
        &mut provider,
        &before,
        "thread/read",
        json!({"threadId":thread,"includeTurns":false}),
    );
    assert_eq!(
        busy.pointer("/thread/status/type").and_then(Value::as_str),
        Some("active")
    );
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
    let staged_path = format!(
        "/opt/spacesuit/codex-package-runtime-{:.24}/.spacesuit-runtime.json",
        &expected_digest.as_str()[7..]
    );
    let staged_identity = exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "set -eu; for attempt in $(seq 1 180); do if test -f \"$1\"; then jq -e --arg digest \"$2\" '.packageDigest == $digest' \"$1\" >/dev/null; stat -c '%d:%i:%Y' \"$1\"; exit 0; fi; sleep 1; done; exit 1",
            "wait-for-staging",
            &staged_path,
            expected_digest.as_str(),
        ],
        true,
    );
    let staged = connection(&administration, project, &environment);
    assert_eq!(staged.process, before.process);
    assert_eq!(staged.runtime, before.runtime);
    let busy = rpc(
        &mut provider,
        &before,
        "thread/read",
        json!({"threadId":thread,"includeTurns":false}),
    );
    assert_eq!(
        busy.pointer("/thread/status/type").and_then(Value::as_str),
        Some("active")
    );
    eprintln!(
        "model update: verified official package staged while the retained managed thread stayed busy on the original process"
    );
    exec(project, &["touch", "/workspace/release-update-hold"], true);
    let deadline = Instant::now() + Duration::from_secs(300);
    let mut last_report = None;
    loop {
        let ControllerAdminResponse::CodexUpdateStatus { status } = administration
            .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                project_id: project.clone(),
                environment_id: environment.clone(),
            })
            .unwrap()
        else {
            panic!("Controller update status is unavailable")
        };
        let report = (status.phase, status.reason.clone());
        if last_report.as_ref() != Some(&report) {
            eprintln!(
                "model update: Controller phase {:?}; reason {:?}",
                report.0, report.1
            );
            last_report = Some(report);
        }
        assert_ne!(
            status.phase,
            crate::CodexUpdatePhase::Failed,
            "Controller preparation failed: {:?}",
            status.reason
        );
        if status.phase == crate::CodexUpdatePhase::Applied {
            assert_eq!(
                status.current_release.as_deref(),
                Some(expected_release.as_str())
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Controller did not activate the package at observed idle: {:?}",
            status.reason
        );
        std::thread::sleep(Duration::from_secs(3));
    }
    let after = connection(&administration, project, &environment);
    assert_eq!(
        after.resources.primary_ownership(),
        before.resources.primary_ownership()
    );
    assert!(before.resources.compute_instance_id().is_some());
    assert_eq!(
        after.resources.compute_instance_id(),
        before.resources.compute_instance_id()
    );
    assert_eq!(
        after
            .resources
            .handles()
            .iter()
            .find(
                |handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute
            )
            .expect("same primary Pod")
            .uid,
        pod_uid
    );
    assert_eq!(claims(&fixture.deployment), before_claims);
    assert!(after.process.process_generation > before.process.process_generation);
    assert_eq!(after.process.runtime_digest, expected_digest);
    assert_eq!(after.runtime.release, expected_release);
    assert_eq!(
        exec(project, &["stat", "-c", "%d:%i:%Y", &staged_path], true),
        staged_identity
    );
    exec(project, &["rm", "/workspace/release-update-hold"], true);
    exec(project, &["python3", "-m", "unittest", "-v"], true);
    let tests_digest = exec(project, &["sha256sum", "/workspace/test_total.py"], true);
    let code_digest = exec(project, &["sha256sum", "/workspace/total.py"], true);
    let resumed = rpc(
        &mut provider,
        &after,
        "thread/resume",
        json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
    );
    assert_eq!(
        resumed.pointer("/thread/id").and_then(Value::as_str),
        Some(thread)
    );
    // The completion notice is a retained user-shell result, with no model
    // invocation. Inspect only its expected output and never print history.
    let notice = format!(
        "Spacesuit: Codex updated from {} to {}. Your conversation is ready to continue.",
        before.runtime.release, expected_release
    );
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let history = rpc(
            &mut provider,
            &after,
            "thread/read",
            json!({"threadId":thread,"includeTurns":true}),
        );
        let notices = history
            .pointer("/thread/turns")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .flat_map(|turn| turn["items"].as_array().into_iter().flatten())
            .filter(|item| {
                item["type"] == "commandExecution"
                    && item["source"] == "userShell"
                    && item["aggregatedOutput"]
                        .as_str()
                        .is_some_and(|output| output.trim_end_matches('\n') == notice)
                    && item["status"] == "completed"
                    && item["exitCode"] == 0
            })
            .count();
        if notices > 0 {
            assert_eq!(notices, 1);
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the updated thread has no completion notice"
        );
        std::thread::sleep(Duration::from_secs(2));
    }
    let started = rpc(
        &mut provider,
        &after,
        "turn/start",
        json!({
            "threadId":thread,"input":[{"type":"text","text":"Extend total.py with an optional keyword-only factor argument defaulting to one. Return start plus factor times the sum of values. Keep the change minimal, preserve test_total.py, and run python3 -m unittest -v. Also verify total([2,3], start=7, factor=2) == 17."}],
            "approvalPolicy":"never", "sandboxPolicy":{"type":"dangerFullAccess"}
        }),
    );
    let turn = started
        .pointer("/turn/id")
        .and_then(Value::as_str)
        .expect("actual managed turn")
        .to_owned();
    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        let history = rpc(
            &mut provider,
            &after,
            "thread/read",
            json!({"threadId":thread,"includeTurns":true}),
        );
        let status = history
            .pointer("/thread/turns")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|entry| entry["id"].as_str() == Some(&turn))
            .and_then(|entry| entry["status"].as_str());
        if status == Some("completed") {
            break;
        }
        assert!(
            !matches!(status, Some("failed" | "interrupted")),
            "managed model turn did not complete; private history was discarded"
        );
        assert!(
            Instant::now() < deadline,
            "managed model turn exceeded its bound"
        );
        std::thread::sleep(Duration::from_secs(2));
    }
    assert_ne!(
        exec(project, &["sha256sum", "/workspace/total.py"], true),
        code_digest
    );
    assert_eq!(
        exec(project, &["sha256sum", "/workspace/test_total.py"], true),
        tests_digest
    );
    exec(project, &["python3", "-m", "unittest", "-v"], true);
    exec(
        project,
        &[
            "python3",
            "-c",
            "from total import total; assert total([2,3], start=7, factor=2)==17; assert total([], start=4, factor=3)==4; assert total([2,3])==5",
        ],
        true,
    );
    eprintln!(
        "model update: Controller idle activation preserved the Pod, claims, Python and upstream thread; one retained notice and a third independently verified edit passed"
    );
}
