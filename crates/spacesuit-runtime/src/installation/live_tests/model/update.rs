//! TC-ACC-BACKEND-KUBERNETES-001 K23: Controller updates with a real retained thread.
use super::*;
use spacesuit_core::{
    backend::{RuntimeConnection, RuntimeProvider, RuntimeResources},
    configuration::Digest,
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, KubernetesStream, ObjectName, ResourceKind,
    ResourceScope,
};
use std::{
    io::{BufRead, BufReader, Read, Write},
    time::Instant,
};

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;

// One owned guardian holds the existing package lock, then withholds only the
// successful publication reply. It restores the lexical sync entry before the
// held witness and on every cleanup path; no package or executable is copied.
const PACKAGE_GUARD: &str = r#"import fcntl, hashlib, json, os, select, signal, subprocess, sys, tempfile, time
release, digest, staged, pid, ticks, idle = sys.argv[1:]
pid, ticks, idle = int(pid), int(ticks), float(idle)
end, cancelled, finished = time.monotonic() + 1190, False, False
lock, child, directory, tool, backup, owned, wrapper_path = -1, -1, None, None, None, None, None
watch_until, unlocked, baseline, original = 0, False, None, None
def cancel(*_):
    global cancelled
    cancelled = True
for sig in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT): signal.signal(sig, cancel)
def identity(path):
    s = os.lstat(path)
    return [s.st_dev, s.st_ino, s.st_mode, s.st_uid, s.st_gid, s.st_size, s.st_mtime_ns,
            os.readlink(path) if os.path.islink(path) else None]
def lifetime(pid):
    try:
        with open(f'/proc/{pid}/stat') as file: fields = file.read(4096).rsplit(')', 1)[1].split()
        return None if fields[0] in ('Z', 'X', 'x') else int(fields[19])
    except FileNotFoundError: return None
def emit(value):
    print(value, flush=True)
def marker():
    if directory is None or not os.path.exists(directory + '/marker'): return None
    with open(directory + '/marker') as file:
        try: fcntl.flock(file, fcntl.LOCK_SH | fcntl.LOCK_NB)
        except BlockingIOError: return None
        value = file.read(4097)
        if not value: return None
        if len(value) > 4096: raise RuntimeError()
        return json.loads(value)
def held(value):
    if value is None: return False
    for process, start in value['processes']:
        if lifetime(process) != start: raise RuntimeError()
    if value['phase'] != 'held': return False
    if identity(tool) != original or identity('/opt/spacesuit/codex-package') != value['active']: raise RuntimeError()
    if os.path.exists(directory + '/release'): raise RuntimeError()
    return True
