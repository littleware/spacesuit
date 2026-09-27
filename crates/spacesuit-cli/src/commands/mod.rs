mod codex_update;
mod completion;
mod config;
mod extensions;
mod foundation;
mod fresh;
mod headless;
mod native_path;
mod project;
mod radio;
mod remote;
mod runtime;

use std::fmt;

use clap::{Parser, Subcommand};

use spacesuit_core::{
    codex::CodexError, configuration::ConfigurationError, environment::EnvironmentError,
    host_control::HostControlError, network_control::NetworkError, projections::ProjectionError,
    workspace::WorkspaceError,
};

#[derive(Debug, Parser)]
#[command(
    name = "spacesuit",
    disable_version_flag = true,
    about = "Owner-controlled development environments for coding agents",
    arg_required_else_help = false,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    /// Report the exact product build and supported public schema versions.
    #[arg(long)]
    version: bool,

    #[command(flatten)]
    default_launch: foundation::LaunchCommand,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(hide = true, name = "__ssh-prepare")]
    SshPrepare(foundation::SshPrepareCommand),
    #[command(hide = true, name = "__network-controller")]
    NetworkController(foundation::NetworkControllerCommand),
    /// Create the minimal Spacesuit configuration and Dev Containers adapter.
    Init(foundation::InitCommand),
    /// Publish or inspect project launch definitions on the selected runtime.
    Project(project::ProjectCommand),
    /// Launch or reuse the project environment, Codex app-server, and durable thread.
    Launch(foundation::LaunchCommand),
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
    /// Export the selected owned workspace to a new local archive.
    Export(extensions::operations::ExportCommand),
    /// Remove project environments or explicitly selected shared service runtimes.
    Remove(extensions::operations::RemoveCommand),
    /// Reset only explicitly selected, authorized, proven-owned scopes.
    Reset(extensions::operations::ResetCommand),
    /// Recreate only explicitly selected, authorized, proven-owned scopes.
    Recreate(extensions::operations::RecreateCommand),
    /// Preview or apply ownership-proven garbage collection.
    Gc(extensions::operations::GarbageCollectionCommand),
    /// Configure and operate the optional outbound-only Slack Radio controller.
    Radio(radio::RadioCommand),
    /// Pair a phone with the running Codex app-server for direct Remote access.
    Remote(remote::RemoteCommand),
}

impl Cli {
    pub fn run(self) -> Result<(), CommandError> {
        if self.version {
            let format = match self.default_launch.output_format() {
                foundation::LaunchOutputFormat::Human => {
                    extensions::operations::VersionFormat::Human
                }
                foundation::LaunchOutputFormat::Json => extensions::operations::VersionFormat::Json,
            };
            return extensions::operations::render_version(format).map_err(Into::into);
        }
        match self.command.unwrap_or(Command::Launch(self.default_launch)) {
            Command::SshPrepare(command) => command.run(),
            Command::NetworkController(command) => command.run(),
            Command::Init(command) => command.run().map_err(Into::into),
            Command::Project(command) => command.run(),
            Command::Launch(command) => command.run(),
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
            Command::Export(command) => command.run(),
            Command::Remove(command) => command.run(),
            Command::Reset(command) => command.run(),
            Command::Recreate(command) => command.run(),
            Command::Gc(command) => command.run(),
            Command::Radio(command) => command.run(),
            Command::Remote(command) => command.run(),
        }
    }

    #[cfg(test)]
    fn into_launch_request(self) -> Option<foundation::LaunchRequest> {
        if self.version {
            return None;
        }
        match self.command.unwrap_or(Command::Launch(self.default_launch)) {
            Command::Launch(command) => Some(command.normalize()),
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
    Network(NetworkError),
    Projection(ProjectionError),
    Workspace(WorkspaceError),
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

impl From<spacesuit_provider_docker::DockerPreparationError> for CommandError {
    fn from(value: spacesuit_provider_docker::DockerPreparationError) -> Self {
        match value {
            spacesuit_provider_docker::DockerPreparationError::Configuration(error) => {
                Self::Configuration(error)
            }
            spacesuit_provider_docker::DockerPreparationError::HostControl(error) => {
                Self::HostControl(error)
            }
            spacesuit_provider_docker::DockerPreparationError::Projection(error) => {
                Self::Projection(error)
            }
            spacesuit_provider_docker::DockerPreparationError::Workspace(error) => {
                Self::Workspace(error)
            }
        }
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

impl From<NetworkError> for CommandError {
    fn from(value: NetworkError) -> Self {
        Self::Network(value)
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
            Self::Network(error) => error.fmt(formatter),
            Self::Projection(error) => error.fmt(formatter),
            Self::Workspace(error) => error.fmt(formatter),
            Self::Radio(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for CommandError {}
