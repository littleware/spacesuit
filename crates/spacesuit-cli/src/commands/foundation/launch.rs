use std::path::PathBuf;

use clap::Args;
use serde::Serialize;
use spacesuit_core::{
    configuration::{Digest, ProjectConfigurationOverrides},
    host_control::{HostControlError, Id},
    operations::{ContractRecordReference, LifecycleState},
};
use spacesuit_provider_docker::{AppServerProcess, CodexRuntimeIdentity};

use crate::commands::{CommandError, runtime};

use super::{ProjectOverrideArguments, controller, desktop_ssh};

#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct LaunchCommand {
    /// Root of the initialized project to realize.
    #[arg(
        long,
        default_value = ".",
        value_parser = super::super::native_path::parse
    )]
    project_root: PathBuf,

    /// Rebuild the Compose project image once before launching.
    #[arg(long)]
    rebuild: bool,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchRequest {
    pub project_root: PathBuf,
    pub overrides: ProjectConfigurationOverrides,
    pub rebuild: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchResult {
    kind: LaunchResultKind,
    environment_id: Id,
    state: LifecycleState,
    app_server_instance_id: Id,
    app_server_generation: u64,
    codex_release: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    codex_update: Option<runtime::CodexUpdateResult>,
    desktop_ssh_host: String,
    records: Vec<ContractRecordReference>,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum LaunchResultKind {
    Launch,
}

pub(crate) struct LaunchedProject {
    pub active: runtime::ActiveDockerEnvironment,
    pub runtime: CodexRuntimeIdentity,
    pub process: AppServerProcess,
    pub desktop_ssh: desktop_ssh::DesktopSshRegistration,
}

pub(crate) struct PreparedProject {
    pub canonical_root: PathBuf,
    pub configuration: spacesuit_core::configuration::ConfigurationDocument,
}

impl LaunchCommand {
    #[must_use]
    pub fn normalize(self) -> LaunchRequest {
        let overrides = self.overrides.resolve(&self.project_root);
        LaunchRequest {
            project_root: self.project_root,
            overrides,
            rebuild: self.rebuild,
        }
    }

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let prepared = prepare_project(&request.project_root, &request.overrides)?;
        if prepared.configuration.network_control_enabled() {
            let controller = controller::ensure(&prepared, &request.overrides, request.rebuild)?;
            return render_launch_result(
                controller.resources(),
                controller.runtime(),
                controller.process(),
                controller.desktop_ssh(),
                controller.codex_update().cloned(),
            );
        }
        let launched = activate_prepared_project(prepared, request.rebuild)?;
        let codex_update = launched.active.codex_update_result().cloned();
        render_launch_result(
            &launched.active.resources,
            &launched.runtime,
            &launched.process,
            &launched.desktop_ssh,
            codex_update,
        )
    }
}

fn render_launch_result(
    resources: &spacesuit_provider_docker::DockerResourceSet,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
    desktop_ssh: &desktop_ssh::DesktopSshRegistration,
    codex_update: Option<runtime::CodexUpdateResult>,
) -> Result<(), CommandError> {
    let resource_digest = Digest::of_json(
        &serde_json::to_value(resources).expect("the typed environment resources always serialize"),
    )?;
    let resource_record = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-resource-set",
        resources.container_ownership.resource_id.as_str(),
        resource_digest,
    )?;
    let result = LaunchResult {
        kind: LaunchResultKind::Launch,
        environment_id: resources.environment_id.clone(),
        state: LifecycleState::Ready,
        app_server_instance_id: process.app_server_instance_id.clone(),
        app_server_generation: process.process_generation,
        codex_release: runtime.release.clone(),
        codex_update,
        desktop_ssh_host: desktop_ssh.host_alias().to_owned(),
        records: vec![resource_record],
    };
    println!(
        "{}",
        serde_json::to_string(&result).expect("the typed launch result always serializes")
    );
    Ok(())
}

pub(crate) fn prepare_project(
    project_root: &std::path::Path,
    overrides: &ProjectConfigurationOverrides,
) -> Result<PreparedProject, CommandError> {
    let canonical_project_root = std::fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    if !canonical_project_root.is_dir() {
        return Err(HostControlError::invalid("project root is not a directory").into());
    }
    let configuration =
        spacesuit_core::configuration::ConfigurationDocument::from_path_with_overrides(
            canonical_project_root.join(".devcontainer/spacesuit.yaml"),
            overrides,
        )?;
    Ok(PreparedProject {
        canonical_root: canonical_project_root,
        configuration,
    })
}

pub(crate) fn activate_prepared_project(
    prepared: PreparedProject,
    rebuild: bool,
) -> Result<LaunchedProject, CommandError> {
    let project = prepared.configuration.project_id().to_owned();
    std::env::set_current_dir(&prepared.canonical_root)
        .map_err(|_| HostControlError::invalid("project root cannot be selected"))?;
    let mut active = runtime::activate_persistent_for_project_with_configuration(
        &prepared.canonical_root,
        prepared.configuration,
        rebuild,
    )?;
    let runtime = active.activate_codex_runtime()?;
    let process = active.start_app_server(runtime.runtime_digest.clone())?;
    let identity = desktop_ssh::prepare_identity(&project)?;
    let ready = active.start_desktop_ssh(&process, identity.public_key())?;
    let desktop_ssh = desktop_ssh::register(&identity, ready)?;
    Ok(LaunchedProject {
        active,
        runtime,
        process,
        desktop_ssh,
    })
}