wrapper = '''import fcntl, json, os, subprocess, sys, time
def identity(path):
    s = os.lstat(path)
    return [s.st_dev,s.st_ino,s.st_mode,s.st_uid,s.st_gid,s.st_size,s.st_mtime_ns,os.readlink(path) if os.path.islink(path) else None]
def lifetime(pid):
    with open(f'/proc/{pid}/stat') as file: fields = file.read(4096).rsplit(')',1)[1].split()
    if fields[0] in ('Z','X','x'): raise RuntimeError()
    return [pid,int(fields[19])]
with open(f'/proc/{os.getppid()}/cmdline','rb') as file: args = file.read(131072).split(b'\\0')[:-1]
matches = sys.argv[1:] == ['-f','/opt/spacesuit'] and len(args) == 14 and args[3] == b'spacesuit-codex-updater' and args[4].decode() == cfg['release'] and args[7].decode() == cfg['digest'] and args[8].decode() == cfg['target'] and args[-1] == b'publish'
if not matches: sys.exit(subprocess.run(['sync',*sys.argv[1:]],executable=cfg['backup'],timeout=30).returncode)
value = {'phase':'entered','processes':[lifetime(os.getpid()),lifetime(os.getppid())]}
with open(cfg['directory'] + '/marker','x+') as file:
    def record():
        fcntl.flock(file,fcntl.LOCK_EX)
        file.seek(0); file.truncate(); json.dump(value,file); file.flush(); os.fsync(file.fileno())
        fcntl.flock(file,fcntl.LOCK_UN)
    record()
    result = subprocess.run(['sync',*sys.argv[1:]],executable=cfg['backup'],timeout=30).returncode
    if result: sys.exit(result)
    if identity(cfg['backup']) != cfg['original']: raise RuntimeError()
    os.replace(cfg['backup'],cfg['tool'])
    value.update(phase='held',active=identity('/opt/spacesuit/codex-package'))
    record()
    end = time.monotonic() + 600
    while not os.path.exists(cfg['directory'] + '/release'):
        if time.monotonic() >= end: raise RuntimeError()
        time.sleep(.1)
'''
def install():
    global directory, tool, backup, original, owned, original_digest, wrapper_path
    tool = subprocess.check_output(['/bin/sh','-c','command -v sync'],text=True,timeout=5).strip()
    if not os.path.isabs(tool): raise RuntimeError()
    original = identity(tool)
    with open(tool,'rb') as file: original_digest = hashlib.file_digest(file,'sha256').hexdigest()
    directory = tempfile.mkdtemp(prefix='.spacesuit-k23-',dir='/opt/spacesuit')
    backup = os.path.join(os.path.dirname(tool),os.path.basename(directory) + '-sync')
    os.link(tool,backup,follow_symlinks=False)
    cfg = dict(tool=tool,backup=backup,directory=directory,original=original,release=release,digest=digest,target=os.path.basename(os.path.dirname(staged)))
    source = '#!/usr/bin/python3\ncfg=' + repr(cfg) + '\n' + wrapper
    if len(source.encode()) + 8192 >= 16384: raise RuntimeError()
    wrapper_path = backup + '-wrapper'
    with open(wrapper_path,'x') as file: file.write(source)
    os.chmod(wrapper_path,0o755)
    owned = identity(wrapper_path)
    os.replace(wrapper_path,tool)
def cleanup():
    restored = True
    try:
        if tool is not None and original is not None:
            if identity(tool) != original:
                if owned is None or identity(tool) != owned or identity(backup) != original: raise RuntimeError()
                os.replace(backup,tool)
            if identity(tool) != original: raise RuntimeError()
            with open(tool,'rb') as file:
                if hashlib.file_digest(file,'sha256').hexdigest() != original_digest: raise RuntimeError()
    except BaseException: restored = False
    try:
        if directory is not None:
            with open(directory + '/release','x'): pass
    except BaseException: restored = False
    if lock >= 0: fcntl.flock(lock,fcntl.LOCK_UN)
    stop = time.monotonic() + 30
    while True:
        value = marker()
        alive = value and any(lifetime(p) == t for p,t in value['processes'])
        try:
            if lock >= 0: fcntl.flock(lock,fcntl.LOCK_EX | fcntl.LOCK_NB)
            free = True
        except BlockingIOError: free = False
        if not alive and free: break
        if lock >= 0: fcntl.flock(lock,fcntl.LOCK_UN)
        if time.monotonic() >= stop: raise RuntimeError()
        time.sleep(.1)
    if not restored: raise RuntimeError()
    if value and value['phase'] == 'held' and identity('/opt/spacesuit/codex-package') != value['active']: raise RuntimeError()
    if backup is not None and os.path.lexists(backup):
        if identity(backup) != original: raise RuntimeError()
        os.unlink(backup)
    if directory is not None:
        for name in ('marker','release'):
            path = directory + '/' + name
            if os.path.lexists(path): os.unlink(path)
        os.rmdir(directory)
    if wrapper_path is not None and os.path.lexists(wrapper_path):
        if identity(wrapper_path) != owned: raise RuntimeError()
        os.unlink(wrapper_path)
    if lock >= 0: fcntl.flock(lock,fcntl.LOCK_UN); os.close(lock)
    if child >= 0: os.close(child)
