use std::{
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    codex::{ArgumentPassthrough, protect_remote_arguments},
    configuration::StatuslineConfiguration,
    host_control::HostControlError,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
};
use spacesuit_runtime::{RemoteTunnel, run_native_remote_client};

use zeroize::{Zeroize, Zeroizing};

use crate::commands::CommandError;

use super::controller::ControllerHandle;

/// A host-client observation, never an environment lifecycle record.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct NativeClientObservation {
    binding: spacesuit_core::configuration::Digest,
    executable_digest: spacesuit_core::configuration::Digest,
    compatibility: spacesuit_core::operations::CodexCompatibility,
}

fn connection_binding<R: spacesuit_core::backend::RuntimeResources>(
    connection: &spacesuit_runtime::LaunchedEnvironment<R>,
) -> Result<spacesuit_core::configuration::Digest, CommandError> {
    Ok(spacesuit_core::configuration::Digest::of_json(
        &serde_json::json!({
            "project": connection.resources.project_id(),
            "environment": connection.resources.environment_id(),
            "generation": connection.environment_generation,
            "target": connection.resources.target_fingerprint(),
            "compute": connection.resources.primary_ownership(),
            "runtime": connection.runtime,
        }),
    )?)
}

fn executable_digest(path: &Path) -> Result<spacesuit_core::configuration::Digest, CommandError> {
    use sha2::{Digest as _, Sha256};
    use std::io::Read;
    let failure = || HostControlError::invalid("native Codex executable identity is unavailable");
    let mut file = std::fs::File::open(path).map_err(|_| failure())?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let length = file.read(&mut buffer).map_err(|_| failure())?;
        if length == 0 {
            break;
        }
        hash.update(&buffer[..length]);
    }
    let hex = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("sha256:{hex}")
        .try_into()
        .map_err(|_| failure().into())
}

pub(crate) fn observe_native_compatibility<C: spacesuit_runtime::ControllerAdministration>(
    system: &C,
    state: &mut spacesuit_core::operations::EnvironmentStateRecord,
) -> Result<(), CommandError> {
    use spacesuit_core::backend::RuntimeResources;
    use spacesuit_core::operations::LifecycleState;
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    if state.lifecycle != LifecycleState::Ready || state.backend.is_none() || state.image.is_none()
    {
        return Ok(());
    }
    let ControllerAdminResponse::EnvironmentConnection { connection } =
        system.controller_admin(&ControllerAdminRequest::EnvironmentConnection {
            project_id: state.project_id.clone(),
            environment_id: state.environment_id.clone(),
        })?
    else {
        return Err(HostControlError::provider_contract_mismatch().into());
    };
    if connection.resources.project_id() != &state.project_id
        || connection.resources.environment_id() != &state.environment_id
        || state.backend.as_ref().is_none_or(|backend| {
            &backend.target_fingerprint != connection.resources.target_fingerprint()
        })
        || !state.resources.iter().any(|resource| {
            &resource.recorded_ownership == connection.resources.primary_ownership()
                && resource.observed_ownership.as_ref()
                    == Some(connection.resources.primary_ownership())
                && resource.activity == spacesuit_core::operations::ResourceActivity::Active
        })
    {
        return Ok(());
    }
    let Some(observed) = super::desktop_ssh::native_client_observation(&connection.resources)?
    else {
        return Ok(());
    };
    let Ok(installed) = discover_native_codex() else {
        return Ok(());
    };
    let Ok(digest) = executable_digest(&installed.path) else {
        return Ok(());
    };
    if observed.matches(
        &connection_binding(&connection)?,
        &digest,
        &installed.release,
    ) && observed.compatibility.environment_runtime_version == connection.runtime.release
        && observed.compatibility.environment_runtime_digest == connection.runtime.runtime_digest
    {
        state.codex = Some(observed.compatibility);
        state.validate()?;
    }
    Ok(())
}

