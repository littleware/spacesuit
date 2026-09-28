use std::{
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use spacesuit_core::{
    codex::{ArgumentPassthrough, protect_remote_arguments},
    configuration::StatuslineConfiguration,
    host_control::HostControlError,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
};
use spacesuit_provider_docker::{
    AppServerProcess, DockerFoundationProvider, DockerResourceSet, RemoteTunnel,
    run_native_remote_client,
};
use zeroize::{Zeroize, Zeroizing};

use crate::commands::CommandError;

use super::{LaunchedProject, controller::ControllerHandle};

struct InstalledNativeCodex {
    path: PathBuf,
    release: String,
}

pub(crate) struct PreparedNativeClient {
    installed: InstalledNativeCodex,
    arguments: ArgumentPassthrough,
}

pub(crate) fn prepare(
    configuration: Option<&serde_json::Map<String, serde_json::Value>>,
    statusline: Option<StatuslineConfiguration>,
    user_arguments: &[OsString],
) -> Result<PreparedNativeClient, CommandError> {
    Ok(PreparedNativeClient {
        installed: discover_native_codex()?,
        arguments: native_codex_arguments(configuration, statusline, user_arguments)?,
    })
}

impl PreparedNativeClient {
    fn remote_arguments(&self, host_workspace: &Path) -> Result<ArgumentPassthrough, CommandError> {
        // The TUI waits for config-backed host MCP names, although Remote MCP
        // startup belongs to the environment. Exclude plugin contributions
        // from this inspection: they are not in that local expectation set.
        let output = inspect_native_client(
            &self.installed.path,
            &["-c", "features.plugins=false", "mcp", "list", "--json"],
            Some(host_workspace),
            1024 * 1024,
            "MCP configuration inspection",
        )?;
        let mut arguments = Vec::new();
        if let Some(config) = native_mcp_expectations(&output)? {
            // Upstream Remote start/resume/fork do not forward mcp_servers
            // session overrides. Environment MCP configuration stays intact.
            arguments.extend([OsString::from("-c"), OsString::from(config)]);
        }
        arguments.extend(self.arguments.arguments().iter().map(OsString::from));
        Ok(protect_remote_arguments(&arguments)?)
    }

    pub(crate) fn run_with_controller(
        &self,
        controller: &ControllerHandle,
        host_workspace: &Path,
    ) -> Result<(), CommandError> {
        let arguments = self.remote_arguments(host_workspace)?;
        let exit = run_native_remote_client(
            &self.installed.path,
            host_workspace,
            controller.remote_endpoint(),
            controller.remote_token(),
            &arguments,
        )?;
        if exit.exit_code == Some(0) {
            controller.record_native_client(&self.installed.release)?;
            Ok(())
        } else {
            Err(HostControlError::process_exit().into())
        }
    }

    pub(crate) fn run_with_launched_project(
        &self,
        launched: &mut LaunchedProject,
        host_workspace: PathBuf,
    ) -> Result<(), CommandError> {
        self.run_with_environment(
            launched.active.take_session_provider(),
            launched.active.resources.clone(),
            launched.process.clone(),
            host_workspace,
        )?;
        let _environment_set = launched.active.lock_native_client_compatibility()?;
        launched
            .active
            .record_native_client_compatibility(&self.installed.release, &launched.runtime)?;
        Ok(())
    }

    pub(super) fn run_with_environment(
        &self,
        provider: DockerFoundationProvider,
        resources: DockerResourceSet,
        process: AppServerProcess,
        host_workspace: PathBuf,
    ) -> Result<(), CommandError> {
        let arguments = self.remote_arguments(&host_workspace)?;
        let tunnel = RemoteTunnel::start(provider, resources, process, host_workspace)?;
        self.run_with_tunnel(&tunnel, &arguments)
    }

    pub(super) fn run_with_proxy(
        &self,
        command: NativeCommand,
        host_workspace: PathBuf,
    ) -> Result<(), CommandError> {
        let arguments = self.remote_arguments(&host_workspace)?;
        let tunnel = RemoteTunnel::start_with_proxy(command, host_workspace)?;
        self.run_with_tunnel(&tunnel, &arguments)
    }

    fn run_with_tunnel(
        &self,
        tunnel: &RemoteTunnel,
        arguments: &ArgumentPassthrough,
    ) -> Result<(), CommandError> {
        let exit = tunnel.run_native_client(&self.installed.path, arguments)?;
        if exit.exit_code == Some(0) {
            Ok(())
        } else {
            Err(HostControlError::process_exit().into())
        }
    }
}

fn native_codex_arguments(
    configuration: Option<&serde_json::Map<String, serde_json::Value>>,
    statusline: Option<StatuslineConfiguration>,
    user_arguments: &[OsString],
) -> Result<ArgumentPassthrough, spacesuit_core::codex::CodexError> {
    let mut arguments = Vec::with_capacity(user_arguments.len() + 2);
    if let Some(configuration) = configuration {
        // These settings belong to the client/session as well as the remote
        // runtime. Environment paths, providers and MCP transports stay in
        // the environment's complete config.toml.
        for key in [
            "model",
            "model_reasoning_effort",
            "model_reasoning_summary",
            "model_verbosity",
            "service_tier",
            "personality",
            "web_search",
            "features",
            "tui",
        ] {
            if let Some(value) = configuration.get(key).and_then(native_toml_value) {
                arguments.extend([
                    OsString::from("-c"),
                    OsString::from(format!("{key}={value}")),
                ]);
            }
        }
    }
    if let Some(statusline) = statusline {
        let items = if statusline.enabled {
            statusline.items
        } else {
            Some(Vec::new())
        };
        if let Some(items) = items {
            arguments.push(OsString::from("-c"));
            arguments.push(OsString::from(format!(
                "tui.status_line={}",
                serde_json::Value::Array(items.into_iter().map(Into::into).collect())
            )));
        }
    }
    arguments.extend_from_slice(user_arguments);
    protect_remote_arguments(&arguments)
}

fn native_toml_value(value: &serde_json::Value) -> Option<String> {
    use serde_json::Value;
    match value {
        Value::String(_) | Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        Value::Array(items) => items
            .iter()
            .map(native_toml_value)
            .collect::<Option<Vec<_>>>()
            .map(|items| format!("[{}]", items.join(","))),
        Value::Object(table) => table
            .iter()
            .map(|(key, value)| {
                Some(format!(
                    "{}={}",
                    serde_json::to_string(key).ok()?,
                    native_toml_value(value)?
                ))
            })
            .collect::<Option<Vec<_>>>()
            .map(|items| format!("{{{}}}", items.join(","))),
        Value::Null => None,
    }
}

fn discover_native_codex() -> Result<InstalledNativeCodex, CommandError> {
    let path = env::var_os("PATH")
        .ok_or_else(|| HostControlError::invalid("native PATH is unavailable"))?;
    Ok(discover_native_codex_on_path(&path, |candidate| {
        let output =
            inspect_native_client(candidate, &["--version"], None, 16 * 1024, "--version")?;
        native_codex_release(&output).ok_or_else(|| {
            HostControlError::invalid(
                "native Codex CLI was found on PATH, but --version did not report a valid codex-cli release",
            )
        })
    })?)
}

fn discover_native_codex_on_path(
    path: &OsStr,
    observe: impl Fn(&Path) -> Result<String, HostControlError>,
) -> Result<InstalledNativeCodex, HostControlError> {
    let executable_names: &[&str] = if cfg!(target_os = "windows") {
        &["codex.exe", "codex"]
    } else {
        &["codex"]
    };
    for directory in env::split_paths(path) {
        for name in executable_names {
            let candidate = directory.join(name);
            let candidate = match candidate.canonicalize() {
                Ok(candidate) => candidate,
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                    ) =>
                {
                    continue;
                }
                Err(_) => {
                    return Err(HostControlError::invalid(
                        "native Codex CLI candidate on PATH could not be accessed",
                    ));
                }
            };
            if !candidate.is_file() {
                continue;
            }
            // Honor PATH order. A broken selected installation must not turn
            // into a missing-client error or silently select another release.
            let release = observe(&candidate)?;
            return Ok(InstalledNativeCodex {
                path: candidate,
                release,
            });
        }
    }
    Err(HostControlError::invalid(
        "an executable official Codex CLI was not found on PATH; install or update the native Codex CLI before connecting",
    ))
}

