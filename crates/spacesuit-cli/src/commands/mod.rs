mod completion;
mod config;
mod extensions;
mod foundation;
mod headless;
mod native_path;
mod radio;
mod radio_autostart;
mod runtime;

use std::fmt;

use clap::{Parser, Subcommand};

use spacesuit_core::{
    codex::CodexError, configuration::ConfigurationError, environment::EnvironmentError,
    host_control::HostControlError, projections::ProjectionError, workspace::WorkspaceError,
};

#[derive(Debug, Parser)]
#[command(
    name = "spacesuit",
    disable_version_flag = true,
    about = "Owner-controlled development environments for Codex",
    arg_required_else_help = false,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    /// Report the exact product build and supported public schema versions.
    #[arg(long)]
    version: bool,

    /// Select human or versioned JSON output for --version.
    #[arg(long = "format", value_enum, requires = "version")]
    version_format: Option<extensions::operations::VersionFormat>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create the minimal Spacesuit configuration and Dev Containers adapter.
    Init(foundation::InitCommand),
    /// Resolve or reuse the environment without launching Codex.
    Start(foundation::StartCommand),
    /// Resolve or reuse the environment and open the official Codex client.
    Open(foundation::OpenCommand),
    /// Inspect the frozen Spacesuit configuration contract.
    Config(config::ConfigCommand),
    /// Generate native command completion from this exact command registry.
    Completion(completion::CompletionCommand),
    /// Run the official Codex noninteractively in the selected environment.
    Codex(headless::CodexCommand),
    /// Run one literal argv in the selected environment.
    Exec(headless::ExecCommand),
    /// Render requested, effective, realized, verified, and residual authority.
    Policy(extensions::policy::PolicyCommand),
    /// Report the selected environment's observed compatibility.
    Status(extensions::operations::StatusCommand),
    /// List known project and environment records without starting a backend.
    List(extensions::operations::ListCommand),
    /// Stop selected compute while retaining declared durable state.
    Stop(extensions::operations::StopCommand),
    /// Refresh only eligible generated project projections.
    Sync(extensions::operations::SyncCommand),
    /// Inspect or refresh configured Codex authentication projections.
    Auth(extensions::operations::AuthCommand),
    /// Inspect prerequisites or create an explicitly consented local diagnostic bundle.
    Doctor(extensions::operations::DoctorCommand),
    /// Read bounded metadata-only controller records.
    Logs(extensions::operations::LogsCommand),
    /// Inspect or finalize an interrupted journaled operation.
    Recover(extensions::operations::RecoverCommand),
    /// Export the selected owned workspace to an opaque configured destination.
    Export(extensions::operations::ExportCommand),
    /// Remove only explicitly selected, authorized, proven-owned scopes.
    Remove(extensions::operations::RemoveCommand),
    /// Reset only explicitly selected, authorized, proven-owned scopes.
    Reset(extensions::operations::ResetCommand),
    /// Recreate only explicitly selected, authorized, proven-owned scopes.
    Recreate(extensions::operations::RecreateCommand),
    /// Preview or apply ownership-proven garbage collection.
    Gc(extensions::operations::GarbageCollectionCommand),
    /// Preview, apply, or roll back a verified compatible release.
    Update(extensions::operations::UpdateCommand),
    /// Configure and operate the optional outbound-only Slack Radio controller.
    Radio(radio::RadioCommand),
}

