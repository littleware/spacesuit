use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use spacesuit_core::{
    configuration::Digest,
    host_control::{HostControlError, Id},
    operations::{ContractRecordReference, LifecycleState},
};

use crate::commands::{CommandError, runtime};

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct StartCommand {
    /// Root of the initialized project to realize.
    #[arg(
        long,
        default_value = ".",
        value_parser = super::super::native_path::parse
    )]
    project_root: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StartRequest {
    pub project_root: PathBuf,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartResult {
    kind: StartResultKind,
    environment_id: Id,
    state: LifecycleState,
    records: Vec<ContractRecordReference>,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum StartResultKind {
    Environment,
}

impl StartCommand {
    #[must_use]
    pub fn normalize(self) -> StartRequest {
        StartRequest {
            project_root: self.project_root,
        }
    }

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let attach_project_root = std::path::absolute(&request.project_root)
            .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
        let project_root = std::fs::canonicalize(&request.project_root)
            .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
        if !project_root.is_dir() {
            return Err(HostControlError::invalid("project root is not a directory").into());
        }
        std::env::set_current_dir(project_root)
            .map_err(|_| HostControlError::invalid("project root cannot be selected"))?;

        let active = runtime::activate_persistent_for_project(&attach_project_root)?;
        let resource_digest = Digest::of_json(
            &serde_json::to_value(&active.resources)
                .expect("the typed environment resources always serialize"),
        )?;
        let resource_record = ContractRecordReference::new(
            "IFC-BACKEND-DOCKER-PROVIDER-001",
            "1.0.0",
            "docker-resource-set",
            active.resources.container_ownership.resource_id.as_str(),
            resource_digest,
        )?;
        let result = StartResult {
            kind: StartResultKind::Environment,
            environment_id: active.resources.environment_id,
            state: LifecycleState::Ready,
            records: vec![resource_record],
        };
        println!(
            "{}",
            serde_json::to_string(&result).expect("the typed start result always serializes")
        );
        Ok(())
    }
}
