use std::{
    ffi::OsString,
    io::{Read as _, Write as _},
    path::PathBuf,
    time::Duration,
};

use clap::{ArgGroup, Args, Subcommand};
use spacesuit_core::{
    codex::{
        HeadlessEventCollector, HeadlessInput, HeadlessInvocation, HeadlessOutputLimits,
        HeadlessOutputMode, HeadlessTermination, MAX_HEADLESS_PROMPT_BYTES,
        PreparedHeadlessInvocation,
    },
    host_control::{HostControlError, Id},
    operations::EnvironmentSetGuard,
    process::{
        CancellationToken, NativeProcessTermination, SupervisedTermination, SupervisionLimits,
        supervise_child,
    },
};
use spacesuit_provider_docker::{
    CapturedExecResult, CodexRuntimeIdentity, DockerFoundationProvider, DockerResourceSet,
};

use crate::commands::{
    foundation::{
        ProjectOverrideArguments, SessionArguments, ensure_network_controller, prepare_project,
    },
    radio, runtime,
};

const DEFAULT_TIMEOUT_SECONDS: u64 = 30 * 60;
const DEFAULT_BUFFER_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETAINED_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETENTION_SECONDS: u64 = 60 * 60;
const DEFAULT_STALL_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
enum OutputFormat {
    #[default]
    Json,
    Jsonl,
}

