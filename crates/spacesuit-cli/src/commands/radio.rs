use std::{collections::BTreeSet, ffi::OsString, path::PathBuf, time::Duration};

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::{Value, json};
use spacesuit_core::{
    configuration::{ConfigurationDocument, ConfiguredSecretValue, Digest},
    host_control::{HostControlError, Id},
    operations::{LifecycleState, OperationsStore},
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RegisteredEnvironmentProfile,
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerQuota,
        RuntimeControllerRequest,
    },
};
use spacesuit_provider_docker::{
    AppServerProcess, CodexRuntimeIdentity, DOCKER_RUNTIME_BACKEND_KIND,
    DOCKER_RUNTIME_REALIZATION_VERSION, DockerControllerAdminRequest,
    DockerControllerAdminResponse, DockerDesktopSshReady, DockerEnvironmentReadinessRegistration,
    DockerHostArchitecture, DockerRadioHubStatus, DockerRadioSystem, DockerResourceSet,
    DockerRuntimeRealization,
};
use spacesuit_radio::{
    DriverArchitecture, HubAdminResponse, HubAdminResult, HubEnvironmentRoute,
    HubEnvironmentSessionRoute, HubLifecycleProfile, HubProjectRoute, HubProviderRegistration,
    ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, accepted_driver_compatibility,
};
use zeroize::Zeroizing;

use super::{CommandError, runtime};

const CONFIGURATION_PATH: &str = ".devcontainer/spacesuit.yaml";
const DEFAULT_SLACK_CREDENTIAL_REF: &str = "slack-primary";
const LOCAL_RUNTIME_ID: &str = "local-runtime";
const MAX_ADMIN_RESPONSE_BYTES: usize = 1024 * 1024;

