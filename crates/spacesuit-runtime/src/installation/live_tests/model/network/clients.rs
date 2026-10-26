//! Online K10 and default-off K29, on the completed K15 installation.
use super::*;
use spacesuit_core::{backend::RuntimeTransportAccess, configuration::Digest};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    panic::AssertUnwindSafe,
    path::PathBuf,
    time::SystemTime,
};

#[derive(Debug)]
pub(super) struct CleanupUncertain;

pub(super) struct Clients {
    root: PathBuf,
    code: PathBuf,
    cli: PathBuf,
    preserve: bool,
}

// Code's module loader drops namespace prefixes when forming extension file URLs.
fn client_path(path: &Path) -> String {
    let path = path.to_str().unwrap();
    if let Some(path) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{path}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    }
}

fn ssh_failure(root: &Path, started: SystemTime) -> Value {
    let locate = || -> Result<PathBuf, &'static str> {
        let mut paths = vec![root.join("profile/logs")];
        let mut entries = 0;
        for depth in 0..5 {
            let mut next = Vec::new();
            for path in paths {
                let directory = fs::read_dir(path).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::NotFound {
                        "missing"
                    } else {
                        "unreadable"
                    }
                })?;
                for entry in directory {
                    entries += 1;
                    if entries > 128 {
                        return Err("bounded");
                    }
                    let entry = entry.map_err(|_| "unreadable")?;
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    let selected = match depth {
                        0 => {
                            name.len() == 15
                                && name.bytes().enumerate().all(|(i, b)| {
                                    if i == 8 {
                                        b == b'T'
                                    } else {
                                        b.is_ascii_digit()
                                    }
                                })
                        }
                        1 => name.strip_prefix("window").is_some_and(|n| {
                            !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                        }),
                        2 => name == "exthost",
                        3 => name.starts_with("output_logging_"),
                        _ => name.strip_suffix("-Remote - SSH.log").is_some_and(|n| {
                            !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
                        }),
                    };
                    if !selected {
                        continue;
                    }
                    let kind = entry.file_type().map_err(|_| "unreadable")?;
                    if (depth < 4 && kind.is_dir())
                        || (depth == 4
                            && kind.is_file()
                            && entry
                                .metadata()
                                .and_then(|m| m.modified())
                                .map_err(|_| "unreadable")?
                                >= started)
                    {
                        next.push(entry.path());
                    }
                }
            }
            paths = next;
        }
        if paths.is_empty() {
            return Err("missing");
        }
        if paths.len() != 1 {
            return Err("ambiguous");
        }
        Ok(paths.remove(0))
    };
    let read = |path: &Path| -> Result<(String, u64), &'static str> {
        let mut file = fs::File::open(path).map_err(|_| "unreadable")?;
        let metadata = file.metadata().map_err(|_| "unreadable")?;
        if metadata.modified().map_err(|_| "unreadable")? < started {
            return Err("stale");
        }
        let length = metadata.len();
        file.seek(SeekFrom::Start(length.saturating_sub(65536)))
            .map_err(|_| "unreadable")?;
        let mut bytes = Vec::new();
        file.take(65536)
            .read_to_end(&mut bytes)
            .map_err(|_| "unreadable")?;
        Ok((String::from_utf8_lossy(&bytes).into_owned(), length))
    };
    let path = match locate() {
        Ok(value) => value,
        Err(status) => return json!({"sshLog": status}),
    };
    let (text, length) = match read(&path) {
        Ok(value) => value,
        Err(status) => return json!({"sshLog": status}),
    };
    let resolver = text.rsplit_once("Resolver error: ").map(|(_, error)| error);
    let host = read(&path.parent().unwrap().parent().unwrap().join("exthost.log"));
    let host_text = host.as_ref().map(|(text, _)| text.as_str()).unwrap_or("");
    let activation = host_text.rsplit_once(
        " [error] Activating extension ms-vscode-remote.remote-ssh failed due to an error:",
    );
    let host_status = if activation.is_some() {
        "activation"
    } else {
        host.as_ref().err().copied().unwrap_or("none")
    };
    let activation = activation.and_then(|(_, tail)| {
        let tail = tail
            .strip_prefix("\r\n")
            .or_else(|| tail.strip_prefix('\n'))?;
        (tail.get(23..32)? == " [error] ").then(|| &tail[32..])
    });
    let error = resolver.or(activation);
    let record_start = |line: &str| {
        let pattern: &[u8] = if resolver.is_some() {
            b"[00:00:00.000] "
        } else {
            b"0000-00-00 00:00:00.000"
        };
        line.get(..pattern.len()).is_some_and(|stamp| {
            stamp.bytes().zip(pattern).all(|(byte, expected)| {
                if *expected == b'0' {
                    byte.is_ascii_digit()
                } else {
                    byte == *expected
                }
            })
        }) && (resolver.is_some()
            || [
                " [trace] ",
                " [debug] ",
                " [info] ",
                " [warning] ",
                " [error] ",
            ]
            .iter()
            .any(|level| line[23..].starts_with(level)))
    };
    let lines = error
        .unwrap_or("")
        .lines()
        .take_while(|line| !record_start(line));
    let first = lines.clone().next().unwrap_or("");
    let kind = [
        "Error",
        "TypeError",
        "ReferenceError",
        "RangeError",
        "SyntaxError",
    ]
    .into_iter()
    .find(|kind| {
        first
            .strip_prefix(*kind)
            .is_some_and(|rest| rest.starts_with(':') || rest.starts_with(" ["))
    })
    .unwrap_or("other");
    let code = ["ERR_INVALID_ARG_TYPE", "ENOENT", "EACCES", "EPERM"]
        .into_iter()
        .chain(["MODULE_NOT_FOUND", "ERR_MODULE_NOT_FOUND"])
        .find(|code| first.contains(&format!("[{code}]")));
    let tag = if first.contains("CANNOT use API proposal:") {
        "proposal-denied"
    } else if first.starts_with("Error: command '") && first.ends_with("' already exists") {
        "duplicate-command"
    } else if first.contains("Protocol handler already registered for extension ") {
        "duplicate-uri-handler"
    } else if first.contains("Cannot find module ") || first.contains("Cannot find package ") {
        "module-load"
    } else if first.contains("[UriError]: cannot call joinPath on URI without path:") {
        "uri-empty-path"
    } else if first.contains("[UriError]:") {
        "uri-invalid"
    } else {
        "other"
    };
    let frames = |host| {
        lines
            .clone()
            .skip(1)
            .filter(|line| line.trim_start().starts_with("at "))
            .filter_map(|line| {
                let line = line.replace('\\', "/");
                let position = if host {
                    line.split_once("/out/vs/workbench/api/node/extensionHostProcess.js:")?
                        .1
                } else {
                    let (_, extension) = line.split_once("/ms-vscode-remote.remote-ssh-")?;
                    extension.split_once("/out/extension.js:")?.1
                };
                let (line, column) = position.trim_end_matches(')').split_once(':')?;
                Some([line.parse::<u32>().ok()?, column.parse::<u32>().ok()?])
            })
            .take(3)
            .collect::<Vec<_>>()
    };
    let install = text
        .rsplit_once("exitCode==")
        .and_then(|(_, value)| value.split_once("=="))
        .and_then(|(value, _)| value.parse::<u16>().ok())
        .filter(|value| *value <= 1023);
    json!({"sshLog":"present", "resolverError":resolver.is_some(), "errorKind":kind,
        "nodeCode":code, "errorTag":tag, "sshFrames":frames(false), "hostFrames":frames(true),
        "installExit":install, "truncated":length > 65536,
        "sshLogBytes":length, "resolverCalled":text.contains("SSH Resolver called for \""),
        "setupStarted":text.contains("Setting up SSH remote \""), "hostFailure":host_status,
        "hostTruncated":host.as_ref().is_ok_and(|(_, length)| *length > 65536),
        "errorSource":if resolver.is_some() { "resolver" } else if activation.is_some() { "activation" } else { "unavailable" }})
}

