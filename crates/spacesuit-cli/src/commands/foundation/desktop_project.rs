//! Declare remote workspaces through Codex Desktop's versioned config importer.

use std::{
    collections::BTreeSet,
    env,
    fs::{File, OpenOptions},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use spacesuit_core::host_control::HostControlError;
#[cfg(any(windows, target_os = "macos"))]
use spacesuit_core::process::{
    CancellationToken, NativeProcessTermination, SupervisedTermination, SupervisionLimits,
};

#[cfg(any(windows, target_os = "macos"))]
use super::desktop_ssh::ssh_command;
use super::desktop_ssh::{
    ensure_directory, existing_directory, read_regular_file, regular_file, replace_file,
};
use crate::commands::{
    CommandError,
    runtime::{ActiveDockerEnvironment, DesktopDeclaration, DesktopDeclarationOwnership},
};

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
#[cfg(any(windows, target_os = "macos"))]
const APPLY_CONFIG_URL: &str = "codex://codex-app/apply-config";

pub(super) fn register(
    alias: &str,
    label: &str,
    active: &mut ActiveDockerEnvironment,
) -> Result<(), CommandError> {
    let previous = active.desktop_declaration().cloned();
    register_connection(alias, label, previous.as_ref(), |declaration| {
        active.record_desktop_declaration(declaration)
    })
}

pub(super) fn register_connection(
    alias: &str,
    label: &str,
    previous: Option<&DesktopDeclaration>,
    mut record: impl FnMut(DesktopDeclaration) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    let home = codex_home()?;
    ensure_directory(&home, true)?;
    let directory = home.join("codex-app");
    let (changed, ownership) = register_at(
        &directory,
        alias,
        label,
        previous
            .filter(|declaration| declaration.directory == directory)
            .map(|declaration| declaration.ownership),
    )?;
    // A crash before this write leaves unknown ownership, which cleanup
    // conservatively preserves. Never adopt an existing manual declaration.
    record(DesktopDeclaration {
        directory,
        ownership,
    })?;
    if changed {
        // The same importer also runs at Desktop startup. An absent optional
        // GUI application does not make an authenticated SSH session unusable.
        if let Err(error) = apply_config(&home) {
            eprintln!(
                "The Desktop project is declared, but the app could not import it: {error}. Restart Desktop to import the declaration."
            );
        }
    }
    Ok(())
}

pub(super) fn codex_home() -> Result<PathBuf, CommandError> {
    env::var_os("CODEX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
        .filter(|home| home.is_absolute())
        .ok_or_else(|| invalid("the native Codex home must be an absolute path"))
}

fn register_at(
    directory: &Path,
    alias: &str,
    label: &str,
    previous: Option<DesktopDeclarationOwnership>,
) -> Result<(bool, DesktopDeclarationOwnership), CommandError> {
    ensure_directory(directory, true)?;
    let _lock = lock_config(&directory.join("config.spacesuit.lock"))?;
    let path = directory.join("config.json");
    let mut config = read_config(&path)?.unwrap_or_else(|| json!({"version": 1}));
    let connection = config
        .get("remoteConnections")
        .and_then(Value::as_array)
        .and_then(|connections| {
            connections
                .iter()
                .find(|connection| connection["sshAlias"].as_str().map(str::trim) == Some(alias))
        });
    let ownership = match connection {
        None => DesktopDeclarationOwnership::Connection,
        Some(connection)
            if !connection
                .get("projects")
                .and_then(Value::as_array)
                .is_some_and(|projects| projects.iter().any(is_workspace)) =>
        {
            if previous == Some(DesktopDeclarationOwnership::Connection) {
                DesktopDeclarationOwnership::Connection
            } else {
                DesktopDeclarationOwnership::Workspace
            }
        }
        Some(_) => previous.unwrap_or(DesktopDeclarationOwnership::Reused),
    };
    if !merge_project(&mut config, alias, label) {
        return Ok((false, ownership));
    }
    publish_config(&path, &config)?;
    Ok((true, ownership))
}

pub(super) fn unregister_at(
    directory: &Path,
    alias: &str,
    ownership: Option<DesktopDeclarationOwnership>,
) -> Result<bool, CommandError> {
    if matches!(ownership, None | Some(DesktopDeclarationOwnership::Reused)) {
        return Ok(false);
    }
    if !existing_directory(directory)? {
        return Ok(false);
    }
    let _lock = lock_config(&directory.join("config.spacesuit.lock"))?;
    let path = directory.join("config.json");
    let Some(mut config) = read_config(&path)? else {
        return Ok(false);
    };
    let Some(connections) = config
        .get_mut("remoteConnections")
        .and_then(Value::as_array_mut)
    else {
        return Ok(false);
    };
    let Some(index) = connections
        .iter()
        .position(|connection| connection["sshAlias"].as_str().map(str::trim) == Some(alias))
    else {
        return Ok(false);
    };
    let mut changed = false;
    if let Some(projects) = connections[index]
        .get_mut("projects")
        .and_then(Value::as_array_mut)
    {
        let count = projects.len();
        projects.retain(|project| !is_workspace(project));
        changed = projects.len() != count;
    }
    if ownership == Some(DesktopDeclarationOwnership::Connection)
        && connections[index]
            .get("projects")
            .and_then(Value::as_array)
            .is_none_or(Vec::is_empty)
    {
        connections.remove(index);
        changed = true;
    }
    if !changed {
        return Ok(false);
    }
    publish_config(&path, &config)?;
    // The current Desktop importer is additive. Opening it cannot remove
    // previously imported app entries and would reconnect unrelated hosts.
    Ok(true)
}

fn is_workspace(project: &Value) -> bool {
    project["remotePath"]
        .as_str()
        .map(|path| path.trim().trim_end_matches('/'))
        == Some("/workspace")
}

fn read_config(path: &Path) -> Result<Option<Value>, CommandError> {
    let previous = read_regular_file(path, MAX_CONFIG_BYTES).map_err(|_| {
        invalid("the Desktop project configuration is unreadable, unsafe, or oversized")
    })?;
    let config: Option<Value> = previous
        .as_deref()
        .map(serde_json::from_slice)
        .transpose()
        .map_err(|_| invalid("the Desktop project configuration is not valid JSON"))?;
    if let Some(config) = &config {
        validate_config(config)?;
    }
    Ok(config)
}

fn publish_config(path: &Path, config: &Value) -> Result<(), CommandError> {
    let mut bytes = serde_json::to_vec_pretty(config)
        .map_err(|_| invalid("the Desktop project configuration could not be encoded"))?;
    bytes.push(b'\n');
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(invalid("the Desktop project configuration is oversized"));
    }
    replace_file(path, &bytes, Some(0o600))
        .map_err(|_| invalid("the Desktop project configuration could not be published"))
}

fn merge_project(config: &mut Value, alias: &str, label: &str) -> bool {
    let connections = config
        .as_object_mut()
        .expect("validated configuration object")
        .entry("remoteConnections")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("validated connections array");
    let existing = connections
        .iter()
        .position(|connection| connection["sshAlias"].as_str().map(str::trim) == Some(alias));
    let connection = if let Some(index) = existing {
        &mut connections[index]
    } else {
        connections.push(json!({"sshAlias": alias, "projects": []}));
        connections.last_mut().expect("just inserted a connection")
    };
    let projects = connection
        .as_object_mut()
        .expect("validated connection object")
        .entry("projects")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .expect("validated projects array");
    if projects.iter().any(is_workspace) {
        return false;
    }
    projects.push(json!({"remotePath": "/workspace", "label": label}));
    true
}

fn validate_config(config: &Value) -> Result<(), CommandError> {
    let object = config
        .as_object()
        .ok_or_else(|| invalid("the Desktop project configuration must be an object"))?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "version"
                | "remoteConnections"
                | "remoteConnectionMaxRetryAttempts"
                | "sshConnectTimeoutSeconds"
        )
    }) || object
        .get("version")
        .is_some_and(|value| value.as_f64() != Some(1.0))
        || [
            "remoteConnectionMaxRetryAttempts",
            "sshConnectTimeoutSeconds",
        ]
        .iter()
        .any(|key| {
            object.get(*key).is_some_and(|value| {
                !value
                    .as_f64()
                    .is_some_and(|number| number >= 0.0 && number.fract() == 0.0)
            })
        })
    {
        return Err(invalid(
            "the Desktop project configuration schema is unsupported",
        ));
    }
    let Some(connections) = object.get("remoteConnections") else {
        return Ok(());
    };
    let connections = connections
        .as_array()
        .ok_or_else(|| invalid("Desktop remoteConnections must be an array"))?;
    let mut aliases = BTreeSet::new();
    for connection in connections {
        let connection = connection
            .as_object()
            .ok_or_else(|| invalid("a Desktop connection must be an object"))?;
        let alias = connection
            .get("sshAlias")
            .and_then(Value::as_str)
            .map(str::trim);
        if connection
            .keys()
            .any(|key| !matches!(key.as_str(), "sshAlias" | "projects"))
            || alias.is_none_or(str::is_empty)
            || !aliases.insert(alias.unwrap_or_default())
        {
            return Err(invalid("a Desktop SSH alias is invalid or duplicated"));
        }
        let Some(projects) = connection.get("projects") else {
            continue;
        };
        let projects = projects
            .as_array()
            .ok_or_else(|| invalid("Desktop projects must be an array"))?;
        let mut paths = BTreeSet::new();
        for project in projects {
            let project = project
                .as_object()
                .ok_or_else(|| invalid("a Desktop project must be an object"))?;
            let path = project
                .get("remotePath")
                .and_then(Value::as_str)
                .map(str::trim);
            if project
                .keys()
                .any(|key| !matches!(key.as_str(), "remotePath" | "label"))
                || path.is_none_or(str::is_empty)
                || !paths.insert(path.unwrap_or_default().trim_end_matches('/'))
                || project.get("label").is_some_and(|label| !label.is_string())
            {
                return Err(invalid(
                    "a Desktop project path or label is invalid or duplicated",
                ));
            }
        }
    }
    Ok(())
}

