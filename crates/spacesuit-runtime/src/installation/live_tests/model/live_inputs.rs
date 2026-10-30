//! TC-SEC-BACKEND-KUBERNETES-001 / K16: registered live authentication,
//! private retained work, host-offline reconnect, explicit in-place refresh,
//! and concurrent official token renewal.
use super::*;
use spacesuit_core::{
    backend::{RuntimeConnection, RuntimeProvider},
    configuration::Digest,
};
use spacesuit_provider_kubernetes::{
    KubernetesResourceSet, KubernetesRuntimeProvider, KubernetesStream, ObjectName, PodSelection,
    ResourceKind, ResourceScope,
};
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::Barrier,
    time::Instant,
};
use zeroize::Zeroizing;

type Connection = crate::LaunchedEnvironment<KubernetesResourceSet>;
const AUTH_LIMIT: usize = 16 * 1024 * 1024;
const TESTS: &str = "set -eu\ntest \"$(sh total.sh 2 3)\" = 5\ntest \"$(sh total.sh)\" = 0\ntest \"$(sh total.sh -4 7 1)\" = 4\n";

struct Inputs(PathBuf);
impl Inputs {
    fn create() -> Self {
        let path = std::env::temp_dir().join(format!(
            "spacesuit-live-auth-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn populate(&self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700)).unwrap();
        }
        for directory in ["sources", "first", "second"] {
            fs::create_dir(self.0.join(directory)).unwrap();
        }
        for directory in ["first", "second"] {
            let compose = self.0.join(directory).join(".devcontainer");
            fs::create_dir(&compose).unwrap();
            crate::project::write(
                &compose.join("spacesuit.compose.yaml"),
                &json!({"services":{"spacesuit":{"image":setting("SPACESUIT_K8S_NETWORK_TEST_IMAGE")}}}),
            )
            .unwrap();
        }
        // Read the selected host credential once, privately and within the
        // existing authentication size bound. Only this fixture copy is written.
        let source = PathBuf::from(setting("SPACESUIT_K8S_CODEX_AUTH_FILE"));
        let before = fs::metadata(&source).expect("selected authentication metadata");
        assert!(before.is_file() && before.len() > 0 && before.len() <= AUTH_LIMIT as u64);
        let mut bytes = Zeroizing::new(Vec::new());
        fs::File::open(&source)
            .expect("selected authentication readable")
            .take(AUTH_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .expect("bounded authentication read");
        let after = fs::metadata(&source).expect("selected authentication metadata");
        assert!(
            bytes.len() == before.len() as usize
                && before.len() == after.len()
                && before.modified().ok() == after.modified().ok(),
            "selected authentication changed during private fixture capture"
        );
        auth_proof(&bytes);
        crate::runtime_control::write_new_file(&self.0.join("sources/auth.json"), &bytes).unwrap();
        for (file, content) in [("shared", "host-v1\n"), ("sibling", "unselected\n")] {
            crate::runtime_control::write_new_file(
                &self.0.join("sources").join(file),
                content.as_bytes(),
            )
            .unwrap();
        }
    }

    fn cleanup(&self) -> std::io::Result<()> {
        let absent_or_removed = |result: std::io::Result<()>| match result {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        };
        for directory in ["sources", "offline"] {
            for file in ["auth.json", "shared", "sibling"] {
                absent_or_removed(fs::remove_file(self.0.join(directory).join(file)))?;
            }
            absent_or_removed(fs::remove_dir(self.0.join(directory)))?;
        }
        for directory in ["first", "second"] {
            let compose = self.0.join(directory).join(".devcontainer");
            absent_or_removed(fs::remove_file(compose.join("spacesuit.compose.yaml")))?;
            absent_or_removed(fs::remove_dir(compose))?;
            absent_or_removed(fs::remove_dir(self.0.join(directory)))?;
        }
        absent_or_removed(fs::remove_dir(&self.0))?;
        match fs::symlink_metadata(&self.0) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => Err(std::io::Error::other(
                "private fixture directory was not removed",
            )),
        }
    }
}
impl Drop for Inputs {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

// The descriptor fences every signal to one exact child lifetime. EOF, signal,
// timeout and protocol failure all attempt CONT; only an explicit release can
// produce exit zero. The guardian never reads authentication or writes files.
const HOLD_WRITER: &str = r#"import os, select, signal, sys, time
pid, expected = map(int, sys.argv[1:])
end = time.monotonic() + 1190
cancelled = False
fd, armed, released, resumed = -1, False, False, False
def cancel(*_):
    global cancelled
    cancelled = True
for sig in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT):
    signal.signal(sig, cancel)
os.set_blocking(1, False)
def stat(path):
    with open(path) as file:
        fields = file.read(4096).rsplit(')', 1)[1].split()
    return fields[0], int(fields[19])
def states():
    if select.select([fd], [], [], 0)[0]: raise RuntimeError('identity')
    state, ticks = stat(f'/proc/{pid}/stat')
    if ticks != expected or state in ('Z', 'X', 'x'): raise RuntimeError('identity')
    tasks = os.listdir(f'/proc/{pid}/task')
    if not tasks: raise RuntimeError('identity')
    result = [stat(f'/proc/{pid}/task/{tid}/stat')[0] for tid in tasks]
    if select.select([fd], [], [], 0)[0]: raise RuntimeError('identity')
    return result
def live():
    if cancelled or time.monotonic() >= end: raise RuntimeError()
def emit(value):
    if os.write(1, value) != len(value): raise RuntimeError()
try:
    while not select.select([0], [], [], 0.25)[0]: live()
    if os.read(0, 1) != b'S': raise RuntimeError()
    live()
    fd = os.pidfd_open(pid, 0)
    if any(state in ('T', 't') for state in states()): raise RuntimeError()
    live()
    armed = True
    signal.pidfd_send_signal(fd, signal.SIGSTOP, None, 0)
    stop_end = min(end, time.monotonic() + 5)
    while not all(state == 'T' for state in states()):
        live()
        if time.monotonic() >= stop_end: raise RuntimeError()
        time.sleep(0.02)
    live()
    emit(b'READY\n')
    while True:
        live()
        ready, _, _ = select.select([0, fd], [], [], 0.25)
        if fd in ready: raise RuntimeError()
        if 0 not in ready: continue
        command = os.read(0, 1)
        live()
        if command == b'R':
            released = True
            break
        if command != b'P' or not all(state == 'T' for state in states()): raise RuntimeError()
        live()
        emit(b'ACTIVE\n')
except BaseException:
    released = False
finally:
    if armed:
        try:
            signal.pidfd_send_signal(fd, signal.SIGCONT, None, 0)
            resume_end = time.monotonic() + 5
            while True:
                if time.monotonic() >= resume_end: raise RuntimeError()
                try:
                    running = not any(state in ('T', 't') for state in states())
                except FileNotFoundError as error:
                    parts = (error.filename or '').split('/')
                    if len(parts) != 6 or parts[:4] != ['', 'proc', str(pid), 'task'] or parts[5] != 'stat' or not parts[4].isdecimal() or int(parts[4]) == pid: raise
                else:
                    if time.monotonic() >= resume_end: raise RuntimeError()
                    if running: break
                time.sleep(0.02)
            resumed = True
        except BaseException as error:
            released = False
            if isinstance(error, FileNotFoundError) and error.filename and error.filename.startswith(f'/proc/{pid}/task/'):
                category = 'missing-task-stat'
            elif error.args == ('identity',) or isinstance(error, ProcessLookupError) or (isinstance(error, FileNotFoundError) and error.filename in (f'/proc/{pid}/stat', f'/proc/{pid}/task')):
                category = 'leader-or-pidfd'
            else: category = 'other'
            try:
                os.set_blocking(2, False)
                os.write(2, category.encode() + b'\n')
            except OSError: pass
    if fd >= 0: os.close(fd)
    if resumed:
        try: emit(b'RESUMED\n')
        except BaseException: released = False
sys.exit(0 if released and resumed else 1)
"#;

pub(super) struct Guardian {
    stream: KubernetesStream,
    input: Option<Box<dyn Write + Send>>,
    output: Option<Box<dyn Read + Send>>,
}
impl Guardian {
    fn expect(&mut self, expected: &[u8]) -> std::io::Result<()> {
        let mut received = vec![0; expected.len()];
        self.output
            .as_mut()
            .ok_or_else(|| std::io::Error::other("guardian output unavailable"))?
            .read_exact(&mut received)?;
        if received != expected {
            return Err(std::io::Error::other("guardian response mismatch"));
        }
        Ok(())
    }
    fn send(&mut self, command: &[u8]) -> std::io::Result<()> {
        let input = self
            .input
            .as_mut()
            .ok_or_else(|| std::io::Error::other("guardian input unavailable"))?;
        input.write_all(command)?;
        input.flush()
    }
    pub(super) fn active(&mut self) {
        self.stream
            .set_deadline(Instant::now() + Duration::from_secs(10))
            .unwrap();
        assert!(
            self.stream.try_wait().unwrap().is_none(),
            "authentication writer guard exited early"
        );
        self.send(b"P").expect("authentication writer guard probe");
        self.expect(b"ACTIVE\n")
            .expect("authentication writer remained stopped");
    }
    fn release(&mut self) -> bool {
        let requested = self
            .stream
            .set_deadline(Instant::now() + Duration::from_secs(10))
            .is_ok()
            && self.send(b"R").is_ok();
        // Drop only stdin: EOF also runs remote CONT cleanup. Keep the stream
        // owner alive until restoration/exit is observed or visibly unconfirmed.
        drop(self.input.take());
        let deadline = Instant::now() + Duration::from_secs(45);
        let bounded = self.stream.set_deadline(deadline).is_ok();
        let resumed = bounded && self.expect(b"RESUMED\n").is_ok();
        eprintln!("writer restoration: requested={requested} resumed={resumed}");
        while Instant::now() < deadline {
            match self.stream.try_wait() {
                Ok(Some(exit)) => {
                    let mut diagnostic = Vec::new();
                    if let Some(stderr) = self.stream.take_stderr() {
                        let _ = stderr.take(64).read_to_end(&mut diagnostic);
                    }
                    let python = match diagnostic.as_slice() {
                        b"missing-task-stat\n" => "missing-task-stat",
                        b"leader-or-pidfd\n" => "leader-or-pidfd",
                        b"other\n" => "other",
                        b"" => "not-reported",
                        _ => "unrecognized",
                    };
                    let exit_category = match exit.exit_code {
                        Some(0) => "zero",
                        Some(_) => "nonzero",
                        None => "unknown",
                    };
                    eprintln!("writer restoration: exit={exit_category} python={python}");
                    return requested && resumed && exit.exit_code == Some(0);
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => {
                    eprintln!("writer restoration: exit=unavailable");
                    return false;
                }
            }
        }
        eprintln!("writer restoration: exit=deadline");
        false
    }
}

pub(super) fn with_writers_held(
    fixture: &InstalledFixture,
    connections: &[Connection],
    action: impl FnOnce(&mut [Guardian]),
) {
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    let lifetimes: Vec<_> = connections
        .iter()
        .map(|connection| {
            provider
                .process_lifetime(&connection.resources, &connection.process)
                .unwrap()
        })
        .collect();
    let mut guards = Vec::new();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for (connection, lifetime) in connections.iter().zip(&lifetimes) {
            let mut stream = fixture
                .client
                .exec_stream(
                    &fixture.deployment,
                    &selected(fixture, connection),
                    &[
                        "python3".into(),
                        "-c".into(),
                        HOLD_WRITER.into(),
                        lifetime.pid.to_string(),
                        lifetime.start_time.to_string(),
                    ],
                    true,
                    false,
                )
                .unwrap();
            let input = stream.take_stdin();
            let output = stream.take_stdout();
            guards.push(Guardian {
                stream,
                input,
                output,
            });
            let guard = guards.last_mut().unwrap();
            guard
                .stream
                .set_deadline(Instant::now() + Duration::from_secs(10))
                .unwrap();
            guard
                .send(b"S")
                .expect("owned authentication writer guard start");
            guard
                .expect(b"READY\n")
                .expect("exact authentication writer stopped");
        }
        action(&mut guards);
    }));
    eprintln!("writer restoration: action_panicked={}", result.is_err());
    let mut restored = true;
    for guard in &mut guards {
        restored &= guard.release();
    }
    for (connection, lifetime) in connections.iter().zip(&lifetimes) {
        let observed = provider.process_lifetime(&connection.resources, &connection.process);
        let category = match &observed {
            Ok(after) if after == lifetime => "same",
            Ok(_) => "changed",
            Err(_) => "unavailable",
        };
        eprintln!("writer restoration: post_lifetime={category}");
        restored &= observed.is_ok_and(|after| after == *lifetime);
    }
    assert!(
        restored,
        "authentication writer restoration was not confirmed"
    );
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}

