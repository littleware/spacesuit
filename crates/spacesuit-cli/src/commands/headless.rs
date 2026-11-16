use std::{
    ffi::OsString,
    io::{Read as _, Write as _},
    path::PathBuf,
    time::Duration,
};

use clap::{ArgGroup, Args, Subcommand};
use spacesuit_core::{
    backend::RuntimeResources,
    codex::{
        HeadlessEventCollector, HeadlessInput, HeadlessInvocation, HeadlessOutputLimits,
        HeadlessOutputMode, HeadlessTermination, MAX_HEADLESS_PROMPT_BYTES,
        PreparedHeadlessInvocation,
    },
    host_control::{HostControlError, Id, MachineEnvelope, OperationOutcome},
    process::{
        CancellationToken, NativeProcessTermination, SupervisedProcessOutcome,
        SupervisedTermination, SupervisionLimits,
    },
};
use spacesuit_provider_docker::{CodexRuntimeIdentity, DockerFoundationProvider};

use crate::commands::{
    foundation::{
        ProjectOverrideArguments, SessionArguments, ensure_network_controller, prepare_project,
    },
    runtime,
};

const DEFAULT_TIMEOUT_SECONDS: u64 = 30 * 60;
const DEFAULT_BUFFER_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETAINED_BYTES: u64 = 16 * 1024 * 1024;
const DEFAULT_RETENTION_SECONDS: u64 = 60 * 60;
const DEFAULT_STALL_SECONDS: u64 = 30;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
enum OutputFormat {
    #[default]
    Human,
    Json,
    Jsonl,
}

impl From<OutputFormat> for Option<HeadlessOutputMode> {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Human => None,
            OutputFormat::Json => Some(HeadlessOutputMode::Json),
            OutputFormat::Jsonl => Some(HeadlessOutputMode::Jsonl),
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