fn lock_config(path: &Path) -> Result<File, CommandError> {
    // Windows denies reads through other handles while the file is locked.
    // Inspect its type and size without reading before waiting for the lock.
    regular_file(path, 0)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| invalid("the Desktop project configuration lock is unavailable"))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => return Err(invalid("the Desktop project configuration is busy")),
        }
    }
}

fn apply_config(_home: &Path) -> Result<(), CommandError> {
    #[cfg(windows)]
    let command = {
        use winreg::{RegKey, enums::HKEY_CLASSES_ROOT};
        if RegKey::predef(HKEY_CLASSES_ROOT)
            .open_subkey("codex")
            .is_err()
        {
            return Ok(());
        }
        let executable = env::var_os("SystemRoot")
            .map(PathBuf::from)
            .ok_or_else(|| invalid("the Windows system directory is unavailable"))?
            .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        ssh_command(&executable).args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                r#"$ErrorActionPreference='Stop'
$startInfo=[System.Diagnostics.ProcessStartInfo]::new()
$startInfo.FileName='{APPLY_CONFIG_URL}'
$startInfo.UseShellExecute=$true
$startInfo.WindowStyle=[System.Diagnostics.ProcessWindowStyle]::Hidden
[void][System.Diagnostics.Process]::Start($startInfo)"#
            ),
        ])
    };
    #[cfg(target_os = "macos")]
    let command = ssh_command(Path::new("/usr/bin/open")).args(["-g", APPLY_CONFIG_URL]);
    #[cfg(not(any(windows, target_os = "macos")))]
    return Ok(());

    #[cfg(any(windows, target_os = "macos"))]
    {
        let outcome = command
            .env("CODEX_HOME", _home.as_os_str())
            .run_supervised(
                None,
                SupervisionLimits::new(4096, 4096, Duration::from_secs(15))?,
                CancellationToken::default(),
            )?;
        if outcome.termination != SupervisedTermination::Natural
            || outcome.process != (NativeProcessTermination::Exit { exit_code: 0 })
        {
            return Err(invalid(
                "Desktop's configuration importer could not be opened",
            ));
        }
        Ok(())
    }
}