pub(super) fn selected(fixture: &InstalledFixture, connection: &Connection) -> PodSelection {
    let handle = connection
        .resources
        .handles()
        .iter()
        .find(|handle| handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute)
        .unwrap();
    assert!(
        fixture
            .client
            .inspect_resource(&fixture.deployment, handle)
            .unwrap()
            .is_some(),
        "exact environment ownership is unavailable"
    );
    let selected = fixture
        .client
        .select_pod(
            &fixture.deployment,
            &fixture.deployment.workload_namespace,
            &handle.name,
            &ObjectName::new("environment").unwrap(),
        )
        .unwrap();
    let physical = connection.resources.physical().unwrap();
    assert!(
        selected.uid == handle.uid
            && selected.uid == physical.pod_uid
            && selected.container_id == physical.container_id
            && selected.restart_count == physical.restart_count as i32,
        "exact environment identity changed"
    );
    selected
}

fn capture_auth(
    fixture: &InstalledFixture,
    connection: &Connection,
) -> (String, Zeroizing<Vec<u8>>) {
    let selected = selected(fixture, connection);
    let script = "set -eu; file=$CODEX_HOME/auth.json; test -f \"$file\"; test ! -L \"$file\"; before=$(stat -c '%d:%i:%s:%Y' \"$file\"); stat -c '%d:%i' \"$file\"; cat \"$file\"; test \"$(stat -c '%d:%i:%s:%Y' \"$file\")\" = \"$before\"";
    let result = fixture
        .client
        .exec_captured(
            &fixture.deployment,
            &selected,
            &["/bin/sh".into(), "-c".into(), script.into()],
            Zeroizing::default(),
            AUTH_LIMIT + 128,
            Duration::from_secs(30),
            CancellationToken::default(),
        )
        .expect("bounded private authentication capture");
    let stdout = Zeroizing::new(result.stdout);
    let stderr = Zeroizing::new(result.stderr);
    assert!(
        result.exit_code == Some(0) && stderr.is_empty(),
        "private authentication capture was incomplete"
    );
    let boundary = stdout
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("authentication inode observation");
    let inode = std::str::from_utf8(&stdout[..boundary]).unwrap().to_owned();
    let bytes = Zeroizing::new(stdout[boundary + 1..].to_vec());
    auth_proof(&bytes);
    (inode, bytes)
}

