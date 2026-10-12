use spacesuit_runtime::ControllerAdministration;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use serde_json::json;
use spacesuit_core::{
    configuration::{ConfigurationDocument, OperationalSelector},
    host_control::{HostControlError, Id},
    operations::OperationsStore,
};

use crate::commands::{CommandError, radio, runtime};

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
        let configuration = runtime::kubernetes::resolve_configuration(
            ConfigurationDocument::from_path(&self.config)?,
        )?;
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
        let selector = if let Some(environment) = self.environment.as_deref() {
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

        let accepted = if let Some(environment) = &self.environment {
            let project_id = Id::new(project)?;
            let environment_id = Id::new(environment)?;
            if let Some(runtime) = runtime::kubernetes::for_project(&project_id)? {
                let system =
                    spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
                Some(inspect_environment(&system, &project_id, &environment_id)?)
            } else {
                let store = OperationsStore::for_current_user()?;
                let native = store
                    .read_environment(&project_id, &environment_id)?
                    .filter(|state| state.image.is_some())
                    .map(|state| runtime::load_docker_operation_record(&store, &state))
                    .transpose()?
                    .filter(|record| {
                        record.resources().network_access
                            == spacesuit_provider_docker::DockerNetworkAccess::Isolated
                    });
                Some(if let Some(record) = native {
                    runtime::inspect_native_policy(&configuration, &record)?
                } else {
                    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
                    let system = runtime::system_for_project(&project_id)?;
                    let transport = radio::controller_reconciliation_transport(&system)?;
                    let ControllerAdminResponse::PolicyObservation { observation } =
                        radio::controller_admin_via(
                            &system,
                            transport,
                            &ControllerAdminRequest::InspectPolicy {
                                project_id: project_id.clone(),
                                environment_id: environment_id.clone(),
                            },
                        )?
                    else {
                        return Err(HostControlError::backend_rejected(
                            "Controller policy inspection is unavailable",
                        )
                        .into());
                    };
                    if observation.project_id != project_id
                        || observation.environment_id != environment_id
                    {
                        return Err(HostControlError::provider_contract_mismatch().into());
                    }
                    *observation
                })
            }
        } else {
            None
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

fn inspect_environment<C: ControllerAdministration>(
    system: &C,
    project: &Id,
    environment: &Id,
) -> Result<spacesuit_runtime::PolicyObservation, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    match system.controller_admin(&ControllerAdminRequest::InspectPolicy {
        project_id: project.clone(),
        environment_id: environment.clone(),
    })? {
        ControllerAdminResponse::PolicyObservation { observation }
            if observation.project_id == *project && observation.environment_id == *environment =>
        {
            Ok(*observation)
        }
        _ => Err(
            HostControlError::backend_rejected("Controller policy inspection is unavailable")
                .into(),
        ),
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
