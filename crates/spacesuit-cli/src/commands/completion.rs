use std::io::Write as _;

use clap::{Args, CommandFactory as _, ValueEnum};
use clap_complete::{generate, shells::PowerShell};
use spacesuit_core::host_control::HostControlError;

use super::Cli;

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum CompletionShell {
    Powershell,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct CompletionCommand {
    /// Native shell whose data-only completion script is written to stdout.
    #[arg(value_enum)]
    shell: CompletionShell,
}

impl CompletionCommand {
    pub fn run(self) -> Result<(), HostControlError> {
        let bytes = self.generate();
        std::io::stdout()
            .write_all(&bytes)
            .map_err(|_| HostControlError::invalid("completion output could not be written"))
    }

    fn generate(self) -> Vec<u8> {
        let mut command = Cli::command();
        let mut output = Vec::new();
        match self.shell {
            CompletionShell::Powershell => {
                generate(PowerShell, &mut command, "spacesuit", &mut output);
            }
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory as _, Parser as _};

    use super::CompletionCommand;
    use crate::commands::{Cli, Command};

    fn powershell() -> CompletionCommand {
        match Cli::try_parse_from(["spacesuit", "completion", "powershell"])
            .unwrap()
            .command
            .unwrap()
        {
            Command::Completion(command) => command,
            _ => panic!("expected completion command"),
        }
    }

    #[test]
    fn powershell_completion_is_deterministic_and_uses_the_help_registry() {
        let first = powershell().generate();
        let second = powershell().generate();
        assert_eq!(first, second);
        let script = String::from_utf8(first).unwrap();
        assert!(script.contains("Register-ArgumentCompleter"));
        for command in Cli::command().get_subcommands() {
            assert!(
                script.contains(command.get_name()),
                "completion omitted {}",
                command.get_name()
            );
        }
    }
}