fn auth_proof(bytes: &[u8]) -> ([Digest; 2], Option<jiff::Timestamp>) {
    #[derive(serde::Deserialize)]
    struct Tokens<'a> {
        access_token: &'a str,
        refresh_token: &'a str,
    }
    #[derive(serde::Deserialize)]
    struct Auth<'a> {
        auth_mode: Option<&'a str>,
        #[serde(borrow)]
        tokens: Tokens<'a>,
        last_refresh: Option<&'a str>,
    }
    let auth: Auth<'_> = serde_json::from_slice(bytes)
        .unwrap_or_else(|_| panic!("selected managed ChatGPT authentication shape is invalid"));
    assert!(
        auth.auth_mode.is_none_or(|mode| mode == "chatgpt")
            && !auth.tokens.access_token.is_empty()
            && !auth.tokens.refresh_token.is_empty(),
        "K16 renewal requires selected managed ChatGPT authentication"
    );
    (
        [
            Digest::of_bytes(auth.tokens.access_token.as_bytes()),
            Digest::of_bytes(auth.tokens.refresh_token.as_bytes()),
        ],
        auth.last_refresh.map(|value| {
            value
                .parse()
                .unwrap_or_else(|_| panic!("official authentication refresh timestamp is invalid"))
        }),
    )
}

