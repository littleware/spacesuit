use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use clap::{Args, ValueEnum};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::{Digest, ProjectConfigurationOverrides},
    host_control::{HostControlError, Id},
    network_control::PrivateControlIngress,
    operations::{ContractRecordReference, LifecycleState},
};
use spacesuit_provider_docker::{AppServerProcess, CodexRuntimeIdentity};

use crate::commands::{CommandError, radio, runtime};

use super::{ProjectOverrideArguments, SessionArguments, controller, desktop_ssh, native_client};

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub struct LaunchCommand {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(
        long = "project",
        value_name = "PATH",
        value_parser = super::super::native_path::parse
    )]
    project_root: Option<PathBuf>,

    /// Rebuild the Compose project image once before launching.
    #[arg(long)]
    rebuild: bool,

    /// Connect the official native Codex CLI after the environment is ready.
    #[arg(short = 'c', long)]
    connect: bool,

    /// Select concise human output or the complete JSON result.
    #[arg(
        long = "format",
        value_name = "FORMAT",
        value_enum,
        default_value_t = LaunchOutputFormat::Human,
        conflicts_with = "connect"
    )]
    launch_format: LaunchOutputFormat,

    #[command(flatten)]
    overrides: ProjectOverrideArguments,

    #[command(flatten)]
    session: SessionArguments,

    /// Arguments passed unchanged to the official native Codex client.
    #[arg(last = true, allow_hyphen_values = true, requires = "connect")]
    codex_arguments: Vec<OsString>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LaunchRequest {
    pub project_root: Option<PathBuf>,
    pub overrides: ProjectOverrideArguments,
    pub rebuild: bool,
    pub connect: bool,
    pub output_format: LaunchOutputFormat,
    pub codex_arguments: Vec<OsString>,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum LaunchOutputFormat {
    #[default]
    Human,
    Json,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchResult {
    kind: LaunchResultKind,
    environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    environment_id: Id,
    environment_generation: u64,
    state: LifecycleState,
    app_server_instance_id: Id,
    app_server_generation: u64,
    codex_release: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    codex_update: Option<runtime::CodexUpdateResult>,
    desktop_ssh_host: String,
    radio: RadioLaunchStatus,
    remote_lifecycle: RemoteLifecycleLaunchStatus,
    records: Vec<ContractRecordReference>,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum LaunchResultKind {
    Launch,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RadioLaunchStatus {
    state: RadioLaunchState,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum RadioLaunchState {
    Disabled,
    Ready,
    Unavailable,
}

impl RadioLaunchStatus {
    pub(crate) const fn disabled() -> Self {
        Self {
            state: RadioLaunchState::Disabled,
            error_code: None,
        }
    }

    pub(crate) const fn ready() -> Self {
        Self {
            state: RadioLaunchState::Ready,
            error_code: None,
        }
    }

    fn unavailable(error: Option<&CommandError>) -> Self {
        let error_code = error.and_then(stable_radio_error_code).map(str::to_owned);
        Self {
            state: RadioLaunchState::Unavailable,
            error_code,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RemoteLifecycleLaunchStatus {
    state: RemoteLifecycleLaunchState,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum RemoteLifecycleLaunchState {
    Disabled,
    Ready,
    Unavailable,
}

impl RemoteLifecycleLaunchStatus {
    pub(crate) const fn disabled() -> Self {
        Self {
            state: RemoteLifecycleLaunchState::Disabled,
            error_code: None,
        }
    }

    const fn ready() -> Self {
        Self {
            state: RemoteLifecycleLaunchState::Ready,
            error_code: None,
        }
    }

    pub(crate) fn unavailable(error: Option<&CommandError>) -> Self {
        let error_code = error.and_then(stable_radio_error_code).map(str::to_owned);
        Self {
            state: RemoteLifecycleLaunchState::Unavailable,
            error_code,
        }
    }

    fn unavailable_for_radio(status: &RadioLaunchStatus) -> Self {
        Self {
            state: RemoteLifecycleLaunchState::Unavailable,
            error_code: status.error_code.clone(),
        }
    }

    fn from_registration(result: Result<radio::RemoteLifecycleRegistration, CommandError>) -> Self {
        match result {
            Ok(radio::RemoteLifecycleRegistration::Disabled) => Self::disabled(),
            Ok(radio::RemoteLifecycleRegistration::Unavailable) => Self::unavailable(None),
            Ok(radio::RemoteLifecycleRegistration::Ready) => Self::ready(),
            Err(error) => Self::unavailable(Some(&error)),
        }
    }
}

fn stable_radio_error_code(error: &CommandError) -> Option<&'static str> {
    match error {
        CommandError::HostControl(error) => Some(error.code.as_str()),
        CommandError::Radio(error) => Some(error.code.as_str()),
        _ => None,
    }
}

pub(crate) struct LaunchedProject {
    pub active: runtime::ActiveDockerEnvironment,
    pub runtime: CodexRuntimeIdentity,
    pub process: AppServerProcess,
    pub desktop_ssh: desktop_ssh::DesktopSshRegistration,
    pub radio: RadioLaunchStatus,
    pub remote_lifecycle: RemoteLifecycleLaunchStatus,
}

pub(crate) struct PreparedProject {
    pub canonical_root: PathBuf,
    pub configuration: spacesuit_core::configuration::ConfigurationDocument,
}

impl LaunchCommand {
    #[must_use]
    pub fn normalize(self) -> LaunchRequest {
        LaunchRequest {
            project_root: self.project_root,
            overrides: self.overrides,
            rebuild: self.rebuild,
            connect: self.connect,
            output_format: self.launch_format,
            codex_arguments: self.codex_arguments,
            environment_instance: self.session.selected(),
        }
    }

    pub(crate) const fn output_format(&self) -> LaunchOutputFormat {
        self.launch_format
    }

    pub fn run(self) -> Result<(), CommandError> {
        let request = self.normalize();
        let project_root = resolve_project_root(request.project_root.as_deref())?;
        let overrides = request.overrides.resolve(&project_root);
        let prepared = prepare_project(&project_root, &overrides)?;
        runtime::validate_activation_configuration(&prepared.configuration, request.rebuild)?;
        let host_workspace = prepared.canonical_root.clone();
        let statusline = prepared.configuration.codex_statusline();
        let native_client = request
            .connect
            .then(|| native_client::prepare(statusline, &request.codex_arguments))
            .transpose()?;
        if prepared.configuration.network_control_enabled() {
            let radio_enabled = prepared.configuration.radio_enabled();
            let controller = controller::ensure(
                &prepared,
                &overrides,
                &request.environment_instance,
                request.rebuild,
            )?;
            if let Some(native_client) = &native_client {
                return native_client.run_with_controller(&controller, &host_workspace);
            }
            return render_launch_result(
                controller.resources(),
                controller.runtime(),
                controller.process(),
                controller.desktop_ssh(),
                controller.radio_status(radio_enabled),
                controller.remote_lifecycle_status(radio_enabled),
                controller.codex_update().cloned(),
                controller.environment_instance_id().clone(),
                controller.environment_generation(),
                request.output_format,
            );
        }
        let mut launched =
            activate_prepared_project(prepared, &request.environment_instance, request.rebuild)?;
        if let Some(native_client) = &native_client {
            return native_client.run_with_launched_project(&mut launched, host_workspace);
        }
        let codex_update = launched.active.codex_update_result().cloned();
        render_launch_result(
            &launched.active.resources,
            &launched.runtime,
            &launched.process,
            &launched.desktop_ssh,
            launched.radio.clone(),
            launched.remote_lifecycle.clone(),
            codex_update,
            launched.active.environment_instance_id().clone(),
            launched.active.environment_generation(),
            request.output_format,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn render_launch_result(
    resources: &spacesuit_provider_docker::DockerResourceSet,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
    desktop_ssh: &desktop_ssh::DesktopSshRegistration,
    radio: RadioLaunchStatus,
    remote_lifecycle: RemoteLifecycleLaunchStatus,
    codex_update: Option<runtime::CodexUpdateResult>,
    environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    environment_generation: u64,
    output_format: LaunchOutputFormat,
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
        environment_instance,
        environment_id: resources.environment_id.clone(),
        environment_generation,
        state: LifecycleState::Ready,
        app_server_instance_id: process.app_server_instance_id.clone(),
        app_server_generation: process.process_generation,
        codex_release: runtime.release.clone(),
        codex_update,
        desktop_ssh_host: desktop_ssh.host_alias().to_owned(),
        radio,
        remote_lifecycle,
        records: vec![resource_record],
    };
    match output_format {
        LaunchOutputFormat::Human => println!(
            "{}",
            human_launch_result(&result, &resources.owner_id, &resources.container_name)
        ),
        LaunchOutputFormat::Json => println!(
            "{}",
            serde_json::to_string(&result).expect("the typed launch result always serializes")
        ),
    }
    Ok(())
}

fn human_launch_result(result: &LaunchResult, project: &Id, container: &str) -> String {
    [
        "Spacesuit environment is ready.".to_owned(),
        format!("  Project: {project}"),
        format!("  Session: {}", result.environment_instance),
        format!("  Container: {container}"),
        format!("  Codex: {}", result.codex_release),
        format!("  Desktop/Remote SSH: {}", result.desktop_ssh_host),
        format!(
            "  Slack Radio: {}",
            human_status(
                result.radio.state.as_str(),
                result.radio.error_code.as_deref()
            )
        ),
        format!(
            "  Remote lifecycle: {}",
            human_status(
                result.remote_lifecycle.state.as_str(),
                result.remote_lifecycle.error_code.as_deref(),
            )
        ),
    ]
    .join("\n")
}

fn human_status(state: &str, error_code: Option<&str>) -> String {
    match error_code {
        Some(code) => format!("{state} ({code})"),
        None => state.to_owned(),
    }
}

impl RadioLaunchState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Ready => "ready",
            Self::Unavailable => "unavailable",
        }
    }
}

impl RemoteLifecycleLaunchState {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Ready => "ready",
            Self::Unavailable => "unavailable",
        }
    }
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
    if !canonical_project_root
        .join(".devcontainer/spacesuit.yaml")
        .is_file()
    {
        return Err(HostControlError::invalid(
            "the selected path is not an initialized Spacesuit project root",
        )
        .into());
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

pub(crate) fn resolve_project_root(selected: Option<&Path>) -> Result<PathBuf, CommandError> {
    match selected {
        Some(path) => resolve_project_root_from(Some(path), Path::new(".")),
        None => {
            let current = std::env::current_dir()
                .map_err(|_| HostControlError::invalid("current directory is unavailable"))?;
            resolve_project_root_from(None, &current)
        }
    }
}

pub(super) fn resolve_project_root_from(
    selected: Option<&Path>,
    current: &Path,
) -> Result<PathBuf, CommandError> {
    let selected = match selected {
        Some(path) => {
            let root = std::fs::canonicalize(path)
                .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
            if !root.is_dir() || !root.join(".devcontainer/spacesuit.yaml").is_file() {
                return Err(HostControlError::invalid(
                    "the selected path is not an initialized Spacesuit project root",
                )
                .into());
            }
            return Ok(root);
        }
        None => current.to_path_buf(),
    };
    let selected = std::fs::canonicalize(selected)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    selected
        .ancestors()
        .find(|directory| directory.join(".devcontainer/spacesuit.yaml").is_file())
        .map(Path::to_path_buf)
        .ok_or_else(|| {
            HostControlError::invalid(
                "no initialized Spacesuit project was found at or above the current directory",
            )
            .into()
        })
}

pub(crate) fn activate_prepared_project(
    prepared: PreparedProject,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
) -> Result<LaunchedProject, CommandError> {
    let project = prepared.configuration.project_id().to_owned();
    let radio_configuration = prepared
        .configuration
        .radio_enabled()
        .then(|| prepared.configuration.clone());
    let (private_control_ingress, radio_hub_failure) = match radio_configuration.as_ref() {
        Some(_) => match radio::ensure_hub_for_launch() {
            Ok(()) => (Some(PrivateControlIngress::radio_hub_ssh()?), None),
            Err(error) => (None, Some(error)),
        },
        None => (None, None),
    };
    std::env::set_current_dir(&prepared.canonical_root)
        .map_err(|_| HostControlError::invalid("project root cannot be selected"))?;
    let mut active = runtime::activate_persistent_for_project_instance_with_configuration(
        &prepared.canonical_root,
        prepared.configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
    )?;
    let runtime = active.activate_codex_runtime()?;
    let remote_reconciliation = if radio_configuration.is_some() {
        radio::reconcile_remote_lifecycle(&project, &mut active)?
    } else {
        radio::RemoteLifecycleReconciliation::default()
    };
    let process = active.start_app_server_with_generation(
        runtime.runtime_digest.clone(),
        remote_reconciliation.app_server_process_generation,
    )?;
    let identity = desktop_ssh::prepare_identity(
        &project,
        active.environment_instance_id(),
        &active.resources.environment_id,
    )?;
    enum RadioPreparation {
        Disabled,
        Ready(radio::RadioEnvironmentCredential),
        Unavailable(RadioLaunchStatus),
    }

    let radio_preparation = match (radio_configuration.as_ref(), radio_hub_failure) {
        (None, _) => RadioPreparation::Disabled,
        (Some(_), Some(error)) => {
            RadioPreparation::Unavailable(RadioLaunchStatus::unavailable(Some(&error)))
        }
        (Some(_), None) if remote_reconciliation.radio_route_unavailable => {
            RadioPreparation::Unavailable(RadioLaunchStatus::unavailable(None))
        }
        (Some(configuration), None) => match radio::prepare_environment_credential(
            configuration,
            &active.resources.environment_id,
            active.environment_generation(),
            remote_reconciliation.retained_credential_ref.as_ref(),
        ) {
            Ok(Some(credential)) => RadioPreparation::Ready(credential),
            Ok(None) => RadioPreparation::Unavailable(RadioLaunchStatus::unavailable(None)),
            Err(error) => {
                RadioPreparation::Unavailable(RadioLaunchStatus::unavailable(Some(&error)))
            }
        },
    };
    let ready = match &radio_preparation {
        RadioPreparation::Ready(credential) => active.start_environment_ssh(
            &process,
            identity.public_key(),
            Some((&credential.public_key, active.environment_generation())),
        )?,
        RadioPreparation::Disabled | RadioPreparation::Unavailable(_) => {
            active.start_desktop_ssh(&process, identity.public_key())?
        }
    };
    let desktop_ssh = desktop_ssh::register(&identity, ready.clone())?;
    let (radio, remote_lifecycle) = match radio_preparation {
        RadioPreparation::Disabled => (
            RadioLaunchStatus::disabled(),
            RemoteLifecycleLaunchStatus::disabled(),
        ),
        RadioPreparation::Unavailable(status) => {
            let remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable_for_radio(&status);
            (status, remote_lifecycle)
        }
        RadioPreparation::Ready(credential) => {
            match radio::register_environment(
                &credential,
                &project,
                &active.resources.environment_id,
                active.environment_generation(),
                active.plan_fingerprint(),
                &runtime,
                &process,
                &ready,
                active.environment_instance_id().is_default(),
            ) {
                Ok(()) => (
                    RadioLaunchStatus::ready(),
                    RemoteLifecycleLaunchStatus::from_registration(
                        radio::register_remote_lifecycle_profile(
                            &credential,
                            &project,
                            &active,
                            &process,
                            identity.public_key(),
                            &ready,
                        ),
                    ),
                ),
                Err(error) => (
                    RadioLaunchStatus::unavailable(Some(&error)),
                    RemoteLifecycleLaunchStatus::unavailable(Some(&error)),
                ),
            }
        }
    };
    Ok(LaunchedProject {
        active,
        runtime,
        process,
        desktop_ssh,
        radio,
        remote_lifecycle,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::{
        environment::EnvironmentInstanceId,
        host_control::{HostControlError, Id},
        operations::LifecycleState,
    };
    use spacesuit_radio::{RadioError, RadioErrorCode};

    use crate::commands::radio;

    use super::{
        CommandError, LaunchResult, LaunchResultKind, RadioLaunchStatus,
        RemoteLifecycleLaunchStatus, human_launch_result,
    };

    #[test]
    fn human_launch_output_is_concise_and_explains_degraded_services() {
        let result = LaunchResult {
            kind: LaunchResultKind::Launch,
            environment_instance: EnvironmentInstanceId::default(),
            environment_id: Id::new("environment-1").unwrap(),
            environment_generation: 1,
            state: LifecycleState::Ready,
            app_server_instance_id: Id::new("app-server-1").unwrap(),
            app_server_generation: 1,
            codex_release: "0.151.0".to_owned(),
            codex_update: None,
            desktop_ssh_host: "spacesuit-example".to_owned(),
            radio: RadioLaunchStatus::unavailable(Some(&CommandError::from(
                HostControlError::backend_failure(true),
            ))),
            remote_lifecycle: RemoteLifecycleLaunchStatus::ready(),
            records: Vec::new(),
        };

        assert_eq!(
            human_launch_result(
                &result,
                &Id::new("example").unwrap(),
                "spacesuit-example-a1b2c3",
            ),
            "Spacesuit environment is ready.\n  Project: example\n  Session: default\n  Container: spacesuit-example-a1b2c3\n  Codex: 0.151.0\n  Desktop/Remote SSH: spacesuit-example\n  Slack Radio: unavailable (OPS_BACKEND_FAILURE)\n  Remote lifecycle: ready"
        );
    }

    #[test]
    fn radio_launch_status_is_typed_and_content_free() {
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::disabled()).unwrap(),
            json!({ "state": "disabled" })
        );
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::ready()).unwrap(),
            json!({ "state": "ready" })
        );

        let error = CommandError::from(RadioError::new(
            RadioErrorCode::ProviderUnavailable,
            true,
            "provider details must not enter launch output",
        ));
        assert_eq!(
            serde_json::to_value(RadioLaunchStatus::unavailable(Some(&error))).unwrap(),
            json!({
                "state": "unavailable",
                "errorCode": "RAD_PROVIDER_UNAVAILABLE"
            })
        );
    }

    #[test]
    fn failed_radio_registration_becomes_unavailable_instead_of_failing_launch() {
        let error = CommandError::from(HostControlError::backend_failure(true));
        let status = RadioLaunchStatus::unavailable(Some(&error));
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({
                "state": "unavailable",
                "errorCode": "OPS_BACKEND_FAILURE"
            })
        );
    }

    #[test]
    fn optional_lifecycle_status_is_explicit_without_changing_radio_status() {
        let radio = RadioLaunchStatus::ready();
        assert_eq!(
            serde_json::to_value(radio).unwrap(),
            json!({ "state": "ready" })
        );

        let status = RemoteLifecycleLaunchStatus::from_registration(Err(CommandError::from(
            HostControlError::backend_failure(false),
        )));
        assert_eq!(
            serde_json::to_value(status).unwrap(),
            json!({ "state": "unavailable", "errorCode": "OPS_BACKEND_FAILURE" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Disabled,
            )))
            .unwrap(),
            json!({ "state": "disabled" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Unavailable,
            )))
            .unwrap(),
            json!({ "state": "unavailable" })
        );
        assert_eq!(
            serde_json::to_value(RemoteLifecycleLaunchStatus::from_registration(Ok(
                radio::RemoteLifecycleRegistration::Ready,
            )))
            .unwrap(),
            json!({ "state": "ready" })
        );
    }
}