fn inspect_native_client(
    path: &Path,
    arguments: &[&str],
    current_directory: Option<&Path>,
    output_limit: u64,
    operation: &str,
) -> Result<Zeroizing<Vec<u8>>, HostControlError> {
    let mut command = NativeCommand::new(path.as_os_str())?.args(arguments.iter().copied());
    // Keep this bootstrap environment aligned with run_native_remote_client.
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "CODEX_HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "TERM",
        "COLORTERM",
        "WT_SESSION",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = env::var_os(name) {
            command = command.env(name, value);
        }
    }
    if let Some(directory) = current_directory {
        command = command.current_dir(directory);
    }
    let limits = SupervisionLimits::new(output_limit, output_limit, Duration::from_secs(10))?;
    let outcome = command
        .run_supervised(None, limits, CancellationToken::default())
        .map_err(|error| {
            HostControlError::invalid(format!(
                "native Codex CLI was found on PATH, but {operation} could not run: {}",
                error.message
            ))
        })?;
    native_inspection_output(outcome, operation)
}

fn native_inspection_output(
    mut outcome: SupervisedProcessOutcome,
    operation: &str,
) -> Result<Zeroizing<Vec<u8>>, HostControlError> {
    let stdout = Zeroizing::new(std::mem::take(&mut outcome.stdout));
    outcome.stderr.zeroize();
    let failure = match outcome.termination {
        SupervisedTermination::TimedOut => Some("timed out after 10 seconds".to_owned()),
        SupervisedTermination::Cancelled => Some("was cancelled".to_owned()),
        SupervisedTermination::Backpressure(_) => Some("exceeded its output limit".to_owned()),
        SupervisedTermination::Natural => match outcome.process {
            NativeProcessTermination::Exit { exit_code: 0 } => None,
            NativeProcessTermination::Exit { exit_code } => {
                Some(format!("failed with exit code {exit_code}"))
            }
            NativeProcessTermination::Signal { .. } => Some("was terminated".to_owned()),
        },
    };
    if let Some(failure) = failure {
        return Err(HostControlError::invalid(format!(
            "native Codex CLI was found on PATH, but {operation} {failure}"
        )));
    }
    Ok(stdout)
}

