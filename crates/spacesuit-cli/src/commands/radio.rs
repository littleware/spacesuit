use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::PathBuf,
    time::{Duration, Instant},
};

use clap::{Args, Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::{Value, json};
use spacesuit_core::{
    configuration::{ConfigurationDocument, ConfiguredSecretValue, Digest},
    host_control::{HostControlError, Id},
    network_control::PrivateControlIngress,
    operations::{LifecycleState, OperationsStore},
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    runtime_control::{
        DeleteClaim, FreshOutcome, RUNTIME_CONTROLLER_CONTRACT_VERSION,
        RegisteredEnvironmentProfile, RuntimeControllerControlFailure,
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
        RuntimeControllerEnvironmentCapability, RuntimeControllerErrorCode,
        RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerQuota,
        RuntimeControllerReceipt, RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest,
        RuntimeControllerRequest,
    },
};
use spacesuit_provider_docker::{
    AppServerProcess, CodexRuntimeIdentity, DOCKER_RUNTIME_BACKEND_KIND,
    DOCKER_RUNTIME_REALIZATION_VERSION, DockerControllerAdminRequest,
    DockerControllerAdminResponse, DockerControllerUnregistrationFences, DockerDesktopSshReady,
    DockerEnvironmentReadinessRegistration, DockerFreshEnvironmentImport, DockerFreshHostResult,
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
const LIFECYCLE_RECONCILIATION_ATTEMPTS: usize = 3;
const LIFECYCLE_RETRY_DELAY: Duration = Duration::from_millis(25);
const HUB_QUIESCENCE_TIMEOUT: Duration = Duration::from_secs(150);
const HUB_QUIESCENCE_MAX_DELAY: Duration = Duration::from_secs(1);

/// Configure and operate the installation-scoped Radio Hub.
#[derive(Clone, Debug, Eq, PartialEq, Args)]
pub struct RadioCommand {
    #[command(subcommand)]
    action: RadioAction,
}

#[derive(Clone, Debug, Eq, PartialEq, Subcommand)]
enum RadioAction {
    /// Register templates and run the optional native Fresh worker.
    Fresh(super::fresh::FreshCommand),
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
    /// Select the Radio Hub image until a later explicit override.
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
    /// Select the Runtime Controller image until a later explicit override.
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

#[derive(Clone, Debug, serde::Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RadioEnvironmentCredential {
    pub credential_ref: RadioId,
    pub public_key: Vec<u8>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RemoteLifecycleReconciliation {
    pub app_server_process_generation: Option<u64>,
    pub retained_credential_ref: Option<RadioId>,
    retained_route: Option<HubEnvironmentRoute>,
}

impl RemoteLifecycleReconciliation {
    /// A Controller observation records the last process generation, including
    /// when Docker is running but its app-server has disappeared. Retire remote
    /// authority before the local launcher replaces that missing process.
    pub(crate) fn prepare_local_app_server_start(
        &self,
        active: &mut runtime::ActiveDockerEnvironment,
    ) -> Result<(), CommandError> {
        self.prepare_local_app_server_start_at_generation(active, active.environment_generation())
    }

    fn prepare_local_app_server_start_at_generation(
        &self,
        active: &mut runtime::ActiveDockerEnvironment,
        registered_environment_generation: u64,
    ) -> Result<(), CommandError> {
        if active.resources.private_control_ingress.is_none() {
            let system = radio_system()?;
            unregister_controller_environment(
                &system,
                &active.resources.owner_id,
                &active.resources.environment_id,
                registered_environment_generation,
                active.runtime_controller_registration(),
            )?;
            return active.complete_runtime_controller_unregistration();
        }
        with_hub_lifecycle_reconciliation(|system, transport| {
            let environment_id = RadioId::new(active.resources.environment_id.as_str().to_owned())?;
            let current = existing_environment_route_via(system, transport, &environment_id)?;
            require_unchanged_recovery_route(self.retained_route.as_ref(), current.as_ref())?;
            if let Some(route) = &current {
                mark_environment_route_unavailable(system, transport, route)?;
            }
            unregister_controller_environment(
                system,
                &active.resources.owner_id,
                &active.resources.environment_id,
                registered_environment_generation,
                active.runtime_controller_registration(),
            )?;
            active.complete_runtime_controller_unregistration()
        })
    }
}

fn require_unchanged_recovery_route(
    expected: Option<&HubEnvironmentRoute>,
    current: Option<&HubEnvironmentRoute>,
) -> Result<(), CommandError> {
    if current != expected {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment route changed before local app-server recovery",
        )
        .into());
    }
    Ok(())
}

pub(crate) struct ControllerEnvironmentObservation {
    pub capability: Option<RuntimeControllerEnvironmentCapability>,
    pub receipt: Option<RuntimeControllerReceipt>,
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
    Stopped,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReconciliationTransport {
    Socket,
    OneShot,
}

impl RadioCommand {
    pub fn run(self) -> Result<(), CommandError> {
        if self.action.requires_installation_lock() {
            return with_installation_mutation_lock(|| self.run_unlocked());
        }
        self.run_unlocked()
    }

    fn run_unlocked(self) -> Result<(), CommandError> {
        match self.action {
            RadioAction::Fresh(command) => command.run(),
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

impl RadioAction {
    const fn requires_installation_lock(&self) -> bool {
        !matches!(
            self,
            Self::Status
                | Self::Fresh(_)
                | Self::RemoteLifecycle(RemoteLifecycleCommand {
                    action: RemoteLifecycleAction::Status,
                })
                | Self::Panic
        )
    }
}

pub(crate) fn with_installation_mutation_lock<T>(
    operation: impl FnOnce() -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let store = OperationsStore::for_current_user()?;
    with_installation_mutation_lock_from_store(&store, operation)
}

fn with_installation_mutation_lock_from_store<T>(
    store: &OperationsStore,
    operation: impl FnOnce() -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let _environment_set = store.lock_environment_set()?;
    operation()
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
            DockerRadioHubStatus::Stopped => println!("Runtime Controller is stopped."),
            DockerRadioHubStatus::Starting => println!("Runtime Controller is starting."),
            DockerRadioHubStatus::Healthy => println!("Runtime Controller is healthy."),
            DockerRadioHubStatus::Unhealthy => println!("Runtime Controller is unhealthy."),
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

/// Select the private control route used by every persistent activation.
/// Radio-enabled activation must ensure the Hub before the provider records
/// its network plan; otherwise a later activation could silently remove the
/// route established by `launch`.
pub(crate) fn private_control_ingress_for_activation(
    radio_enabled: bool,
) -> Result<Option<PrivateControlIngress>, CommandError> {
    private_control_ingress_with(radio_enabled, ensure_hub_for_launch)
}

pub(crate) fn private_control_ingress_with(
    radio_enabled: bool,
    ensure_hub: impl FnOnce() -> Result<(), CommandError>,
) -> Result<Option<PrivateControlIngress>, CommandError> {
    if !radio_enabled {
        return Ok(None);
    }
    ensure_hub()?;
    Ok(Some(PrivateControlIngress::radio_hub_ssh()?))
}

/// Retire exact older registration after native compute replacement, or
/// reconcile the native generation after a retained remote restart. Observation
/// adds no lifecycle authority and is accepted only from the exact locally
/// enabled Controller registration. The existing Hub credential remains bound
/// to that retained environment independently of current Controller health.
pub(crate) fn reconcile_remote_lifecycle(
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<RemoteLifecycleReconciliation, CommandError> {
    let system = radio_system()?;
    let project_id = RadioId::new(project_id.to_owned())?;
    let environment_id = RadioId::new(active.resources.environment_id.as_str().to_owned())?;
    let mut reconciliation = RemoteLifecycleReconciliation {
        retained_route: existing_environment_route(&system, &environment_id)?,
        ..RemoteLifecycleReconciliation::default()
    };
    let mut expectation = RetainedRadioRouteExpectation {
        project_id,
        environment_id,
        maximum_environment_generation: active.environment_generation(),
        maximum_process_generation: active.app_server_process_generation(),
        container_host: RadioId::new(active.resources.container_name.clone())?,
    };
    if let Some(registered_generation) = active
        .runtime_controller_registration()
        .superseded_environment_generation(active.environment_generation())
    {
        // Validate the retained route's identity before quiescing it or retiring
        // Controller authority for the replaced compute.
        retained_radio_credential(&expectation, reconciliation.retained_route.as_ref())?;
        reconciliation
            .prepare_local_app_server_start_at_generation(active, registered_generation)?;
    }

    let observed_process_generation = reconcile_local_controller(&system, active)?;

    expectation.maximum_environment_generation = active.environment_generation();
    expectation.maximum_process_generation =
        observed_process_generation.or(active.app_server_process_generation());
    reconciliation.app_server_process_generation = observed_process_generation;
    reconciliation.retained_credential_ref =
        retained_radio_credential(&expectation, reconciliation.retained_route.as_ref())?;
    Ok(reconciliation)
}

/// Remote-only activation shares Controller fencing without using the Hub.
pub(crate) fn reconcile_remote_only_lifecycle(
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<RemoteLifecycleReconciliation, CommandError> {
    let system = radio_system()?;
    let mut reconciliation = RemoteLifecycleReconciliation::default();
    if let Some(generation) = active
        .runtime_controller_registration()
        .superseded_environment_generation(active.environment_generation())
    {
        reconciliation.prepare_local_app_server_start_at_generation(active, generation)?;
    }
    reconciliation.app_server_process_generation = reconcile_local_controller(&system, active)?;
    Ok(reconciliation)
}

fn reconcile_local_controller(
    system: &DockerRadioSystem,
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<Option<u64>, CommandError> {
    let observation =
        reconcile_registered_controller(active.runtime_controller_registration(), || {
            let transport = controller_reconciliation_transport(system)?;
            observe_controller_registration(
                system,
                transport,
                &active.resources.owner_id,
                &active.resources.environment_id,
            )
        })?;
    match observation {
        Some(observation) if observation.capability.is_none() && observation.receipt.is_none() => {
            let registration = active.runtime_controller_registration().clone();
            unregister_controller_environment(
                system,
                &active.resources.owner_id,
                &active.resources.environment_id,
                active.environment_generation(),
                &registration,
            )?;
            active.complete_runtime_controller_unregistration()?;
            Ok(None)
        }
        Some(observation) => active.reconcile_runtime_controller_state(
            observation.capability.as_ref(),
            observation.receipt.as_ref(),
        ),
        None => Ok(None),
    }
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
    credential_ref: &RadioId,
    retained: bool,
    observed: Option<&DockerDesktopSshReady>,
) -> Result<Option<RadioEnvironmentCredential>, CommandError> {
    if !configuration.radio_enabled() {
        return Ok(None);
    }
    let system = ensure_radio_system(None)?;
    let status = match reconciliation_admin_json::<Value>(&system, "status", None)? {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::Status { status }),
            error: None,
        } => status,
        _ => return Err(HostControlError::backend_failure(false).into()),
    };
    if status.panic_locked {
        return Err(radio_error(
            RadioErrorCode::Disabled,
            "Radio is panic-locked and cannot be enabled by project launch",
        )
        .into());
    }
    if !status.enabled {
        install_credentials(&system, configuration)?;
        require_accepted_action(
            reconciliation_admin_json::<Value>(&system, "enable-for-launch", None)?,
            "enable-for-launch",
        )?;
    }

    let known_host = observed.map(|ready| {
        let endpoint = ready.radio_endpoint.as_ref().ok_or_else(|| HostControlError::backend_failure(false))?;
        Ok::<_, HostControlError>(json!({"host": endpoint.host, "port": endpoint.port, "hostPublicKey": ready.host_public_key}))
    }).transpose()?;
    let body =
        json!({ "credentialRef": credential_ref, "retained": retained, "knownHost": known_host });
    let response =
        reconciliation_admin_json(&system, "ensure-environment-credential", Some(&body))?;
    let (returned_ref, public_key) = match response {
        HubAdminResponse {
            ok: true,
            result:
                Some(HubAdminResult::EnvironmentCredential {
                    credential_ref,
                    public_key,
                }),
            error: None,
        } => (credential_ref, public_key),
        _ => return Err(HostControlError::backend_failure(false).into()),
    };
    if (&returned_ref != credential_ref
        && returned_ref != spacesuit_radio::environment_credential_replacement_ref(credential_ref)?)
        || public_key.len() > 1024
    {
        return Err(HostControlError::backend_failure(false).into());
    }
    Ok(Some(RadioEnvironmentCredential {
        credential_ref: returned_ref,
        public_key: public_key.into_bytes(),
    }))
}

pub(crate) fn ensure_project_for_launch(
    configuration: &ConfigurationDocument,
    project: &str,
) -> Result<(), CommandError> {
    if !configuration.radio_enabled() {
        return Ok(());
    }
    let system = ensure_radio_system(None)?;
    let status = reconciliation_admin_json::<Value>(&system, "status", None)?;
    if !matches!(status.result, Some(HubAdminResult::Status { ref status }) if !status.panic_locked)
    {
        return Err(radio_error(RadioErrorCode::Disabled, "Radio is panic-locked").into());
    }
    install_credentials(&system, configuration)?;
    require_accepted_action(
        reconciliation_admin_json::<Value>(&system, "enable-for-launch", None)?,
        "enable-for-launch",
    )?;
    let configured = configuration.radio_slack_credentials().ok_or_else(|| {
        radio_error(
            RadioErrorCode::InvalidState,
            "Slack credentials are absent from the Radio configuration",
        )
    })?;
    let project = RadioId::new(project.to_owned())?;
    let request = json!({"projectId": project, "credentialRef": DEFAULT_SLACK_CREDENTIAL_REF, "ownerUserId": configured.owner_user_id});
    let mut response = reconciliation_admin_json(&system, "ensure-project-setup", Some(&request))?;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        match response {
            HubAdminResponse {
                ok: true,
                result: Some(HubAdminResult::ProjectSetup { setup: Some(setup) }),
                error: None,
            } if setup.project_id == project => {
                if setup.ready {
                    return Ok(());
                }
                if let Some(failure) = setup.failure {
                    let message = match failure {
                        spacesuit_radio::HubProjectSetupFailure::Credentials => {
                            "Configured Slack credentials or grants were rejected"
                        }
                        spacesuit_radio::HubProjectSetupFailure::Authority => {
                            "Configured Slack owner or project authority could not be verified"
                        }
                        spacesuit_radio::HubProjectSetupFailure::Channel => {
                            "Slack project channel setup could not be completed"
                        }
                        spacesuit_radio::HubProjectSetupFailure::Capacity => {
                            "Slack project setup exceeded its bounded capacity"
                        }
                    };
                    return Err(radio_error(RadioErrorCode::ProviderUnavailable, message).into());
                }
            }
            _ => return Err(HostControlError::backend_failure(false).into()),
        }
        if Instant::now() >= deadline {
            return Err(radio_error(
                RadioErrorCode::ProviderUnavailable,
                "Slack project setup is still recovering; the Hub retains its setup intent",
            )
            .into());
        }
        std::thread::sleep(Duration::from_millis(250));
        response = reconciliation_admin_json(
            &system,
            "get-project-setup",
            Some(&json!({"projectId": project})),
        )?;
    }
}

pub(crate) fn owned_environment_credential_ref(
    environment_id: &Id,
    environment_generation: u64,
    retained_credential_ref: Option<&RadioId>,
) -> Result<RadioId, CommandError> {
    retained_credential_ref
        .cloned()
        .map(Ok)
        .unwrap_or_else(|| environment_credential_ref(environment_id, environment_generation))
        .map_err(Into::into)
}

fn existing_environment_route(
    system: &DockerRadioSystem,
    environment_id: &RadioId,
) -> Result<Option<HubEnvironmentRoute>, CommandError> {
    existing_environment_route_via(system, ReconciliationTransport::Socket, environment_id)
}

fn existing_environment_route_via(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    environment_id: &RadioId,
) -> Result<Option<HubEnvironmentRoute>, CommandError> {
    let query = json!({ "environmentId": environment_id });
    decode_environment_route_response(reconciliation_admin_json_via(
        system,
        transport,
        "get-environment",
        Some(&query),
    )?)
}

fn decode_environment_route_response(
    response: HubAdminResponse,
) -> Result<Option<HubEnvironmentRoute>, CommandError> {
    match response {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::EnvironmentRoute { route }),
            error: None,
        } => Ok(route.map(|route| *route)),
        _ => Err(HostControlError::backend_failure(false).into()),
    }
}

fn existing_lifecycle_profile(
    system: &DockerRadioSystem,
    project_id: &RadioId,
    environment_id: &RadioId,
) -> Result<Option<HubLifecycleProfile>, CommandError> {
    existing_lifecycle_profile_via(
        system,
        ReconciliationTransport::Socket,
        project_id,
        environment_id,
    )
}

fn existing_lifecycle_profile_via(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    project_id: &RadioId,
    environment_id: &RadioId,
) -> Result<Option<HubLifecycleProfile>, CommandError> {
    let query = json!({
        "projectId": project_id,
        "environmentId": environment_id,
    });
    match reconciliation_admin_json_via(system, transport, "get-lifecycle-profile", Some(&query))? {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::LifecycleProfile { profile }),
            error: None,
        } => Ok(profile.map(|profile| *profile)),
        _ => Err(HostControlError::backend_failure(false).into()),
    }
}

fn require_accepted_action(
    response: HubAdminResponse,
    expected_action: &'static str,
) -> Result<(), CommandError> {
    match response {
        HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::Accepted { action }),
            error: None,
        } if action == expected_action => Ok(()),
        HubAdminResponse {
            ok: false,
            result: None,
            error: Some(error),
        } => Err(HostControlError::backend_rejected(format!(
            "Radio Hub rejected {expected_action} ({}): {}",
            error.code, error.message
        ))
        .into()),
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
    if existing.as_ref().is_some_and(|route| {
        route.session.credential_ref == credential.credential_ref && route.session != session
    }) {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "active environment SSH endpoint changed without a compute generation change",
        )
        .into());
    }
    let known_host = json!({
        "credentialRef": &credential.credential_ref,
        "host": &host,
        "port": radio_endpoint.port,
        "hostPublicKey": &ready.host_public_key,
    });
    require_accepted_action(
        reconciliation_admin_json(&system, "install-environment-known-host", Some(&known_host))?,
        "install-environment-known-host",
    )?;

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
    let candidate = HubEnvironmentRoute {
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
    let route = route_for_registration(existing.as_ref(), candidate);
    register_environment_route(&system, existing.as_ref(), &route)?;
    if existing_environment_route(&system, &environment_id)?.as_ref() != Some(&route) {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment route registration did not converge",
        )
        .into());
    }
    if set_as_default {
        let body = json!({
            "projectId": project_id,
            "environmentId": environment_id,
        });
        require_accepted_action(
            reconciliation_admin_json(&system, "set-default-environment", Some(&body))?,
            "set-default-environment",
        )?;
    }
    Ok(())
}

