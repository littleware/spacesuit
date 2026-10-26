//! Actual Mac PTY counterparts to the recovered Windows console adapters.
use super::*;
use serde_json::Value;
use std::time::Instant;

pub(super) fn terminal(arguments: &[&str]) -> NativeCommand {
    let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/installation/live_tests/clients/mac-terminal.py");
    let mut argv = vec!["-B", adapter.to_str().unwrap()];
    argv.extend_from_slice(arguments);
    fixture_command(&setting("SPACESUIT_K8S_TEST_PYTHON"), &argv)
}

pub(super) fn resize(alias: &str) {
    let working = std::env::temp_dir().join(unique_id("spacesuit-tty").unwrap().as_str());
    std::fs::create_dir(&working).unwrap();
    let result_path = working.join("result.json");
    let outcome = terminal(&[
        "resize",
        "--alias",
        alias,
        "--cwd",
        working.to_str().unwrap(),
        "--result",
        result_path.to_str().unwrap(),
    ])
    .run_supervised_secret(
        zeroize::Zeroizing::default(),
        SupervisionLimits::new(4096, 4096, Duration::from_secs(105)).unwrap(),
        CancellationToken::default(),
    );
    let bytes = std::fs::read(&result_path);
    if result_path.exists() {
        std::fs::remove_file(result_path).unwrap();
    }
    std::fs::remove_dir(working).expect("owned terminal cleanup failed");
    let result: Value = serde_json::from_slice(&bytes.expect("terminal result missing")).unwrap();
    eprintln!("K05 native Mac SSH terminal: {result}");
    let outcome = outcome.unwrap();
    assert_eq!(outcome.termination, SupervisedTermination::Natural);
    assert_eq!(
        outcome.process,
        NativeProcessTermination::Exit { exit_code: 0 }
    );
    assert_eq!(result["passed"], true);
    assert_eq!(result["sameShell"], true);
    assert_eq!(result["forcedCleanup"], false);
}

pub(super) fn codex_console(
    project: &Id,
    thread: &str,
    continuation: Option<(&str, &mut dyn FnMut() -> bool)>,
) -> f64 {
    let (prompt, completed) =
        continuation.expect("Mac continuation requires independent useful-work verification");
    let working = std::env::temp_dir().join(unique_id("spacesuit-native").unwrap().as_str());
    std::fs::create_dir(&working).unwrap();
    let result_path = working.join("result.json");
    let completion_path = working.join("completion");
    let pending = working.join("completion.pending");
    let run = || {
        terminal(&[
            "console",
            "--cli",
            &setting("SPACESUIT_K8S_TEST_CLI"),
            "--project",
            project.as_str(),
            "--thread",
            thread,
            "--prompt",
            prompt,
            "--cwd",
            working.to_str().unwrap(),
            "--result",
            result_path.to_str().unwrap(),
            "--completion",
            completion_path.to_str().unwrap(),
        ])
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(4096, 4096, Duration::from_secs(345)).unwrap(),
            CancellationToken::default(),
        )
    };
    let (observation, publication, outcome) = std::thread::scope(|scope| {
        let child = scope.spawn(run);
        let observation = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let deadline = Instant::now() + Duration::from_secs(300);
            loop {
                assert!(
                    !child.is_finished(),
                    "native Mac client exited before verified completion"
                );
                if completed() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "native Mac continuation timed out"
                );
                std::thread::sleep(Duration::from_secs(2));
            }
        }));
        let publication = std::fs::write(
            &pending,
            if observation.is_ok() {
                "complete"
            } else {
                "abort"
            },
        )
        .and_then(|()| std::fs::rename(&pending, &completion_path));
        (observation, publication, child.join())
    });
    let bytes = std::fs::read(&result_path);
    for path in [&result_path, &completion_path, &pending] {
        if path.exists() {
            std::fs::remove_file(path).unwrap();
        }
    }
    std::fs::remove_dir(working).expect("owned native client cleanup failed");
    let result: Value = serde_json::from_slice(&bytes.expect("native Mac result missing")).unwrap();
    eprintln!("K23 native Mac client: {result}");
    publication.unwrap();
    observation.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    let outcome = outcome.unwrap().unwrap();
    assert_eq!(outcome.termination, SupervisedTermination::Natural);
    assert_eq!(
        outcome.process,
        NativeProcessTermination::Exit { exit_code: 0 }
    );
    for key in [
        "passed",
        "promptSubmitted",
        "completionObserved",
        "configuredThreadSeen",
    ] {
        assert_eq!(result[key], true, "native Mac assertion: {key}");
    }
    assert_eq!(result["forcedCleanup"], false);
    result["readyMs"]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .unwrap()
}
