//! TC-SEC-BACKEND-KUBERNETES-001 / TC-CON-BACKEND-KUBERNETES-001.
//! Real Linux PID-1 behavior in an isolated, credential-free Docker harness.
//! This does not establish Pod user namespaces, network admission or useful work.
use spacesuit_admission_supervisor::{
    AdmissionState, CloseRequest, EXECUTABLE, Inspection, OpenRequest, RuntimeStartRequest,
    RuntimeStopRequest, digest,
};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Fixture {
    context: String,
    image: String,
    container: String,
    ownership: String,
}

impl Fixture {
    fn docker(&self, arguments: &[&str], input: Option<&[u8]>) -> Output {
        let mut child = Command::new("docker")
            .args(["--context", &self.context])
            .args(arguments)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        if let Some(input) = input {
            child.stdin.take().unwrap().write_all(input).unwrap();
        }
        child.wait_with_output().unwrap()
    }

    fn success(&self, arguments: &[&str], input: Option<&[u8]>) -> Vec<u8> {
        let output = self.docker(arguments, input);
        assert!(
            output.status.success(),
            "fixture command failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn inspection(&self) -> Inspection {
        serde_json::from_slice(&self.success(
            &["exec", &self.container, EXECUTABLE, "inspect-primary"],
            None,
        ))
        .unwrap()
    }

    fn call(&self, action: &str, body: &impl serde::Serialize) -> Output {
        self.docker(
            &["exec", "--interactive", &self.container, EXECUTABLE, action],
            Some(&serde_json::to_vec(body).unwrap()),
        )
    }

    fn canaries(&self) -> [bool; 4] {
        serde_json::from_slice(&self.success(
            &["exec", &self.container, "/spacesuit-test/read-canaries"],
            None,
        ))
        .unwrap()
    }

    fn admitted(&self) -> Inspection {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let inspection = self.inspection();
            if inspection.complete && inspection.app_server_processes.len() == 1 {
                assert_eq!(inspection.state, AdmissionState::Open);
                return inspection;
            }
            assert!(
                Instant::now() < deadline,
                "service inspection did not become complete"
            );
            thread::sleep(Duration::from_millis(25));
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.container.is_empty() {
            return;
        }
        let owned = self.docker(
            &[
                "inspect",
                "--format",
                "{{index .Config.Labels \"dev.spacesuit.wp026-fixture\"}}",
                &self.container,
            ],
            None,
        );
        if owned.status.success() && String::from_utf8_lossy(&owned.stdout).trim() == self.ownership
        {
            let _ = self.docker(&["rm", "--force", &self.container], None);
        }
    }
}

#[test]
#[ignore = "requires explicit local Docker context, base-image pin and freshly built supervisor image"]
fn closed_boot_excludes_disk_code_and_restarts_closed_after_child_failure() {
    let context = std::env::var("SPACESUIT_WP026_DOCKER_CONTEXT").expect("explicit Docker context");
    let base = std::env::var("SPACESUIT_WP026_BASE_IMAGE").expect("explicit qualified base image");
    let build =
        std::env::var("SPACESUIT_WP026_SUPERVISOR_BUILD").expect("fresh helper-builder image");
    let mut nonce = [0; 16];
    getrandom::getrandom(&mut nonce).unwrap();
    let ownership = format!("supervisor-{}", &digest(&nonce)[7..31]);
    let image = format!("spacesuit-supervisor-fixture:{ownership}");
    let mut fixture = Fixture {
        context,
        image,
        container: String::new(),
        ownership,
    };
    fixture.success(
        &[
            "build",
            "--quiet",
            "--file",
            &format!("{}/tests/fixtures/Dockerfile", env!("CARGO_MANIFEST_DIR")),
            "--build-arg",
            &format!("BASE_IMAGE={base}"),
            "--build-arg",
            &format!("SUPERVISOR_BUILD={build}"),
            "--tag",
            &fixture.image,
            env!("CARGO_MANIFEST_DIR"),
        ],
        None,
    );
    let created = fixture.success(
        &[
            "run",
            "--detach",
            "--name",
            &format!("spacesuit-{}", fixture.ownership),
            "--label",
            &format!("dev.spacesuit.wp026-fixture={}", fixture.ownership),
            "--network",
            "none",
            "--user",
            "1000:1000",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--read-only",
            "--tmpfs",
            "/tmp:rw,mode=1777",
            "--tmpfs",
            "/run:rw,uid=1000,gid=1000,mode=0700",
            "--tmpfs",
            "/workspace:rw,uid=1000,gid=1000,mode=0700",
            "--tmpfs",
            "/home/developer:rw,uid=1000,gid=1000,mode=0700",
            &fixture.image,
        ],
        None,
    );
    fixture.container = String::from_utf8(created).unwrap().trim().to_owned();
    assert_eq!(fixture.container.len(), 64);
    let first = fixture.inspection();
    assert_eq!(first.state, AdmissionState::Closed);
    assert!(first.complete && first.app_server_processes.is_empty());
    assert_eq!(first.process_generation, 0);
    assert_eq!(first.security.uid, 1000);
    assert_eq!(first.security.gid, 1000);
    assert!(first.security.no_new_privileges);
    assert_eq!(first.security.effective_capabilities, 0);
    assert_eq!(first.security.permitted_capabilities, 0);
    assert_eq!(first.security.bounding_capabilities, 0);
    assert_eq!(fixture.canaries(), [false; 4]);
    let artifact = digest(b"synthetic Controller-qualified runtime identity");
    let mut open = OpenRequest {
        admission_nonce_digest: digest(b"stale boot"),
        runtime_artifact_digest: artifact.clone(),
        process_generation: 1,
        staged_package: None,
    };
    assert!(!fixture.call("open", &open).status.success());
    assert_eq!(fixture.inspection(), first);
    assert_eq!(fixture.canaries(), [false; 4]);
    open.admission_nonce_digest = first.admission_nonce_digest.clone();
    assert!(fixture.call("open", &open).status.success());
    let ready = fixture.admitted();
    assert_eq!(
        ready.app_server_processes[0].runtime_artifact_digest,
        artifact
    );
    assert!(fixture.canaries()[0]);
    assert!(fixture.call("open", &open).status.success());
    assert_eq!(fixture.admitted(), ready);
    // No continuing control connection is held. A later read still sees the
    // same admitted process; a lost observation is not a stop instruction.
    thread::sleep(Duration::from_millis(150));
    assert_eq!(fixture.admitted(), ready);
    let mut stop = RuntimeStopRequest {
        admission_nonce_digest: digest(b"stale boot"),
        process_generation: ready.process_generation,
    };
    assert!(!fixture.call("stop-runtime", &stop).status.success());
    assert_eq!(fixture.admitted(), ready);
    stop.admission_nonce_digest = ready.admission_nonce_digest.clone();
    assert!(fixture.call("stop-runtime", &stop).status.success());
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let stopped = fixture.inspection();
        if stopped.complete && stopped.app_server_processes.is_empty() {
            assert_eq!(stopped.state, AdmissionState::Open);
            assert_eq!(stopped.admission_nonce_digest, ready.admission_nonce_digest);
            assert_eq!(
                stopped.supervisor_identity_digest,
                ready.supervisor_identity_digest
            );
            break;
        }
        assert!(Instant::now() < deadline, "deliberate drain did not finish");
        thread::sleep(Duration::from_millis(25));
    }
    assert!(fixture.call("stop-runtime", &stop).status.success());
    let start = RuntimeStartRequest {
        admission_nonce_digest: ready.admission_nonce_digest.clone(),
        process_generation: ready.process_generation + 1,
        runtime_artifact_digest: artifact,
    };
    assert!(fixture.call("start-runtime", &start).status.success());
    let restarted = fixture.admitted();
    assert_eq!(
        restarted.admission_nonce_digest,
        ready.admission_nonce_digest
    );
    assert_eq!(
        restarted.supervisor_identity_digest,
        ready.supervisor_identity_digest
    );
    assert_eq!(restarted.process_generation, ready.process_generation + 1);
    assert_ne!(
        restarted.app_server_processes[0],
        ready.app_server_processes[0]
    );
    assert!(fixture.call("start-runtime", &start).status.success());
    assert!(!fixture.call("stop-runtime", &stop).status.success());
    assert_eq!(fixture.admitted(), restarted);
    fixture.success(
        &[
            "exec",
            &fixture.container,
            "/usr/bin/kill",
            "-TERM",
            &restarted.app_server_processes[0].pid.to_string(),
        ],
        None,
    );
    let exited = fixture.success(&["wait", &fixture.container], None);
    assert_eq!(String::from_utf8(exited).unwrap().trim(), "70");
    fixture.success(&["start", &fixture.container], None);
    let second = fixture.inspection();
    assert_eq!(second.state, AdmissionState::Closed);
    assert!(second.complete && second.app_server_processes.is_empty());
    assert_ne!(second.admission_nonce_digest, first.admission_nonce_digest);
    assert_ne!(
        second.supervisor_identity_digest,
        first.supervisor_identity_digest
    );
    assert_eq!(fixture.canaries(), [false; 4]);
    assert!(!fixture.call("open", &open).status.success());
    assert_eq!(fixture.inspection(), second);
    assert!(
        fixture
            .call(
                "close",
                &CloseRequest {
                    admission_nonce_digest: second.admission_nonce_digest
                }
            )
            .status
            .success()
    );
    assert_eq!(
        String::from_utf8(fixture.success(&["wait", &fixture.container], None))
            .unwrap()
            .trim(),
        "0"
    );
}