fn rpc(
    fixture: &InstalledFixture,
    connection: &Connection,
    method: &str,
    params: Value,
) -> Result<Vec<Value>, spacesuit_core::codex::CodexError> {
    let mut provider =
        KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone()).unwrap();
    crate::tunnel::app_server_requests_bounded(
        &mut provider,
        &connection.resources,
        &connection.process,
        &[(method, params)],
        MODEL_OUTPUT_BYTES as usize,
    )
}

fn private_work(
    fixture: &InstalledFixture,
    connections: &[Connection],
    projects: &[Id; 2],
    threads: &[String],
) {
    for index in 0..2 {
        let own = &threads[index];
        let peer = &threads[1 - index];
        let read = || {
            let result = rpc(
                fixture,
                &connections[index],
                "thread/read",
                json!({"threadId":own,"includeTurns":true}),
            )
            .expect("own retained history readable");
            assert!(
                result[0].pointer("/thread/id").and_then(Value::as_str) == Some(own.as_str())
                    && result[0]
                        .pointer("/thread/turns")
                        .and_then(Value::as_array)
                        .is_some_and(|turns| !turns.is_empty())
            );
        };
        read();
        let rejected = rpc(
            fixture,
            &connections[index],
            "thread/read",
            json!({"threadId":peer,"includeTurns":true}),
        );
        assert!(
            rejected.is_err_and(
                |error| error.code == spacesuit_core::codex::CodexErrorCode::Incompatible
            ),
            "peer private history was not rejected by the upstream app-server"
        );
        read();
        exec(
            &projects[index],
            &[
                "sh",
                "-c",
                "set -eu; for base in \"$HOME\" \"$CODEX_HOME\" /workspace; do test -f \"$base/private-$1\"; test ! -e \"$base/private-$2\"; done; test ! -e \"$CODEX_HOME/sibling\"; test ! -e /workspace/sibling",
                "private-canaries",
                if index == 0 { "first" } else { "second" },
                if index == 0 { "second" } else { "first" },
            ],
            true,
        );
    }
}