/// Configure and operate the installation-scoped Radio Hub.
#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct RadioCommand {
    #[command(subcommand)]
    action: RadioAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum RadioAction {
    /// Ensure the installation-scoped Hub container is running.
    Ensure(EnsureCommand),
    /// Install configured Slack credentials and enable Radio.
    Enable(EnsureCommand),
    /// Report Hub health, mode, and bounded route counts.
    Status,
    /// Control the optional privileged Runtime Controller.
    RemoteLifecycle(RemoteLifecycleCommand),
    /// Register one authenticated provider installation.
    RegisterProvider(RegisterProviderCommand),
    /// Attach one project to one immutable provider channel.
    RegisterProjectChannel(RegisterProjectChannelCommand),
    /// Change one registered project's native notification policy.
    SetProjectNotifications(SetProjectNotificationsCommand),
    /// Detach an unused project channel.
    DetachProjectChannel(DetachProjectChannelCommand),
    /// Stop Hub compute while retaining routes and secrets.
    Stop,
    /// Disable provider processing while retaining the Hub.
    Disable,
    /// Immediately disable and panic-lock Radio.
    Panic,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
struct EnsureCommand {
    /// Override the Radio Hub image for this invocation.
    #[arg(long)]
    image: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct RemoteLifecycleCommand {
    #[command(subcommand)]
    action: RemoteLifecycleAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum RemoteLifecycleAction {
    /// Start the optional Runtime Controller and wait until it is healthy.
    Enable(RemoteLifecycleEnableCommand),
    /// Physically stop the optional Runtime Controller.
    Disable,
    /// Report the Runtime Controller's actual container state.
    Status,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
struct RemoteLifecycleEnableCommand {
    /// Override the Runtime Controller image for this invocation.
    #[arg(long)]
    image: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct RegisterProviderCommand {
    #[arg(long)]
    provider_registration_id: String,
    #[arg(long, default_value = "slack")]
    provider_kind: String,
    #[arg(long)]
    installation_id: String,
    #[arg(long)]
    tenant_id: String,
    #[arg(long)]
    application_id: String,
    #[arg(long)]
    owner_user_id: String,
    #[arg(long, default_value = DEFAULT_SLACK_CREDENTIAL_REF)]
    credential_ref: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum NotificationPolicyArgument {
    Off,
    NeedsAttention,
    #[default]
    NeedsAttentionAndCompletion,
}

impl From<NotificationPolicyArgument> for ProjectNotificationPolicy {
    fn from(value: NotificationPolicyArgument) -> Self {
        match value {
            NotificationPolicyArgument::Off => Self::Off,
            NotificationPolicyArgument::NeedsAttention => Self::NeedsAttention,
            NotificationPolicyArgument::NeedsAttentionAndCompletion => {
                Self::NeedsAttentionAndCompletion
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct RegisterProjectChannelCommand {
    #[arg(long)]
    project_id: String,
    /// Concise owner-authored project name shown in Mission Control.
    #[arg(long)]
    project_name: String,
    #[arg(long)]
    registration_id: String,
    #[arg(long)]
    provider_registration_id: String,
    #[arg(long)]
    channel_id: String,
    #[arg(long)]
    default_environment_id: Option<String>,
    #[arg(long, value_enum, default_value_t)]
    notifications: NotificationPolicyArgument,
    /// Immutable Slack user IDs authorized for this project channel.
    #[arg(long = "authorized-principal", required = true)]
    authorized_principals: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct DetachProjectChannelCommand {
    #[arg(long)]
    project_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Args)]
struct SetProjectNotificationsCommand {
    #[arg(long)]
    project_id: String,
    #[arg(long, value_enum)]
    policy: NotificationPolicyArgument,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SlackCredentialInstall<'a> {
    credential_ref: &'a str,
    app_token: &'a str,
    bot_token: &'a str,
}

pub(crate) struct RadioEnvironmentCredential {
    pub credential_ref: RadioId,
    pub public_key: Vec<u8>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RemoteLifecycleReconciliation {
    pub app_server_process_generation: Option<u64>,
    pub retained_credential_ref: Option<RadioId>,
    pub radio_route_unavailable: bool,
}

struct RetainedRadioRouteExpectation {
    project_id: RadioId,
    environment_id: RadioId,
    maximum_environment_generation: u64,
    maximum_process_generation: Option<u64>,
    container_host: RadioId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RemoteLifecycleRegistration {
    Disabled,
    Ready,
    Unavailable,
}

impl RadioCommand {
    pub fn run(self) -> Result<(), CommandError> {
        match self.action {
            RadioAction::Ensure(command) => ensure(command),
            RadioAction::Enable(command) => enable(command),
            RadioAction::Status => status(),
            RadioAction::RemoteLifecycle(command) => remote_lifecycle(command),
            RadioAction::RegisterProvider(command) => register_provider(command),
            RadioAction::RegisterProjectChannel(command) => register_project_channel(command),
            RadioAction::SetProjectNotifications(command) => set_project_notifications(command),
            RadioAction::DetachProjectChannel(command) => detach_project_channel(command),
            RadioAction::Stop => stop(),
            RadioAction::Disable => mode_action("disable"),
            RadioAction::Panic => mode_action("panic"),
        }
    }
}

fn remote_lifecycle(command: RemoteLifecycleCommand) -> Result<(), CommandError> {
    let system = radio_system()?;
    match command.action {
        RemoteLifecycleAction::Enable(command) => {
            system.ensure_runtime_controller(command.image.as_deref())?;
            println!("Remote lifecycle is enabled; the Runtime Controller is healthy.");
        }
        RemoteLifecycleAction::Disable => {
            system.stop_runtime_controller()?;
            println!("Remote lifecycle is disabled; the Runtime Controller is removed.");
        }
        RemoteLifecycleAction::Status => match system.runtime_controller_status()? {
            DockerRadioHubStatus::Absent => println!("Runtime Controller is absent."),
            DockerRadioHubStatus::Starting => println!("Runtime Controller is starting."),
            DockerRadioHubStatus::Healthy => println!("Runtime Controller is healthy."),
            DockerRadioHubStatus::Unhealthy => {
                println!("Runtime Controller is stopped or unhealthy.")
            }
        },
    }
    Ok(())
}

fn ensure(command: EnsureCommand) -> Result<(), CommandError> {
    ensure_radio_system(command.image.as_deref())?;
    println!("Radio Hub is running.");
    Ok(())
}

fn enable(command: EnsureCommand) -> Result<(), CommandError> {
    let configuration = ConfigurationDocument::from_path(CONFIGURATION_PATH)?;
    if !configuration.radio_enabled() {
        return Err(radio_error(
            RadioErrorCode::Disabled,
            "capabilities.radio.enabled is not true in .devcontainer/spacesuit.yaml",
        )
        .into());
    }
    let system = ensure_radio_system(command.image.as_deref())?;
    install_credentials_and_enable(&system, &configuration)?;
    println!("Radio is enabled.");
    Ok(())
}

/// Ensure the fixed installation Hub exists before an environment network is
/// created, so the provider can attach and admit that one verified peer.
pub(crate) fn ensure_hub_for_launch() -> Result<(), CommandError> {
    ensure_radio_system(None)?;
    Ok(())
}

/// Reconcile the native launcher's local generation after one retained remote
/// restart. Observation adds no lifecycle authority and is accepted only from
/// the exact locally enabled Controller registration. The existing Hub
/// credential remains bound to that retained environment independently of
/// current Controller health.
pub(crate) fn reconcile_remote_lifecycle(
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<RemoteLifecycleReconciliation, CommandError> {
    let system = radio_system()?;
    let project_id = RadioId::new(project_id.to_owned())?;
    let environment_id = RadioId::new(active.resources.environment_id.as_str().to_owned())?;
    let route_state = existing_environment_route(&system, &environment_id);
    let radio_route_unavailable = route_state.is_err();

    let mut observed_process_generation = None;
    if matches!(
        system.runtime_controller_status(),
        Ok(DockerRadioHubStatus::Healthy)
    ) {
        let identity = Digest::of_json(&json!({
            "kind": "local-launch-runtime-observation",
            "runtimeId": LOCAL_RUNTIME_ID,
            "environmentId": active.resources.environment_id,
        }))?;
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::ObserveEnvironment,
            runtime_id: Id::new(LOCAL_RUNTIME_ID)?,
            project_id: None,
            environment_id: active.resources.environment_id.clone(),
            profile_generation: None,
            expected_environment_generation: None,
            idempotency_key: Id::new(format!(
                "local-observe-{}",
                &identity.as_str().trim_start_matches("sha256:")[..24]
            ))?,
            retain_state: None,
        };
        let control = RuntimeControllerControlRequest::Runtime {
            request: Box::new(request.clone()),
        };
        if let Ok(RuntimeControllerControlResponse::Runtime { receipt }) =
            system.controller_request(&control)
        {
            let receipt = *receipt;
            if receipt.validate_for_request(&request).is_ok()
                && receipt.outcome == RuntimeControllerOutcome::Observed
            {
                observed_process_generation = active
                    .reconcile_runtime_controller_observation(&receipt)
                    .ok()
                    .flatten();
            }
        }
    }

    let retained_credential_ref = match route_state {
        Ok(route) => {
            let container_host = RadioId::new(active.resources.container_name.clone())?;
            let expectation = RetainedRadioRouteExpectation {
                project_id: project_id.clone(),
                environment_id: environment_id.clone(),
                maximum_environment_generation: active.environment_generation(),
                maximum_process_generation: observed_process_generation
                    .or(active.app_server_process_generation()),
                container_host,
            };
            match retained_radio_credential(&expectation, route.as_ref()) {
                Ok(credential_ref) => credential_ref,
                Err(_) => {
                    return Ok(RemoteLifecycleReconciliation {
                        app_server_process_generation: observed_process_generation,
                        retained_credential_ref: None,
                        radio_route_unavailable: true,
                    });
                }
            }
        }
        Err(_) => None,
    };
    Ok(RemoteLifecycleReconciliation {
        app_server_process_generation: observed_process_generation,
        retained_credential_ref,
        radio_route_unavailable,
    })
}

fn retained_radio_credential(
    expected: &RetainedRadioRouteExpectation,
    route: Option<&HubEnvironmentRoute>,
) -> Result<Option<RadioId>, RadioError> {
    let Some(route) = route else {
        return Ok(None);
    };
    let app_server_instance_id = RadioId::new(format!("app-server-{}", expected.environment_id))?;
    let same_compute_generation =
        route.environment_generation == expected.maximum_environment_generation;
    let valid = route.project_id == expected.project_id
        && route.environment_id == expected.environment_id
        && route.route_generation > 0
        && route.environment_generation > 0
        && route.environment_generation <= expected.maximum_environment_generation
        && route.app_server_instance_id == app_server_instance_id
        && route.app_server_process_generation > 0
        && (!same_compute_generation
            || (route.session.host == expected.container_host
                && expected
                    .maximum_process_generation
                    .is_some_and(|maximum| route.app_server_process_generation <= maximum)));
    if !valid {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "the retained lifecycle route does not match the active environment",
        ));
    }
    Ok(same_compute_generation.then(|| route.session.credential_ref.clone()))
}

pub(crate) fn prepare_environment_credential(
    configuration: &ConfigurationDocument,
    environment_id: &Id,
    environment_generation: u64,
    retained_credential_ref: Option<&RadioId>,
) -> Result<Option<RadioEnvironmentCredential>, CommandError> {
    if !configuration.radio_enabled() {
        return Ok(None);
    }
    let system = ensure_radio_system(None)?;
    let status = admin_json::<Value>(&system, ["status"], None)?;
    let Some(HubAdminResult::Status { status }) = status.result else {
        return Err(HostControlError::backend_failure(false).into());
    };
    if status.panic_locked {
        return Err(radio_error(
            RadioErrorCode::Disabled,
            "Radio is panic-locked and cannot be enabled by project launch",
        )
        .into());
    }
    if !status.enabled {
        install_credentials_and_enable(&system, configuration)?;
    }

    let credential_ref = retained_credential_ref
        .cloned()
        .unwrap_or(environment_credential_ref(
            environment_id,
            environment_generation,
        )?);
    let body = json!({ "credentialRef": &credential_ref });
    let response = admin_json(&system, ["ensure-environment-credential"], Some(&body))?;
    let Some(HubAdminResult::EnvironmentCredential {
        credential_ref: returned_ref,
        public_key,
    }) = response.result
    else {
        return Err(HostControlError::backend_failure(false).into());
    };
    if returned_ref != credential_ref || public_key.len() > 1024 {
        return Err(HostControlError::backend_failure(false).into());
    }
    Ok(Some(RadioEnvironmentCredential {
        credential_ref,
        public_key: public_key.into_bytes(),
    }))
}

fn existing_environment_route(
    system: &DockerRadioSystem,
    environment_id: &RadioId,
) -> Result<Option<HubEnvironmentRoute>, CommandError> {
    let query = json!({ "environmentId": environment_id });
    match admin_json(system, ["get-environment"], Some(&query))?.result {
        Some(HubAdminResult::EnvironmentRoute { route }) => Ok(route.map(|route| *route)),
        _ => Err(HostControlError::backend_failure(false).into()),
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn register_environment(
    credential: &RadioEnvironmentCredential,
    project_id: &str,
    environment_id: &Id,
    environment_generation: u64,
    plan_fingerprint: &Digest,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
    ready: &DockerDesktopSshReady,
    set_as_default: bool,
) -> Result<(), CommandError> {
    let system = radio_system()?;
    let project_id = RadioId::new(project_id.to_owned())?;
    let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
    let existing = existing_environment_route(&system, &environment_id)?;
    if existing
        .as_ref()
        .is_some_and(|route| route.project_id != project_id)
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment identity is already registered to another project",
        )
        .into());
    }

    let radio_endpoint = ready
        .radio_endpoint
        .as_ref()
        .ok_or_else(|| HostControlError::invalid("Radio SSH endpoint is unavailable"))?;
    let host = RadioId::new(radio_endpoint.host.clone())?;
    let user = RadioId::new(radio_endpoint.runtime_user.as_str().to_owned())?;
    let session = HubEnvironmentSessionRoute {
        host: host.clone(),
        port: radio_endpoint.port,
        user,
        credential_ref: credential.credential_ref.clone(),
    };
    if existing
        .as_ref()
        .is_none_or(|route| route.session.credential_ref != credential.credential_ref)
    {
        let known_host = json!({
            "credentialRef": &credential.credential_ref,
            "host": &host,
            "port": radio_endpoint.port,
            "hostPublicKey": &ready.host_public_key,
        });
        admin_json(
            &system,
            ["install-environment-known-host"],
            Some(&known_host),
        )?;
    } else if existing
        .as_ref()
        .is_some_and(|route| route.session != session)
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "active environment SSH endpoint changed without a compute generation change",
        )
        .into());
    }

    let driver_compatibility = accepted_driver_compatibility(
        &runtime.release,
        &runtime.runtime_digest,
        match runtime.architecture {
            DockerHostArchitecture::Amd64 => DriverArchitecture::LinuxAmd64,
            DockerHostArchitecture::Arm64 => DriverArchitecture::LinuxArm64,
        },
    )?;
    let expected_route_generation = existing.as_ref().map(|route| route.route_generation);
    let route_generation = expected_route_generation
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| HostControlError::backend_failure(false))?;
    let route = HubEnvironmentRoute {
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
        route_generation,
        environment_generation,
        app_server_instance_id: RadioId::new(process.app_server_instance_id.as_str().to_owned())?,
        app_server_process_generation: process.process_generation,
        plan_fingerprint: plan_fingerprint.clone(),
        driver_compatibility,
        session,
    };
    let mut comparable = route.clone();
    if let Some(existing) = &existing {
        comparable.route_generation = existing.route_generation;
    }
    if existing.as_ref() != Some(&comparable) {
        let body = json!({
            "expectedRouteGeneration": expected_route_generation,
            "route": route,
        });
        admin_json(&system, ["register-environment"], Some(&body))?;
    }
    if set_as_default {
        let body = json!({
            "projectId": project_id,
            "environmentId": environment_id,
        });
        admin_json(&system, ["set-default-environment"], Some(&body))?;
    }
    Ok(())
}

/// Project an already-provisioned environment into the optional
/// Runtime Controller. The controller is an opt-in installation service, so a
/// stopped or absent controller leaves the normal launch path unchanged.
pub(crate) fn register_remote_lifecycle_profile(
    credential: &RadioEnvironmentCredential,
    project_id: &str,
    active: &runtime::ActiveDockerEnvironment,
    process: &AppServerProcess,
    desktop_authorized_public_key: &[u8],
    ssh: &DockerDesktopSshReady,
) -> Result<RemoteLifecycleRegistration, CommandError> {
    let system = radio_system()?;
    match system.runtime_controller_status() {
        Ok(DockerRadioHubStatus::Healthy) => {}
        Ok(DockerRadioHubStatus::Absent) => return Ok(RemoteLifecycleRegistration::Disabled),
        Ok(DockerRadioHubStatus::Starting | DockerRadioHubStatus::Unhealthy) => {
            return Ok(RemoteLifecycleRegistration::Unavailable);
        }
        Err(error) => return Err(error.into()),
    }

    let project_id = RadioId::new(project_id.to_owned())?;
    let environment_id = RadioId::new(active.resources.environment_id.as_str().to_owned())?;
    let query = json!({
        "projectId": &project_id,
        "environmentId": &environment_id,
    });
    let current = match admin_json(&system, ["get-lifecycle-profile"], Some(&query))? {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::LifecycleProfile { profile }),
            error: None,
        } => profile.map(|profile| *profile),
        _ => return Err(HostControlError::backend_failure(false).into()),
    };
    let resource_set_fingerprint =
        DockerRuntimeRealization::fingerprint_imported_resources(&active.resources)?;
    let (expected_profile_generation, hub_profile) = next_lifecycle_profile(
        &project_id,
        &active.resources.environment_id,
        active.plan_fingerprint(),
        &resource_set_fingerprint,
        &credential.credential_ref,
        current.as_ref(),
    )?;

    let runtime_id = Id::new(LOCAL_RUNTIME_ID)?;
    let core_project_id = Id::new(project_id.as_str().to_owned())?;
    let core_profile_id = Id::new(hub_profile.profile_id.as_str().to_owned())?;
    let realization = DockerRuntimeRealization {
        contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.to_owned(),
        runtime_id: runtime_id.clone(),
        project_id: core_project_id.clone(),
        profile_id: core_profile_id.clone(),
        profile_generation: hub_profile.profile_generation,
        target_fingerprint: active.provider.target().fingerprint().clone(),
        plan_fingerprint: active.plan_fingerprint().clone(),
        resource_set_fingerprint,
    };
    let project_quota = runtime_controller_project_quota(&system)?;
    let profile = RegisteredEnvironmentProfile {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        profile_id: core_profile_id.clone(),
        runtime_id,
        project_id: core_project_id,
        generation: hub_profile.profile_generation,
        backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND)?,
        realization_digest: realization.digest()?,
        project_quota,
    };
    let readiness = DockerEnvironmentReadinessRegistration::new(
        process,
        ssh,
        desktop_authorized_public_key,
        &credential.public_key,
    )?;
    let app_server_process_generation = readiness.app_server_process_generation;
    let response = system.controller_admin(&DockerControllerAdminRequest::ImportEnvironment {
        profile,
        realization,
        environment_generation: active.environment_generation(),
        readiness,
        resources: Box::new(active.resources.clone()),
    })?;
    match response {
        DockerControllerAdminResponse::Registered {
            profile_id,
            profile_generation,
            app_server_process_generation: registered_process_generation,
        } if profile_id == core_profile_id
            && profile_generation == hub_profile.profile_generation
            && registered_process_generation == app_server_process_generation => {}
        DockerControllerAdminResponse::InstallationQuota { .. }
        | DockerControllerAdminResponse::Registered { .. }
        | DockerControllerAdminResponse::Failed { .. } => {
            return Err(HostControlError::backend_failure(false).into());
        }
    }

    let body = json!({
        "expectedProfileGeneration": expected_profile_generation,
        "profile": hub_profile,
    });
    match admin_json(&system, ["register-lifecycle-profile"], Some(&body))? {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::Accepted { action }),
            error: None,
        } if action == "register-lifecycle-profile" => {}
        _ => return Err(HostControlError::backend_failure(false).into()),
    }

    Ok(RemoteLifecycleRegistration::Ready)
}