try:
    while True:
        if cancelled or time.monotonic() >= end: raise RuntimeError()
        watching = watch_until > time.monotonic()
        ready = select.select([0,child] if watching else [0],[],[],min(.25,max(.001,watch_until-time.monotonic())) if watching else .25)[0]
        if watching and child in ready: raise RuntimeError()
        if unlocked: held(marker())
        if 0 not in ready: continue
        command = os.read(0,1)
        if command == b'S' and lock < 0:
            lock = os.open('/opt/spacesuit/.codex-update.lock',os.O_WRONLY | os.O_NOFOLLOW)
            fcntl.flock(lock,fcntl.LOCK_EX | fcntl.LOCK_NB)
            baseline = os.fstat(lock).st_mtime_ns
            active, candidate = identity('/opt/spacesuit/codex-package'), identity(staged)
            child = os.pidfd_open(pid,0)
            if lifetime(pid) != ticks: raise RuntimeError()
            emit('LOCKED')
        elif command == b'C' and lock >= 0 and not unlocked:
            if lifetime(pid) != ticks: raise RuntimeError()
            watch_until = time.monotonic() + idle
            emit('WATCHING')
        elif command == b'P' and lock >= 0:
            if identity(staged) != candidate: raise RuntimeError()
            if unlocked: emit('HELD' if held(marker()) else 'WAITING')
            else:
                if identity('/opt/spacesuit/codex-package') != active: raise RuntimeError()
                emit('ATTEMPT' if os.fstat(lock).st_mtime_ns > baseline else 'LOCKED')
        elif command == b'R' and lock >= 0 and not unlocked:
            if time.monotonic() < watch_until: raise RuntimeError()
            install()
            fcntl.flock(lock,fcntl.LOCK_UN)
            unlocked = True
            emit('RELEASED')
        elif command == b'X':
            finished = True
            break
        else: raise RuntimeError()
except BaseException: finished = False
try: cleanup()
except BaseException: finished = False
if finished: emit('CLEAN')
sys.exit(0 if finished else 1)
"#;