pub(crate) fn retire_superseded_environment_credential(
    project_id: &str,
    environment_id: &Id,
    environment_generation: u64,
    current_credential_ref: &RadioId,
    retired_credential_ref: &Id,
) -> Result<bool, CommandError> {
    let system = radio_system()?;
    let project_id = RadioId::new(project_id.to_owned())?;
    let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
    let retired_credential_ref = RadioId::new(retired_credential_ref.as_str().to_owned())?;
    let route = existing_environment_route(&system, &environment_id)?.ok_or_else(|| {
        radio_error(
            RadioErrorCode::Conflict,
            "environment route is missing during credential retirement",
        )
    })?;
    require_route_owner(&route, &project_id, &environment_id)?;
    if existing_lifecycle_profile(&system, &project_id, &environment_id)?
        .is_some_and(|profile| profile.environment_credential_ref == retired_credential_ref)
    {
        return Ok(false);
    }
    retire_environment_credential(
        &system,
        ReconciliationTransport::Socket,
        &route,
        environment_generation,
        current_credential_ref,
        &retired_credential_ref,
    )
    .map(|()| true)
}

fn retire_environment_credential(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    route: &HubEnvironmentRoute,
    expected_environment_generation: u64,
    active_credential_ref: &RadioId,
    retired_credential_ref: &RadioId,
) -> Result<(), CommandError> {
    if route.environment_generation != expected_environment_generation
        || route.session.credential_ref != *active_credential_ref
        || active_credential_ref == retired_credential_ref
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment credential retirement fence is stale",
        )
        .into());
    }
    let body = json!({
        "projectId": &route.project_id,
        "environmentId": &route.environment_id,
        "expectedRouteGeneration": route.route_generation,
        "expectedEnvironmentGeneration": expected_environment_generation,
        "activeCredentialRef": active_credential_ref,
        "retiredCredentialRef": retired_credential_ref,
    });
    require_accepted_action(
        reconciliation_admin_json_via(
            system,
            transport,
            "retire-environment-credential",
            Some(&body),
        )?,
        "retire-environment-credential",
    )
}