fn next_lifecycle_profile(
    project_id: &RadioId,
    environment_id: &Id,
    plan_fingerprint: &Digest,
    resource_set_fingerprint: &Digest,
    environment_credential_ref: &RadioId,
    current: Option<&HubLifecycleProfile>,
) -> Result<(Option<u64>, HubLifecycleProfile), RadioError> {
    let runtime_id = RadioId::new(LOCAL_RUNTIME_ID)?;
    let identity = Digest::of_text(&format!(
        "spacesuit-runtime-profile/v1:{}:{}",
        project_id.as_str(),
        environment_id.as_str(),
    ));
    let canonical_profile_id =
        RadioId::new(format!("runtime-profile-{}", &identity.as_str()[7..31]))?;
    let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
    let (expected_profile_generation, profile_generation) = match current {
        None => (None, 1),
        Some(current)
            if current.project_id == *project_id
                && current.runtime_id == runtime_id
                && current.profile_id == canonical_profile_id
                && current.environment_id == environment_id =>
        {
            let generation = if current.plan_fingerprint == *plan_fingerprint
                && current.resource_set_fingerprint == *resource_set_fingerprint
                && current.environment_credential_ref == *environment_credential_ref
            {
                current.profile_generation
            } else {
                current.profile_generation.checked_add(1).ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Conflict,
                        "lifecycle profile generation is exhausted",
                    )
                })?
            };
            (Some(current.profile_generation), generation)
        }
        Some(_) => {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                "lifecycle profile immutable identity changed",
            ));
        }
    };
    Ok((
        expected_profile_generation,
        HubLifecycleProfile {
            project_id: project_id.clone(),
            runtime_id,
            profile_id: canonical_profile_id,
            profile_generation,
            environment_id,
            plan_fingerprint: plan_fingerprint.clone(),
            resource_set_fingerprint: resource_set_fingerprint.clone(),
            environment_credential_ref: environment_credential_ref.clone(),
        },
    ))
}