struct PackageGuard {
    stream: KubernetesStream,
    input: Option<Box<dyn Write + Send>>,
    output: BufReader<Box<dyn Read + Send>>,
}
impl PackageGuard {
    fn request(&mut self, command: u8) -> std::io::Result<String> {
        self.stream.set_deadline(
            Instant::now() + Duration::from_secs(if command == b'X' { 45 } else { 10 }),
        )?;
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| std::io::Error::other("package guard input unavailable"))?;
        input.write_all(&[command])?;
        input.flush()?;
        let mut line = String::new();
        self.output.by_ref().take(1024).read_line(&mut line)?;
        if !line.ends_with('\n') {
            return Err(std::io::Error::other("package guard response unavailable"));
        }
        Ok(line.trim_end().to_owned())
    }
    fn expect(&mut self, command: u8, response: &str) {
        assert_eq!(
            self.request(command).expect("owned package guard response"),
            response
        );
    }
    fn finish(&mut self) -> bool {
        let clean = self.request(b'X').is_ok_and(|value| value == "CLEAN");
        drop(self.input.take());
        let deadline = Instant::now() + Duration::from_secs(45);
        while Instant::now() < deadline {
            match self.stream.try_wait() {
                Ok(Some(exit)) => return clean && exit.exit_code == Some(0),
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => return false,
            }
        }
        false
    }
}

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

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn observe_interactive_continuation(
    provider: &mut KubernetesRuntimeProvider,
    connection: &Connection,
    project: &Id,
    thread: &str,
    prompt: &str,
    verify: impl Fn(),
) {
    let baseline = rpc(
        provider,
        connection,
        "thread/read",
        json!({"threadId":thread,"includeTurns":true}),
    );
    assert!(baseline["thread"]["id"] == thread);
    let retained = baseline["thread"]["turns"].as_array().unwrap();
    struct HistoryProgress {
        baseline_in_progress: usize,
        validated_polls: usize,
        added_turns: Option<usize>,
        observed_status: &'static str,
    }
    impl Drop for HistoryProgress {
        fn drop(&mut self) {
            if std::thread::panicking() {
                let _ = writeln!(
                    std::io::stderr().lock(),
                    "K23 history_observer baseline_in_progress={} last_validated_polls={} added_turns={:?} observed_status={}",
                    self.baseline_in_progress,
                    self.validated_polls,
                    self.added_turns,
                    self.observed_status,
                );
            }
        }
    }
    let mut progress = HistoryProgress {
        baseline_in_progress: retained
            .iter()
            .filter(|turn| turn["status"] == "inProgress")
            .count(),
        validated_polls: 0,
        added_turns: None,
        observed_status: "unobserved",
    };
    #[cfg(windows)]
    use super::super::performance as console_adapter;
    #[cfg(target_os = "macos")]
    use super::super::mac as console_adapter;
    console_adapter::codex_console(
        project,
        thread,
        Some((prompt, &mut || {
            let history = rpc(
                provider,
                connection,
                "thread/read",
                json!({"threadId":thread,"includeTurns":true}),
            );
            assert!(
                history["thread"]["id"] == thread,
                "interactive continuation changed thread"
            );
            let turns = history["thread"]["turns"].as_array().unwrap();
            assert!(
                turns.len() >= retained.len()
                    && turns
                        .iter()
                        .zip(retained)
                        .all(|(after, before)| after["id"] == before["id"]),
                "interactive continuation lost or reordered retained turns"
            );
            let added = &turns[retained.len()..];
            assert!(
                added.len() <= 1,
                "interactive continuation created multiple turns"
            );
            progress.validated_polls += 1;
            progress.added_turns = Some(added.len());
            progress.observed_status = match added.first() {
                None => "no-turn",
                Some(turn) => match turn["status"].as_str() {
                    Some("inProgress") => "in-progress",
                    Some("completed") => "completed",
                    Some("failed") => "failed",
                    Some("interrupted") => "interrupted",
                    Some(_) => "other",
                    None => "missing",
                },
            };
            let Some(turn) = added.first() else {
                return false;
            };
            assert!(
                turn["error"].is_null()
                    && turn["status"] != "failed"
                    && turn["status"] != "interrupted",
                "interactive model turn failed"
            );
            if turn["status"] != "completed" {
                return false;
            }
            assert!(
                turn["id"].as_str().is_some_and(|id| !id.is_empty())
                    && turn["completedAt"].as_i64().is_some()
            );
            assert!(
                turn["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["type"] == "userMessage"
                        && item["content"].as_array().is_some_and(|content| content
                            .iter()
                            .any(|input| input["type"] == "text" && input["text"] == prompt))),
                "completed turn did not contain the submitted TUI prompt"
            );
            verify();
            true
        })),
    );
}

#[cfg(any(windows, target_os = "macos"))]
pub(super) fn verify_native_continuation(
    provider: &mut KubernetesRuntimeProvider,
    connection: &Connection,
    project: &Id,
    thread: &str,
) {
    let tests_digest = exec(project, &["sha256sum", "/workspace/test_total.py"], true);
    let code_digest = exec(project, &["sha256sum", "/workspace/total.py"], true);
    const PROMPT: &str = "Follow /workspace/update-continuation.md.";
    exec(
        project,
        &[
            "/bin/sh",
            "-c",
            "printf %s \"$1\" > /workspace/update-continuation.md",
            "fixture-instruction",
            "Extend total.py with an optional keyword-only factor argument defaulting to one. Return start plus factor times the sum of values. Keep the change minimal, preserve test_total.py, and run python3 -m unittest -v. Also verify total([2,3], start=7, factor=2) == 17.",
        ],
        true,
    );
    observe_interactive_continuation(provider, connection, project, thread, PROMPT, || {
        exec(
            project,
            &[
                "/bin/sh",
                "-c",
                r#"set -eu
code_after=$(sha256sum /workspace/total.py)
tests_after=$(sha256sum /workspace/test_total.py)
test "$code_after" != "$1"
test "$tests_after" = "$2"
python3 -m unittest -v
python3 -c 'from total import total; assert total([2,3], start=7, factor=2)==17; assert total([], start=4, factor=3)==4; assert total([2,3])==5'"#,
                "verify-k23-continuation",
                std::str::from_utf8(&code_digest)
                    .unwrap()
                    .trim_end_matches('\n'),
                std::str::from_utf8(&tests_digest)
                    .unwrap()
                    .trim_end_matches('\n'),
            ],
            true,
        );
    });
}