fn register_environment_route(
    system: &DockerRadioSystem,
    initial: Option<&HubEnvironmentRoute>,
    route: &HubEnvironmentRoute,
) -> Result<(), CommandError> {
    let mut expected_route_generation = initial.map(|route| route.route_generation);
    for attempt in 0..LIFECYCLE_RECONCILIATION_ATTEMPTS {
        let body = json!({
            "expectedRouteGeneration": expected_route_generation,
            "route": route,
        });
        match admin_json(system, ["register-environment"], Some(&body)) {
            Ok(response) => {
                return require_accepted_action(response, "register-environment");
            }
            Err(error)
                if attempt + 1 < LIFECYCLE_RECONCILIATION_ATTEMPTS
                    && command_error_retryable(&error) =>
            {
                let observed = existing_environment_route(system, &route.environment_id)?;
                expected_route_generation =
                    route_registration_retry_fence(initial, route, observed.as_ref())?;
                std::thread::sleep(LIFECYCLE_RETRY_DELAY);
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("the bounded route registration loop always returns")
}

fn route_registration_retry_fence(
    initial: Option<&HubEnvironmentRoute>,
    desired: &HubEnvironmentRoute,
    observed: Option<&HubEnvironmentRoute>,
) -> Result<Option<u64>, CommandError> {
    if observed == Some(desired) {
        return Ok(Some(desired.route_generation));
    }
    if observed == initial {
        return Ok(initial.map(|route| route.route_generation));
    }
    Err(radio_error(
        RadioErrorCode::Conflict,
        "environment route changed during registration reconciliation",
    )
    .into())
}

fn route_for_registration(
    current: Option<&HubEnvironmentRoute>,
    candidate: HubEnvironmentRoute,
) -> HubEnvironmentRoute {
    let Some(current) = current else {
        return candidate;
    };
    let mut comparable = candidate.clone();
    comparable.route_generation = current.route_generation;
    if comparable == *current {
        current.clone()
    } else {
        candidate
    }
}

/// Fence an exact registered Radio route, then reconcile a retained remote
/// lifecycle mutation before the local runtime changes Docker. The returned
/// Controller receipt has already been checked against the exact Hub route;
/// the caller still verifies its Docker ownership against the local record.
pub(crate) fn reconcile_environment_before_local_stop(
    project_id: &Id,
    environment_id: &Id,
    plan_fingerprint: &Digest,
    recorded_environment_generation: u64,
    recorded_app_server_process_generation: Option<u64>,
    controller_registration: &runtime::DockerRuntimeControllerRegistration,
) -> Result<ControllerEnvironmentObservation, CommandError> {
    with_hub_lifecycle_reconciliation(|system, hub_transport| {
        let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
        let project_id = RadioId::new(project_id.as_str().to_owned())?;
        let route = existing_environment_route_via(system, hub_transport, &environment_id)?;
        if let Some(route) = &route {
            require_route_owner(route, &project_id, &environment_id)?;
            require_route_matches_local_record(
                route,
                plan_fingerprint,
                recorded_environment_generation,
                recorded_app_server_process_generation,
            )?;
            mark_environment_route_unavailable(system, hub_transport, route)?;
        }

        let route_advanced = route.as_ref().is_some_and(|route| {
            route.environment_generation != recorded_environment_generation
                || Some(route.app_server_process_generation)
                    != recorded_app_server_process_generation
        });
        let observation = reconcile_registered_controller(controller_registration, || {
            let controller_transport = controller_reconciliation_transport(system)?;
            observe_controller_registration(
                system,
                controller_transport,
                &Id::new(project_id.as_str().to_owned())?,
                &Id::new(environment_id.as_str().to_owned())?,
            )
        })?
        .unwrap_or(ControllerEnvironmentObservation {
            capability: None,
            receipt: None,
        });

        let Some(receipt) = observation.receipt.as_ref() else {
            return if route_advanced {
                Err(radio_error(
                    RadioErrorCode::Conflict,
                    "the Hub route advanced without a matching Runtime Controller registration",
                )
                .into())
            } else {
                Ok(observation)
            };
        };
        if receipt.project_id.as_ref().map(Id::as_str) != Some(project_id.as_str()) {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                "the Runtime Controller registration belongs to another project",
            )
            .into());
        }
        if let Some(route) = &route
            && (receipt.environment_generation != Some(route.environment_generation)
                || receipt.app_server_process_generation
                    != Some(route.app_server_process_generation))
        {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                "the Hub route and Runtime Controller registration do not agree",
            )
            .into());
        }
        Ok(observation)
    })
}

/// Observe only the Runtime Controller before an ownership-proven full
/// removal. Hub route cleanup occurs after the local resources are gone, so an
/// unavailable Hub cannot prevent an authority-reducing local delete.
pub(crate) fn reconcile_controller_before_local_removal(
    project_id: &Id,
    environment_id: &Id,
    controller_registration: &runtime::DockerRuntimeControllerRegistration,
) -> Result<ControllerEnvironmentObservation, CommandError> {
    let system = radio_system()?;
    reconcile_registered_controller(controller_registration, || {
        let transport = controller_reconciliation_transport(&system)?;
        observe_controller_registration(&system, transport, project_id, environment_id)
    })
    .map(|observation| {
        observation.unwrap_or(ControllerEnvironmentObservation {
            capability: None,
            receipt: None,
        })
    })
}

pub(crate) fn claimed_delete_capability(
    claim: &DeleteClaim,
) -> Result<Option<RuntimeControllerEnvironmentCapability>, CommandError> {
    let system = radio_system()?;
    controller_environment_capability(
        &system,
        controller_reconciliation_transport(&system)?,
        claim
            .request
            .project_id
            .as_ref()
            .ok_or_else(HostControlError::destructive_refused)?,
        &claim.request.environment_id,
    )
}

/// Missing local records can finish only after exact Hub absence; Controller
/// completion independently requires the original durable deregistration stage.
pub(crate) fn require_deleted_environment_unregistered(
    claim: &DeleteClaim,
) -> Result<(), CommandError> {
    with_hub_lifecycle_reconciliation(|system, transport| {
        let project = RadioId::new(
            claim
                .request
                .project_id
                .as_ref()
                .ok_or_else(HostControlError::destructive_refused)?
                .as_str(),
        )?;
        let environment = RadioId::new(claim.request.environment_id.as_str())?;
        if existing_environment_route_via(system, transport, &environment)?.is_some()
            || existing_lifecycle_profile_via(system, transport, &project, &environment)?.is_some()
        {
            return Err(HostControlError::destructive_refused().into());
        }
        Ok(())
    })
}

/// Retire the exact optional Controller registration before local host control
/// stops the container itself. This prevents a retained Controller generation
/// from being mistaken for a remotely recovered app-server on the next local
/// launch. A missing registration is accepted only through the Controller's
/// generation-fenced idempotent deregistration operation.
pub(crate) fn unregister_controller_before_local_stop(
    project_id: &Id,
    environment_id: &Id,
    recorded_environment_generation: u64,
    controller_registration: &runtime::DockerRuntimeControllerRegistration,
) -> Result<(), CommandError> {
    let system = radio_system()?;
    unregister_controller_environment(
        &system,
        project_id,
        environment_id,
        recorded_environment_generation,
        controller_registration,
    )
}