fn invalid(message: &str) -> CommandError {
    HostControlError::invalid(message).into()
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::{Arc, Barrier},
    };

    use super::*;

    fn register_at(directory: &Path, alias: &str, label: &str) -> Result<bool, CommandError> {
        super::register_at(directory, alias, label, None).map(|(changed, _)| changed)
    }

    fn unregister_at(directory: &Path, alias: &str) -> Result<bool, CommandError> {
        super::unregister_at(
            directory,
            alias,
            Some(DesktopDeclarationOwnership::Connection),
        )
    }

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let mut nonce = [0_u8; 8];
            getrandom::getrandom(&mut nonce).unwrap();
            let suffix: String = nonce.iter().map(|byte| format!("{byte:02x}")).collect();
            let root = env::temp_dir().join(format!("spacesuit-desktop-project-{suffix}"));
            fs::create_dir(&root).unwrap();
            Self(root)
        }

        fn path(&self) -> PathBuf {
            self.0.join("config.json")
        }

        fn read(&self) -> Value {
            serde_json::from_slice(&fs::read(self.path()).unwrap()).unwrap()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    // TC-ACC-HOST-CONTROL-001: automatic project discovery must preserve the
    // owner's existing configuration and converge across repeated launches.
    #[test]
    fn adds_workspace_and_preserves_existing_aliases_options_and_labels() {
        let fixture = Fixture::new();
        let original = json!({
            "version": 1,
            "sshConnectTimeoutSeconds": 42,
            "remoteConnectionMaxRetryAttempts": 7,
            "remoteConnections": [
                {"sshAlias": "other-host", "projects": [{"remotePath": "/src", "label": "Custom"}]},
                {"sshAlias": "spacesuit-example", "projects": [{"remotePath": "/other", "label": "Keep"}]}
            ]
        });
        fs::write(fixture.path(), serde_json::to_vec(&original).unwrap()).unwrap();
        assert!(register_at(&fixture.0, "spacesuit-example", "Example").unwrap());
        let result = fixture.read();
        assert_eq!(
            result["remoteConnections"][0],
            original["remoteConnections"][0]
        );
        assert_eq!(
            result["remoteConnections"][1]["projects"][0],
            original["remoteConnections"][1]["projects"][0]
        );
        assert_eq!(
            result["remoteConnections"][1]["projects"][1],
            json!({"remotePath": "/workspace", "label": "Example"})
        );
        assert_eq!(result["sshConnectTimeoutSeconds"], 42);
        assert_eq!(result["remoteConnectionMaxRetryAttempts"], 7);
        let bytes = fs::read(fixture.path()).unwrap();
        assert!(!register_at(&fixture.0, "spacesuit-example", "Renamed elsewhere").unwrap());
        assert_eq!(fs::read(fixture.path()).unwrap(), bytes);
    }

    #[test]
    fn accepts_optional_fields_and_preserves_equivalent_workspace_paths() {
        let fixture = Fixture::new();
        fs::write(fixture.path(), br#"{ "remoteConnections": [{"sshAlias":"spacesuit-example","projects":[{"remotePath":" /workspace/ ","label":"My label"}]}] }"#).unwrap();
        let bytes = fs::read(fixture.path()).unwrap();
        assert!(!register_at(&fixture.0, "spacesuit-example", "New label").unwrap());
        assert_eq!(fs::read(fixture.path()).unwrap(), bytes);
        fs::write(
            fixture.path(),
            br#"{"remoteConnections":[{"sshAlias":"spacesuit-example"}]}"#,
        )
        .unwrap();
        assert!(register_at(&fixture.0, "spacesuit-example", "Example").unwrap());
        assert_eq!(
            fixture.read()["remoteConnections"][0]["projects"][0]["remotePath"],
            "/workspace"
        );
        fs::write(
            fixture.path(),
            br#"{"version":1.0,"sshConnectTimeoutSeconds":12.0}"#,
        )
        .unwrap();
        assert!(register_at(&fixture.0, "spacesuit-example", "Example").unwrap());
        assert_eq!(fixture.read()["sshConnectTimeoutSeconds"], json!(12.0));
    }

    #[test]
    fn removal_preserves_other_projects_and_is_idempotent() {
        let fixture = Fixture::new();
        let other = json!({"sshAlias": "spacesuit-example-review", "projects": [{"remotePath": "/workspace", "label": "Keep"}]});
        fs::write(fixture.path(), serde_json::to_vec(&json!({
            "version": 1,
            "sshConnectTimeoutSeconds": 42,
            "remoteConnections": [
                {"sshAlias": " spacesuit-example ", "projects": [{"remotePath": "/workspace"}, {"remotePath": "/another-folder"}]},
                other.clone()
            ]
        })).unwrap()).unwrap();
        assert!(unregister_at(&fixture.0, "spacesuit-example").unwrap());
        assert_eq!(
            fixture.read()["remoteConnections"],
            json!([
                {"sshAlias": " spacesuit-example ", "projects": [{"remotePath": "/another-folder"}]}, other
            ])
        );
        assert_eq!(fixture.read()["sshConnectTimeoutSeconds"], 42);
        let bytes = fs::read(fixture.path()).unwrap();
        assert!(!unregister_at(&fixture.0, "spacesuit-example").unwrap());
        assert_eq!(fs::read(fixture.path()).unwrap(), bytes);
        let absent = fixture.0.join("absent");
        assert!(!unregister_at(&absent, "spacesuit-example").unwrap());
        assert!(!absent.exists());
    }

    #[test]
    fn concurrent_removal_and_other_session_registration_keep_the_other_session() {
        let fixture = Fixture::new();
        register_at(&fixture.0, "spacesuit-example", "Example").unwrap();
        let barrier = Barrier::new(2);
        thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                unregister_at(&fixture.0, "spacesuit-example").unwrap();
            });
            scope.spawn(|| {
                barrier.wait();
                register_at(&fixture.0, "spacesuit-example-review", "Review").unwrap();
            });
        });
        assert_eq!(
            fixture.read()["remoteConnections"],
            json!([
                {"sshAlias": "spacesuit-example-review", "projects": [{"remotePath": "/workspace", "label": "Review"}]}
            ])
        );
    }

    // TC-ACC-HOST-CONTROL-001: creation provenance determines the inverse;
    // an existing manual declaration never becomes owned just by being reused.
    #[test]
    fn cleanup_uses_creation_ownership_and_preserves_legacy_declarations() {
        for (initial, expected) in [
            (
                json!({"version": 1}),
                DesktopDeclarationOwnership::Connection,
            ),
            (
                json!({"remoteConnections": [{"sshAlias": "spacesuit-example", "projects": [{"remotePath": "/keep"}]}]}),
                DesktopDeclarationOwnership::Workspace,
            ),
            (
                json!({"remoteConnections": [{"sshAlias": "spacesuit-example", "projects": [{"remotePath": "/workspace", "label": "Manual"}]}]}),
                DesktopDeclarationOwnership::Reused,
            ),
        ] {
            let fixture = Fixture::new();
            fs::write(fixture.path(), serde_json::to_vec(&initial).unwrap()).unwrap();
            let (_, ownership) =
                super::register_at(&fixture.0, "spacesuit-example", "Example", None).unwrap();
            assert_eq!(ownership, expected);
            let registered = fs::read(fixture.path()).unwrap();
            assert!(!super::unregister_at(&fixture.0, "spacesuit-example", None).unwrap());
            assert_eq!(fs::read(fixture.path()).unwrap(), registered);
            assert_eq!(
                super::register_at(&fixture.0, "spacesuit-example", "Renamed", Some(ownership))
                    .unwrap(),
                (false, ownership)
            );
            assert_eq!(fs::read(fixture.path()).unwrap(), registered);
            assert_eq!(
                super::unregister_at(&fixture.0, "spacesuit-example", Some(ownership)).unwrap(),
                ownership != DesktopDeclarationOwnership::Reused
            );
            assert!(
                !super::unregister_at(&fixture.0, "spacesuit-example", Some(ownership)).unwrap()
            );
            match ownership {
                DesktopDeclarationOwnership::Connection => {
                    assert_eq!(fixture.read()["remoteConnections"], json!([]))
                }
                DesktopDeclarationOwnership::Workspace => assert_eq!(fixture.read(), initial),
                DesktopDeclarationOwnership::Reused => {
                    assert_eq!(fs::read(fixture.path()).unwrap(), registered)
                }
            }
        }
    }

    #[test]
    fn concurrent_default_and_named_session_registration_keeps_both() {
        let fixture = Fixture::new();
        let barrier = Arc::new(Barrier::new(2));
        thread::scope(|scope| {
            for alias in ["spacesuit-example", "spacesuit-example-review"] {
                let barrier = Arc::clone(&barrier);
                let directory = &fixture.0;
                scope.spawn(move || {
                    barrier.wait();
                    register_at(directory, alias, alias).unwrap();
                });
            }
        });
        let result = fixture.read();
        let connections = result["remoteConnections"].as_array().unwrap();
        assert_eq!(connections.len(), 2);
        for alias in ["spacesuit-example", "spacesuit-example-review"] {
            assert!(
                connections
                    .iter()
                    .any(|connection| connection["sshAlias"] == alias)
            );
        }
    }

    #[test]
    fn registration_waits_for_an_existing_configuration_lock() {
        use std::sync::mpsc;

        let fixture = Fixture::new();
        let lock = lock_config(&fixture.0.join("config.spacesuit.lock")).unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (result_tx, result_rx) = mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                started_tx.send(()).unwrap();
                result_tx
                    .send(register_at(&fixture.0, "spacesuit-example", "Example"))
                    .unwrap();
            });
            started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(
                result_rx.recv_timeout(Duration::from_millis(200)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ));
            drop(lock);
            assert!(
                result_rx
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap()
                    .unwrap()
            );
        });
        assert_eq!(
            fixture.read()["remoteConnections"][0]["projects"][0]["remotePath"],
            "/workspace"
        );
    }

    #[test]
    fn invalid_input_is_preserved_without_publishing_a_partial_registration() {
        let fixture = Fixture::new();
        for bytes in [
            b"not JSON".as_slice(),
            br#"[]"#,
            br#"{"version":2}"#,
            br#"{"version":null}"#,
            br#"{"unknown":true}"#,
            br#"{"sshConnectTimeoutSeconds":-1}"#,
            br#"{"remoteConnections":null}"#,
            br#"{"remoteConnections":[{"sshAlias":"same"},{"sshAlias":" same "}]}"#,
            br#"{"remoteConnections":[{"sshAlias":"host","projects":[{"remotePath":"/workspace"},{"remotePath":"/workspace/"}]}]}"#,
            br#"{"remoteConnections":[{"sshAlias":"host","projects":[{"remotePath":"/workspace","label":null}]}]}"#,
        ] {
            fs::write(fixture.path(), bytes).unwrap();
            assert!(register_at(&fixture.0, "spacesuit-example", "Example").is_err());
            assert!(unregister_at(&fixture.0, "spacesuit-example").is_err());
            assert_eq!(fs::read(fixture.path()).unwrap(), bytes);
        }
        let oversized = vec![b' '; MAX_CONFIG_BYTES as usize + 1];
        fs::write(fixture.path(), &oversized).unwrap();
        assert!(register_at(&fixture.0, "spacesuit-example", "Example").is_err());
        assert!(unregister_at(&fixture.0, "spacesuit-example").is_err());
        assert_eq!(fs::read(fixture.path()).unwrap(), oversized);
        fs::remove_file(fixture.path()).unwrap();
        fs::create_dir(fixture.path()).unwrap();
        assert!(register_at(&fixture.0, "spacesuit-example", "Example").is_err());
        assert!(unregister_at(&fixture.0, "spacesuit-example").is_err());
        assert!(fixture.path().is_dir());
    }
}
