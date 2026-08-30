use std::{env, ffi::OsString, path::PathBuf};

use clap::Args;
use spacesuit_core::{
    codex::{ArgumentPassthrough, protect_remote_arguments},
    configuration::{ProjectConfigurationOverrides, StatuslineConfiguration},
    host_control::HostControlError,
    process::NativeCommand,
};
use spacesuit_provider_docker::{RemoteTunnel, run_native_remote_client};

use crate::commands::CommandError;

use super::{
    EnvironmentInstanceArguments, ProjectOverrideArguments, activate_prepared_project, controller,
    prepare_project,
};

struct InstalledNativeCodex {
    path: PathBuf,
    release: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct ConnectCommand {
    /// Root of the initialized project to connect to.
    #[arg(
        long,
        default_value = ".",
        value_parser = super::super::native_path::parse
    )]
    project_root: PathBuf,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    environment: EnvironmentInstanceArguments,

    /// Arguments passed unchanged to the official native Codex client.
    #[arg(last = true, allow_hyphen_values = true)]
    codex_arguments: Vec<OsString>,
}

impl Default for ConnectCommand {
    fn default() -> Self {
        Self {
            project_root: PathBuf::from("."),
            overrides: ProjectOverrideArguments::default(),
            environment: EnvironmentInstanceArguments::default(),
            codex_arguments: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ConnectRequest {
    pub project_root: PathBuf,
    pub overrides: ProjectConfigurationOverrides,
    pub codex_arguments: Vec<OsString>,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
}

impl ConnectCommand {
    #[must_use]
    pub fn normalize(self) -> ConnectRequest {
        let overrides = self.overrides.resolve(&self.project_root);
        ConnectRequest {
            project_root: self.project_root,
            overrides,
            codex_arguments: self.codex_arguments,
            environment_instance: self.environment.selected().clone(),
        }
    }

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let native = discover_native_codex()?;
        let prepared = prepare_project(&request.project_root, &request.overrides)?;
        let arguments = native_codex_arguments(
            prepared.configuration.codex_statusline(),
            &request.codex_arguments,
        )?;
        if prepared.configuration.network_control_enabled() {
            let controller = controller::ensure(
                &prepared,
                &request.overrides,
                &request.environment_instance,
                false,
            )?;
            let exit = run_native_remote_client(
                &native.path,
                controller.remote_endpoint(),
                controller.remote_token(),
                &arguments,
            )?;
            if exit.exit_code == Some(0) {
                controller.record_native_client(&native.release)?;
                return Ok(());
            }
            return Err(HostControlError::process_exit().into());
        }

        let host_workspace = prepared.canonical_root.clone();
        let mut launched =
            activate_prepared_project(prepared, &request.environment_instance, false)?;
        let tunnel = RemoteTunnel::start(
            launched.active.take_session_provider(),
            launched.active.resources.clone(),
            launched.process.clone(),
            host_workspace,
        )?;
        let exit = tunnel.run_native_client(&native.path, &arguments)?;
        if exit.exit_code == Some(0) {
            launched
                .active
                .record_native_client_compatibility(&native.release, &launched.runtime)?;
            Ok(())
        } else {
            Err(HostControlError::process_exit().into())
        }
    }
}

fn native_codex_arguments(
    statusline: Option<StatuslineConfiguration>,
    user_arguments: &[OsString],
) -> Result<ArgumentPassthrough, spacesuit_core::codex::CodexError> {
    let mut arguments = Vec::with_capacity(user_arguments.len() + 2);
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

fn discover_native_codex() -> Result<InstalledNativeCodex, CommandError> {
    let path = env::var_os("PATH")
        .ok_or_else(|| HostControlError::invalid("native PATH is unavailable"))?;
    let executable_names: &[&str] = if cfg!(target_os = "windows") {
        &["codex.exe", "codex"]
    } else {
        &["codex"]
    };
    for directory in env::split_paths(&path) {
        for name in executable_names {
            let candidate = directory.join(name);
            let Ok(candidate) = candidate.canonicalize() else {
                continue;
            };
            if !candidate.is_file() {
                continue;
            }
            let mut command = NativeCommand::new(candidate.as_os_str())?.arg("--version");
            for name in ["PATH", "PATHEXT", "SystemRoot", "HOME", "USERPROFILE"] {
                if let Some(value) = env::var_os(name) {
                    command = command.env(name, value);
                }
            }
            let Ok(outcome) = command.run() else {
                continue;
            };
            let Some(release) = native_codex_release(&outcome) else {
                continue;
            };
            return Ok(InstalledNativeCodex {
                path: candidate,
                release,
            });
        }
    }
    Err(HostControlError::invalid(
        "an executable official Codex CLI was not found on PATH; install or update the native Codex CLI before connecting",
    )
    .into())
}

fn native_codex_release(outcome: &spacesuit_core::process::NativeProcessOutcome) -> Option<String> {
    if outcome.exit_code != Some(0) || outcome.stdout_truncated || outcome.stderr_truncated {
        return None;
    }
    let release = std::str::from_utf8(&outcome.stdout)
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

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use spacesuit_core::configuration::StatuslineConfiguration;

    use super::native_codex_arguments;

    #[test]
    fn configured_statusline_precedes_user_arguments() {
        let arguments = native_codex_arguments(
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

    #[test]
    fn disabled_statusline_clears_the_native_cli_footer() {
        let arguments = native_codex_arguments(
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