fn require_route_matches_local_record(
    route: &HubEnvironmentRoute,
    plan_fingerprint: &Digest,
    recorded_environment_generation: u64,
    recorded_app_server_process_generation: Option<u64>,
) -> Result<(), CommandError> {
    let canonical_app_server =
        RadioId::new(format!("app-server-{}", route.environment_id.as_str()))?;
    if route.plan_fingerprint != *plan_fingerprint
        || route.app_server_instance_id != canonical_app_server
        || route.environment_generation < recorded_environment_generation
        || recorded_app_server_process_generation
            .is_some_and(|generation| route.app_server_process_generation < generation)
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "the Hub route does not match the local lifecycle record",
        )
        .into());
    }
    Ok(())
}

fn observe_controller_registration(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    project_id: &Id,
    environment_id: &Id,
) -> Result<ControllerEnvironmentObservation, CommandError> {
    let receipt = observe_controller_environment(system, transport, environment_id)?;
    let capability =
        controller_environment_capability(system, transport, project_id, environment_id)?;
    match (&capability, &receipt) {
        (None, None) => {}
        (Some(capability), Some(receipt))
            if receipt.project_id.as_ref() == Some(project_id)
                && receipt.environment_generation == Some(capability.environment_generation)
                && receipt.app_server_process_generation
                    == Some(capability.app_server_process_generation)
                && receipt.running == Some(capability.running) => {}
        (None | Some(_), None | Some(_)) => {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
    }
    Ok(ControllerEnvironmentObservation {
        capability,
        receipt,
    })
}

fn controller_environment_capability(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    project_id: &Id,
    environment_id: &Id,
) -> Result<Option<RuntimeControllerEnvironmentCapability>, CommandError> {
    retry_reconciliation(|| {
        match controller_request_via(system, transport, &RuntimeControllerControlRequest::Health)? {
            RuntimeControllerControlResponse::Healthy { capability } => {
                capability.validate()?;
                if capability.runtime_id.as_str() != LOCAL_RUNTIME_ID {
                    return Err(HostControlError::provider_contract_mismatch().into());
                }
                let observed = capability
                    .environments
                    .iter()
                    .find(|candidate| candidate.environment_id == *environment_id)
                    .cloned();
                if observed
                    .as_ref()
                    .is_some_and(|candidate| candidate.project_id != *project_id)
                {
                    return Err(HostControlError::provider_contract_mismatch().into());
                }
                Ok(observed)
            }
            RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Unavailable,
            } => Err(HostControlError::backend_failure(true).into()),
            RuntimeControllerControlResponse::Runtime { .. }
            | RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            } => Err(HostControlError::backend_failure(false).into()),
        }
    })
}

fn observe_controller_environment(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    environment_id: &Id,
) -> Result<Option<RuntimeControllerReceipt>, CommandError> {
    let identity = Digest::of_json(&json!({
        "kind": "local-stop-runtime-observation",
        "runtimeId": LOCAL_RUNTIME_ID,
        "environmentId": environment_id,
    }))?;
    let request = RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: RuntimeControllerOperation::ObserveEnvironment,
        runtime_id: Id::new(LOCAL_RUNTIME_ID)?,
        project_id: None,
        environment_id: environment_id.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        idempotency_key: Id::new(format!(
            "local-stop-observe-{}",
            &identity.as_str().trim_start_matches("sha256:")[..24]
        ))?,
        retain_state: None,
    };
    let control = RuntimeControllerControlRequest::Runtime {
        request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
    };
    retry_reconciliation(|| {
        let response = controller_request_via(system, transport, &control)?;
        match response {
            RuntimeControllerControlResponse::Runtime { receipt } => {
                let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
                    return Err(HostControlError::provider_contract_mismatch().into());
                };
                receipt.validate_for_request(&request)?;
                match (receipt.outcome, receipt.error_code) {
                    (RuntimeControllerOutcome::Observed, None) => Ok(Some(receipt)),
                    (
                        RuntimeControllerOutcome::Failed,
                        Some(RuntimeControllerErrorCode::Registration),
                    ) => Ok(None),
                    (RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain, _) => {
                        Err(
                            HostControlError::backend_failure(receipt.retryable.unwrap_or(false))
                                .into(),
                        )
                    }
                    _ => Err(HostControlError::provider_contract_mismatch().into()),
                }
            }
            RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Unavailable,
            } => Err(HostControlError::backend_failure(true).into()),
            RuntimeControllerControlResponse::Healthy { .. }
            | RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            } => Err(HostControlError::backend_failure(false).into()),
        }
    })
}

/// Remove the optional Hub and Runtime Controller registrations only after all
/// local resources for the environment have been removed. Exact retries are
/// idempotent, and the Controller registration is removed before the Hub route
/// that carries its generation fence. Remote-only registrations use the
/// independent Controller path without contacting the Hub.
pub(crate) fn unregister_removed_environment(
    project_id: &Id,
    environment_id: &Id,
    recorded_environment_generation: u64,
    recorded_credential_ref: Option<&Id>,
    superseded_credential_ref: Option<&Id>,
    controller_registration: &runtime::DockerRuntimeControllerRegistration,
) -> Result<(), CommandError> {
    let Some(recorded_credential_ref) = recorded_credential_ref else {
        if superseded_credential_ref.is_some() {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        return unregister_controller_environment(
            &radio_system()?,
            project_id,
            environment_id,
            recorded_environment_generation,
            controller_registration,
        );
    };
    with_hub_lifecycle_reconciliation(|system, hub_transport| {
        let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
        let project_id = RadioId::new(project_id.as_str().to_owned())?;
        let route = existing_environment_route_via(system, hub_transport, &environment_id)?;
        let current_credential_ref = RadioId::new(recorded_credential_ref.as_str().to_owned())?;
        let superseded_credential_ref = superseded_credential_ref
            .map(|credential| RadioId::new(credential.as_str().to_owned()))
            .transpose()?;
        let profile = if route.is_none() {
            existing_lifecycle_profile_via(system, hub_transport, &project_id, &environment_id)?
        } else {
            None
        };
        let expected_credential_ref = removal_active_credential(
            route.as_ref(),
            profile.as_ref(),
            &current_credential_ref,
            superseded_credential_ref.as_ref(),
        )?;
        let expected_route_generation = validate_environment_unregistration_route(
            route.as_ref(),
            &project_id,
            &environment_id,
            recorded_environment_generation,
            &expected_credential_ref,
        )?;
        let retired_credential_ref = match superseded_credential_ref.as_ref() {
            Some(superseded) if *superseded == expected_credential_ref => {
                Some(&current_credential_ref)
            }
            Some(superseded) => Some(superseded),
            None => None,
        };
        if let (Some(route), Some(retired_credential_ref)) = (&route, retired_credential_ref) {
            retire_environment_credential(
                system,
                hub_transport,
                route,
                recorded_environment_generation,
                &expected_credential_ref,
                retired_credential_ref,
            )?;
        }
        if let Some(route) = &route {
            mark_environment_route_unavailable(system, hub_transport, route)?;
        }

        unregister_controller_environment(
            system,
            &Id::new(project_id.as_str().to_owned())?,
            &Id::new(environment_id.as_str().to_owned())?,
            recorded_environment_generation,
            controller_registration,
        )?;

        let body = json!({
            "projectId": &project_id,
            "environmentId": &environment_id,
            "expectedRouteGeneration": expected_route_generation,
            "expectedEnvironmentGeneration": recorded_environment_generation,
            "expectedCredentialRef": expected_credential_ref,
        });
        require_accepted_action(
            quiescent_admin_json(system, hub_transport, "unregister-environment", Some(&body))?,
            "unregister-environment",
        )?;
        if route.is_none()
            && let Some(retired_credential_ref) = retired_credential_ref
        {
            let body = json!({
                "projectId": &project_id,
                "environmentId": &environment_id,
                "expectedRouteGeneration": null,
                "expectedEnvironmentGeneration": recorded_environment_generation,
                "expectedCredentialRef": retired_credential_ref,
            });
            require_accepted_action(
                quiescent_admin_json(system, hub_transport, "unregister-environment", Some(&body))?,
                "unregister-environment",
            )?;
        }
        Ok(())
    })
}

fn removal_active_credential(
    route: Option<&HubEnvironmentRoute>,
    profile: Option<&HubLifecycleProfile>,
    current: &RadioId,
    superseded: Option<&RadioId>,
) -> Result<RadioId, CommandError> {
    let observed = route
        .map(|route| &route.session.credential_ref)
        .or_else(|| profile.map(|profile| &profile.environment_credential_ref));
    match observed {
        Some(observed) if observed == current || superseded == Some(observed) => {
            Ok(observed.clone())
        }
        None => Ok(current.clone()),
        Some(_) => Err(radio_error(
            RadioErrorCode::Conflict,
            "environment credential does not match local lifecycle state",
        )
        .into()),
    }
}

fn validate_environment_unregistration_route(
    route: Option<&HubEnvironmentRoute>,
    project_id: &RadioId,
    environment_id: &RadioId,
    expected_environment_generation: u64,
    expected_credential_ref: &RadioId,
) -> Result<Option<u64>, CommandError> {
    let Some(route) = route else {
        return Ok(None);
    };
    require_route_owner(route, project_id, environment_id)?;
    if route.environment_generation != expected_environment_generation
        || route.session.credential_ref != *expected_credential_ref
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment route does not match local lifecycle state",
        )
        .into());
    }
    Ok(Some(route.route_generation))
}

