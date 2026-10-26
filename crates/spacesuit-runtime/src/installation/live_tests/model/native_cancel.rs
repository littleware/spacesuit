//! TC-INT-BACKEND-KUBERNETES-001 / K05: native Ctrl+C stops the selected process.
use super::*;
use spacesuit_provider_kubernetes::{KubernetesResourceSet, KubernetesRuntimeProvider};

const FIXTURE: &str = r#"import json, os, pathlib, sys, time
root = pathlib.Path(__file__).parent
def state(pid):
    try:
        fields = pathlib.Path(f'/proc/{pid}/stat').read_text().rsplit(')', 1)[1].split()
        return None if fields[0] in ('Z', 'X', 'x') else (int(fields[1]), int(fields[19]))
    except FileNotFoundError: return None
def alive(identity):
    observed = state(identity[0])
    return observed is not None and observed[1] == identity[1]
action, role = sys.argv[1:3]
if action == 'hold':
    child = [os.getpid(), state(os.getpid())[1]]
    leader = child
    if role == 'codex':
        expected, matches, pid = os.stat(sys.argv[3]), [], os.getppid()
        for _ in range(32):
            if pid <= 1: break
            observed = state(pid)
            assert observed is not None
            executable = os.stat(f'/proc/{pid}/exe')
            argv = pathlib.Path(f'/proc/{pid}/cmdline').read_bytes().split(b'\0')
            if (executable.st_dev, executable.st_ino) == (expected.st_dev, expected.st_ino) and argv[1:2] == [b'exec']:
                matches.append([pid, observed[1]])
            pid = observed[0]
        assert len(matches) == 1, 'official exec ancestry is ambiguous'
        leader = matches[0]
    ready = root / (role + '.json')
    temporary = root / (role + '.next')
    with temporary.open('x') as file:
        json.dump({'leader': leader, 'child': child}, file)
    os.replace(temporary, ready)
    deadline = time.monotonic() + 600
    while not (root / 'release').exists() and time.monotonic() < deadline: time.sleep(.05)
elif action == 'ready':
    deadline = time.monotonic() + 140
    while not all((root / (name + '.json')).exists() for name in [role, 'sibling']) and time.monotonic() < deadline: time.sleep(.05)
    records = {name: json.loads((root / (name + '.json')).read_text()) for name in [role, 'sibling']}
    assert all(alive(value[key]) for value in records.values() for key in ['leader', 'child'])
    print(json.dumps(records))
elif action == 'ended':
    records = json.load(sys.stdin)
    assert not alive(records[role]['leader']), 'selected command remains alive'
    assert alive(records['sibling']['leader']), 'unrelated command was stopped'
    expected = ('\0'.join(['/spacesuit/admission-supervisor', 'kill-one', sys.argv[3], *map(str, records[role]['leader'])]) + '\0').encode()
    inspected = 0
    with os.scandir('/proc') as entries:
        for entry in entries:
            if not entry.name.isdecimal(): continue
            inspected += 1
            assert inspected <= 4096, 'stop-helper inventory exceeded its bound'
            try:
                with open(entry.path + '/cmdline', 'rb') as file:
                    assert file.read(len(expected) + 1) != expected, 'selected stop helper remains'
            except (FileNotFoundError, ProcessLookupError): pass
elif action == 'cleanup':
    (root / 'release').touch()
    records = [json.loads(path.read_text()) for name in ['exec', 'codex', 'sibling'] if (path := root / (name + '.json')).exists()]
    deadline = time.monotonic() + 20
    while any(alive(record['child']) for record in records) and time.monotonic() < deadline: time.sleep(.05)
    assert all(not alive(record['child']) for record in records), 'fixture child cleanup failed'
    for name in ['exec.json', 'codex.json', 'sibling.json', 'exec.next', 'codex.next', 'sibling.next', 'release', 'hold.py']:
        (root / name).unlink(missing_ok=True)
    root.rmdir()
"#;

