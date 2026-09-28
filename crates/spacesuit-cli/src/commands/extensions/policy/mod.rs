use std::path::PathBuf;

use clap::{Args, ValueEnum};
use serde_json::json;
use spacesuit_core::{
    configuration::{ConfigurationDocument, OperationalSelector},
    host_control::HostControlError,
};

use crate::commands::{CommandError, runtime};

use super::operations::selected_state;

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
        default_value = ".devcontainer/spacesuit.yaml",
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
        if project != configuration.project_id() {
            return Err(HostControlError::invalid(
                "selected project does not match its configuration",
            )
            .into());
        }
        let accepted = if self.environment.is_some() {
            let (store, state) =
                selected_state(&self.config, &self.project, &self.environment, &None)?;
            let (applied, selected, resources) = if state.runtime_owner.is_some() {
                let (_, description) =
                    crate::commands::foundation::managed_environment_description(&store, &state)?;
                let normalized = configuration.runtime_configuration()?.into_document()?;
                (
                    description.configuration_digest,
                    normalized.configuration_digest().clone(),
                    description.resources,
                )
            } else {
                let record = runtime::load_docker_operation_record(&store, &state)?;
                (
                    record.configuration_digest().clone(),
                    configuration.configuration_digest().clone(),
                    record.resources().clone(),
                )
            };
            if applied != selected {
                return Err(HostControlError::invalid(
                    "the selected environment is not bound to this configuration",
                )
                .into());
            }
            Some(resources)
        } else {
            None
        };
        let selector = if let Some(resources) = &accepted {
            OperationalSelector::from_json(json!({
                "operation": "policy",
                "scope": {
                    "kind": "environment",
                    "projectId": project,
                    "environmentId": resources.environment_id,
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

        let project_root = std::env::current_dir()
            .map_err(|_| HostControlError::invalid("project root is unavailable"))?;
        let report =
            runtime::inspect_policy(&project_root, &configuration, &selector, accepted.as_ref())?;
        match self.format {
            PolicyFormat::Json => println!(
                "{}",
                String::from_utf8(report.canonical_bytes()?).expect("canonical JSON is UTF-8")
            ),
            PolicyFormat::Human => render_human(&report)?,
        }
        Ok(())
    }
}

fn render_human(report: &spacesuit_core::configuration::PolicyReport) -> Result<(), CommandError> {
    let value = serde_json::to_value(report)
        .map_err(|_| HostControlError::invalid("policy report could not be rendered"))?;
    println!("policy {}", report.plan_fingerprint());
    for decision in value["decisions"].as_array().into_iter().flatten() {
        println!(
            "{} requested={} effective={} realized={} verified={} reason={}",
            decision["capability"].as_str().unwrap_or("unknown"),
            decision["requested"].as_bool().unwrap_or(false),
            decision["effective"].as_bool().unwrap_or(false),
            decision["realized"].as_str().unwrap_or("unknown"),
            decision["verified"].as_str().unwrap_or("unverifiable"),
            decision["reason"].as_str().unwrap_or("evidence-missing"),
        );
    }
    println!(
        "residual-authority-expansions={}",
        value["assuranceExpansions"].as_array().map_or(0, Vec::len)
    );
    Ok(())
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
