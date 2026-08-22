mod config;

use clap::{Parser, Subcommand};

use spacesuit_core::configuration::ConfigurationError;

#[derive(Debug, Parser)]
#[command(
    name = "spacesuit",
    version,
    about = "Owner-controlled development environments for Codex",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Inspect the frozen Spacesuit configuration contract.
    Config(config::ConfigCommand),
}

impl Cli {
    pub fn run(self) -> Result<(), ConfigurationError> {
        match self.command {
            Command::Config(command) => command.run(),
        }
    }
}