fn runtime_controller_project_quota(
    system: &DockerRadioSystem,
) -> Result<RuntimeControllerQuota, HostControlError> {
    validated_runtime_controller_project_quota(
        system.controller_admin(&DockerControllerAdminRequest::QueryInstallationQuota)?,
    )
}

fn validated_runtime_controller_project_quota(
    response: DockerControllerAdminResponse,
) -> Result<RuntimeControllerQuota, HostControlError> {
    match response {
        DockerControllerAdminResponse::InstallationQuota { quota } => {
            quota.validate()?;
            Ok(quota)
        }
        DockerControllerAdminResponse::Registered { .. }
        | DockerControllerAdminResponse::Failed { .. } => {
            Err(HostControlError::backend_failure(false))
        }
    }
}

fn install_credentials_and_enable(
    system: &DockerRadioSystem,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    let configured = configuration.radio_slack_credentials().ok_or_else(|| {
        radio_error(
            RadioErrorCode::InvalidState,
            "Slack credentials are absent from the Radio configuration",
        )
    })?;
    let app_token = resolve_configured_secret(&configured.app_token)?;
    let bot_token = resolve_configured_secret(&configured.bot_token)?;
    let body = SlackCredentialInstall {
        credential_ref: DEFAULT_SLACK_CREDENTIAL_REF,
        app_token: &app_token,
        bot_token: &bot_token,
    };
    admin_json(system, ["install-slack-credentials"], Some(&body))?;
    admin_json::<Value>(system, ["enable"], None)?;
    Ok(())
}