fn with_hub_lifecycle_reconciliation<T>(
    operation: impl FnOnce(&DockerRadioSystem, ReconciliationTransport) -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let system = radio_system()?;
    operation(
        &system,
        required_reconciliation_transport(system.hub_status()?)?,
    )
}

fn require_route_owner(
    route: &HubEnvironmentRoute,
    project_id: &RadioId,
    environment_id: &RadioId,
) -> Result<(), CommandError> {
    if route.project_id != *project_id || route.environment_id != *environment_id {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment route ownership does not match local lifecycle state",
        )
        .into());
    }
    Ok(())
}

fn mark_environment_route_unavailable(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    route: &HubEnvironmentRoute,
) -> Result<(), CommandError> {
    let body = json!({
        "projectId": &route.project_id,
        "environmentId": &route.environment_id,
        "expectedRouteGeneration": route.route_generation,
        "expectedEnvironmentGeneration": route.environment_generation,
    });
    require_accepted_action(
        quiescent_admin_json(
            system,
            transport,
            "mark-environment-unavailable",
            Some(&body),
        )?,
        "mark-environment-unavailable",
    )
}

fn unregister_controller_environment(
    system: &DockerRadioSystem,
    project_id: &Id,
    environment_id: &Id,
    expected_environment_generation: u64,
    registration: &runtime::DockerRuntimeControllerRegistration,
) -> Result<(), CommandError> {
    if expected_environment_generation == 0 {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            "environment generation cannot be zero",
        )
        .into());
    }
    let Some(transport) = reconcile_registered_controller(registration, || {
        controller_reconciliation_transport(system)
    })?
    else {
        return Ok(());
    };
    let Some(fences) = registration.cleanup_fences() else {
        return Ok(());
    };
    if fences.current.environment_generation != expected_environment_generation {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let request = DockerControllerAdminRequest::UnregisterEnvironment {
        runtime_id: Id::new(LOCAL_RUNTIME_ID)?,
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
        fences: fences.clone(),
    };
    retry_reconciliation(|| {
        let response = controller_admin_via(system, transport, &request)?;
        validate_controller_unregistration_response(response, project_id, environment_id, &fences)
    })
}

fn reconcile_registered_controller<T>(
    registration: &runtime::DockerRuntimeControllerRegistration,
    operation: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Option<T>, CommandError> {
    if !registration.requires_reconciliation() {
        return Ok(None);
    }
    operation().map(Some)
}

fn controller_reconciliation_transport(
    system: &DockerRadioSystem,
) -> Result<ReconciliationTransport, CommandError> {
    required_reconciliation_transport(system.runtime_controller_status()?)
}

fn controller_request_via(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    request: &RuntimeControllerControlRequest,
) -> Result<RuntimeControllerControlResponse, CommandError> {
    match transport {
        ReconciliationTransport::Socket => system.controller_request(request),
        ReconciliationTransport::OneShot => system.controller_request_once(request),
    }
    .map_err(Into::into)
}

fn controller_admin_via(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    request: &DockerControllerAdminRequest,
) -> Result<DockerControllerAdminResponse, CommandError> {
    match transport {
        ReconciliationTransport::Socket => system.controller_admin(request),
        ReconciliationTransport::OneShot => system.controller_admin_once(request),
    }
    .map_err(Into::into)
}

fn with_enabled_controller_reconciliation<T>(
    system: &DockerRadioSystem,
    operation: impl FnOnce(&DockerRadioSystem, ReconciliationTransport) -> Result<T, CommandError>,
) -> Result<Option<(T, ReconciliationTransport)>, CommandError> {
    let Some(transport) =
        enabled_controller_reconciliation_transport(system.runtime_controller_status()?)?
    else {
        return Ok(None);
    };
    operation(system, transport).map(|value| Some((value, transport)))
}

fn enabled_controller_reconciliation_transport(
    status: DockerRadioHubStatus,
) -> Result<Option<ReconciliationTransport>, CommandError> {
    if status == DockerRadioHubStatus::Absent {
        Ok(None)
    } else {
        required_reconciliation_transport(status).map(Some)
    }
}

fn required_reconciliation_transport(
    status: DockerRadioHubStatus,
) -> Result<ReconciliationTransport, CommandError> {
    match status {
        DockerRadioHubStatus::Absent | DockerRadioHubStatus::Stopped => {
            Ok(ReconciliationTransport::OneShot)
        }
        DockerRadioHubStatus::Healthy => Ok(ReconciliationTransport::Socket),
        DockerRadioHubStatus::Starting | DockerRadioHubStatus::Unhealthy => {
            Err(HostControlError::backend_failure(true).into())
        }
    }
}

fn validate_controller_unregistration_response(
    response: DockerControllerAdminResponse,
    expected_project_id: &Id,
    expected_environment_id: &Id,
    expected_fences: &DockerControllerUnregistrationFences,
) -> Result<(), CommandError> {
    match response {
        DockerControllerAdminResponse::Unregistered {
            runtime_id,
            project_id,
            environment_id,
            fences,
            removed: _,
        } if runtime_id.as_str() == LOCAL_RUNTIME_ID
            && project_id == *expected_project_id
            && environment_id == *expected_environment_id
            && fences == *expected_fences =>
        {
            Ok(())
        }
        DockerControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Unavailable,
        } => Err(HostControlError::backend_failure(true).into()),
        _ => Err(HostControlError::backend_failure(false).into()),
    }
}

/// Project an already-provisioned environment into the optional
/// Runtime Controller. The controller is an opt-in installation service, so a
/// stopped or absent controller leaves the normal launch path unchanged.
pub(crate) fn register_remote_lifecycle_profile(
    credential: &RadioEnvironmentCredential,
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
    process: &AppServerProcess,
    desktop_authorized_public_key: &[u8],
    ssh: &DockerDesktopSshReady,
    codex_runtime: &CodexRuntimeIdentity,
) -> Result<RemoteLifecycleRegistration, CommandError> {
    register_lifecycle_profile(
        Some(credential),
        project_id,
        active,
        process,
        desktop_authorized_public_key,
        ssh,
        codex_runtime,
    )
}

pub(crate) fn register_remote_only_lifecycle_profile(
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
    process: &AppServerProcess,
    desktop_authorized_public_key: &[u8],
    ssh: &DockerDesktopSshReady,
    codex_runtime: &CodexRuntimeIdentity,
) -> Result<RemoteLifecycleRegistration, CommandError> {
    register_lifecycle_profile(
        None,
        project_id,
        active,
        process,
        desktop_authorized_public_key,
        ssh,
        codex_runtime,
    )
}

