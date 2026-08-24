use std::path::PathBuf;

use clap::{Args, ValueEnum};
use serde_json::json;
use spacesuit_core::{
    configuration::{ConfigurationDocument, OperationalSelector},
    host_control::HostControlError,
};

use crate::commands::CommandError;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum PolicyFormat {
    #[default]
    Human,
    Json,
}

/// Render the selected immutable plan and its current provider observations.
#[derive(Clone, Debug, Args)]
pub struct PolicyCommand {
    /// Project configuration used to compile the requested authority.
    #[arg(
        long,
        default_value = "spacesuit.yaml",
        value_parser = super::super::native_path::parse
    )]
    config: PathBuf,

    /// Select a project explicitly instead of its configuration ID.
    #[arg(long)]
    project: Option<String>,

    /// Select one recorded environment; omission requests the project view.
    #[arg(long)]
    environment: Option<String>,

    /// Select human or closed JSON policy output.
    #[arg(long, value_enum, default_value_t = PolicyFormat::Human)]
    format: PolicyFormat,
}

impl PolicyCommand {
    pub fn run(self) -> Result<(), CommandError> {
        let configuration = ConfigurationDocument::from_path(&self.config)?;
        let project = self
            .project
            .as_deref()
            .unwrap_or(configuration.project_id());
        let _selector = if let Some(environment) = self.environment {
            OperationalSelector::from_json(json!({
                "operation": "policy",
                "scope": {
                    "kind": "environment",
                    "projectId": project,
                    "environmentId": environment,
                },
                "output": match self.format {
                    PolicyFormat::Human => "human",
                    PolicyFormat::Json => "json",
                },
            }))?
        } else {
            OperationalSelector::from_json(json!({
                "operation": "policy",
                "scope": {"kind": "project", "projectId": project},
                "output": match self.format {
                    PolicyFormat::Human => "human",
                    PolicyFormat::Json => "json",
                },
            }))?
        };

        // Refusing an unavailable observation source prevents requested
        // configuration from being mislabeled as realized or verified.
        Err(HostControlError::provider_unavailable().into())
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use crate::commands::Cli;

    #[test]
    fn project_and_environment_policy_selectors_are_explicit() {
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "policy",
                "--project",
                "example-local",
                "--environment",
                "environment-1",
                "--format",
                "json",
            ])
            .is_ok()
        );
    }
}