fn native_codex_release(output: &[u8]) -> Option<String> {
    let release = std::str::from_utf8(output)
        .ok()?
        .trim()
        .strip_prefix("codex-cli ")?;
    let valid = !release.is_empty()
        && release.len() <= 64
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'));
    valid.then(|| release.to_owned())
}

fn native_mcp_expectations(output: &[u8]) -> Result<Option<String>, HostControlError> {
    #[derive(Deserialize)]
    struct Server<'a> {
        name: &'a str,
        enabled: bool,
    }

    // Borrow only public names. Ignored transport fields may hold credentials.
    let servers: Vec<Server<'_>> = serde_json::from_slice(output).map_err(|_| {
        HostControlError::invalid("native Codex MCP configuration inspection returned invalid data")
    })?;
    if servers.len() > 256 {
        return Err(HostControlError::invalid(
            "native Codex MCP configuration inspection exceeded the server count limit",
        ));
    }
    let mut entries = Vec::new();
    for server in servers.into_iter().filter(|server| server.enabled) {
        if server.name.is_empty()
            || server.name.len() > 256
            || !server.name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(byte, b'-' | b'_' | b':' | b'@' | b'/' | b'.')
            })
        {
            return Err(HostControlError::invalid(
                "native Codex MCP configuration inspection returned an unsupported server name",
            ));
        }
        // A quoted inline-table key preserves punctuation such as dots as part
        // of the server name. An empty table would not clear existing entries.
        entries.push(format!("\"{}\"={{enabled=false}}", server.name));
    }
    let config = format!("mcp_servers={{{}}}", entries.join(","));
    if config.len() > 16 * 1024 {
        return Err(HostControlError::invalid(
            "native Codex MCP startup expectations exceed the native argument limit",
        ));
    }
    Ok((!entries.is_empty()).then_some(config))
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, ffi::OsString, fs, time::SystemTime};

    use spacesuit_core::{
        configuration::StatuslineConfiguration,
        host_control::HostControlError,
        process::{
            NativeProcessTermination, OutputCapacityReason, SupervisedProcessOutcome,
            SupervisedTermination,
        },
    };

    use super::{
        discover_native_codex_on_path, native_codex_arguments, native_codex_release,
        native_inspection_output, native_mcp_expectations,
    };

    // TC-CON-CODEX-001 / FR-CODEX-001-PAIR: keep the user's PATH selection and
    // distinguish a selected installation failure from an absent executable.
    #[test]
    fn discovery_preserves_path_order_and_reports_the_selected_probe_failure() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-native-client-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let first = root.join("first install");
        let second = root.join("second install");
        fs::create_dir(&first).unwrap();
        fs::create_dir(&second).unwrap();
        let name = if cfg!(windows) { "codex.exe" } else { "codex" };
        fs::write(first.join(name), []).unwrap();
        fs::write(second.join(name), []).unwrap();
        let search = std::env::join_paths([root.join("absent"), first.clone(), second]).unwrap();
        let selected = discover_native_codex_on_path(&search, |_| Ok("0.153.4".into())).unwrap();
        assert_eq!(selected.path, first.join(name).canonicalize().unwrap());
        let calls = Cell::new(0);
        let failed = discover_native_codex_on_path(&search, |_| {
            calls.set(calls.get() + 1);
            Err(HostControlError::invalid("selected version probe failed"))
        });
        assert_eq!(calls.get(), 1);
        assert_eq!(
            failed.err().unwrap().message,
            "selected version probe failed"
        );
        let absent = discover_native_codex_on_path(root.join("absent").as_os_str(), |_| {
            panic!("an absent executable must not be probed")
        });
        assert!(absent.err().unwrap().message.contains("not found on PATH"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn version_observation_requires_the_official_bounded_release_format() {
        assert_eq!(
            native_codex_release(b"codex-cli 0.153.4\r\n").as_deref(),
            Some("0.153.4")
        );
        for output in [
            b"codex-cli ".as_slice(),
            b"another-cli 0.153.4",
            b"codex-cli 0.153.4\nextra",
            &[0xff],
        ] {
            assert!(native_codex_release(output).is_none());
        }
        assert!(native_codex_release(format!("codex-cli {}", "1".repeat(65)).as_bytes()).is_none());
    }

    #[test]
    fn inspection_failures_keep_process_classification_and_discard_private_output() {
        for (termination, process, expected) in [
            (
                SupervisedTermination::Natural,
                NativeProcessTermination::Exit { exit_code: 7 },
                "exit code 7",
            ),
            (
                SupervisedTermination::TimedOut,
                NativeProcessTermination::Exit { exit_code: 0 },
                "timed out",
            ),
            (
                SupervisedTermination::Backpressure(OutputCapacityReason::BufferCapacityExhausted),
                NativeProcessTermination::Exit { exit_code: 0 },
                "output limit",
            ),
            (
                SupervisedTermination::Cancelled,
                NativeProcessTermination::Exit { exit_code: 0 },
                "cancelled",
            ),
            (
                SupervisedTermination::Natural,
                NativeProcessTermination::Signal {
                    signal: "terminated".into(),
                    platform_status: None,
                },
                "terminated",
            ),
        ] {
            let error = native_inspection_output(
                SupervisedProcessOutcome {
                    termination,
                    process,
                    stdout: b"private-output-sentinel".to_vec(),
                    stderr: b"private-error-sentinel".to_vec(),
                    buffer_high_water_bytes: 64,
                    retained_bytes: 64,
                },
                "--version",
            )
            .unwrap_err();
            assert!(error.message.contains(expected));
            assert!(error.message.contains("was found on PATH"));
            assert!(!error.message.contains("sentinel"));
        }
    }

    // TC-CON-CODEX-001 / FR-CODEX-003-INTERACTIVE: native startup expectations
    // use literal enabled config names, without copying MCP transport secrets.
    #[test]
    fn remote_mcp_expectations_keep_punctuated_names_literal_and_ignore_transport_data() {
        let config = native_mcp_expectations(br#"[
            {"name":"tools.example/@team:dev-1","enabled":true,"transport":{"env":{"TOKEN":"private-sentinel"}}},
            {"name":"disabled-tools","enabled":false}
        ]"#).unwrap().unwrap();
        assert_eq!(
            config,
            r#"mcp_servers={"tools.example/@team:dev-1"={enabled=false}}"#
        );
        assert!(!config.contains("private-sentinel"));
        assert_eq!(native_mcp_expectations(b"[]").unwrap(), None);
        assert_eq!(
            native_mcp_expectations(br#"[{"name":"tools","enabled":false}]"#).unwrap(),
            None
        );
    }

    #[test]
    fn invalid_mcp_inspection_data_fails_without_exposing_the_input() {
        for output in [
            br#"{"credential":"private-sentinel"}"#.as_slice(),
            br#"[{"name":"private-sentinel"}]"#,
            br#"[{"name":"tools\"=true","enabled":true}]"#,
            br#"[{"name":"","enabled":true}]"#,
            br#"[{"name":"tools","enabled":"private-sentinel"}]"#,
        ] {
            let error = native_mcp_expectations(output).unwrap_err();
            assert!(!error.message.contains("private-sentinel"));
        }
        let excessive = serde_json::to_vec(&vec![
            serde_json::json!({"name":"tools","enabled":true});
            257
        ])
        .unwrap();
        assert!(
            native_mcp_expectations(&excessive)
                .unwrap_err()
                .message
                .contains("count limit")
        );
    }

    #[test]
    fn configured_statusline_precedes_user_arguments() {
        let arguments = native_codex_arguments(
            None,
            Some(StatuslineConfiguration {
                enabled: true,
                items: Some(vec!["model-with-reasoning".into(), "current-dir".into()]),
            }),
            &[OsString::from("--model"), OsString::from("gpt-test")],
        )
        .unwrap();
        assert_eq!(
            arguments.arguments(),
            [
                "-c",
                "tui.status_line=[\"model-with-reasoning\",\"current-dir\"]",
                "--model",
                "gpt-test"
            ]
        );
    }

    /// TC-ACC-HOST-CONTROL-001: current project session settings reach the
    /// native client, and explicit invocation settings retain precedence.
    #[test]
    fn project_session_settings_precede_explicit_native_overrides() {
        let configuration = serde_json::json!({
            "model": "gpt-test", "model_reasoning_effort": "max",
            "model_reasoning_summary": "concise", "service_tier": "fast",
            "features": {"multi_agent": true},
            "mcp_servers": {"fixture": {"command": "/opt/fixture/mcp"}},
            "history": {"persistence": "save-all"}
        });
        let arguments = native_codex_arguments(
            configuration.as_object(),
            None,
            &[
                OsString::from("-c"),
                OsString::from("model_reasoning_effort=high"),
                OsString::from("--model"),
                OsString::from("gpt-explicit"),
            ],
        )
        .unwrap();
        assert_eq!(
            arguments.arguments(),
            [
                "-c",
                "model=\"gpt-test\"",
                "-c",
                "model_reasoning_effort=\"max\"",
                "-c",
                "model_reasoning_summary=\"concise\"",
                "-c",
                "service_tier=\"fast\"",
                "-c",
                "features={\"multi_agent\"=true}",
                "-c",
                "model_reasoning_effort=high",
                "--model",
                "gpt-explicit",
            ]
        );
    }

    #[test]
    fn disabled_statusline_clears_the_native_cli_footer() {
        let arguments = native_codex_arguments(
            None,
            Some(StatuslineConfiguration {
                enabled: false,
                items: None,
            }),
            &[],
        )
        .unwrap();
        assert_eq!(arguments.arguments(), ["-c", "tui.status_line=[]"]);
    }

    #[test]
    fn omitted_items_leave_the_upstream_default_untouched() {
        let arguments = native_codex_arguments(
            None,
            Some(StatuslineConfiguration {
                enabled: true,
                items: None,
            }),
            &[OsString::from("prompt")],
        )
        .unwrap();
        assert_eq!(arguments.arguments(), ["prompt"]);
    }
}