fn register_lifecycle_profile(
    credential: Option<&RadioEnvironmentCredential>,
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
    process: &AppServerProcess,
    desktop_authorized_public_key: &[u8],
    ssh: &DockerDesktopSshReady,
    codex_runtime: &CodexRuntimeIdentity,
) -> Result<RemoteLifecycleRegistration, CommandError> {
    let system = radio_system()?;
    let registered = with_enabled_controller_reconciliation(&system, |system, transport| {
        let project_id = RadioId::new(project_id.to_owned())?;
        let environment_id = RadioId::new(active.resources.environment_id.as_str().to_owned())?;
        let controller_capability = controller_environment_capability(
            system,
            transport,
            &active.resources.owner_id,
            &active.resources.environment_id,
        )?;
        active.reconcile_runtime_controller_state(controller_capability.as_ref(), None)?;
        let resource_set_fingerprint =
            DockerRuntimeRealization::fingerprint_imported_resources(&active.resources)?;
        let hub_registration = credential
            .map(|credential| -> Result<_, CommandError> {
                let current = existing_lifecycle_profile(system, &project_id, &environment_id)?;
                Ok(next_lifecycle_profile(
                    &project_id,
                    &active.resources.environment_id,
                    active.plan_fingerprint(),
                    &resource_set_fingerprint,
                    &credential.credential_ref,
                    current.as_ref(),
                )?)
            })
            .transpose()?;
        let canonical_profile_id =
            lifecycle_profile_id(&project_id, &active.resources.environment_id)?;
        let mut profile_generation = match &hub_registration {
            Some((_, profile)) => profile.profile_generation,
            None => match &controller_capability {
                Some(capability)
                    if capability.profile_id.as_str() == canonical_profile_id.as_str() =>
                {
                    capability.profile_generation
                }
                Some(_) => return Err(HostControlError::provider_contract_mismatch().into()),
                None => 1,
            },
        };

        let runtime_id = Id::new(LOCAL_RUNTIME_ID)?;
        let core_project_id = Id::new(project_id.as_str().to_owned())?;
        let core_profile_id = Id::new(canonical_profile_id.as_str().to_owned())?;
        let mut realization = DockerRuntimeRealization {
            contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: runtime_id.clone(),
            project_id: core_project_id.clone(),
            profile_id: core_profile_id.clone(),
            profile_generation,
            target_fingerprint: active.provider.target().fingerprint().clone(),
            plan_fingerprint: active.plan_fingerprint().clone(),
            resource_set_fingerprint,
        };
        if hub_registration.is_none()
            && controller_capability.is_some()
            && !active
                .runtime_controller_registration()
                .matches_realization(&realization.digest()?)
        {
            profile_generation = profile_generation
                .checked_add(1)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            realization.profile_generation = profile_generation;
        }
        let realization_digest = realization.digest()?;
        let fresh_claim = active.fresh_claim().cloned();
        if fresh_claim.is_some() && credential.is_none() {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let project_quota = if let Some(claim) = &fresh_claim {
            super::fresh::FreshOperation::load(
                claim.project_id.as_str(),
                &claim.environment_instance_id,
                &claim.operation_id,
            )?
            .project_quota()
        } else {
            runtime_controller_project_quota(system, transport)?
        };
        let profile = RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id: core_profile_id.clone(),
            runtime_id,
            project_id: core_project_id,
            generation: profile_generation,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND)?,
            realization_digest: realization_digest.clone(),
            project_quota,
        };
        let readiness = DockerEnvironmentReadinessRegistration::for_clients(
            process,
            ssh,
            desktop_authorized_public_key,
            credential.map(|credential| credential.public_key.as_slice()),
        )?;
        let app_server_process_generation = readiness.app_server_process_generation;
        let import = match &fresh_claim {
            Some(claim) => DockerControllerAdminRequest::CompleteFreshLaunch {
                fence: claim.fence(),
                result: DockerFreshHostResult::Created {
                    import: Box::new(DockerFreshEnvironmentImport {
                        profile,
                        realization,
                        environment_generation: active.environment_generation(),
                        readiness,
                        resources: Box::new(active.resources.clone()),
                    }),
                },
            },
            None => DockerControllerAdminRequest::ImportEnvironment {
                profile,
                realization,
                environment_generation: active.environment_generation(),
                readiness,
                resources: Box::new(active.resources.clone()),
            },
        };
        let import_fence = active.begin_runtime_controller_import(
            core_profile_id.clone(),
            profile_generation,
            realization_digest,
        )?;
        retry_reconciliation(|| {
            let response = controller_admin_via(system, transport, &import)?;
            if let Some(claim) = &fresh_claim {
                return match response {
                    DockerControllerAdminResponse::FreshCompleted { receipt }
                        if receipt.outcome == FreshOutcome::Created
                            && receipt.operation_id.as_ref() == Some(&claim.operation_id)
                            && receipt.attempt == Some(claim.attempt)
                            && receipt.runtime_id == claim.runtime_id
                            && receipt.project_id == claim.project_id
                            && receipt.environment_id.as_ref() == Some(&claim.environment_id)
                            && receipt.profile_id.as_ref() == Some(&core_profile_id)
                            && receipt.profile_generation == Some(profile_generation)
                            && receipt.environment_generation
                                == Some(active.environment_generation())
                            && receipt.app_server_process_generation
                                == Some(app_server_process_generation) =>
                    {
                        receipt.validate()?;
                        Ok(())
                    }
                    _ => Err(HostControlError::backend_failure(true).into()),
                };
            }
            validate_controller_registration_response(
                response,
                &core_profile_id,
                profile_generation,
                app_server_process_generation,
            )
        })?;
        active.complete_runtime_controller_import(&import_fence)?;

        let Some((expected_profile_generation, hub_profile)) = hub_registration else {
            return Ok(());
        };
        let credential = credential.ok_or_else(HostControlError::provider_contract_mismatch)?;

        if fresh_claim.is_some() {
            register_environment(
                credential,
                project_id.as_str(),
                &active.resources.environment_id,
                active.environment_generation(),
                active.plan_fingerprint(),
                codex_runtime,
                process,
                ssh,
                false,
            )?;
        }

        let body = json!({
            "expectedProfileGeneration": expected_profile_generation,
            "profile": &hub_profile,
        });
        reconciliation_admin_json(system, "register-lifecycle-profile", Some(&body))
            .and_then(|response| require_accepted_action(response, "register-lifecycle-profile"))?;
        match existing_lifecycle_profile(system, &project_id, &environment_id) {
            Ok(observed) if observed.as_ref() == Some(&hub_profile) => {}
            Ok(_) => {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    "lifecycle profile registration did not converge",
                )
                .into());
            }
            Err(read_error) => return Err(read_error),
        }
        if fresh_claim.is_some() {
            active.complete_fresh_hub_registration()?;
        }
        Ok(())
    })?;

    Ok(match registered {
        None => RemoteLifecycleRegistration::Disabled,
        Some(((), ReconciliationTransport::OneShot)) => RemoteLifecycleRegistration::Stopped,
        Some(((), ReconciliationTransport::Socket)) => RemoteLifecycleRegistration::Ready,
    })
}

fn validate_controller_registration_response(
    response: DockerControllerAdminResponse,
    expected_profile_id: &Id,
    expected_profile_generation: u64,
    expected_app_server_process_generation: u64,
) -> Result<(), CommandError> {
    match response {
        DockerControllerAdminResponse::Registered {
            profile_id,
            profile_generation,
            app_server_process_generation: registered_process_generation,
        } if profile_id == *expected_profile_id
            && profile_generation == expected_profile_generation
            && registered_process_generation == expected_app_server_process_generation =>
        {
            Ok(())
        }
        DockerControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Unavailable,
        } => Err(HostControlError::backend_failure(true).into()),
        _ => Err(HostControlError::backend_failure(false).into()),
    }
}

fn lifecycle_profile_id(project_id: &RadioId, environment_id: &Id) -> Result<RadioId, RadioError> {
    let identity = Digest::of_text(&format!(
        "spacesuit-runtime-profile/v1:{}:{}",
        project_id.as_str(),
        environment_id.as_str(),
    ));
    RadioId::new(format!("runtime-profile-{}", &identity.as_str()[7..31]))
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
    let canonical_profile_id = lifecycle_profile_id(project_id, environment_id)?;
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
    transport: ReconciliationTransport,
) -> Result<RuntimeControllerQuota, HostControlError> {
    validated_runtime_controller_project_quota(match transport {
        ReconciliationTransport::Socket => {
            system.controller_admin(&DockerControllerAdminRequest::QueryInstallationQuota)
        }
        ReconciliationTransport::OneShot => {
            system.controller_admin_once(&DockerControllerAdminRequest::QueryInstallationQuota)
        }
    }?)
}

fn validated_runtime_controller_project_quota(
    response: DockerControllerAdminResponse,
) -> Result<RuntimeControllerQuota, HostControlError> {
    match response {
        DockerControllerAdminResponse::InstallationQuota { quota } => {
            quota.validate()?;
            Ok(quota)
        }
        _ => Err(HostControlError::backend_failure(false)),
    }
}

fn install_credentials_and_enable(
    system: &DockerRadioSystem,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    install_credentials(system, configuration)?;
    admin_json::<Value>(system, ["enable"], None)?;
    Ok(())
}

fn install_credentials(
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
        DockerRadioHubStatus::Stopped => println!("Radio Hub is stopped."),
        DockerRadioHubStatus::Starting => println!("Radio Hub is starting."),
        DockerRadioHubStatus::Unhealthy => println!("Radio Hub is unhealthy."),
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

pub(crate) fn radio_system() -> Result<DockerRadioSystem, CommandError> {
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

pub(crate) fn radio_system_root() -> Result<PathBuf, RadioError> {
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

fn admin_json_via<T: Serialize>(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    action: &'static str,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    let body = match body {
        Some(value) => Zeroizing::new(
            serde_json::to_vec(value).map_err(|_| HostControlError::backend_failure(false))?,
        ),
        None => Zeroizing::new(Vec::new()),
    };
    let response = match transport {
        ReconciliationTransport::Socket => system.hub_admin([action], body),
        ReconciliationTransport::OneShot => system.hub_admin_once([action], body),
    }?;
    if response.len() > MAX_ADMIN_RESPONSE_BYTES {
        return Err(HostControlError::backend_failure(false).into());
    }
    serde_json::from_slice(&response).map_err(|_| HostControlError::backend_failure(false).into())
}

fn reconciliation_admin_json<T: Serialize>(
    system: &DockerRadioSystem,
    action: &'static str,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    reconciliation_admin_json_via(system, ReconciliationTransport::Socket, action, body)
}

fn reconciliation_admin_json_via<T: Serialize>(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    action: &'static str,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    retry_reconciliation(|| admin_json_via(system, transport, action, body))
}

fn quiescent_admin_json<T: Serialize>(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    action: &'static str,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    retry_hub_quiescence(
        HUB_QUIESCENCE_TIMEOUT,
        LIFECYCLE_RETRY_DELAY,
        HUB_QUIESCENCE_MAX_DELAY,
        || {
            let response = retry_reconciliation(|| admin_json_via(system, transport, action, body))
                .map_err(HubQuiescenceAttemptError::Command)?;
            if hub_is_busy(&response) {
                Err(HubQuiescenceAttemptError::Busy)
            } else {
                Ok(response)
            }
        },
    )
}

enum HubQuiescenceAttemptError {
    Busy,
    Command(CommandError),
}

fn retry_hub_quiescence<T>(
    timeout: Duration,
    initial_delay: Duration,
    maximum_delay: Duration,
    mut operation: impl FnMut() -> Result<T, HubQuiescenceAttemptError>,
) -> Result<T, CommandError> {
    let deadline = Instant::now() + timeout;
    let mut delay = initial_delay;
    loop {
        match operation() {
            Ok(value) => return Ok(value),
            Err(HubQuiescenceAttemptError::Command(error)) => return Err(error),
            Err(HubQuiescenceAttemptError::Busy) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(HostControlError::backend_failure(true).into());
                }
                std::thread::sleep(delay.min(remaining));
                delay = delay.saturating_mul(2).min(maximum_delay);
            }
        }
    }
}

fn hub_is_busy(response: &HubAdminResponse) -> bool {
    matches!(
        response,
        HubAdminResponse {
            ok: false,
            result: None,
            error: Some(error),
        } if error.code == "HUB_BUSY"
    )
}

