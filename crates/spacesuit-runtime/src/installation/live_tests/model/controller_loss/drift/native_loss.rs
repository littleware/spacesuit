//! TC-INT-BACKEND-KUBERNETES-001 / K13: the original turn completes after reply loss.
use super::*;
use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

pub(super) const SCRIPT: &str = r#"set -eu
printf x >> /workspace/reply-loss-busy
/usr/bin/sync -- /workspace/reply-loss-busy /workspace
birth=$(awk '{print $22}' /proc/$$/stat)
printf '%s %s\n' "$$" "$birth" > /workspace/reply-loss-ready.next
mv /workspace/reply-loss-ready.next /workspace/reply-loss-ready
for n in $(seq 1 600); do
    if test -e /workspace/reply-loss-release; then
        printf completed > /workspace/reply-loss-completed
        exit 0
    fi
    sleep 1
done
exit 1
"#;

fn alive(fixture: &InstalledFixture, current: &Connection) -> Vec<u8> {
    witness(
        fixture,
        current,
        r#"set -eu
read -r pid birth extra < /workspace/reply-loss-ready
test -z "$extra"; test "$pid" -gt 1; test "$birth" -gt 0
kill -0 "$pid"
test "$(awk '$3 != "Z" {print $1, $22}' "/proc/$pid/stat")" = "$pid $birth"
test "$(wc -c < /workspace/reply-loss-busy)" -eq 1
test "$(cat /workspace/reply-loss-busy)" = x
test ! -e /workspace/reply-loss-release; test ! -e /workspace/reply-loss-completed
printf '%s %s\n' "$pid" "$birth""#,
    )
}

fn discover(client: &mut Client, expected_cwd: &str) -> Option<String> {
    let page = client.request(
        "thread/list",
        json!({"cwd":"/workspace","sourceKinds":["exec"],"modelProviders":[],"limit":2}),
    );
    let threads = page["data"].as_array().expect("native thread inventory");
    assert!(
        page["nextCursor"].is_null() && threads.len() <= 1,
        "native thread inventory was ambiguous or paginated"
    );
    threads.first().map(|thread| {
        assert!(
            thread["cwd"] == expected_cwd,
            "native thread workspace did not match the observer workspace"
        );
        let id = thread["id"]
            .as_str()
            .expect("actual native thread identity");
        assert!(!id.is_empty());
        id.to_owned()
    })
}

fn read_turn(client: &mut Client, thread: &str, prior: &[Value]) -> Value {
    let history = client.request(
        "thread/read",
        json!({"threadId":thread,"includeTurns":true}),
    );
    assert!(history["thread"]["id"] == thread);
    let turns = history["thread"]["turns"].as_array().unwrap();
    assert_eq!(turns.len(), prior.len() + 1, "native turn count");
    assert!(turns.iter().zip(prior).all(|(turn, id)| &turn["id"] == id));
    turns.last().unwrap().clone()
}

