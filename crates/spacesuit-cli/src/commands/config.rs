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

    /// Print the exact JSON Schema embedded in this binary.
    Schema,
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
            ConfigAction::Schema => {
                print!("{PUBLIC_SCHEMA}");
                Ok(())
            }
        }
    }
}