const TESTS: &str = r#"set -eu
cd /workspace/.k10
. ./calculator.sh
case "$1" in native1|editor1|editor2|native2) ;; *) exit 2;; esac
test "$(add 2 3)" = 5
test "$(add -4 7)" = 3
test "$(add 0 0)" = 0
test "$1" != native1 || exit 0
test "$(subtract 9 4)" = 5
test "$(subtract -2 3)" = -5
test "$1" != editor1 || exit 0
test "$(multiply 6 7)" = 42
test "$(multiply -3 2)" = -6
test "$1" != editor2 || exit 0
test "$(divide 20 4)" = 5
test "$(divide -12 3)" = -4
"#;

// The inner deadline leaves time to terminate the owned tree before the outer
// supervisor can terminate PowerShell. No upstream output is retained.
const CODE: &str = r#"
$ErrorActionPreference='Stop'
$child=$null; $natural=$false; $closed=$false; $exitCode=$null
try {
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$env:SPACESUIT_K10_CODE
    $start.UseShellExecute=$false; $start.CreateNoWindow=$true
    $start.RedirectStandardOutput=$true; $start.RedirectStandardError=$true
    foreach ($argument in (ConvertFrom-Json $env:SPACESUIT_K10_ARGS)) { $start.ArgumentList.Add([string]$argument) }
    if ($env:SPACESUIT_K10_NODE -eq '1') { $start.Environment['ELECTRON_RUN_AS_NODE']='1' }
    else { $null=$start.Environment.Remove('ELECTRON_RUN_AS_NODE') }
    $child=[Diagnostics.Process]::Start($start)
    $stdout=$child.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null,8192)
    $stderr=$child.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null,8192)
    if ($child.WaitForExit(300000)) { $natural=$true; $exitCode=$child.ExitCode }
} catch {} finally {
    if ($child) {
        try {
            if (-not $child.HasExited) {
                $child.Kill($true)
                if (-not $child.WaitForExit(5000)) { throw 'client termination uncertain' }
            }
            $closed=$child.HasExited -and $stdout.Wait(5000) -and $stderr.Wait(5000)
        } catch {}
        $child.Dispose()
    }
}
@{natural=$natural;closed=$closed;exitCode=$exitCode} | ConvertTo-Json -Compress
"#;

