mod config;
mod foundation;
mod headless;

use std::fmt;

use clap::{Parser, Subcommand};

use spacesuit_core::{
    codex::CodexError, configuration::ConfigurationError, host_control::HostControlError,
};

#[derive(Debug, Parser)]
#[command(
    name = "spacesuit",
    version,
    about = "Owner-controlled development environments for Codex",
    arg_required_else_help = false
)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create the one-file Spacesuit project configuration.
    Init(foundation::InitCommand),
    /// Resolve or reuse the environment and open the official Codex client.
    Open(foundation::OpenCommand),
    /// Inspect the frozen Spacesuit configuration contract.
    Config(config::ConfigCommand),
    /// Run the official Codex noninteractively in the selected environment.
    Codex(headless::CodexCommand),
    /// Run one literal argv in the selected environment.
    Exec(headless::ExecCommand),
}

impl Cli {
    pub fn run(self) -> Result<(), CommandError> {
        match self.command.unwrap_or(Command::Open(Default::default())) {
            Command::Init(command) => command.run().map_err(Into::into),
            Command::Open(command) => command.run().map_err(Into::into),
            Command::Config(command) => command.run().map_err(Into::into),
            Command::Codex(command) => command.run(),
            Command::Exec(command) => command.run().map_err(Into::into),
        }
    }

    #[cfg(test)]
    fn into_open_request(self) -> Option<foundation::OpenRequest> {
        match self.command.unwrap_or(Command::Open(Default::default())) {
            Command::Open(command) => Some(command.normalize()),
            Command::Init(_) | Command::Config(_) | Command::Codex(_) | Command::Exec(_) => None,
        }
    }
}

#[derive(Debug)]
pub enum CommandError {
    Configuration(ConfigurationError),
    HostControl(HostControlError),
    Codex(CodexError),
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

impl fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(error) => error.fmt(formatter),
            Self::HostControl(error) => error.fmt(formatter),
            Self::Codex(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for CommandError {}