fn environment_credential_ref(
    environment_id: &Id,
    environment_generation: u64,
) -> Result<RadioId, RadioError> {
    if environment_generation == 0 {
        return Err(radio_error(
            RadioErrorCode::Malformed,
            "environment generation cannot be zero",
        ));
    }
    RadioId::new(format!(
        "environment-{}-generation-{environment_generation}",
        environment_id.as_str()
    ))
}

fn status() -> Result<(), CommandError> {
    let system = radio_system()?;
    match system.hub_status()? {
        DockerRadioHubStatus::Absent => println!("Radio Hub is not installed."),
        DockerRadioHubStatus::Starting => println!("Radio Hub is starting."),
        DockerRadioHubStatus::Unhealthy => println!("Radio Hub is stopped or unhealthy."),
        DockerRadioHubStatus::Healthy => {
            let value = admin_json::<Value>(&system, ["status"], None)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&value)
                    .map_err(|_| HostControlError::backend_failure(false))?
            );
        }
    }
    Ok(())
}

fn register_provider(command: RegisterProviderCommand) -> Result<(), CommandError> {
    let registration = HubProviderRegistration {
        provider_registration_id: id(command.provider_registration_id)?,
        provider_kind: id(command.provider_kind)?,
        installation_id: id(command.installation_id)?,
        tenant_id: id(command.tenant_id)?,
        application_id: id(command.application_id)?,
        owner_user_id: id(command.owner_user_id)?,
        credential_ref: id(command.credential_ref)?,
    };
    admin_json(&radio_system()?, ["register-provider"], Some(&registration))?;
    println!("Radio provider registered.");
    Ok(())
}

fn register_project_channel(command: RegisterProjectChannelCommand) -> Result<(), CommandError> {
    let authorized_principals = command
        .authorized_principals
        .into_iter()
        .map(id)
        .collect::<Result<BTreeSet<_>, _>>()?;
    let route = HubProjectRoute {
        project_id: id(command.project_id)?,
        display_name: Some(command.project_name),
        project_channel_registration_id: id(command.registration_id)?,
        provider_registration_id: id(command.provider_registration_id)?,
        conversation_id: id(command.channel_id)?,
        default_environment_id: command.default_environment_id.map(id).transpose()?,
        notification_policy: command.notifications.into(),
        authorized_principals,
    };
    admin_json(&radio_system()?, ["register-project-channel"], Some(&route))?;
    println!("Project channel registered.");
    Ok(())
}

fn detach_project_channel(command: DetachProjectChannelCommand) -> Result<(), CommandError> {
    let body = json!({ "projectId": id(command.project_id)? });
    admin_json(&radio_system()?, ["detach-project-channel"], Some(&body))?;
    println!("Project channel detached.");
    Ok(())
}

fn set_project_notifications(command: SetProjectNotificationsCommand) -> Result<(), CommandError> {
    let body = json!({
        "projectId": id(command.project_id)?,
        "policy": ProjectNotificationPolicy::from(command.policy),
    });
    admin_json(
        &radio_system()?,
        ["set-project-notification-policy"],
        Some(&body),
    )?;
    println!("Project notification policy updated.");
    Ok(())
}

fn stop() -> Result<(), CommandError> {
    radio_system()?.stop_hub()?;
    println!("Radio Hub stopped; its bounded state and secrets were retained.");
    Ok(())
}

fn mode_action(action: &'static str) -> Result<(), CommandError> {
    admin_json::<Value>(&radio_system()?, [action], None)?;
    if action == "panic" {
        println!("Radio is panic-locked.");
    } else {
        println!("Radio is disabled.");
    }
    Ok(())
}

fn radio_system() -> Result<DockerRadioSystem, CommandError> {
    Ok(DockerRadioSystem::open(
        runtime::selected_docker_target()?,
        radio_system_root()?,
    )?)
}

pub(crate) fn remove_hub_runtime() -> Result<(), CommandError> {
    radio_system()?.remove_hub_runtime().map_err(Into::into)
}