// Only the original, supervisor-owned daemon is re-executed by HUP. Original
// key inodes stay on the same PVC; restoration failures preserve their backup.
const HOST_KEY: &str = r#"set -eu
exec 2>/dev/null
mode=$1; directory=$2; backup=$3
daemon() {
    pid=$(cat /run/sshd.pid)
    case "$pid" in ''|*[!0-9]*) exit 1;; esac
    test /proc/$pid/exe -ef /usr/sbin/sshd
    case "$(tr '\000' ' ' </proc/$pid/cmdline)" in *'/usr/sbin/sshd -D -e -f /spacesuit/ssh/sshd_config'*) ;; *) exit 1;; esac
    printf '%s:%s\n' "$pid" "$(awk '{print $22}' /proc/$pid/stat)"
}
public_key() {
    value=$(ssh-keygen -y -f "$directory/host_key") || return 1
    printf '%s\n' "$value" | awk '{print $1 " " $2}'
}
presented() {
    expected=$(public_key)
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        observed=$(ssh-keyscan -T 1 -p 2222 -t ed25519 127.0.0.1 2>/dev/null | awk '$2 == "ssh-ed25519" {print $2 " " $3}')
        test "$observed" != "$expected" || return 0
        sleep 0.2
    done
    return 1
}
case "$mode" in
inspect)
    daemon
    stat -c '%i %a %u %g' "$directory/host_key"
    ;;
replace)
    umask 077; mkdir "$backup"
    ssh-keygen -q -t ed25519 -N '' -f "$backup/replacement"
    daemon >"$backup/daemon"
    stat -c '%i %a %u %g' "$directory/host_key" >"$backup/metadata"
    mv "$directory/host_key" "$backup/original"
    if test -e "$directory/host_key.pub"; then mv "$directory/host_key.pub" "$backup/original.pub"
    else touch "$backup/no-public"; fi
    mv "$backup/replacement" "$directory/host_key"
    mv "$backup/replacement.pub" "$directory/host_key.pub"
    /usr/sbin/sshd -t -f /spacesuit/ssh/sshd_config
    test "$(daemon)" = "$(cat "$backup/daemon")"
    kill -HUP "$(cat /run/sshd.pid)"
    presented
    test "$(daemon)" = "$(cat "$backup/daemon")"
    public_key
    ;;
restore)
    test -d "$backup" || exit 0
    if test -f "$backup/original"; then mv -f "$backup/original" "$directory/host_key"; fi
    if test -f "$backup/original.pub"; then mv -f "$backup/original.pub" "$directory/host_key.pub"
    elif test -f "$backup/no-public"; then rm -f "$directory/host_key.pub"; fi
    if test -f "$backup/metadata"; then
        test "$(stat -c '%i %a %u %g' "$directory/host_key")" = "$(cat "$backup/metadata")"
        test "$(daemon)" = "$(cat "$backup/daemon")"
        /usr/sbin/sshd -t -f /spacesuit/ssh/sshd_config
        kill -HUP "$(cat /run/sshd.pid)"
        presented
        test "$(daemon)" = "$(cat "$backup/daemon")"
    fi
    rm -f "$backup/replacement" "$backup/replacement.pub" "$backup/daemon" "$backup/metadata" "$backup/no-public"
    rmdir "$backup"
    ;;
*) exit 2;;
esac
"#;