impl From<OutputFormat> for HeadlessOutputMode {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Json => Self::Json,
            OutputFormat::Jsonl => Self::Jsonl,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
#[command(group(
    ArgGroup::new("prompt-source")
        .multiple(false)
        .args(["prompt", "prompt_file", "stdin"])
))]
pub struct CodexCommand {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(
        long = "project",
        value_name = "PATH",
        value_parser = super::native_path::parse
    )]
    project_root: Option<PathBuf>,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,

    #[command(subcommand)]
    action: Option<CodexAction>,

    /// Supply the official headless prompt as one positional Codex argument.
    #[arg(long)]
    prompt: Option<String>,

    /// Read the prompt from this host file and send it through `codex exec -`.
    #[arg(long, value_name = "FILE", value_parser = super::native_path::parse)]
    prompt_file: Option<PathBuf>,

    /// Read the prompt from Spacesuit stdin and send it through `codex exec -`.
    #[arg(long)]
    stdin: bool,

    /// Select one JSON array or an ordered JSONL stream.
    #[arg(long, value_enum, default_value_t = OutputFormat::Jsonl)]
    format: OutputFormat,

    #[arg(long, default_value_t = DEFAULT_TIMEOUT_SECONDS)]
    timeout_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_BUFFER_BYTES)]
    maximum_buffered_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETAINED_BYTES)]
    maximum_retained_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETENTION_SECONDS)]
    retention_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_STALL_SECONDS)]
    consumer_stall_timeout_seconds: u64,

    /// Unrelated official `codex exec` options, preserved as literal argv.
    #[arg(last = true, allow_hyphen_values = true)]
    codex_options: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum CodexAction {
    /// Update the quiescent environment to the latest verified official Codex release.
    Update,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexRequest {
    pub invocation: PreparedHeadlessInvocation,
    pub format: HeadlessOutputMode,
    pub timeout_seconds: u64,
    pub limits: HeadlessOutputLimits,
}

impl CodexCommand {
    pub fn normalize(
        self,
        stdin: Option<Vec<u8>>,
    ) -> Result<CodexRequest, crate::commands::CommandError> {
        let input = match (self.prompt, self.prompt_file, self.stdin) {
            (Some(prompt), None, false) => HeadlessInput::argument(prompt)?,
            (None, Some(path), false) => HeadlessInput::prompt_file(path)?,
            (None, None, true) => HeadlessInput::stdin(stdin.ok_or_else(|| {
                HostControlError::invalid("headless stdin was selected but no bytes were supplied")
            })?)?,
            _ => {
                return Err(
                    HostControlError::invalid("exactly one prompt source is required").into(),
                );
            }
        };
        let limits = HeadlessOutputLimits::new(
            self.maximum_buffered_bytes,
            self.maximum_retained_bytes,
            self.retention_seconds,
            self.consumer_stall_timeout_seconds,
        )?;
        limits.supervision(self.timeout_seconds)?;
        Ok(CodexRequest {
            invocation: HeadlessInvocation::new(input, self.codex_options).prepare()?,
            format: self.format.into(),
            timeout_seconds: self.timeout_seconds,
            limits,
        })
    }

    pub fn run(self) -> Result<(), crate::commands::CommandError> {
        let project_root = super::foundation::resolve_project_root(self.project_root.as_deref())?;
        let overrides = self.overrides.resolve(&project_root);
        let environment_instance = self.session.selected();
        if let Some(action) = self.action {
            return match action {
                CodexAction::Update => {
                    let mut active =
                        activate_project(&project_root, &overrides, &environment_instance)?;
                    let result = {
                        let _environment_set = active.lock_unchanged_environment()?;
                        active.update_codex_runtime_explicit()?
                    };
                    serde_json::to_writer(std::io::stdout().lock(), &result).map_err(|_| {
                        HostControlError::invalid("Codex update result could not be rendered")
                    })?;
                    std::io::stdout().lock().write_all(b"\n").map_err(|_| {
                        HostControlError::invalid("Codex update result could not be written")
                    })?;
                    Ok(())
                }
            };
        }
        let stdin = if self.stdin {
            let limit = u64::try_from(MAX_HEADLESS_PROMPT_BYTES)
                .expect("headless prompt limit fits u64")
                + 1;
            let mut bytes = Vec::new();
            std::io::stdin()
                .take(limit)
                .read_to_end(&mut bytes)
                .map_err(|_| HostControlError::invalid("headless stdin could not be read"))?;
            Some(bytes)
        } else {
            None
        };
        let request = self.normalize(stdin)?;
        let mut active = activate_project(&project_root, &overrides, &environment_instance)?;
        let runtime = {
            let _environment_set = active.lock_unchanged_environment()?;
            active.activate_codex_runtime()?
        };
        let started_at = jiff::Timestamp::now().to_string();
        let run_digest = spacesuit_core::configuration::Digest::of_json(&serde_json::json!({
            "environment": active.resources().environment_id,
            "startedAt": &started_at,
            "arguments": request.invocation.arguments(),
        }))?;
        let run_id = Id::new(format!("run-{}", &run_digest.as_str()[7..31]))?;
        let resources = active.resources().clone();
        let child = active
            .provider_mut()
            .spawn_headless_codex(&resources, &runtime, request.invocation.arguments())
            .map_err(runtime::provider_failure)?;
        let outcome = supervise_child(
            child,
            request.invocation.stdin().map(<[u8]>::to_vec),
            request.limits.supervision(request.timeout_seconds)?,
            CancellationToken::default(),
        )?;
        let completed_at = jiff::Timestamp::now().to_string();
        let termination = HeadlessTermination::from_outcome(
            &outcome,
            Some(completed_at.clone()),
            request.timeout_seconds,
        )?;
        let mut collector = HeadlessEventCollector::new(run_id);
        for line in outcome
            .stdout
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            collector.push_upstream_line(&completed_at, line)?;
        }
        collector.finish(&completed_at, &termination)?;
        std::io::stdout()
            .lock()
            .write_all(&collector.render(request.format)?)
            .map_err(|_| HostControlError::invalid("headless result could not be written"))?;

        match outcome.termination {
            SupervisedTermination::Natural
                if matches!(
                    outcome.process,
                    NativeProcessTermination::Exit { exit_code: 0 }
                ) =>
            {
                Ok(())
            }
            SupervisedTermination::Natural => Err(HostControlError::process_exit().into()),
            SupervisedTermination::Cancelled => Err(HostControlError::process_cancelled().into()),
            SupervisedTermination::TimedOut => Err(HostControlError::process_timed_out().into()),
            SupervisedTermination::Backpressure(_) => {
                Err(HostControlError::process_backpressure().into())
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct ExecCommand {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(
        long = "project",
        value_name = "PATH",
        value_parser = super::native_path::parse
    )]
    project_root: Option<PathBuf>,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,

    /// Select one terminal JSON value or one terminal JSONL record.
    #[arg(long, value_enum, default_value_t = OutputFormat::Json)]
    format: OutputFormat,

    #[arg(long, default_value_t = DEFAULT_TIMEOUT_SECONDS)]
    timeout_seconds: u64,

    #[arg(long, default_value_t = DEFAULT_BUFFER_BYTES)]
    maximum_buffered_bytes: u64,

    #[arg(long, default_value_t = DEFAULT_RETAINED_BYTES)]
    maximum_retained_bytes: u64,

    /// Executable and literal arguments. No shell is implied.
    #[arg(last = true, allow_hyphen_values = true, required = true)]
    argv: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecRequest {
    pub argv: Vec<String>,
    pub format: HeadlessOutputMode,
    pub timeout_seconds: u64,
    pub maximum_buffered_bytes: u64,
    pub maximum_retained_bytes: u64,
}

impl ExecCommand {
    pub fn normalize(self) -> Result<ExecRequest, HostControlError> {
        if self.timeout_seconds == 0
            || self.maximum_buffered_bytes == 0
            || self.maximum_retained_bytes == 0
        {
            return Err(HostControlError::invalid(
                "exec supervision limits must be positive",
            ));
        }
        let argv = self
            .argv
            .into_iter()
            .map(|value| {
                value.into_string().map_err(|_| {
                    HostControlError::invalid("environment argv must be valid Unicode")
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if argv.is_empty()
            || argv.len() > 256
            || argv
                .iter()
                .any(|argument| argument.len() > 32 * 1024 || argument.contains('\0'))
        {
            return Err(HostControlError::invalid(
                "environment argv is outside its bounded contract",
            ));
        }
        Ok(ExecRequest {
            argv,
            format: self.format.into(),
            timeout_seconds: self.timeout_seconds,
            maximum_buffered_bytes: self.maximum_buffered_bytes,
            maximum_retained_bytes: self.maximum_retained_bytes,
        })
    }

    pub fn run(self) -> Result<(), crate::commands::CommandError> {
        let project_root = super::foundation::resolve_project_root(self.project_root.as_deref())?;
        let overrides = self.overrides.resolve(&project_root);
        let environment_instance = self.session.selected();
        let request = self.normalize()?;
        let mut active = activate_project(&project_root, &overrides, &environment_instance)?;
        let resources = active.resources().clone();
        let child = active
            .provider_mut()
            .spawn_tty_free_exec(&resources, &request.argv)
            .map_err(runtime::provider_failure)?;
        let outcome = supervise_child(
            child,
            None,
            SupervisionLimits::new(
                request.maximum_buffered_bytes,
                request.maximum_retained_bytes,
                Duration::from_secs(request.timeout_seconds),
            )?,
            CancellationToken::default(),
        )?;
        let exit_code = match &outcome.process {
            NativeProcessTermination::Exit { exit_code } => i32::try_from(*exit_code).ok(),
            NativeProcessTermination::Signal { .. } => None,
        };
        let result = CapturedExecResult {
            exit_code,
            stdout_digest: spacesuit_core::configuration::Digest::of_bytes(&outcome.stdout),
            stderr_digest: spacesuit_core::configuration::Digest::of_bytes(&outcome.stderr),
            stdout: outcome.stdout,
            stderr: outcome.stderr,
        };
        serde_json::to_writer(std::io::stdout().lock(), &result)
            .map_err(|_| HostControlError::invalid("exec result could not be rendered"))?;
        std::io::stdout()
            .lock()
            .write_all(b"\n")
            .map_err(|_| HostControlError::invalid("exec result could not be written"))?;

        match outcome.termination {
            SupervisedTermination::Natural if exit_code == Some(0) => Ok(()),
            SupervisedTermination::Natural => Err(HostControlError::process_exit().into()),
            SupervisedTermination::Cancelled => Err(HostControlError::process_cancelled().into()),
            SupervisedTermination::TimedOut => Err(HostControlError::process_timed_out().into()),
            SupervisedTermination::Backpressure(_) => {
                Err(HostControlError::process_backpressure().into())
            }
        }
    }
}

fn activate_project(
    project_root: &std::path::Path,
    overrides: &spacesuit_core::configuration::ProjectConfigurationOverrides,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<ActivatedProject, crate::commands::CommandError> {
    let prepared = prepare_project(project_root, overrides)?;
    if let Some((provider, connection)) =
        super::foundation::prepare_managed_execution(&prepared, environment_instance)?
    {
        return Ok(ActivatedProject::Managed(Box::new(ControlledProject {
            provider,
            resources: connection.resources,
            runtime: connection.runtime,
        })));
    }
    if prepared.configuration.network_control_enabled() {
        let controller =
            ensure_network_controller(&prepared, overrides, environment_instance, false)?;
        let provider = controller.provider()?;
        return Ok(ActivatedProject::Controlled(Box::new(ControlledProject {
            provider,
            resources: controller.resources().clone(),
            runtime: controller.runtime().clone(),
        })));
    }
    let private_control_ingress =
        radio::private_control_ingress_for_activation(prepared.configuration.radio_enabled())?;
    runtime::activate_persistent_for_project_instance_with_configuration(
        &prepared.canonical_root,
        prepared.configuration,
        environment_instance,
        false,
        private_control_ingress,
    )
    .map(|active| ActivatedProject::Direct(Box::new(active)))
}

enum ActivatedProject {
    Direct(Box<runtime::ActiveDockerEnvironment>),
    Controlled(Box<ControlledProject>),
    Managed(Box<ControlledProject>),
}

struct ControlledProject {
    provider: DockerFoundationProvider,
    resources: DockerResourceSet,
    runtime: CodexRuntimeIdentity,
}

impl ActivatedProject {
    fn lock_unchanged_environment(
        &self,
    ) -> Result<Option<EnvironmentSetGuard>, crate::commands::CommandError> {
        match self {
            Self::Direct(active) => active.lock_unchanged_environment().map(Some),
            Self::Controlled(_) | Self::Managed(_) => Ok(None),
        }
    }

    fn resources(&self) -> &DockerResourceSet {
        match self {
            Self::Direct(active) => &active.resources,
            Self::Controlled(controlled) | Self::Managed(controlled) => &controlled.resources,
        }
    }

    fn provider_mut(&mut self) -> &mut DockerFoundationProvider {
        match self {
            Self::Direct(active) => &mut active.provider,
            Self::Controlled(controlled) | Self::Managed(controlled) => &mut controlled.provider,
        }
    }

    fn activate_codex_runtime(
        &mut self,
    ) -> Result<CodexRuntimeIdentity, crate::commands::CommandError> {
        match self {
            Self::Direct(active) => active.activate_codex_runtime(),
            Self::Controlled(controlled) | Self::Managed(controlled) => {
                Ok(controlled.runtime.clone())
            }
        }
    }

    fn update_codex_runtime_explicit(
        &mut self,
    ) -> Result<runtime::CodexUpdateResult, crate::commands::CommandError> {
        match self {
            Self::Direct(active) => active.update_codex_runtime_explicit(),
            Self::Controlled(_) => Err(HostControlError::invalid(
                "stop the strong-network environment before updating its Codex runtime",
            )
            .into()),
            Self::Managed(_) => Err(HostControlError::invalid(
                "Codex update for a Controller-owned environment is not yet implemented",
            )
            .into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, path::Path};

    use clap::Parser;

    use super::{CodexCommand, ExecCommand};
    use crate::commands::{Cli, Command};

    fn codex(arguments: &[&str]) -> CodexCommand {
        match Cli::try_parse_from(arguments).unwrap().command.unwrap() {
            Command::Codex(command) => command,
            _ => panic!("expected codex command"),
        }
    }

    fn exec(arguments: &[&str]) -> ExecCommand {
        match Cli::try_parse_from(arguments).unwrap().command.unwrap() {
            Command::Exec(command) => command,
            _ => panic!("expected exec command"),
        }
    }

    #[test]
    fn exactly_one_headless_input_source_is_required() {
        assert!(codex(&["spacesuit", "codex"]).normalize(None).is_err());
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "codex",
                "--prompt",
                "one",
                "--prompt-file",
                "two"
            ])
            .is_err()
        );
    }

    #[test]
    fn codex_update_is_a_first_class_subcommand() {
        let command = codex(&["spacesuit", "codex", "update"]);
        assert!(matches!(command.action, Some(super::CodexAction::Update)));
    }

    #[test]
    fn official_options_after_separator_remain_literal_and_ordered() {
        let request = codex(&[
            "spacesuit",
            "codex",
            "--prompt",
            "DONE",
            "--",
            "--model",
            "gpt-5",
            "value && literal",
        ])
        .normalize(None)
        .unwrap();
        assert!(
            request
                .invocation
                .arguments()
                .windows(2)
                .any(|pair| pair == ["--model", "gpt-5"])
        );
        assert!(
            request
                .invocation
                .arguments()
                .contains(&"value && literal".to_owned())
        );
    }

    #[test]
    fn project_overrides_are_available_to_headless_and_exec_commands() {
        let codex = codex(&[
            "spacesuit",
            "codex",
            "--branch",
            "feature/work",
            "--prompt",
            "DONE",
        ]);
        assert_eq!(
            codex
                .overrides
                .resolve(codex.project_root.as_deref().unwrap_or(Path::new(".")))
                .repository_ref
                .as_deref(),
            Some("branch:feature/work")
        );

        let exec = exec(&["spacesuit", "exec", "--branch", "feature/work", "--", "pwd"]);
        assert_eq!(
            exec.overrides
                .resolve(exec.project_root.as_deref().unwrap_or(Path::new(".")))
                .repository_ref
                .as_deref(),
            Some("branch:feature/work")
        );
    }

    #[test]
    fn container_launching_commands_share_the_project_path_flag() {
        let codex = codex(&[
            "spacesuit",
            "codex",
            "--project",
            r"D:\projects\example",
            "--prompt",
            "DONE",
        ]);
        assert_eq!(
            codex.project_root.as_deref(),
            Some(Path::new(r"D:\projects\example"))
        );

        let exec = exec(&[
            "spacesuit",
            "exec",
            "--project",
            r"D:\projects\example",
            "--",
            "pwd",
        ]);
        assert_eq!(
            exec.project_root.as_deref(),
            Some(Path::new(r"D:\projects\example"))
        );
    }

    #[test]
    fn headless_and_exec_select_named_sessions() {
        let codex = codex(&[
            "spacesuit",
            "codex",
            "--session",
            "review-a",
            "--prompt",
            "DONE",
        ]);
        assert_eq!(codex.session.selected().as_str(), "review-a");

        let exec = exec(&["spacesuit", "exec", "--session", "review-b", "--", "pwd"]);
        assert_eq!(exec.session.selected().as_str(), "review-b");
    }

    #[test]
    fn named_session_exec_activation_preserves_radio_private_control_ingress() {
        let command = exec(&[
            "spacesuit",
            "exec",
            "--session",
            "review-radio",
            "--",
            "pwd",
        ]);
        let ensured = Cell::new(false);
        let ingress = crate::commands::radio::private_control_ingress_with(true, || {
            ensured.set(true);
            Ok(())
        })
        .unwrap()
        .expect("Radio activation has a private control route");

        assert_eq!(command.session.selected().as_str(), "review-radio");
        assert!(ensured.get());
        assert_eq!(
            ingress,
            spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh().unwrap()
        );
    }

    #[test]
    fn stdin_is_explicit_and_never_read_during_parsing() {
        let request = codex(&["spacesuit", "codex", "--stdin"])
            .normalize(Some(b"from stdin".to_vec()))
            .unwrap();
        assert_eq!(request.invocation.stdin(), Some(&b"from stdin"[..]));
    }

    #[test]
    fn exec_is_one_literal_nonempty_argv() {
        let request = exec(&[
            "spacesuit",
            "exec",
            "--",
            "printf",
            "%s",
            "value && literal",
        ])
        .normalize()
        .unwrap();
        assert_eq!(request.argv, ["printf", "%s", "value && literal"]);
        assert!(Cli::try_parse_from(["spacesuit", "exec"]).is_err());
    }

    #[test]
    fn zero_limits_fail_before_provider_access() {
        assert!(
            exec(&["spacesuit", "exec", "--timeout-seconds", "0", "--", "true"])
                .normalize()
                .is_err()
        );
    }
}
