//! TC-SEC-BACKEND-KUBERNETES-001 / TC-CON-BACKEND-KUBERNETES-001.
//! Real Linux PID-1 behavior in an isolated, credential-free Docker harness.
//! This does not establish Pod user namespaces, network admission or useful work.
use spacesuit_admission_supervisor::{
    ADMISSION_MAXIMUM_AGE, AdmissionState, CloseRequest, EXECUTABLE, Inspection, OpenRequest,
    PrepareOpenRequest, PreparedOpen, RuntimeStartRequest, RuntimeStopRequest, digest,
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
        thread::scope(|scope| {
            let writer = input.map(|input| {
                let mut stdin = child.stdin.take().unwrap();
                scope.spawn(move || stdin.write_all(input))
            });
            let output = child.wait_with_output().unwrap();
            if let Some(writer) = writer {
                writer.join().unwrap().unwrap();
            }
            output
        })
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

    fn check_ssh_relay(&self, ready: &Inspection) {
        // The Docker fixture exercises relay I/O directly. The guarded exec
        // path is qualified separately on a mapped-root Kubernetes cell.
        let binary = (0..=255).cycle().take(32_769).collect::<Vec<u8>>();
        let echoed = self.success(
            &[
                "exec",
                "--interactive",
                &self.container,
                "/usr/bin/timeout",
                "--signal=KILL",
                "10",
                "/bin/sh",
                "-eu",
                "-c",
                r#"known=$(mktemp /tmp/spacesuit-relay-known-XXXXXX)
trap 'rm -f "$known"' EXIT
printf 'spacesuit-fixture ' > "$known"
cat /spacesuit/ssh/host_key.pub >> "$known"
/usr/bin/timeout --signal=KILL 5 /bin/sh -c '
    until ssh-keyscan -T 1 -p 2222 -t ed25519 127.0.0.1 > /dev/null 2>&1; do
        sleep 0.025
    done
'
ssh -F /dev/null -T -p 2222 -i /spacesuit/ssh/host_key \
    -o BatchMode=yes -o IdentitiesOnly=yes -o StrictHostKeyChecking=yes \
    -o HostKeyAlias=spacesuit-fixture -o "UserKnownHostsFile=$known" \
    -o 'ProxyCommand=/spacesuit/admission-supervisor ssh-relay' \
    developer@127.0.0.1 /bin/cat"#,
            ],
            Some(&binary),
        );
        assert_eq!(echoed, binary, "relay changed binary SSH payload");

        // A clean input EOF closes only the TCP write half: the full server
        // banner and binary key-exchange response must still reach stdout.
        let reply = self.success(
            &[
                "exec",
                "--interactive",
                &self.container,
                "/usr/bin/timeout",
                "--signal=KILL",
                "5",
                EXECUTABLE,
                "ssh-relay",
            ],
            Some(b"SSH-2.0-SpacesuitFixture\r\n"),
        );
        assert!(reply.starts_with(b"SSH-2.0-"));
        let banner_end = reply.iter().position(|byte| *byte == b'\n').unwrap();
        let packet = &reply[banner_end + 1..];
        assert!(packet.len() >= 6, "missing binary SSH response");
        let packet_length = u32::from_be_bytes(packet[..4].try_into().unwrap()) as usize;
        assert!(packet.len() >= 4 + packet_length, "partial SSH response");
        assert_eq!(packet[5], 20, "expected SSH key-exchange response");

        for script in [
            // sshd closes this invalid conversation, while the stdin pipe is
            // deliberately held open. The relay must not join its input pump.
            r#"tmp=$(mktemp -d /tmp/spacesuit-relay-XXXXXX)
trap 'rm -rf "$tmp"' EXIT
mkfifo "$tmp/in"
exec 3<>"$tmp/in"
printf 'invalid-client\n' >&3
/spacesuit/admission-supervisor ssh-relay <&3 > /dev/null"#,
            // Read only the banner and close stdout while sshd is idle waiting
            // for a client banner. wait observes the actual relay process exit.
            r#"tmp=$(mktemp -d /tmp/spacesuit-relay-XXXXXX)
trap 'rm -rf "$tmp"' EXIT
mkfifo "$tmp/in" "$tmp/out"
exec 3<>"$tmp/in"
/spacesuit/admission-supervisor ssh-relay <&3 >"$tmp/out" & relay=$!
head -n 1 <"$tmp/out" > /dev/null
if wait "$relay"; then exit 1; else test "$?" -eq 70; fi"#,
        ] {
            self.success(
                &[
                    "exec",
                    &self.container,
                    "/usr/bin/timeout",
                    "--signal=KILL",
                    "5",
                    "/bin/sh",
                    "-eu",
                    "-c",
                    script,
                ],
                None,
            );
        }
        assert_eq!(&self.admitted(), ready, "relay changed admitted services");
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
    let boot = fixture.success(
        &["exec", &fixture.container, EXECUTABLE, "inspect-boot"],
        None,
    );
    let records = boot.split(|byte| *byte == 0).collect::<Vec<_>>();
    assert_eq!(records.len(), 3);
    let commands = ["inspect-primary", "image-runtime", "observe-network"];
    for (record, command) in records.iter().zip(commands) {
        assert!(record.len() <= spacesuit_admission_supervisor::MAX_RESPONSE_BYTES);
        let expected = fixture.success(&["exec", &fixture.container, EXECUTABLE, command], None);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(record).unwrap(),
            serde_json::from_slice::<serde_json::Value>(&expected).unwrap()
        );
    }
    assert_eq!(fixture.inspection(), first);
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
    for (expected, accepted) in [
        (digest(b"features.hooks = true\n"), true),
        (digest(b"different requirements"), false),
    ] {
        let result = fixture.docker(
            &[
                "exec",
                "--env",
                "PATH=/spacesuit-test/path",
                "--env",
                "LD_PRELOAD=/spacesuit-test/preload.so",
                &fixture.container,
                EXECUTABLE,
                "verify-requirements",
                &expected,
            ],
            None,
        );
        assert_eq!(result.status.success(), accepted);
        assert!(result.stdout.is_empty());
        assert!(!accepted || result.stderr.is_empty());
        assert_eq!(fixture.inspection(), first);
        assert_eq!(fixture.canaries(), [false; 4]);
    }
    let artifact = digest(b"synthetic Controller-qualified runtime identity");
    let prepare = PrepareOpenRequest {
        admission_nonce_digest: first.admission_nonce_digest.clone(),
        runtime_artifact_digest: artifact.clone(),
        process_generation: 1,
        staged_package: None,
    };
    let mut open = OpenRequest {
        admission_nonce_digest: digest(b"stale boot"),
        runtime_artifact_digest: artifact.clone(),
        process_generation: 1,
        admission_attempt_token: digest(b"missing preparation"),
    };
    assert!(!fixture.call("open", &open).status.success());
    assert_eq!(fixture.inspection(), first);
    assert_eq!(fixture.canaries(), [false; 4]);
    open.admission_nonce_digest = first.admission_nonce_digest.clone();
    assert!(!fixture.call("open", &open).status.success());
    let prepared = fixture.call("prepare-open", &prepare);
    assert!(prepared.status.success());
    let prepared: PreparedOpen = serde_json::from_slice(&prepared.stdout).unwrap();
    open.admission_attempt_token = prepared.admission_attempt_token;
    assert_eq!(fixture.inspection(), first);
    assert_eq!(fixture.canaries(), [false; 4]);
    thread::sleep(ADMISSION_MAXIMUM_AGE + Duration::from_millis(1));
    assert!(!fixture.call("open", &open).status.success());
    assert_eq!(fixture.inspection(), first);
    assert_eq!(fixture.canaries(), [false; 4]);
    let refreshed = fixture.call("prepare-open", &prepare);
    assert!(refreshed.status.success());
    let refreshed: PreparedOpen = serde_json::from_slice(&refreshed.stdout).unwrap();
    assert!(open.admission_attempt_token != refreshed.admission_attempt_token);
    assert!(!fixture.call("open", &open).status.success());
    open.admission_attempt_token = refreshed.admission_attempt_token;
    assert!(fixture.call("open", &open).status.success());
    let admitted = fixture.inspection();
    assert_eq!(admitted.state, AdmissionState::Open);
    assert!(admitted.complete && admitted.app_server_processes.is_empty());
    assert_eq!(admitted.process_generation, 0);
    assert_eq!(fixture.canaries(), [false; 4]);
    assert!(
        !fixture
            .call(
                "stop-runtime",
                &RuntimeStopRequest {
                    admission_nonce_digest: admitted.admission_nonce_digest.clone(),
                    process_generation: 0,
                }
            )
            .status
            .success()
    );
    let first_start = RuntimeStartRequest {
        admission_nonce_digest: admitted.admission_nonce_digest.clone(),
        process_generation: open.process_generation,
        // A default-mode cached update can be verified by the provider after
        // Open, before this first child. Open's original digest must not pin it.
        runtime_artifact_digest: digest(b"synthetic current Controller-qualified runtime"),
    };
    let mut wrong_generation = first_start.clone();
    wrong_generation.process_generation += 1;
    assert!(
        !fixture
            .call("start-runtime", &wrong_generation)
            .status
            .success()
    );
    assert!(fixture.call("open", &open).status.success());
    assert_eq!(fixture.inspection(), admitted);
    assert_eq!(fixture.canaries(), [false; 4]);
    assert!(fixture.call("start-runtime", &first_start).status.success());
    let ready = fixture.admitted();
    assert_eq!(
        ready.app_server_processes[0].runtime_artifact_digest,
        first_start.runtime_artifact_digest
    );
    assert_eq!(ready.process_generation, first_start.process_generation);
    assert!(fixture.call("start-runtime", &first_start).status.success());
    assert_eq!(fixture.admitted(), ready);
    fixture.check_ssh_relay(&ready);
    assert!(fixture.canaries()[0]);
    thread::sleep(ADMISSION_MAXIMUM_AGE + Duration::from_millis(1));
    assert!(fixture.call("open", &open).status.success());
    assert_eq!(fixture.admitted(), ready);
    assert!(!fixture.call("prepare-open", &prepare).status.success());
    let mut changed = open.clone();
    changed.admission_attempt_token = digest(b"different attempt");
    assert!(!fixture.call("open", &changed).status.success());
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
        runtime_artifact_digest: ready.app_server_processes[0]
            .runtime_artifact_digest
            .clone(),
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
    assert!(fixture.call("open", &open).status.success());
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

    fixture.success(&["start", &fixture.container], None);
    for admit in [false, true] {
        let before = fixture.inspection();
        assert_eq!(before.state, AdmissionState::Closed);
        assert!(before.complete && before.app_server_processes.is_empty());
        assert_eq!(fixture.canaries(), [false; 4]);
        let prepare = PrepareOpenRequest {
            admission_nonce_digest: before.admission_nonce_digest.clone(),
            runtime_artifact_digest: open.runtime_artifact_digest.clone(),
            process_generation: restarted.process_generation + 1,
            staged_package: None,
        };
        let prepared = fixture.call("prepare-open", &prepare);
        assert!(prepared.status.success());
        let prepared: PreparedOpen = serde_json::from_slice(&prepared.stdout).unwrap();
        let term_open = OpenRequest {
            admission_nonce_digest: prepare.admission_nonce_digest,
            runtime_artifact_digest: prepare.runtime_artifact_digest,
            process_generation: prepare.process_generation,
            admission_attempt_token: prepared.admission_attempt_token,
        };
        if admit {
            assert!(fixture.call("open", &term_open).status.success());
            let childless = fixture.inspection();
            assert!(childless.complete && childless.app_server_processes.is_empty());
            assert_eq!(childless.state, AdmissionState::Open);
            assert_eq!(childless.process_generation, 0);
            // The fixture's synthetic authorized key survives this restart,
            // while the preload canary proves sshd has not executed after Open.
            assert_eq!(fixture.canaries(), [false; 4]);
            assert!(
                fixture
                    .call(
                        "start-runtime",
                        &RuntimeStartRequest {
                            admission_nonce_digest: term_open.admission_nonce_digest.clone(),
                            process_generation: term_open.process_generation,
                            runtime_artifact_digest: term_open.runtime_artifact_digest.clone(),
                        }
                    )
                    .status
                    .success()
            );
            assert_eq!(
                fixture.admitted().process_generation,
                term_open.process_generation
            );
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        if admit {
            // The container's existing user can end its boot. The exec reply
            // may be lost when PID 1 exits; only actual exit below proves it.
            let _ = fixture.docker(
                &["exec", &fixture.container, "/usr/bin/kill", "-TERM", "1"],
                None,
            );
        } else {
            fixture.success(&["kill", "--signal", "TERM", &fixture.container], None);
        }
        loop {
            let state: serde_json::Value = serde_json::from_slice(&fixture.success(
                &["inspect", "--format", "{{json .State}}", &fixture.container],
                None,
            ))
            .unwrap();
            assert!(Instant::now() < deadline, "PID 1 did not terminate on TERM");
            if state["Running"] == false {
                assert_eq!(state["ExitCode"], 0);
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        fixture.success(&["start", &fixture.container], None);
        let after = fixture.inspection();
        assert_eq!(after.state, AdmissionState::Closed);
        assert!(after.complete && after.app_server_processes.is_empty());
        assert_eq!(after.process_generation, 0);
        assert_ne!(after.admission_nonce_digest, before.admission_nonce_digest);
        assert_ne!(
            after.supervisor_identity_digest,
            before.supervisor_identity_digest
        );
        assert_eq!(fixture.canaries(), [false; 4]);
        assert!(!fixture.call("open", &term_open).status.success());
        assert_eq!(fixture.inspection(), after);
    }
}