impl NativeClientObservation {
    fn matches(
        &self,
        binding: &spacesuit_core::configuration::Digest,
        executable: &spacesuit_core::configuration::Digest,
        release: &str,
    ) -> bool {
        self.binding == *binding
            && self.executable_digest == *executable
            && self.compatibility.native_client_version == release
            && self.compatibility.verdict
                == spacesuit_core::operations::CompatibilityVerdict::Compatible
    }
}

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
    pub(super) fn apply_registered_configuration<R: spacesuit_core::backend::RuntimeResources>(
        &mut self,
        connection: &spacesuit_runtime::LaunchedEnvironment<R>,
        user_arguments: &[OsString],
    ) -> Result<(), CommandError> {
        let configuration = connection
            .native_client_configuration
            .as_ref()
            .ok_or_else(|| {
                HostControlError::invalid(
                    "applied project settings are unavailable for native Codex",
                )
            })?;
        self.arguments = native_codex_arguments(Some(configuration), None, user_arguments)?;
        Ok(())
    }

    pub(super) fn observation<R: spacesuit_core::backend::RuntimeResources>(
        &self,
        connection: &spacesuit_runtime::LaunchedEnvironment<R>,
    ) -> Result<NativeClientObservation, CommandError> {
        use spacesuit_core::operations::{
            CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        };
        let binding = connection_binding(connection)?;
        let executable_digest = executable_digest(&self.installed.path)?;
        let evidence = spacesuit_core::configuration::Digest::of_json(&serde_json::json!({
            "binding": binding, "executable": executable_digest,
            "nativeRelease": self.installed.release,
        }))?;
        Ok(NativeClientObservation {
            binding,
            executable_digest,
            compatibility: CodexCompatibility {
                native_client_version: self.installed.release.clone(),
                environment_runtime_version: connection.runtime.release.clone(),
                environment_runtime_digest: connection.runtime.runtime_digest.clone(),
                evidence: ContractRecordReference::new(
                    "IFC-CODEX-SESSION-001",
                    "5.0.0",
                    "native-client-attachment",
                    connection.process.app_server_instance_id.as_str(),
                    evidence,
                )?,
                verdict: CompatibilityVerdict::Compatible,
            },
        })
    }

    pub(super) fn unchanged(
        &self,
        observation: &NativeClientObservation,
    ) -> Result<bool, CommandError> {
        Ok(executable_digest(&self.installed.path)? == observation.executable_digest)
    }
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

    /// Attach through existing provider transport using returned connection facts.
    /// Client attachment does not own or persist the environment lifecycle.
    pub(crate) fn run_with_environment<P: spacesuit_core::backend::RuntimeProvider + 'static>(
        &self,
        provider: P,
        resources: P::ResourceSet,
        process: spacesuit_core::codex::AppServerProcess,
        host_workspace: PathBuf,
    ) -> Result<bool, CommandError> {
        let arguments = self.remote_arguments(&host_workspace)?;
        let tunnel = RemoteTunnel::start(provider, resources, process, host_workspace)?;
        let exit = tunnel.run_native_client(&self.installed.path, &arguments)?;
        if exit.exit_code == Some(0) {
            Ok(tunnel.native_attachment_observed())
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
        // New Remote threads derive permissions from the native config. Saved
        // Remote tasks own theirs and can reject even matching launch overrides.
        let permission_fields = [
            "approval_policy",
            "approvals_reviewer",
            "sandbox_mode",
            "sandbox_workspace_write",
            "default_permissions",
            "permissions",
        ];
        let saved_thread = selects_saved_native_thread(user_arguments);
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
        ]
        .into_iter()
        .chain(permission_fields.into_iter().filter(|_| !saved_thread))
        {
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

fn selects_saved_native_thread(arguments: &[OsString]) -> bool {
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next().and_then(|argument| argument.to_str()) {
        match argument {
            "resume" | "fork" => return true,
            "--" => return false,
            // These native global options consume a value before the command.
            // Leave every argument untouched, including attached/equal forms.
            "-c" | "--config" | "-m" | "--model" | "-p" | "--profile" | "-i" | "--image"
            | "--enable" | "--disable" | "--local-provider" => {
                arguments.next();
            }
            value if value.starts_with('-') => {}
            _ => return false,
        }
    }
    false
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
    #[test]
    fn native_observation_requires_the_same_environment_and_executable() {
        use spacesuit_core::{
            configuration::Digest,
            operations::{CodexCompatibility, CompatibilityVerdict, ContractRecordReference},
        };
        let binding = Digest::of_text("environment-generation-compute-runtime");
        let executable_digest = Digest::of_text("native executable bytes");
        let mut observation = super::NativeClientObservation {
            binding: binding.clone(),
            executable_digest: executable_digest.clone(),
            compatibility: CodexCompatibility {
                native_client_version: "1.2.3".into(),
                environment_runtime_version: "2.3.4".into(),
                environment_runtime_digest: Digest::of_text("runtime"),
                evidence: ContractRecordReference::new(
                    "IFC-CODEX-SESSION-001",
                    "5.0.0",
                    "native-client-attachment",
                    "server-a",
                    Digest::of_text("evidence"),
                )
                .unwrap(),
                verdict: CompatibilityVerdict::Compatible,
            },
        };
        assert!(observation.matches(&binding, &executable_digest, "1.2.3"));
        assert!(!observation.matches(
            &Digest::of_text("replacement environment"),
            &executable_digest,
            "1.2.3"
        ));
        assert!(!observation.matches(
            &binding,
            &Digest::of_text("replaced binary with same version"),
            "1.2.3"
        ));
        assert!(!observation.matches(&binding, &executable_digest, "1.2.4"));
        observation.compatibility.verdict = CompatibilityVerdict::Unverified;
        assert!(!observation.matches(&binding, &executable_digest, "1.2.3"));
    }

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

    /// FR-CODEX-001-PAIR / TC-CON-CODEX-001: the project selects the policy.
    #[test]
    fn project_permission_values_reach_the_native_invocation_without_mode_substitution() {
        for (policy, mode) in [
            ("on-request", "read-only"),
            ("never", "workspace-write"),
            ("on-request", "danger-full-access"),
        ] {
            let configuration = serde_json::json!({
                "approval_policy": policy, "sandbox_mode": mode,
                "sandbox_workspace_write": {"network_access": false, "writable_roots": ["/workspace/output"]}
            });
            let arguments = native_codex_arguments(configuration.as_object(), None, &[]).unwrap();
            assert_eq!(
                arguments.arguments(),
                [
                    "-c",
                    &format!("approval_policy=\"{policy}\""),
                    "-c",
                    &format!("sandbox_mode=\"{mode}\""),
                    "-c",
                    "sandbox_workspace_write={\"network_access\"=false,\"writable_roots\"=[\"/workspace/output\"]}"
                ]
            );
        }
        for configuration in [None, Some(serde_json::Map::new()).as_ref()] {
            assert!(
                native_codex_arguments(configuration, None, &[])
                    .unwrap()
                    .arguments()
                    .is_empty()
            );
        }
    }

    /// Structured approval and named-profile values remain upstream-owned.
    #[test]
    fn project_permission_profiles_preserve_nested_values() {
        let configuration = serde_json::json!({
            "approval_policy": {"granular": {"mcp_elicitations": false, "rules": false, "sandbox_approval": true}},
            "approvals_reviewer": "user",
            "default_permissions": "project-reader",
            "permissions": {"project-reader": {"filesystem": {"/workspace": "read"}, "network": {"enabled": false}}}
        });
        let arguments = native_codex_arguments(configuration.as_object(), None, &[]).unwrap();
        assert_eq!(
            arguments.arguments(),
            [
                "-c",
                "approval_policy={\"granular\"={\"mcp_elicitations\"=false,\"rules\"=false,\"sandbox_approval\"=true}}",
                "-c",
                "approvals_reviewer=\"user\"",
                "-c",
                "default_permissions=\"project-reader\"",
                "-c",
                "permissions={\"project-reader\"={\"filesystem\"={\"/workspace\"=\"read\"},\"network\"={\"enabled\"=false}}}"
            ]
        );
    }

    #[test]
    fn explicit_native_config_overrides_follow_project_permission_defaults() {
        let configuration =
            serde_json::json!({"approval_policy": "never", "sandbox_mode": "workspace-write"});
        let overrides = [
            "-c",
            "approval_policy=\"on-request\"",
            "-c",
            "sandbox_mode=\"read-only\"",
        ]
        .map(OsString::from);
        let arguments =
            native_codex_arguments(configuration.as_object(), None, &overrides).unwrap();
        assert_eq!(
            arguments.arguments(),
            [
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "sandbox_mode=\"workspace-write\"",
                "-c",
                "approval_policy=\"on-request\"",
                "-c",
                "sandbox_mode=\"read-only\""
            ]
        );
    }

    /// Saved Remote tasks reject launch permission overrides, even matching ones.
    #[test]
    fn saved_native_threads_keep_upstream_permission_authority() {
        let configuration = serde_json::json!({
            "model": "gpt-test", "approval_policy": "never", "approvals_reviewer": "user",
            "sandbox_mode": "workspace-write", "sandbox_workspace_write": {"network_access": false},
            "default_permissions": "project-reader", "permissions": {}
        });
        for command in ["resume", "fork"] {
            for prefix in [
                vec![],
                vec!["--no-alt-screen"],
                vec!["--model", "gpt-test"],
                vec!["--config", "model_verbosity=low"],
            ] {
                let mut input = prefix;
                input.extend([command, "saved-thread", "prompt"]);
                let input = input.into_iter().map(OsString::from).collect::<Vec<_>>();
                let output =
                    native_codex_arguments(configuration.as_object(), None, &input).unwrap();
                let mut expected = vec!["-c".to_owned(), "model=\"gpt-test\"".to_owned()];
                expected.extend(input.iter().map(|s| s.to_str().unwrap().to_owned()));
                assert_eq!(output.arguments(), expected);
            }
        }
        for input in [
            vec!["--", "resume"],
            vec!["--model", "fork", "new prompt"],
            vec!["Please resume the work"],
            vec!["--model=resume", "new prompt"],
        ] {
            let input = input.into_iter().map(OsString::from).collect::<Vec<_>>();
            let output = native_codex_arguments(configuration.as_object(), None, &input).unwrap();
            assert!(
                output
                    .arguments()
                    .iter()
                    .any(|s| s == "sandbox_mode=\"workspace-write\"")
            );
        }
        let explicit =
            ["resume", "saved-thread", "-c", "sandbox_mode=\"read-only\""].map(OsString::from);
        let output = native_codex_arguments(configuration.as_object(), None, &explicit).unwrap();
        assert_eq!(
            &output.arguments()[2..],
            ["resume", "saved-thread", "-c", "sandbox_mode=\"read-only\""]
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