pub(super) fn continue_after_idle_update(
    fixture: &InstalledFixture,
    project: &Id,
    thread: &str,
    idle: Duration,
) {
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
    assert!(resumed.pointer("/thread/id").and_then(Value::as_str) == Some(thread));
    let original_turns: Vec<_> = resumed["thread"]["turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|turn| turn["id"].clone())
        .collect();
    assert!(!original_turns.is_empty(), "pre-update history is empty");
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
    let status = || {
        let ControllerAdminResponse::CodexUpdateStatus { status } = administration
            .controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
                project_id: project.clone(),
                environment_id: environment.clone(),
            })
            .unwrap()
        else {
            panic!("Controller update status is unavailable")
        };
        assert_ne!(
            status.phase,
            crate::CodexUpdatePhase::Failed,
            "Controller preparation failed: {:?}",
            status.reason
        );
        status
    };
    let wait_reason = |expected: &str| {
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let current = status();
            assert_ne!(current.phase, crate::CodexUpdatePhase::Applied);
            if current.reason.as_deref() == Some(expected) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Controller did not report {expected}: {:?}",
                current.reason
            );
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    let lifetime = provider
        .process_lifetime(&before.resources, &before.process)
        .unwrap();
    let controller = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.system_namespace,
            &ObjectName::new("controller-0").unwrap(),
            &ObjectName::new("controller").unwrap(),
        )
        .unwrap();
    let mut stream = fixture
        .client
        .exec_stream(
            &fixture.deployment,
            &live_inputs::selected(fixture, &before),
            &[
                "/usr/bin/sudo".into(),
                "-n".into(),
                "--".into(),
                "python3".into(),
                "-c".into(),
                PACKAGE_GUARD.into(),
                expected_release.clone(),
                expected_digest.as_str()[7..].into(),
                staged_path.clone(),
                lifetime.pid.to_string(),
                lifetime.start_time.to_string(),
                idle.as_secs().to_string(),
            ],
            true,
            false,
        )
        .unwrap();
    let input = stream.take_stdin();
    let output = BufReader::new(stream.take_stdout().expect("package guard output"));
    let mut guard = PackageGuard {
        stream,
        input,
        output,
    };
    // Arm side effects only inside catch_unwind, keeping the stream owner alive
    // until the guardian has restored sync and confirmed both exact exits.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        exec(project, &["touch", "/workspace/release-update-hold"], true);
        wait_reason("waiting for the configured idle interval");
        let mut resumed_at = None;
        live_inputs::with_writers_held(fixture, std::slice::from_ref(&before), |writers| {
            wait_reason("Codex activity transport is unavailable; the idle interval will restart");
            guard.expect(b'S', "LOCKED");
            let deadline = Instant::now() + idle + Duration::from_secs(1);
            while Instant::now() < deadline {
                writers[0].active();
                guard.expect(b'P', "LOCKED");
                assert_ne!(status().phase, crate::CodexUpdatePhase::Applied);
                assert_eq!(
                    provider
                        .process_lifetime(&before.resources, &before.process)
                        .unwrap(),
                    lifetime
                );
                std::thread::sleep(Duration::from_secs(2));
            }
            // The pidfd watcher begins before CONT and rejects any drain for
            // one whole new idle interval, including between host-side probes.
            resumed_at = Some(Instant::now());
            guard.expect(b'C', "WATCHING");
        });
        while Instant::now() < resumed_at.unwrap() + idle {
            guard.expect(b'P', "LOCKED");
            assert_ne!(status().phase, crate::CodexUpdatePhase::Applied);
            std::thread::sleep(Duration::from_secs(2));
        }
        eprintln!(
            "model update: unknown activity blocked activation and a fresh complete idle interval preceded drain"
        );
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let observed = provider
                .inspect_codex_process(&before.resources, &before.process.app_server_instance_id)
                .unwrap();
            let attempted = guard.request(b'P').unwrap() == "ATTEMPT";
            assert_ne!(status().phase, crate::CodexUpdatePhase::Applied);
            assert_eq!(observed.0, before.runtime);
            if observed.1.is_none() && attempted {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "actual package lock failure was not witnessed after drain"
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        assert_eq!(claims(&fixture.deployment), before_claims);
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        guard.expect(b'R', "RELEASED");
        let deadline = Instant::now() + Duration::from_secs(180);
        while guard.request(b'P').unwrap() != "HELD" {
            assert!(
                Instant::now() < deadline,
                "successful publication reply was not held"
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        // Kubernetes publication has a 120-second captured-exec deadline. Keep
        // both remote lifetimes held beyond it before asking for reconciliation.
        let deadline = Instant::now() + Duration::from_secs(121);
        while Instant::now() < deadline {
            guard.expect(b'P', "HELD");
            std::thread::sleep(Duration::from_secs(2));
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            guard.expect(b'P', "HELD");
            let current = status();
            if current.phase == crate::CodexUpdatePhase::Applied {
                assert_eq!(
                    current.current_release.as_deref(),
                    Some(expected_release.as_str())
                );
                break;
            }
            assert!(
                Instant::now() < deadline,
                "publication reply loss did not reconcile: {:?}",
                current.reason
            );
            std::thread::sleep(Duration::from_secs(2));
        }
        let recovered = connection(&administration, project, &environment);
        assert_eq!(
            recovered.process.process_generation,
            before.process.process_generation + 1
        );
        fixture
            .client
            .check_pod(&fixture.deployment, &controller)
            .unwrap();
        guard.expect(b'P', "HELD");
        eprintln!(
            "model update: real lock failure recovered; Applied and one generation reconciled while the successful publisher reply remained withheld"
        );
    }));
    assert!(
        guard.finish(),
        "package fault cleanup or exact process departure was not confirmed"
    );
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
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
    assert_eq!(
        after.process.process_generation,
        before.process.process_generation + 1
    );
    assert_eq!(after.process.runtime_digest, expected_digest);
    assert_eq!(after.runtime.release, expected_release);
    assert_eq!(
        exec(project, &["stat", "-c", "%d:%i:%Y", &staged_path], true),
        staged_identity
    );
    exec(project, &["rm", "/workspace/release-update-hold"], true);
    exec(project, &["python3", "-m", "unittest", "-v"], true);
    let resumed = rpc(
        &mut provider,
        &after,
        "thread/resume",
        json!({"threadId":thread,"cwd":"/workspace","approvalPolicy":"never","sandbox":"danger-full-access"}),
    );
    assert!(resumed.pointer("/thread/id").and_then(Value::as_str) == Some(thread));
    assert!(
        resumed["thread"]["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|turn| &turn["id"])
            .take(original_turns.len())
            .eq(&original_turns),
        "updated thread lost or reordered the pre-update turns"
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
            .filter(|turn| turn["status"] == "completed")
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
    #[cfg(any(windows, target_os = "macos"))]
    verify_native_continuation(&mut provider, &after, project, thread);
    let digest_arguments = [
        "sha256sum",
        "/workspace/total.py",
        "/workspace/test_total.py",
    ];
    let edited_digests = exec(project, &digest_arguments, true);
    let fresh = model_command(
        project,
        None,
        "Create /workspace/headless-after-update.txt containing exactly fresh-headless-after-update followed by one newline. Do not edit any other file.",
    );
    assert!(
        fresh != thread,
        "the fresh headless task reused the retained thread"
    );
    assert!(
        exec(
            project,
            &["cat", "/workspace/headless-after-update.txt"],
            true
        ) == b"fresh-headless-after-update\n",
        "fresh headless task output did not match"
    );
    assert!(
        exec(project, &digest_arguments, true) == edited_digests,
        "fresh headless task modified the retained fixture"
    );
    exec(
        project,
        &[
            "rm",
            "/workspace/headless-after-update.txt",
            "/workspace/update-continuation.md",
        ],
        true,
    );
    eprintln!(
        "model update: Controller idle activation preserved the Pod, claims, Python and upstream thread; one retained notice, a fresh headless task and a third independently verified interactive edit passed"
    );
}