impl Cli {
    pub fn run(self) -> Result<(), CommandError> {
        if self.version {
            return extensions::operations::render_version(self.version_format.unwrap_or_default())
                .map_err(Into::into);
        }
        match self.command.unwrap_or(Command::Open(Default::default())) {
            Command::Init(command) => command.run().map_err(Into::into),
            Command::Start(command) => command.run(),
            Command::Open(command) => command.run(),
            Command::Config(command) => command.run().map_err(Into::into),
            Command::Completion(command) => command.run().map_err(Into::into),
            Command::Codex(command) => command.run(),
            Command::Exec(command) => command.run(),
            Command::Policy(command) => command.run(),
            Command::Status(command) => command.run().map_err(Into::into),
            Command::List(command) => command.run().map_err(Into::into),
            Command::Stop(command) => command.run(),
            Command::Sync(command) => command.run(),
            Command::Auth(command) => command.run(),
            Command::Doctor(command) => command.run().map_err(Into::into),
            Command::Logs(command) => command.run().map_err(Into::into),
            Command::Recover(command) => command.run().map_err(Into::into),
            Command::Export(command) => command.run().map_err(Into::into),
            Command::Remove(command) => command.run(),
            Command::Reset(command) => command.run(),
            Command::Recreate(command) => command.run(),
            Command::Gc(command) => command.run().map_err(Into::into),
            Command::Update(command) => command.run().map_err(Into::into),
            Command::Radio(command) => command.run(),
        }
    }

    #[cfg(test)]
    fn into_open_request(self) -> Option<foundation::OpenRequest> {
        if self.version {
            return None;
        }
        match self.command.unwrap_or(Command::Open(Default::default())) {
            Command::Open(command) => Some(command.normalize()),
            Command::Init(_)
            | Command::Start(_)
            | Command::Config(_)
            | Command::Completion(_)
            | Command::Codex(_)
            | Command::Exec(_)
            | Command::Policy(_)
            | Command::Status(_)
            | Command::List(_)
            | Command::Stop(_)
            | Command::Sync(_)
            | Command::Auth(_)
            | Command::Doctor(_)
            | Command::Logs(_)
            | Command::Recover(_)
            | Command::Export(_)
            | Command::Remove(_)
            | Command::Reset(_)
            | Command::Recreate(_)
            | Command::Gc(_)
            | Command::Update(_) => None,
            Command::Radio(_) => None,
        }
    }

    #[cfg(test)]
    fn into_start_request(self) -> Option<foundation::StartRequest> {
        if self.version {
            return None;
        }
        match self.command? {
            Command::Start(command) => Some(command.normalize()),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub enum CommandError {
    Configuration(ConfigurationError),
    HostControl(HostControlError),
    Codex(CodexError),
    Environment(EnvironmentError),
    Projection(ProjectionError),
    Workspace(WorkspaceError),
    Kubernetes(spacesuit_core::kubernetes_targets::KubernetesTargetError),
    Radio(spacesuit_radio::RadioError),
}

impl From<ConfigurationError> for CommandError {
    fn from(value: ConfigurationError) -> Self {
        Self::Configuration(value)
    }
}

impl From<HostControlError> for CommandError {
    fn from(value: HostControlError) -> Self {
        Self::HostControl(value)
    }
}

impl From<CodexError> for CommandError {
    fn from(value: CodexError) -> Self {
        Self::Codex(value)
    }
}

impl From<EnvironmentError> for CommandError {
    fn from(value: EnvironmentError) -> Self {
        Self::Environment(value)
    }
}

impl From<ProjectionError> for CommandError {
    fn from(value: ProjectionError) -> Self {
        Self::Projection(value)
    }
}

impl From<WorkspaceError> for CommandError {
    fn from(value: WorkspaceError) -> Self {
        Self::Workspace(value)
    }
}

impl From<spacesuit_core::kubernetes_targets::KubernetesTargetError> for CommandError {
    fn from(value: spacesuit_core::kubernetes_targets::KubernetesTargetError) -> Self {
        Self::Kubernetes(value)
    }
}

impl From<spacesuit_radio::RadioError> for CommandError {
    fn from(value: spacesuit_radio::RadioError) -> Self {
        Self::Radio(value)
    }
}

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(error) => error.fmt(formatter),
            Self::HostControl(error) => error.fmt(formatter),
            Self::Codex(error) => error.fmt(formatter),
            Self::Environment(error) => error.fmt(formatter),
            Self::Projection(error) => error.fmt(formatter),
            Self::Workspace(error) => error.fmt(formatter),
            Self::Kubernetes(error) => error.fmt(formatter),
            Self::Radio(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for CommandError {}
