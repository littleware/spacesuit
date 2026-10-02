use std::path::PathBuf;

use clap::{Args, Subcommand, ValueEnum};
use serde_json::json;
use spacesuit_core::configuration::{ConfigurationDocument, ConfigurationError, PUBLIC_SCHEMA};

#[derive(Debug, Args)]
pub struct ConfigCommand {
    #[command(subcommand)]
    action: ConfigAction,
}

#[derive(Debug, Subcommand)]
enum ConfigAction {
    /// Validate one complete spacesuit.yaml without provider access or mutation.
    Validate {
        /// Configuration file to validate.
        #[arg(default_value = ".devcontainer/spacesuit.yaml", value_parser = super::native_path::parse)]
        path: PathBuf,

        /// Select human or versioned JSON output.
        #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
        format: OutputFormat,
    },

    /// Describe the configuration schema, or export it with --format json.
    Schema {
        #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
        format: OutputFormat,
    },
}

#[derive(Clone, Copy, Debug, Default, ValueEnum)]
enum OutputFormat {
    #[default]
    Human,
    Json,
}

impl ConfigCommand {
    pub fn run(self) -> Result<(), ConfigurationError> {
        match self.action {
            ConfigAction::Validate { path, format } => {
                let document = ConfigurationDocument::from_path(&path)?;
                match format {
                    OutputFormat::Human => println!(
                        "valid configuration schema={} digest={}",
                        document.schema_version(),
                        document.configuration_digest()
                    ),
                    OutputFormat::Json => println!(
                        "{}",
                        json!({
                            "schema": "spacesuit.configuration-validation/v1",
                            "status": "valid",
                            "configurationSchemaVersion": document.schema_version(),
                            "configurationDigest": document.configuration_digest(),
                        })
                    ),
                }
                Ok(())
            }
            ConfigAction::Schema { format } => {
                print!("{}", render_schema(format));
                Ok(())
            }
        }
    }
}

fn render_schema(format: OutputFormat) -> &'static str {
    match format {
        OutputFormat::Human => {
            "Spacesuit project configuration schema.\nUse spacesuit config validate to check .devcontainer/spacesuit.yaml.\nUse spacesuit config schema --format json to export the embedded JSON Schema.\n"
        }
        OutputFormat::Json => PUBLIC_SCHEMA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn schema_is_human_by_default_and_exports_the_exact_schema_explicitly() {
        for (args, machine) in [
            (vec!["spacesuit", "config", "schema"], false),
            (
                vec!["spacesuit", "config", "schema", "--format", "json"],
                true,
            ),
        ] {
            let crate::commands::Command::Config(command) =
                crate::commands::Cli::try_parse_from(args)
                    .unwrap()
                    .command
                    .unwrap()
            else {
                panic!("expected config")
            };
            let ConfigAction::Schema { format } = command.action else {
                panic!("expected schema")
            };
            let rendered = render_schema(format);
            if machine {
                assert_eq!(rendered, PUBLIC_SCHEMA);
                assert!(serde_json::from_str::<serde_json::Value>(rendered).is_ok());
            } else {
                assert!(rendered.starts_with("Spacesuit project configuration schema."));
                assert!(rendered.contains("--format json"));
            }
        }
    }
}