impl Clients {
    pub(super) fn prepare() -> Self {
        if !cfg!(any(windows, target_os = "macos")) {
            panic!("K10 requires a supported native client adapter");
        }
        let code = PathBuf::from(setting("SPACESUIT_K8S_TEST_VSCODE"))
            .canonicalize()
            .unwrap();
        let cli = PathBuf::from(setting("SPACESUIT_K8S_TEST_VSCODE_CLI"))
            .canonicalize()
            .unwrap();
        let client_root = if cfg!(target_os = "macos") {
            code.parent().unwrap().parent().unwrap()
        } else {
            code.parent().unwrap()
        };
        assert!(code.is_file() && cli.is_file() && cli.starts_with(client_root));
        let selected = setting("SPACESUIT_K8S_TEST_REMOTE_SSH");
        let version = selected
            .strip_prefix("ms-vscode-remote.remote-ssh@")
            .expect("pinned Remote SSH required");
        assert!(
            version.split('.').count() == 3
                && version.split('.').all(|part| part.parse::<u32>().is_ok())
        );
        let package: Value = serde_json::from_slice(
            &fs::read(cli.parent().unwrap().parent().unwrap().join("package.json")).unwrap(),
        )
        .unwrap();
        let code_version = package["version"].as_str().unwrap();
        assert!(
            code_version.len() < 32
                && code_version
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
        );
        let nonce = unique_id("spacesuit-k10").unwrap();
        // macOS binds Code's main IPC socket beneath the profile (103-byte limit).
        let directory = if cfg!(target_os = "macos") {
            format!("k10-{}", &nonce.as_str()[nonce.as_str().len() - 16..])
        } else {
            nonce.as_str().to_owned()
        };
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(directory);
        if cfg!(target_os = "macos") {
            assert!(root.join("profile").as_os_str().len() <= 80,
                "K10 requires a shorter private TMPDIR for Code's IPC socket");
        }
        fs::create_dir(&root).unwrap();
        let mut clients = Self {
            root,
            code,
            cli,
            preserve: false,
        };
        #[cfg(windows)]
        {
        let acl = r#"$ErrorActionPreference='Stop'; $sid=[Security.Principal.WindowsIdentity]::GetCurrent().User; $acl=[Security.AccessControl.DirectorySecurity]::new(); $acl.SetOwner($sid); $acl.SetAccessRuleProtection($true,$false); $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($sid,'FullControl','ContainerInherit,ObjectInherit','None','Allow')); Set-Acl -LiteralPath $env:SPACESUIT_K10_ROOT -AclObject $acl"#;
        let secured = fixture_command("pwsh", &["-NoLogo", "-NoProfile", "-Command", acl])
            .env("SPACESUIT_K10_ROOT", &clients.root)
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(4096, 4096, Duration::from_secs(30)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        assert!(
            secured.termination == SupervisedTermination::Natural
                && secured.process == (NativeProcessTermination::Exit { exit_code: 0 })
        );
        }
        #[cfg(target_os = "macos")]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&clients.root, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::create_dir_all(clients.root.join("profile/User")).unwrap();
        fs::write(
            clients.root.join("profile/User/settings.json"),
            serde_json::to_vec(&json!({
                "security.workspace.trust.enabled":false, "telemetry.telemetryLevel":"off",
                "update.mode":"none", "extensions.autoUpdate":false,
                "extensions.autoCheckUpdates":false, "remote.SSH.useLocalServer":false
            }))
            .unwrap(),
        )
        .unwrap();
        let mut arguments = vec![clients.cli.to_str().unwrap().to_owned()];
        arguments.extend(clients.profile_args());
        arguments.extend(["--install-extension".into(), selected.clone()]);
        clients.run_code(arguments, true, "", "");
        let installed = fs::read_dir(clients.root.join("extensions"))
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                let Ok(bytes) = fs::read(entry.path().join("package.json")) else {
                    return false;
                };
                let Ok(manifest) = serde_json::from_slice::<Value>(&bytes) else {
                    return false;
                };
                manifest["publisher"] == "ms-vscode-remote"
                    && manifest["name"] == "remote-ssh"
                    && manifest["version"] == version
            });
        assert!(installed, "selected Remote SSH version was not installed");
        eprintln!("K10 selected clients: VS Code {code_version}; Remote SSH {version}");
        clients
    }

    fn profile_args(&self) -> Vec<String> {
        vec![
            "--user-data-dir".into(),
            client_path(&self.root.join("profile")),
            "--extensions-dir".into(),
            client_path(&self.root.join("extensions")),
            "--shared-data-dir".into(),
            client_path(&self.root.join("shared")),
        ]
    }

    fn run_code(&mut self, arguments: Vec<String>, node: bool, alias: &str, phase: &str) {
        self.preserve = true;
        let started = SystemTime::now();
        #[cfg(not(target_os = "macos"))]
        let mut command = fixture_command("pwsh", &["-NoLogo", "-NoProfile", "-Command", CODE]);
        #[cfg(target_os = "macos")]
        let mut command = {
            let _ = CODE;
            let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/installation/live_tests/clients/mac-vscode.py");
            fixture_command(&setting("SPACESUIT_K8S_TEST_PYTHON"), &["-B", adapter.to_str().unwrap()])
        };
        // Remote SSH uses both Program Files roots before searching PATH for SSH.
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(value) = std::env::var_os(key) {
                command = command.env(key, value);
            }
        }
        let outcome = command
            .env("SPACESUIT_K10_CODE", &self.code)
            .env(
                "SPACESUIT_K10_ARGS",
                serde_json::to_string(&arguments).unwrap(),
            )
            .env("SPACESUIT_K10_NODE", if node { "1" } else { "0" })
            .env("SPACESUIT_K8S_VSCODE_ALIAS", alias)
            .env("SPACESUIT_K8S_VSCODE_PHASE", phase)
            .env(
                "SPACESUIT_K8S_VSCODE_RESULT",
                self.root.join(format!("{phase}.json")),
            )
            .run_supervised_secret(
                zeroize::Zeroizing::default(),
                SupervisionLimits::new(4096, 4096, Duration::from_secs(330)).unwrap(),
                CancellationToken::default(),
            )
            .unwrap();
        let status = serde_json::from_slice::<Value>(&outcome.stdout).unwrap_or(Value::Null);
        if outcome.termination == SupervisedTermination::Natural
            && outcome.process == (NativeProcessTermination::Exit { exit_code: 0 })
            && status["closed"] == true
        {
            self.preserve = false;
        }
        if self.preserve {
            eprintln!("K10 client closure uncertain; private client area preserved");
            std::panic::panic_any(CleanupUncertain);
        }
        let natural = status["natural"].as_bool();
        let exit_code = status["exitCode"].as_i64();
        let success = natural == Some(true) && exit_code == Some(0);
        let mut bytes = Vec::new();
        let failure = if success {
            None
        } else {
            fs::File::open(self.root.join(format!("{phase}.json")))
                .and_then(|file| file.take(4096).read_to_end(&mut bytes))
                .ok()
                .and_then(|_| serde_json::from_slice::<Value>(&bytes).ok())
        };
        let stage = failure
            .as_ref()
            .and_then(|value| value["failureStage"].as_str())
            .filter(|stage| {
                matches!(
                    *stage,
                    "input"
                        | "host"
                        | "workspace"
                        | "open"
                        | "show"
                        | "edit"
                        | "save"
                        | "task"
                        | "result"
                )
            })
            .unwrap_or("unavailable");
        let stat = failure
            .as_ref()
            .and_then(|value| value["fileStat"].as_str())
            .filter(|stat| {
                matches!(
                    *stat,
                    "present"
                        | "unobserved"
                        | "other"
                        | "FileNotFound"
                        | "FileExists"
                        | "FileNotADirectory"
                        | "FileIsADirectory"
                        | "NoPermissions"
                        | "Unavailable"
                        | "Unknown"
                )
            })
            .unwrap_or("unavailable");
        if !success && !node {
            eprintln!(
                "K10 Remote SSH failure: {}",
                ssh_failure(&self.root, started)
            );
        }
        assert!(
            success,
            "K10 client did not exit successfully and naturally (natural={natural:?}, exitCode={exit_code:?}, stage={stage}, fileStat={stat})"
        );
    }

    fn editor(&mut self, alias: &str, phase: &str) {
        let settings_path = self.root.join("profile/User/settings.json");
        let mut settings: Value =
            serde_json::from_slice(&fs::read(&settings_path).unwrap()).unwrap();
        settings["remote.SSH.remotePlatform"] = json!({(alias):"linux"});
        fs::write(&settings_path, serde_json::to_vec(&settings).unwrap()).unwrap();
        let adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/installation/live_tests/clients/vscode");
        let mut arguments = self.profile_args();
        arguments.extend([
            "--new-window".into(),
            "--disable-workspace-trust".into(),
            "--skip-welcome".into(),
            "--skip-release-notes".into(),
            "--extensionDevelopmentPath".into(),
            adapter.to_str().unwrap().into(),
            "--extensionTestsPath".into(),
            adapter.join("runner.js").to_str().unwrap().into(),
            "--folder-uri".into(),
            format!("vscode-remote://ssh-remote+{alias}/workspace"),
        ]);
        self.run_code(arguments, false, alias, phase);
        let path = self.root.join(format!("{phase}.json"));
        assert!(fs::metadata(&path).unwrap().len() <= 4096);
        let result: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert!(
            result
                == json!({"phase":phase,"remoteName":"ssh-remote","authority":format!("ssh-remote+{alias}"),"documentSaved":true,"taskExitCode":0}),
            "K10 editor result differs"
        );
    }

    fn cleanup(&self) -> std::io::Result<()> {
        if self.preserve {
            return Err(std::io::Error::other("client closure uncertain"));
        }
        if !self.root.try_exists()? {
            return Ok(());
        }
        let resolved = self.root.canonicalize()?;
        if resolved != self.root || !resolved.starts_with(std::env::temp_dir().canonicalize()?) {
            return Err(std::io::Error::other(
                "owned client directory identity changed",
            ));
        }
        fs::remove_dir_all(&resolved)?;
        if self.root.try_exists()? {
            return Err(std::io::Error::other("owned client directory remains"));
        }
        Ok(())
    }

    pub(super) fn qualify(
        mut self,
        fixture: &InstalledFixture,
        subject: &Environment,
        peer: &Environment,
        retired: &Connection,
        radio: bool,
    ) {
        let mut provider =
            KubernetesRuntimeProvider::new(fixture.client.clone(), fixture.deployment.clone())
                .unwrap();
        let identities =
            [subject, peer].map(|env| controller_loss::identity(&mut provider, &env.current));
        let disks = claims(&fixture.deployment);
        let mut created = false;
        let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
            remote(
                fixture,
                subject,
                "test ! -e /workspace/.k10; mkdir /workspace/.k10",
            );
            created = true;
            for (name, bytes) in [
                (
                    "calculator.sh",
                    b"add() { printf '%s\\n' \"$(($1 - $2))\"; }\n".as_slice(),
                ),
                ("test.sh", TESTS.as_bytes()),
            ] {
                let observed = pod_exec(
                    fixture,
                    &subject.pod,
                    &[
                        "/bin/sh",
                        "-c",
                        "umask 077; cat > \"$1\" && cat \"$1\"",
                        "k10-write",
                        &format!("/workspace/.k10/{name}"),
                    ],
                    bytes.to_vec(),
                    true,
                );
                assert!(
                    observed.as_slice() == bytes,
                    "K10 initial upload differs: {name}"
                );
            }
            let initial = source(fixture, subject);
            let thread = model_command(
                &subject.project,
                None,
                "Fix only the add function in /workspace/.k10/calculator.sh so it adds its two integer arguments. Preserve the file's final newline. Do not edit /workspace/.k10/test.sh. Run sh /workspace/.k10/test.sh native1 and report success only after it passes.",
            );
            verify(fixture, subject, "native1");
            let first = source(fixture, subject);
            assert!(first != initial);
            let retained = history(&mut provider, subject, &thread);
            assert!(retained.len() == 1);
            self.ssh_security(fixture, subject, peer, retired, &provider, radio);
            self.editor(&subject.alias, "first");
            verify(fixture, subject, "editor1");
            let second = source(fixture, subject);
            assert!(second.len() > first.len() && second.starts_with(&first));
            self.editor(&subject.alias, "second");
            verify(fixture, subject, "editor2");
            let third = source(fixture, subject);
            assert!(third.len() > second.len() && third.starts_with(&second));
            if radio {
                actors::default_off(fixture, subject, peer);
            }
            assert!(history(&mut provider, subject, &thread) == retained);
            let resumed = model_command(
                &subject.project,
                Some(&thread),
                "Append a divide shell function to /workspace/.k10/calculator.sh that divides its two integer arguments. Preserve all existing file bytes and the final newline. Do not edit /workspace/.k10/test.sh. Run sh /workspace/.k10/test.sh native2 and report success only after it passes.",
            );
            assert!(resumed == thread);
            verify(fixture, subject, "native2");
            let final_source = source(fixture, subject);
            assert!(final_source.len() > third.len() && final_source.starts_with(&third));
            let turns = history(&mut provider, subject, &thread);
            assert!(
                turns.len() == retained.len() + 1
                    && turns.starts_with(&retained)
                    && turns[0] != turns[1]
            );
            // Observe native UI readiness after the owning K10 headless pair;
            // an interactive attachment must not intervene in that sequence.
            #[cfg(target_os = "macos")]
            {
                let ready_ms = mac::codex_console(&subject.project, &thread, None);
                eprintln!("Native Mac reconnect fresh-status readiness_ms={ready_ms:.3}; samples=1; not_K25_distribution=true");
            }
            assert_eq!(history(&mut provider, subject, &thread), turns);
            assert!(
                [subject, peer].map(|env| controller_loss::identity(&mut provider, &env.current))
                    == identities
            );
            assert!(claims(&fixture.deployment) == disks);
        }));
        let cleanup = std::panic::catch_unwind(AssertUnwindSafe(|| {
            assert!(!self.preserve);
            if created {
                remote(
                    fixture,
                    subject,
                    "rm -f /workspace/.k10/calculator.sh /workspace/.k10/test.sh; rmdir /workspace/.k10",
                );
            }
            self.cleanup()
                .expect("K10 private client area cleanup failed");
        }));
        if cleanup.is_err()
            || result
                .as_ref()
                .is_err_and(|failure| failure.is::<CleanupUncertain>())
        {
            self.preserve = true;
            eprintln!("K10 cleanup uncertain; preserve the installation and owned client area");
            std::panic::panic_any(CleanupUncertain);
        }
        result.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
        if radio {
            eprintln!("Online K10 and default-off K29 assertions passed; shared cleanup pending");
        } else {
            eprintln!("Native editor/SSH continuation subcheck passed; Hub SSH and K29 unproven, shared cleanup pending");
        }
    }

    fn ssh_security(
        &mut self,
        fixture: &InstalledFixture,
        subject: &Environment,
        peer: &Environment,
        retired: &Connection,
        provider: &KubernetesRuntimeProvider,
        radio: bool,
    ) {
        let owner = |extra: &[&str]| ssh(subject, extra, Some("printf K10_OWNER"), None);
        assert!(owner(&[]) == b"K10_OWNER");
        assert!(subject.current.ssh.host_public_key != peer.current.ssh.host_public_key);
        let pin = self.root.join("known_hosts");
        fs::write(
            &pin,
            format!("{} {}\n", subject.alias, peer.current.ssh.host_public_key),
        )
        .unwrap();
        let path = client_path(&pin);
        assert!(!path.contains(['\r', '\n', '\0', '"']));
        let path = path.replace('\\', "/").replace('%', "%%");
        let option = format!("-oUserKnownHostsFile=\"{path}\"");
        let temporary = [option.as_str(), "-oGlobalKnownHostsFile=none"];
        ssh(
            subject,
            &temporary,
            Some("true"),
            Some("Host key verification failed"),
        );
        assert!(owner(&[]) == b"K10_OWNER");
        let directory = format!(
            "/home/{}/.codex/spacesuit-ssh",
            subject.current.resources.runtime_user()
        );
        let backup = format!("{directory}/{}", unique_id("k10-key").unwrap());
        let key = |mode: &str| {
            pod_exec(
                fixture,
                &subject.pod,
                &[
                    "/bin/sh",
                    "-c",
                    HOST_KEY,
                    "k10-host-key",
                    mode,
                    &directory,
                    &backup,
                ],
                Vec::new(),
                true,
            )
        };
        let original = key("inspect");
        let replaced = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let replacement = key("replace");
            let public = std::str::from_utf8(&replacement).unwrap().trim();
            assert!(
                public.starts_with("ssh-ed25519 ") && public != subject.current.ssh.host_public_key
            );
            fs::write(&pin, format!("{} {public}\n", subject.alias)).unwrap();
            assert!(owner(&temporary) == b"K10_OWNER");
            ssh(
                subject,
                &[],
                Some("true"),
                Some("Host key verification failed"),
            );
        }));
        let restored = std::panic::catch_unwind(AssertUnwindSafe(|| {
            key("restore");
            assert!(key("inspect") == original);
            assert!(owner(&[]) == b"K10_OWNER");
        }));
        if restored.is_err() {
            self.preserve = true;
            eprintln!("K10 original SSH identity restoration uncertain; preserve the key backup");
            std::panic::panic_any(CleanupUncertain);
        }
        replaced.unwrap_or_else(|failure| std::panic::resume_unwind(failure));
        ssh(
            subject,
            &["-l", "root"],
            Some("true"),
            Some("Permission denied (publickey)"),
        );
        assert!(owner(&[]) == b"K10_OWNER");
        assert!(
            retired.environment_generation != peer.current.environment_generation
                && retired.resources.compute_instance_id()
                    != peer.current.resources.compute_instance_id()
        );
        assert!(
            provider
                .open_ssh_transport(&retired.resources, RuntimeTransportAccess::Retained)
                .is_err()
        );
        assert!(ssh(peer, &[], Some("printf K10_OWNER"), None) == b"K10_OWNER");
        let policy = remote(
            fixture,
            subject,
            "sudo -n /usr/sbin/sshd -T -f /spacesuit/ssh/sshd_config",
        );
        let policy = std::str::from_utf8(&policy).unwrap();
        for (name, expected) in [
            ("disableforwarding", "no"),
            ("allowtcpforwarding", "local"),
            ("permitopen", "127.0.0.1:*"),
            ("allowstreamlocalforwarding", "no"),
            ("allowagentforwarding", "no"),
            ("x11forwarding", "no"),
            ("permittunnel", "no"),
        ] {
            assert!(
                policy
                    .lines()
                    .any(|line| line
                        .split_once(' ')
                        .is_some_and(|(keyword, value)| keyword.eq_ignore_ascii_case(name)
                            && value == expected)),
                "K10 installed SSH policy differs for {name}"
            );
        }
        let forwarded = ssh(subject, &["-W127.0.0.1:2222"], None, None);
        assert!(forwarded.starts_with(b"SSH-2.0-"));
        let denied = ssh(
            subject,
            &[&format!("-W{}:2222", subject.address)],
            None,
            Some("administratively prohibited"),
        );
        assert!(
            std::str::from_utf8(&denied)
                .unwrap()
                .contains("stdio forwarding failed")
        );
        ssh(
            subject,
            &[
                "-oClearAllForwardings=no",
                "-oExitOnForwardFailure=yes",
                "-N",
                "-R127.0.0.1:0:127.0.0.1:9",
            ],
            None,
            Some("remote port forwarding failed"),
        );
        if radio {
            actors::hub_forward_denied(fixture, subject);
        }
        assert!(owner(&[]) == b"K10_OWNER");
        if radio {
            eprintln!("K10 actual owner/Hub TCP boundaries passed; other forwarding restrictions verified in installed effective policy");
        } else {
            eprintln!("K10 actual owner TCP boundaries passed; installed policy inspected; Hub forwarding unproven");
        }
    }
}