fn retry_reconciliation<T>(
    mut operation: impl FnMut() -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    for attempt in 0..LIFECYCLE_RECONCILIATION_ATTEMPTS {
        match operation() {
            Ok(value) => return Ok(value),
            Err(error)
                if attempt + 1 < LIFECYCLE_RECONCILIATION_ATTEMPTS
                    && command_error_retryable(&error) =>
            {
                std::thread::sleep(LIFECYCLE_RETRY_DELAY);
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!("the bounded reconciliation loop always returns")
}

const fn command_error_retryable(error: &CommandError) -> bool {
    match error {
        CommandError::HostControl(error) => error.retryable,
        CommandError::Radio(error) => error.retryable,
        CommandError::Configuration(_)
        | CommandError::Codex(_)
        | CommandError::Environment(_)
        | CommandError::Network(_)
        | CommandError::Projection(_)
        | CommandError::Workspace(_) => false,
    }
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
        collections::{BTreeSet, VecDeque},
        fs,
        time::{Duration, SystemTime, UNIX_EPOCH},
    };

    use clap::Parser;
    use spacesuit_core::{
        configuration::Digest,
        host_control::{HostControlError, Id},
        operations::OperationsStore,
        runtime_control::{RuntimeControllerControlFailure, RuntimeControllerQuota},
    };
    use spacesuit_provider_docker::{
        DockerControllerAdminResponse, DockerControllerEnvironmentFence,
        DockerControllerUnregistrationFences, DockerRadioHubStatus,
    };
    use spacesuit_radio::{
        DriverArchitecture, HubAdminFailure, HubAdminResponse, HubAdminResult, HubEnvironmentRoute,
        HubEnvironmentSessionRoute, HubLifecycleProfile, RadioErrorCode, RadioId,
        accepted_driver_compatibility,
    };

    use super::{
        EnsureCommand, HubQuiescenceAttemptError, LOCAL_RUNTIME_ID, NotificationPolicyArgument,
        RadioAction, ReconciliationTransport, RemoteLifecycleAction, RemoteLifecycleCommand,
        RetainedRadioRouteExpectation, decode_environment_route_response,
        enabled_controller_reconciliation_transport, environment_credential_ref, hub_is_busy,
        next_lifecycle_profile, reconcile_recorded_project_controls,
        reconcile_registered_controller, removal_active_credential, require_accepted_action,
        require_unchanged_recovery_route, required_reconciliation_transport,
        retained_radio_credential, retry_hub_quiescence, retry_reconciliation,
        route_for_registration, route_registration_retry_fence,
        validate_controller_registration_response, validate_controller_unregistration_response,
        validate_environment_unregistration_route, validated_runtime_controller_project_quota,
        with_installation_mutation_lock_from_store,
    };
    use crate::commands::{
        Cli, CommandError,
        runtime::{DockerRuntimeControllerFence, DockerRuntimeControllerRegistration},
    };

    #[test]
    fn installation_mutation_lock_excludes_other_lifecycle_mutations() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-radio-installation-lock-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = OperationsStore::open(&root).unwrap();

        with_installation_mutation_lock_from_store(&store, || {
            assert!(store.lock_environment_set().is_err());
            Ok::<_, CommandError>(())
        })
        .unwrap();
        assert!(store.lock_environment_set().is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejected_hub_action_preserves_the_bounded_provider_diagnostic() {
        let error = require_accepted_action(
            HubAdminResponse {
                ok: false,
                result: None,
                error: Some(HubAdminFailure {
                    code: "RAD_INTEGRITY".to_owned(),
                    message: "Hub state is inconsistent".to_owned(),
                }),
            },
            "mark-environment-unavailable",
        )
        .unwrap_err();

        assert!(matches!(
            error,
            CommandError::HostControl(error)
                if error.message
                    == "Radio Hub rejected mark-environment-unavailable (RAD_INTEGRITY): Hub state is inconsistent"
        ));
    }

    #[test]
    fn radio_observations_and_emergency_panic_do_not_wait_for_the_mutation_lock() {
        assert!(!RadioAction::Status.requires_installation_lock());
        assert!(!RadioAction::Panic.requires_installation_lock());
        assert!(RadioAction::Ensure(EnsureCommand::default()).requires_installation_lock());
        assert!(RadioAction::Stop.requires_installation_lock());
        assert!(
            RadioAction::RemoteLifecycle(RemoteLifecycleCommand {
                action: RemoteLifecycleAction::Disable,
            })
            .requires_installation_lock()
        );
        assert!(
            !RadioAction::RemoteLifecycle(RemoteLifecycleCommand {
                action: RemoteLifecycleAction::Status,
            })
            .requires_installation_lock()
        );
    }

    #[test]
    fn unregistered_controller_performs_no_reconciliation_work() {
        let calls = Cell::new(0);
        assert_eq!(
            reconcile_registered_controller(
                &DockerRuntimeControllerRegistration::Unregistered,
                || {
                    calls.set(calls.get() + 1);
                    Ok::<_, CommandError>(())
                },
            )
            .unwrap(),
            None
        );
        assert_eq!(calls.get(), 0);

        let registered = DockerRuntimeControllerRegistration::Registered {
            current: DockerRuntimeControllerFence::new(Id::new("profile-1").unwrap(), 1, 1)
                .unwrap(),
        };
        assert_eq!(
            reconcile_registered_controller(&registered, || {
                calls.set(calls.get() + 1);
                required_reconciliation_transport(DockerRadioHubStatus::Absent)
            })
            .unwrap(),
            Some(ReconciliationTransport::OneShot)
        );
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn project_registration_defaults_to_attention_and_completion_notifications() {
        assert_eq!(
            NotificationPolicyArgument::default(),
            NotificationPolicyArgument::NeedsAttentionAndCompletion
        );
    }

    #[test]
    fn hub_quiescence_retries_busy_then_accepts() {
        let mut responses = VecDeque::from([
            HubAdminResponse {
                ok: false,
                result: None,
                error: Some(HubAdminFailure {
                    code: "HUB_BUSY".to_owned(),
                    message: "live routes are quiescing".to_owned(),
                }),
            },
            HubAdminResponse {
                ok: true,
                result: Some(HubAdminResult::Accepted {
                    action: "unregister-environment".to_owned(),
                }),
                error: None,
            },
        ]);
        let response = retry_hub_quiescence(
            // Test the response sequence without imposing a scheduler deadline.
            Duration::from_secs(5),
            Duration::ZERO,
            Duration::ZERO,
            || {
                let response = responses.pop_front().unwrap();
                if hub_is_busy(&response) {
                    Err(HubQuiescenceAttemptError::Busy)
                } else {
                    Ok(response)
                }
            },
        )
        .unwrap();

        assert!(matches!(
            response.result,
            Some(HubAdminResult::Accepted { action }) if action == "unregister-environment"
        ));
        assert!(responses.is_empty());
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

    #[test]
    fn exact_route_read_distinguishes_absence_from_a_hub_failure() {
        let absent = decode_environment_route_response(HubAdminResponse {
            ok: true,
            result: Some(HubAdminResult::EnvironmentRoute { route: None }),
            error: None,
        })
        .unwrap();
        assert_eq!(absent, None);

        let error = decode_environment_route_response(HubAdminResponse {
            ok: false,
            result: None,
            error: Some(HubAdminFailure {
                code: "HUB_STORAGE".to_owned(),
                message: "bounded failure".to_owned(),
            }),
        })
        .unwrap_err();
        assert!(matches!(error, CommandError::HostControl(_)));
    }

    #[test]
    fn lifecycle_reconciliation_retries_only_retryable_failures() {
        let retryable_attempts = Cell::new(0);
        let result = retry_reconciliation(|| {
            let attempt = retryable_attempts.get() + 1;
            retryable_attempts.set(attempt);
            if attempt < 3 {
                Err(CommandError::from(HostControlError::backend_failure(true)))
            } else {
                Ok("converged")
            }
        })
        .unwrap();
        assert_eq!(result, "converged");
        assert_eq!(retryable_attempts.get(), 3);

        let definitive_attempts = Cell::new(0);
        assert!(
            retry_reconciliation(|| {
                definitive_attempts.set(definitive_attempts.get() + 1);
                Err::<(), _>(CommandError::from(HostControlError::backend_failure(false)))
            })
            .is_err()
        );
        assert_eq!(definitive_attempts.get(), 1);
    }

    #[test]
    fn stopped_or_absent_runtime_uses_one_shot_reconciliation() {
        assert_eq!(
            required_reconciliation_transport(DockerRadioHubStatus::Stopped).unwrap(),
            ReconciliationTransport::OneShot
        );
        assert_eq!(
            required_reconciliation_transport(DockerRadioHubStatus::Absent).unwrap(),
            ReconciliationTransport::OneShot
        );
        assert!(required_reconciliation_transport(DockerRadioHubStatus::Unhealthy).is_err());
        assert_eq!(
            enabled_controller_reconciliation_transport(DockerRadioHubStatus::Absent).unwrap(),
            None
        );
        assert_eq!(
            enabled_controller_reconciliation_transport(DockerRadioHubStatus::Stopped).unwrap(),
            Some(ReconciliationTransport::OneShot)
        );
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

    // TC-CON-HOST-CONTROL-001: recovery consumes one exact validated route
    // observation, even when a failed launch already recorded a newer plan.
    #[test]
    fn local_app_server_recovery_rejects_a_changed_route_snapshot() {
        let (expected, _) = retained_route_fixture();
        require_unchanged_recovery_route(Some(&expected), Some(&expected)).unwrap();
        require_unchanged_recovery_route(None, None).unwrap();
        assert!(require_unchanged_recovery_route(Some(&expected), None).is_err());
        assert!(require_unchanged_recovery_route(None, Some(&expected)).is_err());

        let mut changed_routes = vec![expected.clone(); 7];
        changed_routes[0].route_generation += 1;
        changed_routes[1].environment_generation += 1;
        changed_routes[2].app_server_process_generation += 1;
        changed_routes[3].plan_fingerprint = Digest::of_text("changed-plan");
        changed_routes[4].project_id = RadioId::new("different-project").unwrap();
        changed_routes[5].session.credential_ref = RadioId::new("different-credential").unwrap();
        changed_routes[6].session.host = RadioId::new("different-container").unwrap();
        for changed in changed_routes {
            assert!(require_unchanged_recovery_route(Some(&expected), Some(&changed)).is_err());
        }
    }

    #[test]
    fn remote_restart_removal_uses_the_retained_credential_even_when_the_route_is_absent() {
        let (mut route, _) = retained_route_fixture();
        route.environment_generation = 2;
        route.app_server_process_generation = 2;
        route.session.credential_ref =
            RadioId::new("environment-environment-1-generation-1").unwrap();
        let project_id = route.project_id.clone();
        let environment_id = route.environment_id.clone();
        let retained = route.session.credential_ref.clone();

        assert_eq!(
            validate_environment_unregistration_route(
                Some(&route),
                &project_id,
                &environment_id,
                2,
                &retained,
            )
            .unwrap(),
            Some(route.route_generation)
        );
        assert_eq!(
            validate_environment_unregistration_route(
                None,
                &project_id,
                &environment_id,
                2,
                &retained,
            )
            .unwrap(),
            None
        );
        assert!(
            validate_environment_unregistration_route(
                Some(&route),
                &project_id,
                &environment_id,
                2,
                &RadioId::new("environment-environment-1-generation-2").unwrap(),
            )
            .is_err()
        );
    }

    #[test]
    fn interrupted_rotation_cleanup_selects_the_exact_hub_owned_credential() {
        let (mut route, mut profile) = retained_route_fixture();
        let previous = route.session.credential_ref.clone();
        let next = RadioId::new("credential-2").unwrap();
        route.session.credential_ref = next.clone();
        assert_eq!(
            removal_active_credential(Some(&route), None, &next, Some(&previous)).unwrap(),
            next
        );

        profile.environment_credential_ref = previous.clone();
        assert_eq!(
            removal_active_credential(None, Some(&profile), &next, Some(&previous)).unwrap(),
            previous
        );
        assert!(
            removal_active_credential(
                Some(&route),
                None,
                &RadioId::new("credential-3").unwrap(),
                Some(&RadioId::new("credential-4").unwrap()),
            )
            .is_err()
        );
    }

    #[test]
    fn exact_route_retry_preserves_its_fence_and_changed_content_advances_it() {
        let (current, _) = retained_route_fixture();
        let mut exact_candidate = current.clone();
        exact_candidate.route_generation += 1;
        assert_eq!(
            route_for_registration(Some(&current), exact_candidate),
            current
        );

        let mut changed_candidate = current.clone();
        changed_candidate.route_generation += 1;
        changed_candidate.app_server_process_generation += 1;
        assert_eq!(
            route_for_registration(Some(&current), changed_candidate.clone()),
            changed_candidate
        );
    }

    #[test]
    fn lost_route_registration_response_requires_an_accepted_exact_revalidation() {
        let (current, _) = retained_route_fixture();
        let mut desired = current.clone();
        desired.route_generation += 1;
        desired.app_server_process_generation += 1;

        assert_eq!(
            route_registration_retry_fence(Some(&current), &desired, Some(&current)).unwrap(),
            Some(current.route_generation)
        );
        assert_eq!(
            route_registration_retry_fence(Some(&current), &desired, Some(&desired)).unwrap(),
            Some(desired.route_generation)
        );

        let mut crossed = desired.clone();
        crossed.route_generation += 1;
        assert!(route_registration_retry_fence(Some(&current), &desired, Some(&crossed)).is_err());
    }

    #[test]
    fn controller_import_retries_typed_unavailable_and_requires_exact_registration() {
        let profile_id = Id::new("profile-1").unwrap();
        let attempts = Cell::new(0);
        retry_reconciliation(|| {
            let attempt = attempts.get() + 1;
            attempts.set(attempt);
            let response = if attempt == 1 {
                DockerControllerAdminResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                }
            } else {
                DockerControllerAdminResponse::Registered {
                    profile_id: profile_id.clone(),
                    profile_generation: 2,
                    app_server_process_generation: 3,
                }
            };
            validate_controller_registration_response(response, &profile_id, 2, 3)
        })
        .unwrap();
        assert_eq!(attempts.get(), 2);

        assert!(
            validate_controller_registration_response(
                DockerControllerAdminResponse::Registered {
                    profile_id,
                    profile_generation: 2,
                    app_server_process_generation: 4,
                },
                &Id::new("profile-1").unwrap(),
                2,
                3,
            )
            .is_err()
        );
    }

    #[test]
    fn controller_unregistration_requires_the_exact_recorded_identity() {
        let (route, _) = retained_route_fixture();
        let project_id = Id::new(route.project_id.as_str().to_owned()).unwrap();
        let environment_id = Id::new(route.environment_id.as_str().to_owned()).unwrap();
        let profile_id = Id::new("profile-1").unwrap();
        let profile_generation = 2;
        let fences = DockerControllerUnregistrationFences {
            previous: Some(DockerControllerEnvironmentFence {
                profile_id: profile_id.clone(),
                profile_generation: 1,
                environment_generation: route.environment_generation,
            }),
            current: DockerControllerEnvironmentFence {
                profile_id,
                profile_generation,
                environment_generation: route.environment_generation,
            },
        };
        let exact = DockerControllerAdminResponse::Unregistered {
            runtime_id: Id::new(LOCAL_RUNTIME_ID).unwrap(),
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
            fences: fences.clone(),
            removed: true,
        };
        validate_controller_unregistration_response(
            exact.clone(),
            &project_id,
            &environment_id,
            &fences,
        )
        .unwrap();

        let mut stale = exact.clone();
        let DockerControllerAdminResponse::Unregistered {
            fences: stale_fences,
            ..
        } = &mut stale
        else {
            unreachable!()
        };
        stale_fences.current.environment_generation += 1;
        assert!(
            validate_controller_unregistration_response(
                stale,
                &Id::new(route.project_id.as_str().to_owned()).unwrap(),
                &Id::new(route.environment_id.as_str().to_owned()).unwrap(),
                &fences,
            )
            .is_err()
        );

        let mut stale_previous = fences.clone();
        stale_previous.previous.as_mut().unwrap().profile_generation = 0;
        assert!(
            validate_controller_unregistration_response(
                DockerControllerAdminResponse::Unregistered {
                    runtime_id: Id::new(LOCAL_RUNTIME_ID).unwrap(),
                    project_id: Id::new(route.project_id.as_str().to_owned()).unwrap(),
                    environment_id: Id::new(route.environment_id.as_str().to_owned()).unwrap(),
                    fences: stale_previous,
                    removed: false,
                },
                &Id::new(route.project_id.as_str().to_owned()).unwrap(),
                &Id::new(route.environment_id.as_str().to_owned()).unwrap(),
                &fences,
            )
            .is_err()
        );

        let unavailable = validate_controller_unregistration_response(
            DockerControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Unavailable,
            },
            &Id::new(route.project_id.as_str().to_owned()).unwrap(),
            &Id::new(route.environment_id.as_str().to_owned()).unwrap(),
            &fences,
        )
        .unwrap_err();
        assert!(matches!(
            unavailable,
            CommandError::HostControl(error) if error.retryable
        ));

        let attempts = Cell::new(0);
        retry_reconciliation(|| {
            let attempt = attempts.get() + 1;
            attempts.set(attempt);
            let response = if attempt == 1 {
                DockerControllerAdminResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                }
            } else {
                DockerControllerAdminResponse::Unregistered {
                    runtime_id: Id::new(LOCAL_RUNTIME_ID).unwrap(),
                    project_id: Id::new(route.project_id.as_str().to_owned()).unwrap(),
                    environment_id: Id::new(route.environment_id.as_str().to_owned()).unwrap(),
                    fences: fences.clone(),
                    removed: false,
                }
            };
            validate_controller_unregistration_response(
                response,
                &Id::new(route.project_id.as_str().to_owned()).unwrap(),
                &Id::new(route.environment_id.as_str().to_owned()).unwrap(),
                &fences,
            )
        })
        .unwrap();
        assert_eq!(attempts.get(), 2);
    }

    // TC-CON-HOST-CONTROL-002: quiescence cannot act on a crossed or newer route.
    #[test]
    fn recreated_compute_requires_a_prior_exact_route_before_retirement() {
        let (route, _) = retained_route_fixture();
        let mut expectation = retained_route_expectation();
        expectation.maximum_process_generation = None;
        assert_eq!(
            retained_radio_credential(&expectation, Some(&route)).unwrap(),
            None
        );
        assert_eq!(retained_radio_credential(&expectation, None).unwrap(), None);

        let mut crossed = route.clone();
        crossed.project_id = RadioId::new("other-project").unwrap();
        assert!(retained_radio_credential(&expectation, Some(&crossed)).is_err());

        let mut current = route;
        current.environment_generation = expectation.maximum_environment_generation;
        assert!(retained_radio_credential(&expectation, Some(&current)).is_err());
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