fn useful_work(project: &Id, thread: Option<&str>, stage: usize) -> String {
    let before = exec(project, &["sha256sum", "/workspace/total.sh"], true);
    let tests = exec(project, &["sha256sum", "/workspace/test_total.sh"], true);
    let prompt = [
        "Fix total.sh to print the sum of all integer arguments, or zero with no arguments. Use a minimal portable shell script. Do not edit test_total.sh. Run sh test_total.sh.",
        "Extend total.sh so TOTAL_START, when set, supplies the initial sum; keep the default zero. Do not edit test_total.sh. Run the existing tests and verify TOTAL_START=7 sh total.sh 2 3 prints 12.",
        "Extend total.sh so TOTAL_DOUBLE=1 doubles the final result, including TOTAL_START; preserve all existing behavior. Do not edit test_total.sh. Run the tests and verify TOTAL_START=7 TOTAL_DOUBLE=1 sh total.sh 2 3 prints 24.",
    ][stage];
    let actual = model_command(project, thread, prompt);
    assert!(thread.is_none_or(|expected| actual == expected));
    exec(project, &["sh", "/workspace/test_total.sh"], true);
    if stage > 0 {
        exec(
            project,
            &[
                "sh",
                "-c",
                "set -eu; test \"$(TOTAL_START=7 sh /workspace/total.sh 2 3)\" = 12; test \"$(TOTAL_START=4 sh /workspace/total.sh)\" = 4",
            ],
            true,
        );
    }
    if stage > 1 {
        exec(
            project,
            &[
                "sh",
                "-c",
                "set -eu; test \"$(TOTAL_START=7 TOTAL_DOUBLE=1 sh /workspace/total.sh 2 3)\" = 24; test \"$(TOTAL_DOUBLE=1 sh /workspace/total.sh -4 7 1)\" = 8",
            ],
            true,
        );
    }
    assert!(
        exec(project, &["sha256sum", "/workspace/total.sh"], true) != before
            && exec(project, &["sha256sum", "/workspace/test_total.sh"], true) == tests,
        "useful edit or immutable independent test evidence missing"
    );
    actual
}