impl Drop for Clients {
    fn drop(&mut self) {
        if self.cleanup().is_err() {
            eprintln!("K10 owned client area remains preserved for recovery");
        }
    }
}

fn remote(fixture: &InstalledFixture, env: &Environment, script: &str) -> Vec<u8> {
    pod_exec(
        fixture,
        &env.pod,
        &["/bin/sh", "-c", &format!("set -eu; {script}")],
        Vec::new(),
        true,
    )
}

fn source(fixture: &InstalledFixture, env: &Environment) -> Vec<u8> {
    let bytes = remote(
        fixture,
        env,
        "test $(wc -c </workspace/.k10/calculator.sh) -le 4096; cat /workspace/.k10/calculator.sh",
    );
    assert!(bytes.len() <= 4096);
    bytes
}

fn verify(fixture: &InstalledFixture, env: &Environment, phase: &str) {
    let tests = remote(fixture, env, "cat /workspace/.k10/test.sh");
    assert!(
        Digest::of_bytes(&tests) == Digest::of_bytes(TESTS.as_bytes()),
        "K10 independent test script differs (observed bytes={}, expected bytes={})",
        tests.len(),
        TESTS.len()
    );
    pod_exec(
        fixture,
        &env.pod,
        &["sh", "/workspace/.k10/test.sh", phase],
        Vec::new(),
        true,
    );
}