pub(crate) fn remove_runtime_controller() -> Result<(), CommandError> {
    radio_system()?
        .remove_runtime_controller()
        .map_err(Into::into)
}

pub(crate) fn remove_all_system_runtimes() -> Result<(), CommandError> {
    radio_system()?.remove_all_runtimes().map_err(Into::into)
}

fn ensure_radio_system(image: Option<&str>) -> Result<DockerRadioSystem, CommandError> {
    let system = radio_system()?;
    let ensured = system.ensure_hub(image)?;
    let recovery_required = ensured.project_control_recovery_required();
    reconcile_recorded_project_controls(
        recovery_required,
        recorded_docker_resources,
        |resources| {
            system.reattach_project_controls(resources)?;
            Ok(())
        },
        || {
            system.complete_project_control_recovery(&ensured)?;
            Ok(())
        },
    )?;
    Ok(system)
}

fn reconcile_recorded_project_controls<R, E>(
    recovery_required: bool,
    recorded_resources: impl FnOnce() -> Result<Vec<R>, E>,
    reattach: impl FnOnce(&[R]) -> Result<(), E>,
    complete: impl FnOnce() -> Result<(), E>,
) -> Result<(), E> {
    if !recovery_required {
        return Ok(());
    }
    let resources = recorded_resources()?;
    reattach(&resources)?;
    complete()
}

fn recorded_docker_resources() -> Result<Vec<DockerResourceSet>, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let mut resources = Vec::new();
    for project_id in store.project_ids()? {
        for environment_id in store.environment_ids(&project_id)? {
            let Some(state) = store.read_environment(&project_id, &environment_id)? else {
                continue;
            };
            if state.lifecycle == LifecycleState::Absent {
                continue;
            }
            let Some(reference) = state.image.as_ref().map(|image| &image.evidence) else {
                continue;
            };
            if reference.record_type.as_str() != "docker-operation-record" {
                continue;
            }
            let record = runtime::load_docker_operation_record(&store, &state)?;
            resources.push(record.resources().clone());
        }
    }
    Ok(resources)
}

fn radio_system_root() -> Result<PathBuf, RadioError> {
    dirs::data_local_dir()
        .map(|root| root.join("spacesuit").join("system"))
        .filter(|root| root.is_absolute())
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Storage,
                "the local Spacesuit system directory is unavailable",
            )
        })
}

fn admin_json<T: Serialize>(
    system: &DockerRadioSystem,
    arguments: impl IntoIterator<Item = &'static str>,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    let body = match body {
        Some(value) => Zeroizing::new(
            serde_json::to_vec(value).map_err(|_| HostControlError::backend_failure(false))?,
        ),
        None => Zeroizing::new(Vec::new()),
    };
    let response = system.hub_admin(arguments, body)?;
    if response.len() > MAX_ADMIN_RESPONSE_BYTES {
        return Err(HostControlError::backend_failure(false).into());
    }
    serde_json::from_slice(&response).map_err(|_| HostControlError::backend_failure(false).into())
}

fn resolve_configured_secret(
    source: &ConfiguredSecretValue,
) -> Result<Zeroizing<String>, RadioError> {
    let value = match source {
        ConfiguredSecretValue::Literal(value) => value.clone(),
        ConfiguredSecretValue::Environment(name) => std::env::var(name).map_err(|_| {
            radio_error(
                RadioErrorCode::ProviderUnavailable,
                "configured Radio environment secret is unavailable",
            )
        })?,
        ConfiguredSecretValue::OnePassword(reference) => resolve_one_password(reference)?,
    };
    Ok(Zeroizing::new(value))
}

fn resolve_one_password(reference: &str) -> Result<String, RadioError> {
    let mut command = NativeCommand::new("op")
        .map_err(|_| secret_resolution_error())?
        .args([OsString::from("read"), OsString::from(reference)]);
    for name in ["PATH", "PATHEXT", "SystemRoot", "HOME", "USERPROFILE"] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    let limits = SupervisionLimits::new(8 * 1024, 8 * 1024, Duration::from_secs(30))
        .map_err(|_| secret_resolution_error())?;
    let outcome = command
        .run_supervised(None, limits, CancellationToken::default())
        .map_err(|_| secret_resolution_error())?;
    if outcome.termination != SupervisedTermination::Natural
        || outcome.process != (NativeProcessTermination::Exit { exit_code: 0 })
        || outcome.stdout.len() > 4098
    {
        return Err(secret_resolution_error());
    }
    let mut output = Zeroizing::new(outcome.stdout);
    let value = std::str::from_utf8(&output)
        .map_err(|_| secret_resolution_error())?
        .trim_end_matches(['\r', '\n'])
        .to_owned();
    output.fill(0);
    if value.is_empty() {
        return Err(secret_resolution_error());
    }
    Ok(value)
}

fn secret_resolution_error() -> RadioError {
    radio_error(
        RadioErrorCode::ProviderUnavailable,
        "configured 1Password Radio secret could not be resolved",
    )
}

fn id(value: String) -> Result<RadioId, RadioError> {
    RadioId::new(value)
}