    /// Use the saved project and session without a local checkout.
    #[arg(long, value_name = "PROJECT_ID", value_parser = crate::commands::fresh::parse_id,
        conflicts_with_all = ["project_root", "repo", "repository_ref", "branch", "overlay_path", "assignments"])]
    registered_project: Option<Id>,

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

    /// Select human text, one JSON array, or an ordered JSONL stream.
    #[arg(long, global = true, value_enum, default_value_t = OutputFormat::Human)]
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
    /// Request preparation of the latest verified official Codex release.
    Update,
    /// Show background preparation and activation status without launching work.
    Status,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexRequest {
    pub invocation: PreparedHeadlessInvocation,
    pub format: Option<HeadlessOutputMode>,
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
        let registered_project = self.registered_project.clone();
        let project_root = if registered_project.is_none() {
            Some(super::foundation::resolve_project_root(
                self.project_root.as_deref(),
            )?)
        } else {
            None
        };
        let overrides = project_root
            .as_deref()
            .map(|root| self.overrides.resolve(root))
            .unwrap_or_default();
        let environment_instance = self.session.selected();
        if let Some(action) = self.action {
            return match action {
                CodexAction::Update => {
                    let result = if let Some(project) = &registered_project {
                        let environment =
                            Id::new(spacesuit_core::environment::derive_environment_id(
                                project.as_str(),
                                &environment_instance,
                            )?)?;
                        runtime::update_codex_through_runtime(project, &environment)?
                    } else {
                        update_codex(
                            project_root.as_deref().expect("checkout selected"),
                            &overrides,
                            &environment_instance,
                        )?
                    };
                    render_update(&result, self.format, &mut std::io::stdout().lock())?;
                    Ok(())
                }
                CodexAction::Status => {
                    let project_id = match registered_project {
                        Some(project) => project,
                        None => Id::new(
                            prepare_project(
                                project_root.as_deref().expect("checkout selected"),
                                &overrides,
                            )?
                            .configuration
                            .project_id(),
                        )?,
                    };
                    let environment_id =
                        Id::new(spacesuit_core::environment::derive_environment_id(
                            project_id.as_str(),
                            &environment_instance,
                        )?)?;
                    let status = runtime::codex_update_status(&project_id, &environment_id)?;
                    render_status(&status, self.format, &mut std::io::stdout().lock())?;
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
        let mut active = match registered_project {
            Some(project) => activate_registered_project(&project, &environment_instance)?,
            None => activate_project(
                project_root.as_deref().expect("checkout selected"),
                &overrides,
                &environment_instance,
            )?,
        };
        let started_at = jiff::Timestamp::now().to_string();
        let run_digest = spacesuit_core::configuration::Digest::of_json(&serde_json::json!({
            "environment": active.environment_id(),
            "startedAt": &started_at,
            "arguments": request.invocation.arguments(),
        }))?;
        let run_id = Id::new(format!("run-{}", &run_digest.as_str()[7..31]))?;
        let outcome = active.execute(
            request.invocation.arguments(),
            true,
            request.invocation.stdin().map(<[u8]>::to_vec),
            request.limits.supervision(request.timeout_seconds)?,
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
        let rendered = match request.format {
            Some(mode) => collector.render(mode)?,
            None => collector.render_text()?,
        };
        std::io::stdout()
            .lock()
            .write_all(&rendered)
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

    /// Use the saved project and session without a local checkout.
    #[arg(long, value_name = "PROJECT_ID", value_parser = crate::commands::fresh::parse_id,
        conflicts_with_all = ["project_root", "repo", "repository_ref", "branch", "overlay_path", "assignments"])]
    registered_project: Option<Id>,

    /// Use the selected environment's currently applied configuration and inputs.
    #[arg(long, conflicts_with_all = ["repo", "repository_ref", "branch", "overlay_path", "assignments"])]
    use_applied_config: bool,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,

    /// Select program output or an explicit terminal JSON/JSONL record.
    #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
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
    pub format: Option<HeadlessOutputMode>,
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
        let registered_project = self.registered_project.clone();
        let project_root = if registered_project.is_none() {
            Some(super::foundation::resolve_project_root(
                self.project_root.as_deref(),
            )?)
        } else {
            None
        };
        let overrides = project_root
            .as_deref()
            .map(|root| self.overrides.resolve(root))
            .unwrap_or_default();
        let environment_instance = self.session.selected();
        let use_applied_config = self.use_applied_config;
        let request = self.normalize()?;
        let prepared = project_root
            .as_deref()
            .map(|root| prepare_project(root, &overrides))
            .transpose()?;
        let (project, kubernetes) = match &prepared {
            Some(prepared) => (
                Id::new(prepared.configuration.project_id())?,
                runtime::kubernetes::for_configuration(&prepared.configuration)?,
            ),
            None => {
                let project = registered_project.expect("registered project selected");
                let runtime = runtime::kubernetes::for_project(&project)?;
                (project, runtime)
            }
        };
        let limits = SupervisionLimits::new(
            request.maximum_buffered_bytes,
            request.maximum_retained_bytes,
            Duration::from_secs(request.timeout_seconds),
        )?;
        let (environment_id, started_at, outcome) = if let Some(runtime) = kubernetes {
            let environment = Id::new(spacesuit_core::environment::derive_environment_id(
                project.as_str(),
                &environment_instance,
            )?)?;
            let cancellation = native_cancellation()?;
            let started_at = jiff::Timestamp::now().to_string();
            let stream = runtime::kubernetes::open_exec(
                prepared,
                &project,
                &runtime,
                &environment_instance,
                use_applied_config,
                &request.argv,
                &cancellation,
            )?;
            let outcome =
                spacesuit_core::process::supervise_process(stream, None, limits, cancellation)?;
            (environment, started_at, outcome)
        } else {
            if use_applied_config {
                return Err(HostControlError::invalid(
                    "--use-applied-config requires a Kubernetes runtime",
                )
                .into());
            }
            let pending = if prepared.is_none() {
                runtime::pending_docker_workspace(&project, &environment_instance)?
            } else {
                None
            };
            if let Some((resources, mut provider)) = pending {
                let started_at = jiff::Timestamp::now().to_string();
                let child = provider
                    .spawn_tty_free_exec(&resources, &request.argv)
                    .map_err(runtime::provider_failure)?;
                let outcome = spacesuit_core::process::supervise_process(
                    child,
                    None,
                    limits,
                    native_cancellation()?,
                )?;
                (resources.environment_id().clone(), started_at, outcome)
            } else {
                let mut active = match prepared {
                    Some(prepared) => {
                        activate_prepared_docker(prepared, &overrides, &environment_instance)?
                    }
                    None => activate_registered_project(&project, &environment_instance)?,
                };
                let started_at = jiff::Timestamp::now().to_string();
                let environment = active.environment_id().clone();
                let outcome = active.execute(&request.argv, false, None, limits)?;
                (environment, started_at, outcome)
            }
        };
        let digest = spacesuit_core::configuration::Digest::of_json(&serde_json::json!({
            "environment": environment_id,
            "startedAt": &started_at,
            "arguments": &request.argv,
        }))?;
        let operation_id = Id::new(format!("exec-{}", &digest.as_str()[7..31]))?;
        let completed_at = jiff::Timestamp::now().to_string();
        let result = match outcome.termination {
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
        };
        render_exec(
            outcome,
            operation_id,
            &started_at,
            &completed_at,
            request.format,
            &mut std::io::stdout().lock(),
            &mut std::io::stderr().lock(),
        )?;
        result
    }
}

fn render_status(
    status: &spacesuit_runtime::CodexUpdateStatus,
    format: OutputFormat,
    output: &mut impl std::io::Write,
) -> Result<(), HostControlError> {
    let error = |_| HostControlError::invalid("Codex update status could not be written");
    if format == OutputFormat::Human {
        writeln!(output, "Codex updates: {:?}", status.phase).map_err(error)?;
        if let Some(release) = &status.current_release {
            writeln!(output, "Current: {release}").map_err(error)?;
        }
        if let Some(release) = &status.available_release {
            writeln!(output, "Available: {release}").map_err(error)?;
        }
        if let Some(reason) = &status.reason {
            writeln!(output, "{reason}").map_err(error)?;
        }
        if let Some(next) = status
            .next_check_unix
            .and_then(|value| i64::try_from(value).ok())
            .and_then(|value| jiff::Timestamp::from_second(value).ok())
        {
            writeln!(output, "Next check: {next}").map_err(error)?;
        }
        writeln!(output, "Images: {}", status.image).map_err(error)?;
    } else {
        serde_json::to_writer(&mut *output, &status)
            .map_err(|_| HostControlError::invalid("Codex update status could not be rendered"))?;
        writeln!(output).map_err(error)?;
    }
    Ok(())
}

fn render_update(
    result: &runtime::CodexUpdateResult,
    format: OutputFormat,
    output: &mut impl std::io::Write,
) -> Result<(), HostControlError> {
    if format == OutputFormat::Human {
        let status = match result.disposition {
            spacesuit_runtime::codex_update::CodexUpdateDisposition::Current => "is current",
            spacesuit_runtime::codex_update::CodexUpdateDisposition::Updated => "was updated",
            spacesuit_runtime::codex_update::CodexUpdateDisposition::Deferred => {
                "update was deferred"
            }
        };
        writeln!(output, "Codex {status} ({}).", result.release)
            .map_err(|_| HostControlError::invalid("Codex update result could not be written"))?;
        if let Some(reason) = &result.reason {
            writeln!(output, "{reason}").map_err(|_| {
                HostControlError::invalid("Codex update result could not be written")
            })?;
        }
    } else {
        serde_json::to_writer(&mut *output, result)
            .map_err(|_| HostControlError::invalid("Codex update result could not be rendered"))?;
        output
            .write_all(b"\n")
            .map_err(|_| HostControlError::invalid("Codex update result could not be written"))?;
    }
    Ok(())
}

fn render_exec(
    result: SupervisedProcessOutcome,
    operation_id: Id,
    started_at: &str,
    completed_at: &str,
    format: Option<HeadlessOutputMode>,
    output: &mut impl std::io::Write,
    error_output: &mut impl std::io::Write,
) -> Result<(), HostControlError> {
    if format.is_some() {
        let envelope = MachineEnvelope::operation_outcome(OperationOutcome::from_process(
            operation_id,
            started_at,
            completed_at,
            result,
        )?);
        serde_json::to_writer(&mut *output, &envelope)
            .map_err(|_| HostControlError::invalid("exec result could not be rendered"))?;
        output
            .write_all(b"\n")
            .map_err(|_| HostControlError::invalid("exec result could not be written"))?;
    } else {
        output
            .write_all(&result.stdout)
            .and_then(|()| error_output.write_all(&result.stderr))
            .map_err(|_| HostControlError::invalid("exec result could not be written"))?;
    }
    Ok(())
}

/// Connection facts only; lifecycle authority stays with the selected controller.
enum ActivatedProject {
    Docker(Box<Activated<DockerFoundationProvider>>),
    Kubernetes(Box<Activated<spacesuit_provider_kubernetes::KubernetesRuntimeProvider>>),
}

struct Activated<P: spacesuit_core::backend::RuntimeProvider> {
    provider: P,
    resources: P::ResourceSet,
    runtime: CodexRuntimeIdentity,
}

impl ActivatedProject {
    fn environment_id(&self) -> &Id {
        match self {
            Self::Docker(active) => active.resources.environment_id(),
            Self::Kubernetes(active) => active.resources.environment_id(),
        }
    }

    fn execute(
        &mut self,
        argv: &[String],
        codex: bool,
        stdin: Option<Vec<u8>>,
        limits: SupervisionLimits,
    ) -> Result<spacesuit_core::process::SupervisedProcessOutcome, crate::commands::CommandError>
    {
        match self {
            Self::Docker(active) => {
                let Activated {
                    provider,
                    resources,
                    runtime,
                } = active.as_mut();
                let child = if codex {
                    provider.spawn_headless_codex(resources, runtime, argv)
                } else {
                    provider.spawn_tty_free_exec(resources, argv)
                }
                .map_err(runtime::provider_failure)?;
                Ok(spacesuit_core::process::supervise_process(
                    child,
                    stdin,
                    limits,
                    native_cancellation()?,
                )?)
            }
            Self::Kubernetes(active) => {
                let cancellation = native_cancellation()?;
                let Activated {
                    provider,
                    resources,
                    runtime,
                } = active.as_mut();
                let stream = if codex {
                    provider.spawn_headless_codex(resources, runtime, argv)
                } else {
                    provider.spawn_tty_free_exec(resources, argv)
                }
                .map_err(HostControlError::from)?;
                Ok(spacesuit_core::process::supervise_process(
                    stream,
                    stdin,
                    limits,
                    cancellation,
                )?)
            }
        }
    }
}

fn native_cancellation() -> Result<CancellationToken, HostControlError> {
    let cancellation = CancellationToken::default();
    let interrupt = cancellation.clone();
    ctrlc::set_handler(move || interrupt.cancel()).map_err(|_| {
        HostControlError::invalid("native cancellation handler could not be installed")
    })?;
    Ok(cancellation)
}

fn activate_registered_project(
    project: &Id,
    instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<ActivatedProject, crate::commands::CommandError> {
    let (launched, _) =
        super::foundation::launch_registered_environment(project, instance, true, None)?;
    Ok(match launched {
        runtime::NativeEnvironment::Docker(launched) => {
            let environment = launched.environment.ready()?;
            ActivatedProject::Docker(Box::new(Activated {
                provider: launched.provider,
                resources: environment.resources,
                runtime: environment.runtime,
            }))
        }
        runtime::NativeEnvironment::Kubernetes(launched) => {
            let environment = launched.environment.ready()?;
            ActivatedProject::Kubernetes(Box::new(Activated {
                provider: launched.provider,
                resources: environment.resources,
                runtime: environment.runtime,
            }))
        }
    })
}

fn activate_project(
    project_root: &std::path::Path,
    overrides: &spacesuit_core::configuration::ProjectConfigurationOverrides,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<ActivatedProject, crate::commands::CommandError> {
    let prepared = prepare_project(project_root, overrides)?;
    if let Some(runtime) = runtime::kubernetes::for_configuration(&prepared.configuration)? {
        let (environment, provider, _) = super::foundation::launch_kubernetes_environment(
            prepared,
            environment_instance,
            false,
            &runtime,
            true,
        )?;
        let environment = environment.ready()?;
        return Ok(ActivatedProject::Kubernetes(Box::new(Activated {
            provider,
            resources: environment.resources,
            runtime: environment.runtime,
        })));
    }
    activate_prepared_docker(prepared, overrides, environment_instance)
}

fn activate_prepared_docker(
    prepared: super::foundation::PreparedProject,
    overrides: &spacesuit_core::configuration::ProjectConfigurationOverrides,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<ActivatedProject, crate::commands::CommandError> {
    if prepared.configuration.network_control_enabled() {
        let controller =
            ensure_network_controller(&prepared, overrides, environment_instance, false)?;
        return Ok(ActivatedProject::Docker(Box::new(Activated {
            provider: controller.provider()?,
            resources: controller.resources().clone(),
            runtime: controller.runtime().clone(),
        })));
    }
    let (environment, _) = super::foundation::launch_runtime_environment(
        prepared,
        environment_instance,
        false,
        true,
        None,
    )?;
    let environment = environment.ready()?;
    Ok(ActivatedProject::Docker(Box::new(Activated {
        provider: DockerFoundationProvider::new(runtime::selected_docker_target()?),
        resources: environment.resources,
        runtime: environment.runtime,
    })))
}

fn update_codex(
    project_root: &std::path::Path,
    overrides: &spacesuit_core::configuration::ProjectConfigurationOverrides,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<runtime::CodexUpdateResult, crate::commands::CommandError> {
    let prepared = prepare_project(project_root, overrides)?;
    let project_id = Id::new(prepared.configuration.project_id())?;
    let environment_id = Id::new(spacesuit_core::environment::derive_environment_id(
        project_id.as_str(),
        environment_instance,
    )?)?;
    runtime::update_codex_through_runtime(&project_id, &environment_id)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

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
    fn native_output_defaults_to_human_and_machine_formats_are_explicit() {
        assert_eq!(
            codex(&["spacesuit", "codex", "--prompt", "DONE"])
                .normalize(None)
                .unwrap()
                .format,
            None
        );
        assert_eq!(
            exec(&["spacesuit", "exec", "--", "pwd"])
                .normalize()
                .unwrap()
                .format,
            None
        );
        for (name, mode) in [
            ("json", spacesuit_core::codex::HeadlessOutputMode::Json),
            ("jsonl", spacesuit_core::codex::HeadlessOutputMode::Jsonl),
        ] {
            assert_eq!(
                codex(&["spacesuit", "codex", "--format", name, "--prompt", "DONE"])
                    .normalize(None)
                    .unwrap()
                    .format,
                Some(mode)
            );
            assert_eq!(
                exec(&["spacesuit", "exec", "--format", name, "--", "pwd"])
                    .normalize()
                    .unwrap()
                    .format,
                Some(mode)
            );
        }
        assert_eq!(
            codex(&["spacesuit", "codex", "update"]).format,
            super::OutputFormat::Human
        );
        assert_eq!(
            codex(&["spacesuit", "codex", "update", "--format", "json"]).format,
            super::OutputFormat::Json
        );
    }

    #[test]
    fn exec_preserves_program_bytes_and_explicit_machine_result() {
        use spacesuit_core::process::{
            NativeProcessTermination, SupervisedProcessOutcome, SupervisedTermination,
        };
        let result = SupervisedProcessOutcome {
            termination: SupervisedTermination::Natural,
            process: NativeProcessTermination::Exit { exit_code: 130 },
            stdout: b"{\"program\":true}\n".to_vec(),
            stderr: b"detail\n".to_vec(),
            buffer_high_water_bytes: 24,
            retained_bytes: 24,
        };
        let operation_id = super::Id::new("exec-test").unwrap();
        let started = "2026-10-14T00:00:00Z";
        let completed = "2026-10-14T00:00:01Z";
        let (mut out, mut err) = (Vec::new(), Vec::new());
        super::render_exec(
            result.clone(),
            operation_id.clone(),
            started,
            completed,
            None,
            &mut out,
            &mut err,
        )
        .unwrap();
        assert_eq!(out, result.stdout);
        assert_eq!(err, result.stderr);
        for (termination, exit_code, expected_status, expected_process) in [
            (
                SupervisedTermination::Natural,
                130,
                "failed",
                serde_json::json!({"kind":"exit", "exitCode":130}),
            ),
            (
                SupervisedTermination::Cancelled,
                137,
                "cancelled",
                serde_json::json!({"kind":"cancelled"}),
            ),
        ] {
            out.clear();
            err.clear();
            let mut observed = result.clone();
            observed.termination = termination;
            observed.process = NativeProcessTermination::Exit { exit_code };
            super::render_exec(
                observed,
                operation_id.clone(),
                started,
                completed,
                Some(spacesuit_core::codex::HeadlessOutputMode::Json),
                &mut out,
                &mut err,
            )
            .unwrap();
            let envelope: serde_json::Value = serde_json::from_slice(&out).unwrap();
            assert_eq!(envelope["schema"], "spacesuit.machine/v1");
            assert_eq!(envelope["payload"]["kind"], "operation-outcome");
            assert_eq!(envelope["payload"]["outcome"]["status"], expected_status);
            assert_eq!(
                envelope["payload"]["outcome"]["result"]["process"],
                expected_process
            );
            assert!(err.is_empty());
        }
        let update = super::runtime::CodexUpdateResult {
            disposition: spacesuit_runtime::codex_update::CodexUpdateDisposition::Deferred,
            previous_release: "1.0.0".into(),
            release: "1.0.0".into(),
            reason: Some("Active work is running.".into()),
        };
        out.clear();
        super::render_update(&update, super::OutputFormat::Human, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "Codex update was deferred (1.0.0).\nActive work is running.\n"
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
    fn exec_applied_configuration_preserves_project_session_and_literal_arguments() {
        assert!(!exec(&["spacesuit", "exec", "--", "pwd"]).use_applied_config);
        let selections: &[&[&str]] = &[
            &[],
            &["--project", r"D:\projects\example"],
            &["--registered-project", "project-1"],
        ];
        for selection in selections {
            let mut arguments = vec![
                "spacesuit",
                "exec",
                "--use-applied-config",
                "--session",
                "review",
            ];
            arguments.extend_from_slice(selection);
            arguments.extend(["--", "printf", "%s", "value && literal"]);
            let command = exec(&arguments);
            assert!(command.use_applied_config);
            assert_eq!(command.session.selected().as_str(), "review");
            assert_eq!(
                command.normalize().unwrap().argv,
                ["printf", "%s", "value && literal"]
            );
        }
    }

    #[test]
    fn exec_applied_configuration_conflicts_with_current_input_overrides() {
        for (option, value) in [
            ("--repo", "https://example.com/project.git"),
            ("--ref", "branch:main"),
            ("--branch", "main"),
            ("--config-overlay", "overlay.yaml"),
            ("--set", "project.name=project-1"),
        ] {
            let error = Cli::try_parse_from([
                "spacesuit",
                "exec",
                "--use-applied-config",
                option,
                value,
                "--",
                "pwd",
            ])
            .unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
        let error =
            Cli::try_parse_from(["spacesuit", "codex", "--use-applied-config"]).unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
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