pub(super) fn run(
    fixture: &InstalledFixture,
    current: &crate::LaunchedEnvironment<KubernetesResourceSet>,
    project: &Id,
    provider: &mut KubernetesRuntimeProvider,
) {
    use base64::Engine;
    let identity = controller_loss::identity(provider, current);
    let selected = live_inputs::selected(fixture, current);
    let name = unique_id("spacesuit-k05-cancel").unwrap();
    let remote = format!("/workspace/{}", name.as_str());
    let script = format!("{remote}/hold.py");
    exec(
        project,
        &[
            "python3",
            "-c",
            "import pathlib,sys; p=pathlib.Path(sys.argv[1]); p.mkdir(); (p/'hold.py').write_text(sys.argv[2])",
            &remote,
            FIXTURE,
        ],
        true,
    );
    let observe = |action: &str, role: &str, input: Vec<u8>| {
        fixture
            .client
            .exec_captured(
                &fixture.deployment,
                &selected,
                &[
                    "python3".into(),
                    script.clone(),
                    action.into(),
                    role.into(),
                    current
                        .resources
                        .physical()
                        .unwrap()
                        .primary
                        .admission_nonce_digest
                        .to_string(),
                ],
                zeroize::Zeroizing::new(input),
                4096,
                Duration::from_secs(150),
                CancellationToken::default(),
            )
            .unwrap()
    };
    let sibling = fixture
        .client
        .exec_stream(
            &fixture.deployment,
            &selected,
            &[
                "python3".into(),
                script.clone(),
                "hold".into(),
                "sibling".into(),
            ],
            false,
            false,
        )
        .unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        for role in ["exec", "codex"] {
            let local =
                std::env::temp_dir().join(unique_id("spacesuit-native-cancel").unwrap().as_str());
            std::fs::create_dir(&local).unwrap();
            let trigger = local.join("interrupt");
            let result_path = local.join("result.json");
            let mut argv = vec![
                role.to_owned(),
                "--registered-project".into(),
                project.to_string(),
                "--timeout-seconds".into(),
                "240".into(),
            ];
            if role == "exec" {
                argv.extend([
                    "--".into(),
                    "python3".into(),
                    script.clone(),
                    "hold".into(),
                    role.into(),
                ]);
            } else {
                argv.extend(["--prompt".into(), format!("Run exactly this one foreground command, wait for it to finish, and do not run other commands or edit files: python3 {script} hold codex {}", current.runtime.installed_path)]);
            }
            let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/installation/live_tests/clients/native-cancel.ps1");
            let quote = |value: &str| format!("'{}'", value.replace('\'', "''"));
            let inner = format!(
                "& {} -Executable {} -ArgumentsJson {} -TriggerPath {} -ResultPath {}; exit $LASTEXITCODE",
                quote(adapter.to_str().unwrap()),
                quote(&setting("SPACESUIT_K8S_TEST_CLI")),
                quote(&serde_json::to_string(&argv).unwrap()),
                quote(trigger.to_str().unwrap()),
                quote(result_path.to_str().unwrap())
            );
            let encoded = base64::engine::general_purpose::STANDARD.encode(
                inner
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes)
                    .collect::<Vec<_>>(),
            );
            let wrapper = format!(
                "$ErrorActionPreference='Stop'; $child=$null; try {{ $child=Start-Process -FilePath (Get-Process -Id $PID).Path -ArgumentList @('-NoLogo','-NoProfile','-EncodedCommand','{encoded}') -WorkingDirectory {} -WindowStyle Hidden -PassThru; if (-not $child.WaitForExit(215000)) {{ throw 'Cancellation adapter deadline expired' }}; exit $child.ExitCode }} finally {{ if ($child -and -not $child.HasExited) {{ $child.Kill($true); $null=$child.WaitForExit(5000) }}; if ($child) {{ $child.Dispose() }} }}",
                quote(local.to_str().unwrap())
            );
            let (ready, joined) = std::thread::scope(|scope| {
                let native = scope.spawn(|| {
                    #[cfg(not(target_os = "macos"))]
                    let command = fixture_command("pwsh", &["-NoLogo", "-NoProfile", "-Command", &wrapper]);
                    #[cfg(target_os = "macos")]
                    let command = {
                        let _ = &wrapper;
                        super::super::mac::terminal(&[
                            "cancel", "--cli", &setting("SPACESUIT_K8S_TEST_CLI"),
                            "--arguments", &serde_json::to_string(&argv).unwrap(),
                            "--trigger", trigger.to_str().unwrap(), "--result", result_path.to_str().unwrap(),
                            "--cwd", local.to_str().unwrap(),
                        ])
                    };
                    command
                        .run_supervised_secret(
                            zeroize::Zeroizing::default(),
                            SupervisionLimits::new(65536, 65536, Duration::from_secs(230)).unwrap(),
                            CancellationToken::default(),
                        )
                });
                let ready = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let observed = observe("ready", role, Vec::new());
                    assert_eq!(
                        observed.exit_code,
                        Some(0),
                        "remote cancellation fixture was not ready"
                    );
                    observed.stdout
                }));
                // Even a failed observation interrupts and joins this owned caller.
                let triggered = std::fs::write(&trigger, b"");
                let joined = native.join();
                (ready, (triggered, joined))
            });
            let bytes = std::fs::read(&result_path);
            for path in [&trigger, &result_path] {
                if path.exists() {
                    std::fs::remove_file(path).unwrap();
                }
            }
            std::fs::remove_dir(&local).expect("native cancellation directory cleanup failed");
            joined.0.unwrap();
            let outcome = joined.1.unwrap().unwrap();
            let receipt: Value =
                serde_json::from_slice(&bytes.expect("native cancellation result missing"))
                    .unwrap();
            let ready = ready.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
            assert!(
                outcome.termination == SupervisedTermination::Natural
                    && outcome.process == (NativeProcessTermination::Exit { exit_code: 0 })
            );
            assert!(
                receipt["passed"] == true
                    && receipt["signalSent"] == true
                    && receipt["forcedCleanup"] == false
                    && receipt["exitCode"].as_i64().is_some_and(|code| code != 0)
            );
            assert_eq!(
                observe("ended", role, ready).exit_code,
                Some(0),
                "selected process/helper stop or unrelated process survival was not proved"
            );
            assert_eq!(controller_loss::identity(provider, current), identity);
        }
    }));
    let cleanup = observe("cleanup", "all", Vec::new());
    drop(sibling);
    assert_eq!(
        cleanup.exit_code,
        Some(0),
        "remote cancellation fixture cleanup failed"
    );
    result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
    eprintln!(
        "K05: actual native Ctrl+C stopped exec and official Codex with no selected stop helper left; unrelated work and managed app-server survived; exact fixture cleanup passed"
    );
}