fn radio_error(code: RadioErrorCode, message: &'static str) -> RadioError {
    RadioError::new(code, false, message)
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeSet,
    };

    use clap::Parser;
    use spacesuit_core::{
        configuration::Digest, host_control::Id, runtime_control::RuntimeControllerQuota,
    };
    use spacesuit_provider_docker::DockerControllerAdminResponse;
    use spacesuit_radio::{
        DriverArchitecture, HubEnvironmentRoute, HubEnvironmentSessionRoute, HubLifecycleProfile,
        RadioErrorCode, RadioId, accepted_driver_compatibility,
    };

    use super::{
        NotificationPolicyArgument, RetainedRadioRouteExpectation, environment_credential_ref,
        next_lifecycle_profile, reconcile_recorded_project_controls, retained_radio_credential,
        validated_runtime_controller_project_quota,
    };
    use crate::commands::Cli;

    #[test]
    fn project_registration_defaults_to_attention_and_completion_notifications() {
        assert_eq!(
            NotificationPolicyArgument::default(),
            NotificationPolicyArgument::NeedsAttentionAndCompletion
        );
    }

    #[test]
    fn one_shot_hub_actions_parse() {
        for action in ["ensure", "enable", "status", "stop", "disable", "panic"] {
            assert!(Cli::try_parse_from(["spacesuit", "radio", action]).is_ok());
        }
        for action in ["enable", "disable", "status"] {
            assert!(
                Cli::try_parse_from(["spacesuit", "radio", "remote-lifecycle", action]).is_ok(),
                "remote-lifecycle action {action} did not parse",
            );
        }
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "remote-lifecycle",
                "enable",
                "--image",
                "example.test/spacesuit-runtime-controller:v1",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "remote-lifecycle",
                "disable",
                "--image",
                "example.test/not-accepted:v1",
            ])
            .is_err()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "detach-project-channel",
                "--project-id",
                "project-1",
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit",
                "radio",
                "register-project-channel",
                "--project-id",
                "project-1",
                "--project-name",
                "Spacesuit",
                "--registration-id",
                "registration-1",
                "--provider-registration-id",
                "provider-1",
                "--channel-id",
                "channel-1",
                "--authorized-principal",
                "owner-1",
            ])
            .is_ok()
        );
        for policy in ["off", "needs-attention", "needs-attention-and-completion"] {
            assert!(
                Cli::try_parse_from([
                    "spacesuit",
                    "radio",
                    "set-project-notifications",
                    "--project-id",
                    "project-1",
                    "--policy",
                    policy,
                ])
                .is_ok(),
                "notification policy {policy} did not parse",
            );
        }
    }

    #[test]
    fn partial_project_control_recovery_retries_without_rescanning_after_completion() {
        let pending = Cell::new(true);
        let fail_second_once = Cell::new(true);
        let scans = Cell::new(0);
        let attached = RefCell::new(BTreeSet::new());

        let first = reconcile_recorded_project_controls(
            pending.get(),
            || {
                scans.set(scans.get() + 1);
                Ok::<_, &'static str>(vec!["project-a", "project-b"])
            },
            |resources| {
                for resource in resources {
                    if *resource == "project-b" && fail_second_once.replace(false) {
                        return Err("transient attachment failure");
                    }
                    attached.borrow_mut().insert(*resource);
                }
                Ok(())
            },
            || {
                pending.set(false);
                Ok(())
            },
        );
        assert_eq!(first, Err("transient attachment failure"));
        assert!(pending.get());
        assert_eq!(*attached.borrow(), BTreeSet::from(["project-a"]));

        reconcile_recorded_project_controls(
            pending.get(),
            || {
                scans.set(scans.get() + 1);
                Ok::<_, &'static str>(vec!["project-a", "project-b"])
            },
            |resources| {
                attached.borrow_mut().extend(resources.iter().copied());
                Ok(())
            },
            || {
                pending.set(false);
                Ok(())
            },
        )
        .unwrap();
        assert!(!pending.get());
        assert_eq!(
            *attached.borrow(),
            BTreeSet::from(["project-a", "project-b"])
        );

        reconcile_recorded_project_controls(
            pending.get(),
            || -> Result<Vec<&str>, &str> { panic!("completed recovery must not rescan records") },
            |_| panic!("completed recovery must not inspect Docker attachments"),
            || panic!("completed recovery must not rewrite the marker"),
        )
        .unwrap();
        assert_eq!(scans.get(), 2);
    }

    #[test]
    fn environment_credentials_rotate_only_with_compute_generation() {
        let environment = Id::new("project-review-a").unwrap();
        let first = environment_credential_ref(&environment, 1).unwrap();
        let same = environment_credential_ref(&environment, 1).unwrap();
        let replacement = environment_credential_ref(&environment, 2).unwrap();
        assert_eq!(first, same);
        assert_ne!(first, replacement);
        assert!(environment_credential_ref(&environment, 0).is_err());
    }

    fn retained_route_fixture() -> (HubEnvironmentRoute, HubLifecycleProfile) {
        let project_id = RadioId::new("project-1").unwrap();
        let environment_id = RadioId::new("environment-1").unwrap();
        let credential_ref = RadioId::new("credential-1").unwrap();
        let plan_fingerprint = Digest::of_text("retained-plan");
        let resource_set_fingerprint = Digest::of_text("retained-resources");
        let route = HubEnvironmentRoute {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
            route_generation: 1,
            environment_generation: 1,
            app_server_instance_id: RadioId::new("app-server-environment-1").unwrap(),
            app_server_process_generation: 1,
            plan_fingerprint: plan_fingerprint.clone(),
            driver_compatibility: accepted_driver_compatibility(
                "0.151.0",
                &Digest::of_text("runtime"),
                DriverArchitecture::LinuxAmd64,
            )
            .unwrap(),
            session: HubEnvironmentSessionRoute {
                host: RadioId::new("environment-container").unwrap(),
                port: 2222,
                user: RadioId::new("developer").unwrap(),
                credential_ref: credential_ref.clone(),
            },
        };
        let profile = HubLifecycleProfile {
            project_id,
            runtime_id: RadioId::new("local-runtime").unwrap(),
            profile_id: RadioId::new("profile-1").unwrap(),
            profile_generation: 2,
            environment_id,
            plan_fingerprint,
            resource_set_fingerprint,
            environment_credential_ref: credential_ref,
        };
        (route, profile)
    }

    fn retained_route_expectation() -> RetainedRadioRouteExpectation {
        RetainedRadioRouteExpectation {
            project_id: RadioId::new("project-1").unwrap(),
            environment_id: RadioId::new("environment-1").unwrap(),
            maximum_environment_generation: 2,
            maximum_process_generation: Some(2),
            container_host: RadioId::new("environment-container").unwrap(),
        }
    }

    #[test]
    fn retained_lifecycle_route_rotates_credentials_for_a_stale_generation() {
        let (mut route, _) = retained_route_fixture();
        route.plan_fingerprint = Digest::of_text("newer-local-plan");
        route.session.host = RadioId::new("replacement-container").unwrap();
        let mut expectation = retained_route_expectation();
        expectation.maximum_process_generation = None;
        let credential = retained_radio_credential(&expectation, Some(&route)).unwrap();

        assert_eq!(credential, None);
    }

    #[test]
    fn retained_lifecycle_route_reuses_credentials_for_the_same_generation() {
        let (mut route, _) = retained_route_fixture();
        route.environment_generation = 2;
        route.app_server_process_generation = 2;
        let credential =
            retained_radio_credential(&retained_route_expectation(), Some(&route)).unwrap();

        assert_eq!(credential, Some(RadioId::new("credential-1").unwrap()));
    }

    #[test]
    fn retained_lifecycle_route_rejects_crossed_or_ahead_state() {
        let (route, _) = retained_route_fixture();
        let expectation = retained_route_expectation();

        let mut ahead = route.clone();
        ahead.environment_generation = 3;
        assert!(retained_radio_credential(&expectation, Some(&ahead)).is_err());

        let mut crossed = route;
        crossed.project_id = RadioId::new("other-project").unwrap();
        assert!(retained_radio_credential(&expectation, Some(&crossed)).is_err());
    }

    #[test]
    fn current_radio_route_requires_a_known_process_bound() {
        let (mut route, _) = retained_route_fixture();
        route.environment_generation = 2;
        route.app_server_process_generation = 2;
        let mut expectation = retained_route_expectation();
        expectation.maximum_process_generation = None;

        assert!(retained_radio_credential(&expectation, Some(&route)).is_err());
    }

    #[test]
    fn lifecycle_registration_uses_the_controller_reported_quota() {
        let quota = RuntimeControllerQuota {
            max_environments: 11,
            max_running_environments: 4,
        };
        assert_eq!(
            validated_runtime_controller_project_quota(
                DockerControllerAdminResponse::InstallationQuota { quota }
            )
            .unwrap(),
            quota
        );

        let invalid = RuntimeControllerQuota {
            max_environments: 1,
            max_running_environments: 2,
        };
        assert!(
            validated_runtime_controller_project_quota(
                DockerControllerAdminResponse::InstallationQuota { quota: invalid }
            )
            .is_err()
        );
    }

    #[test]
    fn lifecycle_profile_registration_uses_strict_successor_generations() {
        let project = RadioId::new("project-1").unwrap();
        let environment = Id::new("environment-1").unwrap();
        let credential = RadioId::new("credential-1").unwrap();
        let first_plan = Digest::of_text("plan-1");
        let second_plan = Digest::of_text("plan-2");
        let first_resources = Digest::of_text("resources-1");
        let second_resources = Digest::of_text("resources-2");

        let (expected, first) = next_lifecycle_profile(
            &project,
            &environment,
            &first_plan,
            &first_resources,
            &credential,
            None,
        )
        .unwrap();
        assert_eq!(expected, None);
        assert_eq!(first.profile_generation, 1);

        let (expected, retry) = next_lifecycle_profile(
            &project,
            &environment,
            &first_plan,
            &first_resources,
            &credential,
            Some(&first),
        )
        .unwrap();
        assert_eq!(expected, Some(1));
        assert_eq!(retry, first);

        let (expected, successor) = next_lifecycle_profile(
            &project,
            &environment,
            &second_plan,
            &first_resources,
            &credential,
            Some(&first),
        )
        .unwrap();
        assert_eq!(expected, Some(1));
        assert_eq!(successor.profile_generation, 2);
        assert_eq!(successor.plan_fingerprint, second_plan);
        assert_eq!(successor.profile_id, first.profile_id);

        let (_, resource_successor) = next_lifecycle_profile(
            &project,
            &environment,
            &first_plan,
            &second_resources,
            &credential,
            Some(&first),
        )
        .unwrap();
        assert_eq!(resource_successor.profile_generation, 2);
        assert_eq!(
            resource_successor.resource_set_fingerprint,
            second_resources
        );

        let (_, other_environment) = next_lifecycle_profile(
            &project,
            &Id::new("environment-2").unwrap(),
            &first_plan,
            &first_resources,
            &RadioId::new("credential-2").unwrap(),
            None,
        )
        .unwrap();
        assert_ne!(other_environment.profile_id, first.profile_id);
        assert_ne!(other_environment.environment_id, first.environment_id);
    }

    #[test]
    fn lifecycle_profile_registration_rejects_identity_changes_and_exhaustion() {
        let project = RadioId::new("project-1").unwrap();
        let environment = Id::new("environment-1").unwrap();
        let credential = RadioId::new("credential-1").unwrap();
        let plan = Digest::of_text("plan-1");
        let resources = Digest::of_text("resources-1");
        let (_, mut current) =
            next_lifecycle_profile(&project, &environment, &plan, &resources, &credential, None)
                .unwrap();
        current.profile_id = RadioId::new("other-profile").unwrap();
        assert_eq!(
            next_lifecycle_profile(
                &project,
                &environment,
                &plan,
                &resources,
                &credential,
                Some(&current),
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Conflict
        );

        let (_, mut current) =
            next_lifecycle_profile(&project, &environment, &plan, &resources, &credential, None)
                .unwrap();
        current.runtime_id = RadioId::new("other-runtime").unwrap();
        assert_eq!(
            next_lifecycle_profile(
                &project,
                &environment,
                &plan,
                &resources,
                &credential,
                Some(&current),
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Conflict
        );

        let (_, mut current) =
            next_lifecycle_profile(&project, &environment, &plan, &resources, &credential, None)
                .unwrap();
        current.profile_generation = u64::MAX;
        assert_eq!(
            next_lifecycle_profile(
                &project,
                &environment,
                &Digest::of_text("changed-plan"),
                &resources,
                &credential,
                Some(&current),
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Conflict
        );
    }
}
