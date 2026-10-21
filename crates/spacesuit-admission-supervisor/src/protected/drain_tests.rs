//! TC-ACC-BACKEND-KUBERNETES-001 K23: non-escalating shutdown of the owned lifetime.
use super::*;
use std::io::BufRead;

#[test]
fn runtime_stop_requests_the_owned_childs_hup_drain_once() {
    let mut child = Command::new("/bin/sh")
        .args([
            "-c",
            "trap 'exit 42' HUP; trap 'exit 43' TERM; printf 'ready\\n'; read -r input",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready, "ready\n");
    let nonce = digest(b"test boot");
    let artifact = digest(b"test runtime");
    let mut boot = Boot {
        nonce: nonce.clone(),
        identity: digest(b"test supervisor"),
        prepared: None,
        admitted: Some(OpenRequest {
            admission_nonce_digest: nonce.clone(),
            runtime_artifact_digest: artifact.clone(),
            process_generation: 1,
            admission_attempt_token: digest(b"test attempt"),
        }),
        runtime: Some(procfs::RuntimeProcess {
            pid: child.id(),
            start_time_ticks: procfs::process_start(Path::new("/proc"), child.id()).unwrap(),
            executable: procfs::Executable::read(
                &Path::new("/proc").join(child.id().to_string()).join("exe"),
            )
            .unwrap(),
            artifact,
            running: true,
        }),
        runtime_pidfd: Some(
            pidfd_open(
                Pid::from_raw(child.id() as i32).unwrap(),
                PidfdFlags::empty(),
            )
            .unwrap(),
        ),
        process_generation: 1,
        stopping_runtime: false,
        ssh_pid: None,
        child_events: None,
    };
    for _ in 0..2 {
        assert!(matches!(
            boot.stop_runtime(RuntimeStopRequest {
                admission_nonce_digest: nonce.clone(),
                process_generation: 1
            })
            .unwrap(),
            Response::Accepted {}
        ));
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if std::time::Instant::now() >= deadline {
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    // This exact test child is the only cleanup target, including on failure.
    if status.is_none() {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    assert_eq!(status.and_then(|status| status.code()), Some(42));
}