fn history(
    provider: &mut KubernetesRuntimeProvider,
    env: &Environment,
    thread: &str,
) -> Vec<Value> {
    let response = update::rpc(
        provider,
        &env.current,
        "thread/read",
        json!({"threadId":thread,"includeTurns":true}),
    );
    assert!(response["thread"]["id"] == thread);
    let turns = response["thread"]["turns"].as_array().unwrap();
    assert!(
        turns
            .iter()
            .all(|turn| turn["id"].as_str().is_some_and(|id| !id.is_empty())
                && turn["status"] == "completed"
                && turn["completedAt"].as_i64().is_some()
                && turn["error"].is_null())
    );
    turns.iter().map(|turn| turn["id"].clone()).collect()
}

fn ssh(env: &Environment, extra: &[&str], command: Option<&str>, denial: Option<&str>) -> Vec<u8> {
    let mut args = vec![
        "-T",
        "-S",
        "none",
        "-oBatchMode=yes",
        "-oStrictHostKeyChecking=yes",
        "-oUpdateHostKeys=no",
        "-oConnectTimeout=10",
    ];
    args.extend_from_slice(extra);
    args.push(&env.alias);
    args.extend(command);
    let outcome = fixture_command("ssh", &args)
        .run_supervised_secret(
            zeroize::Zeroizing::default(),
            SupervisionLimits::new(16384, 16384, Duration::from_secs(30)).unwrap(),
            CancellationToken::default(),
        )
        .unwrap();
    assert!(
        outcome.termination == SupervisedTermination::Natural,
        "K10 SSH did not exit naturally"
    );
    assert!(
        (outcome.process == (NativeProcessTermination::Exit { exit_code: 0 })) == denial.is_none(),
        "K10 SSH returned an unexpected status"
    );
    if let Some(expected) = denial {
        assert!(
            std::str::from_utf8(&outcome.stderr)
                .unwrap()
                .contains(expected),
            "K10 SSH did not reach the expected denial"
        );
        outcome.stderr
    } else {
        outcome.stdout
    }
}