pub(super) fn run(
    fixture: &InstalledFixture,
    current: &Connection,
    project: &Id,
    client: &mut Client,
    expected_cwd: &str,
) -> String {
    let script_digest = format!(
        "{}  /workspace/reply-loss-once.sh\n",
        &Digest::of_text(SCRIPT).as_str()[7..]
    );
    assert!(
        witness(fixture, current, "sha256sum /workspace/reply-loss-once.sh")
            == script_digest.as_bytes()
    );
    assert!(client.thread.is_empty() && discover(client, expected_cwd).is_none());
    let output_limit = MODEL_OUTPUT_BYTES.to_string();
    let invocation = fixture_command(
        &setting("SPACESUIT_K8S_TEST_CLI"),
        &[
            "codex",
            "--registered-project",
            project.as_str(),
            "--timeout-seconds",
            "120",
            "--maximum-buffered-bytes",
            &output_limit,
            "--maximum-retained-bytes",
            &output_limit,
            "--format",
            "jsonl",
            "--stdin",
        ],
    );
    let cancellation = CancellationToken::default();
    let worker_cancellation = cancellation.clone();
    let (thread, turn, shell, output) = std::thread::scope(|scope| {
        let native = scope.spawn(move || {
            invocation.run_supervised_secret(
                zeroize::Zeroizing::new(b"Fix total.sh to print the sum of its integer arguments, or zero with none. Keep a minimal portable shell script. Do not edit test_total.sh or any reply-loss files. Run sh test_total.sh. As your final foreground command, run exactly once: sh /workspace/reply-loss-once.sh. Wait for that command to finish before replying, and do not run it again.".to_vec()),
                SupervisionLimits::new(MODEL_OUTPUT_BYTES, MODEL_OUTPUT_BYTES, Duration::from_secs(180)).unwrap(),
                worker_cancellation,
            )
        });
        // Every pre-join assertion is caught so failure cancels and joins the
        // exact local client before the owning test can uninstall its runtime.
        let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            witness(
                fixture,
                current,
                "set -eu; for n in $(seq 1 90); do if test -f /workspace/reply-loss-ready; then sh /workspace/test_total.sh; exit 0; fi; sleep 1; done; exit 1",
            );
            let started = Instant::now();
            let thread = loop {
                if let Some(thread) = discover(client, expected_cwd) {
                    break thread;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(20),
                    "native thread history was missing"
                );
                std::thread::sleep(Duration::from_millis(100));
            };
            client.thread.clone_from(&thread);
            let pending = read_turn(client, &thread, &[]);
            let turn = pending["id"]
                .as_str()
                .expect("actual native turn")
                .to_owned();
            assert!(!turn.is_empty() && pending["completedAt"].is_null());
            let shell = alive(fixture, current);
            assert!(
                !native.is_finished(),
                "native deadline preceded the durable witness"
            );
            (thread, turn, shell)
        }));
        if observed.is_err() {
            cancellation.cancel();
        }
        let joined = native.join();
        let (thread, turn, shell) =
            observed.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
        let output = joined
            .expect("native driver panicked")
            .expect("native driver supervision failed");
        (thread, turn, shell, output)
    });
    assert!(
        output.termination == SupervisedTermination::Natural
            && output.process == (NativeProcessTermination::Exit { exit_code: 2 })
            && output.stdout.is_empty(),
        "native command did not return its own bounded failure"
    );
    let diagnostic =
        "OPS_BACKEND_FAILURE: process completion is unknown; the command was not replayed";
    let stderr = std::str::from_utf8(&output.stderr).expect("native diagnostic was not UTF-8");
    assert!(
        stderr.lines().filter(|line| *line == diagnostic).count() == 1,
        "native unknown-completion diagnostic missing or duplicated"
    );
    assert!(
        alive(fixture, current) == shell,
        "remote command did not survive native reply loss"
    );
    let pending = read_turn(client, &thread, &[]);
    assert!(pending["id"] == turn && pending["completedAt"].is_null());
    witness(
        fixture,
        current,
        "set -eu; set -C; : > /workspace/reply-loss-release",
    );
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        // Cold reads may infer a status. Only persisted terminal timing proves
        // completion; this observer never resumes or submits input to the thread.
        let completed = read_turn(client, &thread, &[]);
        assert!(completed["id"] == turn, "native turn identity changed");
        if !completed["completedAt"].is_null() {
            assert!(
                completed["completedAt"].as_i64().is_some()
                    && completed["status"] == "completed"
                    && completed["error"].is_null(),
                "original native turn did not complete successfully"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "native terminal event was not persisted"
        );
        std::thread::sleep(Duration::from_secs(2));
    }
    assert!(discover(client, expected_cwd).as_deref() == Some(thread.as_str()));
    witness(
        fixture,
        current,
        "set -eu; test \"$(wc -c < /workspace/reply-loss-busy)\" -eq 1; test \"$(cat /workspace/reply-loss-busy)\" = x; test \"$(cat /workspace/reply-loss-completed)\" = completed; sh /workspace/test_total.sh",
    );
    eprintln!(
        "K13: native deadline reported unknown completion; the same shell survived, and its original single turn completed after release with one fsynced increment"
    );
    thread
}