#[test]
#[ignore = "requires exclusive local k3d, imported pins, public CLI and selected managed ChatGPT authentication"]
fn registered_live_auth_shares_only_selected_file_and_preserves_private_work() {
    let store = OperationsStore::for_current_user().unwrap();
    let name = Id::new("wp026-live-auth").unwrap();
    let projects = [
        unique_id("wp026-live-first").unwrap(),
        unique_id("wp026-live-second").unwrap(),
    ];
    assert!(
        load(&store, &name).unwrap().is_none()
            && store
                .read_runtime::<KubernetesTarget>(&name)
                .unwrap()
                .is_none()
    );
    for project in &projects {
        assert!(store.read_project_runtime(project).unwrap().is_none());
    }
    let original = object_identities(&["get", "nodes,namespaces,pv"]);
    assert_profiles_removed(&original);
    let inputs = Inputs::create();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        inputs.populate();
        let fixture = installed_fixture(name.as_str(), false);
        registration_refusals(
            &fixture,
            &inputs.0.join("first"),
            &projects[0],
            &inputs.0.join("sources/auth.json"),
        );
        let mut prepared = Vec::new();
        let mut threads = Vec::new();
        for (index, project) in projects.iter().enumerate() {
            assert!(
                fixture
                    .store
                    .read_project_runtime(project)
                    .unwrap()
                    .is_none()
            );
            fixture
                .store
                .write_project_runtime(&fixture.runtime.bind_project(project.clone()))
                .unwrap();
            let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
                "schema_version":"1", "project":{"name":project}, "runtime":fixture.runtime.name,
                "workspace":{"mode":"local-only"}, "authentication":{"codex":{"file":inputs.0.join("sources/auth.json"),"mode":"live"}},
                "container":{"engine":{"host":"deny","private":{"enabled":false}}}, "network":{"mode":"default-allow"}, "agents":{"codex":{"auto_update":false}},
                "mounts":{"read_only":[{"source":inputs.0.join("sources/shared"),"target":"/workspace/read-only"}],"read_write":[{"source":inputs.0.join("sources/shared"),"target":"/workspace/shared"}]},
                "seed":{"files":[{"source":inputs.0.join("sources/shared"),"target":"/workspace/copied","permissions":"0600"}]}
            })).unwrap()).unwrap();
            prepared.push(register_model_configuration(
                &fixture,
                configuration,
                &inputs.0.join(if index == 0 { "first" } else { "second" }),
            ));
            assert!(prepared[index].authentication.is_none());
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
                project,
                &["sudo", "apk", "add", "--no-cache", "python3"],
                true,
            );
            exec(
                project,
                &[
                    "sh",
                    "-c",
                    "set -eu; for base in \"$HOME\" \"$CODEX_HOME\" /workspace; do printf private > \"$base/private-$1\"; done; printf '%s\\n' 'printf \"%s\\n\" \"${1:-0}\"' > /workspace/total.sh; printf '%s' \"$2\" > /workspace/test_total.sh; git -C /workspace add total.sh test_total.sh; git -C /workspace -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm fixture; if sh -c 'printf denied >> /workspace/read-only' 2>/dev/null; then exit 1; fi; if sudo sh -c 'printf denied >> /workspace/read-only' 2>/dev/null; then exit 1; fi",
                    "prepare-private-work",
                    if index == 0 { "first" } else { "second" },
                    TESTS,
                ],
                true,
            );
            exec(project, &["sh", "/workspace/test_total.sh"], false);
            threads.push(useful_work(project, None, 0));
        }
        let administration =
            crate::KubernetesControllerAdministration::for_runtime(&fixture.runtime).unwrap();
        let environments = projects.each_ref().map(|project| {
            Id::new(
                spacesuit_core::environment::derive_environment_id(
                    project.as_str(),
                    &Default::default(),
                )
                .unwrap(),
            )
            .unwrap()
        });
        let connections: Vec<_> = (0..2)
            .map(|index| {
                update::connection(&administration, &projects[index], &environments[index])
            })
            .collect();
        let environment_claims: Vec<_> = connections
            .iter()
            .map(|connection| {
                connection
                    .resources
                    .physical()
                    .unwrap()
                    .storage
                    .iter()
                    .find(|claim| claim.scope == ResourceScope::Environment)
                    .unwrap()
                    .claim_uid
                    .clone()
            })
            .collect();
        assert!(environment_claims[0] != environment_claims[1]);
        let auth_before = capture_auth(&fixture, &connections[0]);
        let auth_peer = capture_auth(&fixture, &connections[1]);
        assert!(
            auth_before.0 == auth_peer.0 && auth_before.1 == auth_peer.1,
            "selected live authentication is not the same file"
        );
        let shared_inode = exec(
            &projects[0],
            &["stat", "-c", "%d:%i", "/workspace/shared"],
            true,
        );
        assert!(
            exec(
                &projects[1],
                &["stat", "-c", "%d:%i", "/workspace/shared"],
                true
            ) == shared_inode
        );
        private_work(&fixture, &connections, &projects, &threads);

        fs::rename(inputs.0.join("sources"), inputs.0.join("offline")).unwrap();
        exec(
            &projects[0],
            &[
                "sh",
                "-c",
                "printf 'cluster-v2\\n' > /workspace/shared; printf private-copy > /workspace/copied",
            ],
            true,
        );
        for index in 0..2 {
            assert!(useful_work(&projects[index], Some(&threads[index]), 1) == threads[index]);
            exec(
                &projects[index],
                &[
                    "sh",
                    "-c",
                    "set -eu; test \"$(cat /workspace/shared)\" = cluster-v2; test \"$(cat /workspace/read-only)\" = cluster-v2",
                ],
                true,
            );
        }
        exec(
            &projects[1],
            &["sh", "-c", "test \"$(cat /workspace/copied)\" = host-v1"],
            true,
        );
        private_work(&fixture, &connections, &projects, &threads);
        fs::rename(inputs.0.join("offline"), inputs.0.join("sources")).unwrap();
        assert!(fs::read(inputs.0.join("sources/shared")).unwrap() == b"host-v1\n");
        for project in &projects {
            exec(
                project,
                &["sh", "-c", "test \"$(cat /workspace/shared)\" = cluster-v2"],
                true,
            );
        }

        // The fixture stages current cluster auth while both exact writers are
        // held. This is explicit test arrangement, never automatic reverse sync.
        with_writers_held(&fixture, &connections, |guards| {
            let current = capture_auth(&fixture, &connections[0]);
            let peer = capture_auth(&fixture, &connections[1]);
            assert!(current.0 == auth_before.0 && current.0 == peer.0 && current.1 == peer.1);
            fs::write(inputs.0.join("sources/auth.json"), current.1.as_slice()).unwrap();
            fs::write(inputs.0.join("sources/shared"), b"host-v3\n").unwrap();
            for guard in guards.iter_mut() {
                guard.active();
            }
            assert!(
                crate::native_kubernetes::publish_sources(&administration, &prepared[0], true)
                    .unwrap()
                    == 2
            );
            // This same guardian cannot answer after timeout, failure or CONT.
            for guard in guards.iter_mut() {
                guard.active();
            }
            for (index, connection) in connections.iter().enumerate() {
                let after = capture_auth(&fixture, connection);
                assert!(
                    after.0 == current.0 && after.1 == current.1,
                    "explicit refresh changed shared authentication identity or current content"
                );
                let chosen = selected(&fixture, connection);
                let result = fixture.client.exec_captured(&fixture.deployment, &chosen, &["sh".into(), "-c".into(), "set -eu; test \"$(cat /workspace/shared)\" = host-v3; test \"$(cat /workspace/read-only)\" = host-v3; stat -c '%d:%i' /workspace/shared".into()], Zeroizing::default(), 128, Duration::from_secs(30), CancellationToken::default()).unwrap();
                assert!(
                    result.exit_code == Some(0)
                        && result.stdout == shared_inode
                        && result.stderr.is_empty(),
                    "explicit refresh did not reach the existing file mount"
                );
                assert!(selected(&fixture, &connections[index]) == chosen);
            }
        });

        let before_renewal = capture_auth(&fixture, &connections[0]);
        let proof_before = auth_proof(&before_renewal.1);
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            let handles: Vec<_> = connections
                .iter()
                .map(|connection| {
                    let barrier = &barrier;
                    let fixture = &fixture;
                    scope.spawn(move || {
                        barrier.wait();
                        let result = rpc(
                            fixture,
                            connection,
                            "account/read",
                            json!({"refreshToken":true}),
                        )
                        .expect("official concurrent account refresh request");
                        assert!(
                            result[0].pointer("/account/type").and_then(Value::as_str)
                                == Some("chatgpt"),
                            "managed ChatGPT account did not remain available"
                        );
                    })
                })
                .collect();
            for handle in handles {
                handle
                    .join()
                    .expect("concurrent official renewal request failed");
            }
        });
        let after_renewal = capture_auth(&fixture, &connections[0]);
        let peer_renewal = capture_auth(&fixture, &connections[1]);
        let proof_after = auth_proof(&after_renewal.1);
        assert!(
            after_renewal.0 == before_renewal.0
                && peer_renewal.0 == after_renewal.0
                && peer_renewal.1 == after_renewal.1,
            "concurrent renewal lost the shared authentication inode"
        );
        assert!(
            proof_before.0 != proof_after.0
                && proof_after.1.is_some()
                && proof_after.1 > proof_before.1,
            "actual upstream token renewal was not proven; account/read success alone is insufficient"
        );
        for index in 0..2 {
            assert!(useful_work(&projects[index], Some(&threads[index]), 2) == threads[index]);
        }
        private_work(&fixture, &connections, &projects, &threads);
        eprintln!(
            "K16 live authentication: two registered environments shared one selected file; independent real work and histories remained private; unavailable and stale host inputs did not overwrite cluster data; explicit full refresh preserved mount inodes; overlapping official refresh requests yielded changed tokens and continued work"
        );
    }));
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if load(&store, &name).unwrap().is_some() {
            assert!(remove_command(&name, &["--yes"])["complete"] == true);
        }
        assert!(
            object_identities(&["get", "nodes,namespaces,pv"]) == original
                && load(&store, &name).unwrap().is_none()
                && store
                    .read_runtime::<KubernetesTarget>(&name)
                    .unwrap()
                    .is_none()
        );
        assert_profiles_removed(&original);
        for project in &projects {
            assert!(store.read_project_runtime(project).unwrap().is_none());
        }
    }));
    let inputs_removed = inputs.cleanup().is_ok();
    assert!(
        removed.is_ok() && inputs_removed,
        "K16 runtime or private fixture cleanup was not confirmed"
    );
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
}