type Pipe = ([u8; 8192], usize, usize, bool);

fn forward(source: &mut TcpStream, target: &mut TcpStream, pipe: &mut Pipe) -> io::Result<()> {
    if pipe.1 == pipe.2 && !pipe.3 {
        match source.read(&mut pipe.0) {
            Ok(0) => {
                pipe.3 = true;
                target.shutdown(Shutdown::Write)?;
            }
            Ok(count) => {
                pipe.1 = 0;
                pipe.2 = count;
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
    }
    if pipe.1 < pipe.2 {
        match target.write(&pipe.0[pipe.1..pipe.2]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => pipe.1 += count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn relay(listener: TcpListener, upstream: SocketAddr, state: Arc<AtomicU8>) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let mut pairs: Vec<(TcpStream, TcpStream, [Pipe; 2])> = Vec::new();
    loop {
        if state.compare_exchange(1, 2, Ordering::AcqRel, Ordering::Acquire) == Err(3) {
            return Ok(());
        }
        // ACK freezes all socket activity, including half-closes and error paths.
        if state.load(Ordering::Acquire) == 0 {
            for (native, server, pipes) in &mut pairs {
                forward(native, server, &mut pipes[0])?;
                forward(server, native, &mut pipes[1])?;
            }
            pairs.retain(|(_, _, pipes)| pipes.iter().any(|pipe| !pipe.3 || pipe.1 != pipe.2));
            if pairs.len() < 8 {
                match listener.accept() {
                    Ok((native, _)) => {
                        let server = TcpStream::connect_timeout(&upstream, Duration::from_secs(1))?;
                        native.set_nonblocking(true)?;
                        server.set_nonblocking(true)?;
                        pairs.push((native, server, [([0; 8192], 0, 0, false); 2]));
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(error),
                }
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub(super) fn after(
    fixture: &InstalledFixture,
    current: &Connection,
    project: &Id,
    client: &mut Client,
    thread: &str,
    prompt: &str,
    prior: &[Value],
) {
    let witness = |script: &str| witness(fixture, current, script);
    let tests = format!(
        "{}  /workspace/test_total.sh\n",
        &Digest::of_text(TESTS).as_str()[7..]
    );
    let store = OperationsStore::for_current_user().unwrap();
    let saved = fixture.runtime.clone();
    assert!(
        store.read_runtime::<KubernetesTarget>(&saved.name).unwrap() == Some(saved.clone())
            && store.read_project_runtime(project).unwrap()
                == Some(saved.bind_project(project.clone()))
    );
    let mut connection = saved.target.connection().unwrap().clone();
    let source = Path::new(&connection.kubeconfig_file);
    let mut contents = zeroize::Zeroizing::new(String::new());
    let mut input = std::fs::File::open(source).unwrap().take(16385);
    input.read_to_string(&mut contents).unwrap();
    assert!(contents.len() <= 16384);
    let config: Value = serde_yaml_ng::from_str(&contents).unwrap();
    let named = |items: &str, name: &Value| {
        config[items]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| &item["name"] == name)
            .unwrap()
    };
    let selected = named("contexts", &json!(connection.context));
    let cluster = named("clusters", &selected["context"]["cluster"]);
    let server = cluster["cluster"]["server"].as_str().unwrap();
    let upstream: SocketAddr = server.strip_prefix("https://").unwrap().parse().unwrap();
    assert!(upstream.ip().is_loopback() && contents.matches(server).count() == 1);
    let listener = TcpListener::bind(SocketAddr::new(upstream.ip(), 0)).unwrap();
    let replacement = format!(
        "{}:{}",
        server.rsplit_once(':').unwrap().0,
        listener.local_addr().unwrap().port()
    );
    let suffix = format!("k13-{}-{}", saved.runtime_id, std::process::id());
    let clone = source.with_extension(suffix);
    assert!(!clone.exists());
    let bytes = zeroize::Zeroizing::new(contents.replacen(server, &replacement, 1).into_bytes());
    assert!(bytes.len() <= 16384);
    let mut redirected = false;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            crate::runtime_control::write_new_file(&clone, &bytes).unwrap();
            let metadata = std::fs::symlink_metadata(&clone).unwrap();
            assert!(
                metadata.is_file()
                    && metadata.nlink() == 1
                    && metadata.uid() == std::fs::metadata(clone.parent().unwrap()).unwrap().uid()
                    && metadata.mode() & 0o7777 == 0o600
                    && metadata.len() == bytes.len() as u64,
                "private K13 clone metadata mismatch"
            );
        }
        #[cfg(windows)]
        {
            let output = fixture_command("pwsh", &["-NoProfile", "-NonInteractive", "-Command", r#"
$ErrorActionPreference='Stop'; $stream=$null
try {
    $sid=[Security.Principal.WindowsIdentity]::GetCurrent().User
    $acl=[Security.AccessControl.FileSecurity]::new()
    $acl.SetOwner($sid); $acl.SetAccessRuleProtection($true,$false)
    $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid,'FullControl','Allow'))
    $stream=[IO.FileSystemAclExtensions]::Create([IO.FileInfo]::new($env:SPACESUIT_K13_CLONE),[IO.FileMode]::CreateNew,[Security.AccessControl.FileSystemRights]::FullControl,[IO.FileShare]::None,4096,[IO.FileOptions]::None,$acl)
    $actual=[IO.FileSystemAclExtensions]::GetAccessControl($stream)
    $rules=$actual.GetAccessRules($true,$true,[Security.Principal.SecurityIdentifier])
    if (!$actual.AreAccessRulesProtected -or $actual.GetOwner([Security.Principal.SecurityIdentifier]) -ne $sid -or $rules.Count -ne 1 -or $rules[0].IdentityReference -ne $sid -or $rules[0].AccessControlType -ne 'Allow' -or $rules[0].FileSystemRights -ne 'FullControl') { throw 'private ACL mismatch' }
    [Console]::OpenStandardInput().CopyTo($stream); $stream.Flush($true)
} catch { exit 1 } finally { if ($null -ne $stream) { $stream.Dispose() } }
"#]).env("SPACESUIT_K13_CLONE", clone.as_os_str()).run_supervised_secret(
            bytes, SupervisionLimits::new(1024, 1024, Duration::from_secs(30)).unwrap(), CancellationToken::default(),
        ).unwrap();
            assert!(
                output.stdout.is_empty()
                    && output.termination == SupervisedTermination::Natural
                    && output.process == (NativeProcessTermination::Exit { exit_code: 0 }),
                "private K13 clone failed; output omitted"
            );
        }
        connection.kubeconfig_file = clone.to_str().unwrap().to_owned();
        let mut gated = saved.clone();
        gated.target = KubernetesTarget::new(&fixture.deployment, Some(connection)).unwrap();
        assert!(gated.bind_project(project.clone()) == saved.bind_project(project.clone()));
        redirected = true;
        store.write_runtime(&gated).unwrap();
        witness(&format!(
            "set -eu; test ! -e /workspace/after-loss-busy; printf '%s' '{}' > /workspace/after-loss-once.sh",
            SCRIPT
                .replace("reply-loss", "after-loss")
                .replace('\'', "'\\''")
        ));
        let output_limit = MODEL_OUTPUT_BYTES.to_string();
        let invocation = fixture_command(
            &setting("SPACESUIT_K8S_TEST_CLI"),
            &["codex", "--registered-project", project.as_str()],
        )
        .args(["--timeout-seconds", "240", "--format", "jsonl", "--stdin"])
        .args([
            "--maximum-buffered-bytes",
            &output_limit,
            "--maximum-retained-bytes",
            &output_limit,
        ])
        .args(["--", "resume", thread]);
        let limits = SupervisionLimits::new(
            MODEL_OUTPUT_BYTES,
            MODEL_OUTPUT_BYTES,
            Duration::from_secs(300),
        )
        .unwrap();
        let input = zeroize::Zeroizing::new(format!("{prompt} As your final foreground command, run exactly once: sh /workspace/after-loss-once.sh. Wait for it to finish before replying; never run it again.").into_bytes());
        let cancellation = CancellationToken::default();
        let worker_cancellation = cancellation.clone();
        let state = Arc::new(AtomicU8::new(0));
        let worker_state = state.clone();
        std::thread::scope(|scope| {
            let gate = scope.spawn(move || relay(listener, upstream, worker_state));
            let mut native = None;
            let started = Instant::now();
            let observed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                native = Some(scope.spawn(move || {
                    invocation.run_supervised_secret(input, limits, worker_cancellation)
                }));
                witness(
                    "set -eu; for n in $(seq 1 90); do if test -f /workspace/after-loss-ready; then sh /workspace/test_total.sh; exit 0; fi; sleep 1; done; exit 1",
                );
                let pending = read_turn(client, thread, prior);
                assert!(prior.len() == 2 && pending["completedAt"].is_null());
                let turn = pending["id"].clone();
                state.store(1, Ordering::Release);
                let ack = Instant::now();
                while state.load(Ordering::Acquire) != 2 {
                    assert!(
                        !gate.is_finished() && ack.elapsed() < Duration::from_secs(5),
                        "K13 gate did not acknowledge pause"
                    );
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(!native.as_ref().unwrap().is_finished());
                witness("set -eu; set -C; : > /workspace/after-loss-release");
                loop {
                    let completed = read_turn(client, thread, prior);
                    assert!(completed["id"] == turn);
                    if !completed["completedAt"].is_null() {
                        assert!(
                            completed["completedAt"].as_i64().is_some()
                                && completed["status"] == "completed"
                                && completed["error"].is_null()
                        );
                        break;
                    }
                    assert!(
                        started.elapsed() < Duration::from_secs(200),
                        "K13 completion was not persisted before cut"
                    );
                    std::thread::sleep(Duration::from_secs(1));
                }
                witness(
                    "set -eu; sh /workspace/test_total.sh; test \"$(TOTAL_START=7 sh /workspace/total.sh 2 3)\" = 12; test \"$(wc -c < /workspace/after-loss-busy)\" -eq 1; test \"$(cat /workspace/after-loss-busy)\" = x; test \"$(cat /workspace/after-loss-completed)\" = completed",
                );
                assert!(witness("sha256sum /workspace/test_total.sh") == tests.as_bytes());
                assert!(!native.as_ref().unwrap().is_finished());
            }));
            if observed.is_err() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    witness("touch /workspace/after-loss-release")
                }));
                cancellation.cancel();
            }
            state.store(3, Ordering::Release);
            let gate_result = gate.join();
            let native_result = native.map(|native| native.join());
            observed.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
            gate_result
                .expect("K13 gate panicked")
                .expect("K13 forwarding failed");
            let output = native_result
                .unwrap()
                .expect("K13 native driver panicked")
                .expect("K13 native supervision failed");
            assert!(
                started.elapsed() < Duration::from_secs(240)
                    && output.termination == SupervisedTermination::Natural
                    && output.process == (NativeProcessTermination::Exit { exit_code: 2 })
                    && output.stdout.is_empty(),
                "K13 native did not naturally fail before its deadline"
            );
            assert!(std::str::from_utf8(&output.stderr).unwrap().lines().filter(|line| *line == "OPS_BACKEND_FAILURE: process completion is unknown; the command was not replayed").count() == 1);
        });
    }));
    let restored = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if redirected {
            store.write_runtime(&saved).unwrap();
        }
        assert!(store.read_runtime::<KubernetesTarget>(&saved.name).unwrap() == Some(saved));
        if clone.exists() {
            std::fs::remove_file(&clone).unwrap();
        }
    }))
    .inspect_err(|_| eprintln!("K13 cleanup failed; private output omitted"));
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    restored.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}
