use spacesuit_runtime::ControllerAdministration;
mod native;
pub(crate) use native::System as NativeRadioSystem;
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
    environment::EnvironmentInstanceId,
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
    AppServerProcess, CodexRuntimeIdentity, DockerRadioSystem, DockerResourceSet,
    RuntimeServiceStatus, RuntimeSshReady, TargetArchitecture,
};
use spacesuit_radio::{
    DriverArchitecture, HubAdminResponse, HubAdminResult, HubEnvironmentRoute,
    HubEnvironmentSessionRoute, HubProjectRoute, HubProviderRegistration,
    ProjectNotificationPolicy, RadioError, RadioErrorCode, RadioId, accepted_driver_compatibility,
};
use spacesuit_runtime::{
    ControllerAdminRequest, ControllerAdminResponse, DOCKER_RUNTIME_BACKEND_KIND,
    EnvironmentReadinessRegistration, FreshEnvironmentImport, FreshHostResult,
    RUNTIME_REALIZATION_VERSION, RuntimeRealization,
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
    Status(StatusCommand),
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

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
struct StatusCommand {
    #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
    format: StatusFormat,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
enum StatusFormat {
    #[default]
    Human,
    Json,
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
        active: &runtime::ActiveDockerEnvironment,
    ) -> Result<(), CommandError> {
        let registered_environment_generation = active.environment_generation();
        if active.resources.private_control_ingress.is_none() {
            let system = radio_system()?;
            return unregister_controller_environment(
                &system,
                &active.resources.owner_id,
                &active.resources.environment_id,
                registered_environment_generation,
                &active.resources,
            );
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
                &active.resources,
            )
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
pub(crate) enum ReconciliationTransport {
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
            RadioAction::Status(command) => status(command.format),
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
            Self::Status(_)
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
    let system = native::System::selected(None)?;
    match command.action {
        RemoteLifecycleAction::Enable(command) => {
            system.ensure_controller(command.image.as_deref())?;
            println!("Remote lifecycle is enabled; the Runtime Controller is healthy.");
        }
        RemoteLifecycleAction::Disable => {
            system.stop_controller()?;
            println!("Remote lifecycle is disabled; the Runtime Controller is stopped.");
        }
        RemoteLifecycleAction::Status => match system.controller_status()? {
            RuntimeServiceStatus::Absent => println!("Runtime Controller is absent."),
            RuntimeServiceStatus::Stopped => println!("Runtime Controller is stopped."),
            RuntimeServiceStatus::Stopping => println!("Runtime Controller is stopping."),
            RuntimeServiceStatus::Starting => println!("Runtime Controller is starting."),
            RuntimeServiceStatus::Healthy => println!("Runtime Controller is healthy."),
            RuntimeServiceStatus::Unhealthy => println!("Runtime Controller is unhealthy."),
        },
    }
    Ok(())
}

fn ensure(command: EnsureCommand) -> Result<(), CommandError> {
    native::System::selected(None)?.ensure_hub(command.image.as_deref())?;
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
    let system = native::System::selected(None)?;
    system.ensure_hub(command.image.as_deref())?;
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

/// Reuse a route for the directly discovered process without consulting the
/// Controller. A completed remote restart can have advanced the route while
/// the local cache was offline.
pub(crate) fn reconcile_session_route(
    project_id: &str,
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<RemoteLifecycleReconciliation, CommandError> {
    let system = radio_system()?;
    let environment_id = RadioId::new(active.resources.environment_id.as_str())?;
    let retained_route = existing_environment_route(&system, &environment_id)?;
    let (environment_generation, retained_credential_ref) = discovered_radio_route(
        &RetainedRadioRouteExpectation {
            project_id: RadioId::new(project_id)?,
            environment_id,
            maximum_environment_generation: active.environment_generation(),
            maximum_process_generation: active.app_server_process_generation(),
            container_host: RadioId::new(active.resources.container_name.clone())?,
        },
        active.resources.runtime_user.as_str(),
        retained_route.as_ref(),
    )?;
    if environment_generation != active.environment_generation() {
        active.record_discovered_environment_generation(environment_generation)?;
    }
    Ok(RemoteLifecycleReconciliation {
        retained_route,
        retained_credential_ref,
        app_server_process_generation: active.app_server_process_generation(),
    })
}

/// The caller has already discovered the live process in the owned container.
/// Route process/runtime observations may be stale; SSH readiness validates the
/// retained credential against the current host key before route publication.
fn discovered_radio_route(
    expected: &RetainedRadioRouteExpectation,
    runtime_user: &str,
    route: Option<&HubEnvironmentRoute>,
) -> Result<(u64, Option<RadioId>), CommandError> {
    let Some(route) = route else {
        return Ok((expected.maximum_environment_generation, None));
    };
    require_route_owner(route, &expected.project_id, &expected.environment_id)?;
    if route.environment_generation < expected.maximum_environment_generation {
        return Ok((expected.maximum_environment_generation, None));
    }
    if route.app_server_instance_id.as_str() != format!("app-server-{}", expected.environment_id)
        || route.session.host != expected.container_host
        || route.session.user.as_str() != runtime_user
        || route.app_server_process_generation == 0
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    Ok((
        route.environment_generation,
        Some(route.session.credential_ref.clone()),
    ))
}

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
    if controller_retains_replaced_compute(&system, active)? {
        retained_radio_credential(&expectation, reconciliation.retained_route.as_ref())?;
        reconciliation.prepare_local_app_server_start(active)?;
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
    if controller_retains_replaced_compute(&system, active)? {
        reconciliation.prepare_local_app_server_start(active)?;
    }
    reconciliation.app_server_process_generation = reconcile_local_controller(&system, active)?;
    Ok(reconciliation)
}

fn controller_retains_replaced_compute(
    system: &DockerRadioSystem,
    active: &runtime::ActiveDockerEnvironment,
) -> Result<bool, CommandError> {
    Ok(
        with_enabled_controller_reconciliation(system, |system, transport| {
            controller_environment_capability(
                system,
                transport,
                &active.resources.owner_id,
                &active.resources.environment_id,
            )
        })?
        .and_then(|(capability, _)| capability)
        .is_some_and(|capability| {
            capability.environment_generation < active.environment_generation()
        }),
    )
}

fn reconcile_local_controller(
    system: &DockerRadioSystem,
    active: &mut runtime::ActiveDockerEnvironment,
) -> Result<Option<u64>, CommandError> {
    let observation = with_enabled_controller_reconciliation(system, |system, transport| {
        observe_controller_registration(
            system,
            transport,
            &active.resources.owner_id,
            &active.resources.environment_id,
        )
    })?;
    match observation.map(|(observation, _)| observation) {
        Some(observation) if observation.capability.is_none() && observation.receipt.is_none() => {
            unregister_controller_environment(
                system,
                &active.resources.owner_id,
                &active.resources.environment_id,
                active.environment_generation(),
                &active.resources,
            )?;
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
    observed: Option<&RuntimeSshReady>,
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
    ensure_project_on(&system, configuration, project)
}

pub(crate) fn ensure_project_for_kubernetes(
    system: &spacesuit_runtime::KubernetesControllerAdministration,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    if !configuration.radio_enabled() {
        return Ok(());
    }
    native::ensure_kubernetes_hub(system)?;
    ensure_project_on(system, configuration, configuration.project_id())
}

fn ensure_project_on(
    system: &impl spacesuit_runtime::HubAdministration,
    configuration: &ConfigurationDocument,
    project: &str,
) -> Result<(), CommandError> {
    let configured = configuration.radio_slack_credentials().ok_or_else(|| {
        radio_error(
            RadioErrorCode::InvalidState,
            "Slack credentials are absent from the Radio configuration",
        )
    })?;
    let channel_name =
        spacesuit_radio::slack_project_channel_name(project, configured.channel_name.as_deref())?;
    let status = hub_json::<Value>(system, "status", None)?;
    if !matches!(status.result, Some(HubAdminResult::Status { ref status }) if !status.panic_locked)
    {
        return Err(radio_error(RadioErrorCode::Disabled, "Radio is panic-locked").into());
    }
    install_credentials(system, configuration)?;
    require_accepted_action(
        hub_json::<Value>(system, "enable-for-launch", None)?,
        "enable-for-launch",
    )?;
    let project = RadioId::new(project.to_owned())?;
    let request = json!({"projectId": project, "credentialRef": DEFAULT_SLACK_CREDENTIAL_REF, "ownerUserId": configured.owner_user_id, "channelName": channel_name});
    let mut response = hub_json(system, "ensure-project-setup", Some(&request))?;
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
        response = hub_json(
            system,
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
    session_name: &EnvironmentInstanceId,
    environment_generation: u64,
    plan_fingerprint: &Digest,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
    ready: &RuntimeSshReady,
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
            TargetArchitecture::Amd64 => DriverArchitecture::LinuxAmd64,
            TargetArchitecture::Arm64 => DriverArchitecture::LinuxArm64,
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
        session_name: Some(session_name.clone()),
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
) -> Result<ControllerEnvironmentObservation, CommandError> {
    with_hub_lifecycle_reconciliation(|system, hub_transport| {
        let environment_id = RadioId::new(environment_id.as_str().to_owned())?;
        let project_id = RadioId::new(project_id.as_str().to_owned())?;
        let route = existing_environment_route_via(system, hub_transport, &environment_id)?;
        if let Some(route) = &route {
            require_route_owner(route, &project_id, &environment_id)?;
            mark_environment_route_unavailable(system, hub_transport, route)?;
        }

        let observation =
            with_enabled_controller_reconciliation(system, |system, controller_transport| {
                observe_controller_registration(
                    system,
                    controller_transport,
                    &Id::new(project_id.as_str().to_owned())?,
                    &Id::new(environment_id.as_str().to_owned())?,
                )
            })?
            .map(|(observation, _)| observation)
            .unwrap_or(ControllerEnvironmentObservation {
                capability: None,
                receipt: None,
            });

        let Some(receipt) = observation.receipt.as_ref() else {
            return Ok(observation);
        };
        if receipt.project_id.as_ref().map(Id::as_str) != Some(project_id.as_str()) {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                "the Runtime Controller registration belongs to another project",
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
) -> Result<ControllerEnvironmentObservation, CommandError> {
    let system = radio_system()?;
    with_enabled_controller_reconciliation(&system, |system, transport| {
        observe_controller_registration(system, transport, project_id, environment_id)
    })
    .map(|observation| {
        observation.map(|(observation, _)| observation).unwrap_or(
            ControllerEnvironmentObservation {
                capability: None,
                receipt: None,
            },
        )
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
        let environment = RadioId::new(claim.request.environment_id.as_str())?;
        if existing_environment_route_via(system, transport, &environment)?.is_some() {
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
    resources: &spacesuit_provider_docker::DockerResourceSet,
) -> Result<(), CommandError> {
    let system = radio_system()?;
    unregister_controller_environment(
        &system,
        project_id,
        environment_id,
        recorded_environment_generation,
        resources,
    )
}

/// Retire authority left by an interrupted activation before compute can be
/// replaced again. A current or newer Hub route requires ordinary process
/// reconciliation; this path has no recorded process generation to bound it.
pub(crate) fn unregister_controller_before_replacement(
    environment_generation: u64,
    resources: &spacesuit_provider_docker::DockerResourceSet,
) -> Result<(), CommandError> {
    if resources.private_control_ingress.is_none() {
        return unregister_controller_before_local_stop(
            &resources.owner_id,
            &resources.environment_id,
            environment_generation,
            resources,
        );
    }
    with_hub_lifecycle_reconciliation(|system, transport| {
        let expectation = RetainedRadioRouteExpectation {
            project_id: RadioId::new(resources.owner_id.as_str())?,
            environment_id: RadioId::new(resources.environment_id.as_str())?,
            maximum_environment_generation: environment_generation,
            maximum_process_generation: None,
            container_host: RadioId::new(resources.container_name.clone())?,
        };
        let route = existing_environment_route_via(system, transport, &expectation.environment_id)?;
        retained_radio_credential(&expectation, route.as_ref())?;
        if let Some(route) = &route {
            mark_environment_route_unavailable(system, transport, route)?;
        }
        unregister_controller_environment(
            system,
            &resources.owner_id,
            &resources.environment_id,
            environment_generation,
            resources,
        )
    })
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
        creation_idempotency_key: None,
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
    resources: &spacesuit_provider_docker::DockerResourceSet,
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
            resources,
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
        let expected_credential_ref = removal_active_credential(
            route.as_ref(),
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
            resources,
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
    current: &RadioId,
    superseded: Option<&RadioId>,
) -> Result<RadioId, CommandError> {
    let observed = route.map(|route| &route.session.credential_ref);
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
    resources: &spacesuit_provider_docker::DockerResourceSet,
) -> Result<(), CommandError> {
    if expected_environment_generation == 0
        || resources.owner_id != *project_id
        || resources.environment_id != *environment_id
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    // This backend cannot manage a private engine; no runtime import is made.
    if resources.private_engine.is_some() {
        return Ok(());
    }
    let transport = controller_reconciliation_transport(system)?;
    let request = ControllerAdminRequest::ReleaseEnvironment {
        runtime_id: Id::new(LOCAL_RUNTIME_ID)?,
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
        environment_generation: expected_environment_generation,
        resources: Box::new(resources.clone()),
    };
    retry_reconciliation(
        || match controller_admin_via(system, transport, &request)? {
            ControllerAdminResponse::Released {
                runtime_id,
                project_id: project,
                environment_id: environment,
                environment_generation,
            } if runtime_id.as_str() == LOCAL_RUNTIME_ID
                && project == *project_id
                && environment == *environment_id
                && environment_generation == expected_environment_generation =>
            {
                Ok(())
            }
            ControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Unavailable,
            } => Err(HostControlError::backend_failure(true).into()),
            _ => Err(HostControlError::provider_contract_mismatch().into()),
        },
    )?;
    Ok(())
}

pub(crate) fn controller_reconciliation_transport(
    system: &DockerRadioSystem,
) -> Result<ReconciliationTransport, CommandError> {
    required_reconciliation_transport(system.runtime_controller_status()?)
}

/// Use the same Controller handlers with ordinary admission closed for cleanup.
pub(crate) struct ControllerReconciliation<'a, C = DockerRadioSystem> {
    pub system: &'a C,
    pub transport: ReconciliationTransport,
}

impl<C: ControllerAdministration> ControllerAdministration for ControllerReconciliation<'_, C> {
    type ResourceSet = C::ResourceSet;

    fn controller_request(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        match self.transport {
            ReconciliationTransport::Socket => self.system.controller_request(request),
            ReconciliationTransport::OneShot => self.system.controller_request_once(request),
        }
    }

    fn controller_request_once(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, HostControlError> {
        self.system.controller_request_once(request)
    }

    fn exchange_administration(
        &self,
        body: zeroize::Zeroizing<Vec<u8>>,
        one_shot: bool,
    ) -> Result<spacesuit_core::process::SupervisedProcessOutcome, HostControlError> {
        self.system.exchange_administration(
            body,
            one_shot || matches!(self.transport, ReconciliationTransport::OneShot),
        )
    }
}

pub(crate) fn controller_request_via(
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

pub(crate) fn controller_admin_via(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
    request: &ControllerAdminRequest,
) -> Result<ControllerAdminResponse, CommandError> {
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
    status: RuntimeServiceStatus,
) -> Result<Option<ReconciliationTransport>, CommandError> {
    if status == RuntimeServiceStatus::Absent {
        Ok(None)
    } else {
        required_reconciliation_transport(status).map(Some)
    }
}

fn required_reconciliation_transport(
    status: RuntimeServiceStatus,
) -> Result<ReconciliationTransport, CommandError> {
    match status {
        RuntimeServiceStatus::Absent | RuntimeServiceStatus::Stopped => {
            Ok(ReconciliationTransport::OneShot)
        }
        RuntimeServiceStatus::Healthy => Ok(ReconciliationTransport::Socket),
        RuntimeServiceStatus::Starting
        | RuntimeServiceStatus::Stopping
        | RuntimeServiceStatus::Unhealthy => Err(HostControlError::backend_failure(true).into()),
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
    ssh: &RuntimeSshReady,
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
    ssh: &RuntimeSshReady,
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
    ssh: &RuntimeSshReady,
    codex_runtime: &CodexRuntimeIdentity,
) -> Result<RemoteLifecycleRegistration, CommandError> {
    let system = radio_system()?;
    let registered = with_enabled_controller_reconciliation(&system, |system, transport| {
        let fresh_claim = active.fresh_claim().cloned();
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
        let readiness = EnvironmentReadinessRegistration::for_clients(
            process,
            ssh,
            Some(desktop_authorized_public_key),
            credential.map(|credential| credential.public_key.as_slice()),
        )?;
        let import = if let Some(claim) = &fresh_claim {
            // Fresh already owns one allocated identity through its Controller
            // claim. Repetition completes that same immutable operation.
            let profile_id = Id::new(
                lifecycle_profile_id(&RadioId::new(project_id)?, &active.resources.environment_id)?
                    .as_str(),
            )?;
            let realization = RuntimeRealization {
                contract_version: RUNTIME_REALIZATION_VERSION.to_owned(),
                runtime_id: claim.runtime_id.clone(),
                project_id: claim.project_id.clone(),
                profile_id: profile_id.clone(),
                profile_generation: 1,
                target_fingerprint: active.provider.target().fingerprint().clone(),
                plan_fingerprint: active.plan_fingerprint().clone(),
                plan: active.plan().clone(),
                resource_set_fingerprint: RuntimeRealization::fingerprint_imported_resources(
                    &active.resources,
                )?,
            };
            let profile = RegisteredEnvironmentProfile {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                profile_id,
                runtime_id: claim.runtime_id.clone(),
                project_id: claim.project_id.clone(),
                generation: 1,
                backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND)?,
                realization_digest: realization.digest()?,
                project_quota,
            };
            ControllerAdminRequest::CompleteFreshLaunch {
                fence: claim.fence(),
                result: FreshHostResult::Created {
                    import: Box::new(FreshEnvironmentImport {
                        profile,
                        realization,
                        environment_generation: active.environment_generation(),
                        connection: spacesuit_core::runtime_control::RuntimeConnectionFacts {
                            ssh_host: ssh.endpoint.host_address.clone(),
                            ssh_port: ssh.endpoint.host_port,
                            ssh_user: ssh.endpoint.runtime_user.clone(),
                            ssh_host_public_key: ssh.host_public_key.clone(),
                            session_public_key: readiness.radio_authorized_public_key.clone(),
                            plan_fingerprint: active.plan_fingerprint().clone(),
                            architecture: match codex_runtime.architecture {
                                spacesuit_provider_docker::TargetArchitecture::Amd64 => {
                                    spacesuit_core::operations::TargetArchitecture::Amd64
                                }
                                spacesuit_provider_docker::TargetArchitecture::Arm64 => {
                                    spacesuit_core::operations::TargetArchitecture::Arm64
                                }
                            },
                            codex_release: codex_runtime.release.clone(),
                            codex_digest: codex_runtime.runtime_digest.clone(),
                        },
                        resources: Box::new(active.resources.clone()),
                        readiness,
                    }),
                },
            }
        } else {
            ControllerAdminRequest::ReconcileEnvironment {
                plan_fingerprint: active.plan_fingerprint().clone(),
                plan: active.plan().clone(),
                project_quota,
                environment_generation: active.environment_generation(),
                readiness,
                resources: Box::new(active.resources.clone()),
            }
        };
        retry_reconciliation(|| {
            let response = controller_admin_via(system, transport, &import)?;
            match (fresh_claim.as_ref(), response) {
                (Some(claim), ControllerAdminResponse::FreshCompleted { receipt })
                    if receipt.outcome == FreshOutcome::Created
                        && receipt.operation_id.as_ref() == Some(&claim.operation_id)
                        && receipt.runtime_id == claim.runtime_id
                        && receipt.project_id == claim.project_id
                        && receipt.environment_id.as_ref() == Some(&claim.environment_id)
                        && receipt.environment_generation
                            == Some(active.environment_generation())
                        && receipt.app_server_process_generation
                            == Some(process.process_generation) =>
                {
                    receipt.validate()?;
                    Ok(())
                }
                (
                    None,
                    ControllerAdminResponse::Registered {
                        profile_generation,
                        app_server_process_generation,
                        ..
                    },
                ) if profile_generation > 0
                    && app_server_process_generation == process.process_generation =>
                {
                    Ok(())
                }
                (
                    _,
                    ControllerAdminResponse::Failed {
                        failure: RuntimeControllerControlFailure::Unavailable,
                    },
                ) => Err(HostControlError::backend_failure(true).into()),
                _ => Err(HostControlError::provider_contract_mismatch().into()),
            }
        })?;
        if fresh_claim.is_none() {
            let capability = controller_environment_capability(
                system,
                transport,
                &active.resources.owner_id,
                &active.resources.environment_id,
            )?
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
            if capability.app_server_process_generation != process.process_generation {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            active.record_discovered_environment_generation(capability.environment_generation)?;
        }
        if fresh_claim.is_some() {
            let credential = credential.ok_or_else(HostControlError::provider_contract_mismatch)?;
            register_environment(
                credential,
                project_id,
                &active.resources.environment_id,
                active.environment_instance_id(),
                active.environment_generation(),
                active.plan_fingerprint(),
                codex_runtime,
                process,
                ssh,
                false,
            )?;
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

fn lifecycle_profile_id(project_id: &RadioId, environment_id: &Id) -> Result<RadioId, RadioError> {
    let identity = Digest::of_text(&format!(
        "spacesuit-runtime-profile/v1:{}:{}",
        project_id.as_str(),
        environment_id.as_str(),
    ));
    RadioId::new(format!("runtime-profile-{}", &identity.as_str()[7..31]))
}

fn runtime_controller_project_quota(
    system: &DockerRadioSystem,
    transport: ReconciliationTransport,
) -> Result<RuntimeControllerQuota, HostControlError> {
    validated_runtime_controller_project_quota(match transport {
        ReconciliationTransport::Socket => {
            system.controller_admin(&ControllerAdminRequest::QueryInstallationQuota)
        }
        ReconciliationTransport::OneShot => {
            system.controller_admin_once(&ControllerAdminRequest::QueryInstallationQuota)
        }
    }?)
}

fn validated_runtime_controller_project_quota(
    response: ControllerAdminResponse,
) -> Result<RuntimeControllerQuota, HostControlError> {
    match response {
        ControllerAdminResponse::InstallationQuota { quota } => {
            quota.validate()?;
            Ok(quota)
        }
        _ => Err(HostControlError::backend_failure(false)),
    }
}

fn install_credentials_and_enable(
    system: &impl spacesuit_runtime::HubAdministration,
    configuration: &ConfigurationDocument,
) -> Result<(), CommandError> {
    install_credentials(system, configuration)?;
    require_accepted_action(hub_json::<Value>(system, "enable", None)?, "enable")?;
    Ok(())
}

fn install_credentials(
    system: &impl spacesuit_runtime::HubAdministration,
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
    require_accepted_action(
        hub_json(system, "install-slack-credentials", Some(&body))?,
        "install-slack-credentials",
    )?;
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

fn status(format: StatusFormat) -> Result<(), CommandError> {
    let system = native::System::selected(None)?;
    match system.hub_status()? {
        RuntimeServiceStatus::Absent => println!("Radio Hub is not installed."),
        RuntimeServiceStatus::Stopped => println!("Radio Hub is stopped."),
        RuntimeServiceStatus::Stopping => println!("Radio Hub is stopping."),
        RuntimeServiceStatus::Starting => println!("Radio Hub is starting."),
        RuntimeServiceStatus::Unhealthy => println!("Radio Hub is unhealthy."),
        RuntimeServiceStatus::Healthy => {
            let value = hub_json::<Value>(&system, "status", None)?;
            println!("{}", render_status(&value, format)?);
        }
    }
    Ok(())
}

fn render_status(
    value: &HubAdminResponse,
    format: StatusFormat,
) -> Result<String, HostControlError> {
    if format == StatusFormat::Json {
        return serde_json::to_string_pretty(value)
            .map_err(|_| HostControlError::backend_failure(false));
    }
    let Some(HubAdminResult::Status { status }) = &value.result else {
        return Err(HostControlError::backend_failure(false));
    };
    Ok(format!(
        "Radio Hub is healthy.\nReady: {}. Enabled: {}. Panic locked: {}.\nProviders: {}. Projects: {}. Environments: {}.\nThreads: {}. Attachments: {}. Pending output: {}.",
        status.ready,
        status.enabled,
        status.panic_locked,
        status.provider_count,
        status.project_count,
        status.environment_count,
        status.thread_count,
        status.attachment_count,
        status.outbox_count,
    ))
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
    require_accepted_action(
        hub_json(
            &native::System::selected(None)?,
            "register-provider",
            Some(&registration),
        )?,
        "register-provider",
    )?;
    println!("Radio provider registered.");
    Ok(())
}

fn register_project_channel(command: RegisterProjectChannelCommand) -> Result<(), CommandError> {
    let system = native::System::selected(Some(&command.project_id))?;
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
    require_accepted_action(
        hub_json(&system, "register-project-channel", Some(&route))?,
        "register-project-channel",
    )?;
    println!("Project channel registered.");
    Ok(())
}

fn detach_project_channel(command: DetachProjectChannelCommand) -> Result<(), CommandError> {
    let system = native::System::selected(Some(&command.project_id))?;
    let body = json!({ "projectId": id(command.project_id)? });
    require_accepted_action(
        hub_json(&system, "detach-project-channel", Some(&body))?,
        "detach-project-channel",
    )?;
    println!("Project channel detached.");
    Ok(())
}

fn set_project_notifications(command: SetProjectNotificationsCommand) -> Result<(), CommandError> {
    let system = native::System::selected(Some(&command.project_id))?;
    let body = json!({
        "projectId": id(command.project_id)?,
        "policy": ProjectNotificationPolicy::from(command.policy),
    });
    require_accepted_action(
        hub_json(&system, "set-project-notification-policy", Some(&body))?,
        "set-project-notification-policy",
    )?;
    println!("Project notification policy updated.");
    Ok(())
}

fn stop() -> Result<(), CommandError> {
    native::System::selected(None)?.stop_hub()?;
    println!("Radio Hub stopped; its bounded state and secrets were retained.");
    Ok(())
}

fn mode_action(action: &'static str) -> Result<(), CommandError> {
    require_accepted_action(
        hub_json::<Value>(&native::System::selected(None)?, action, None)?,
        action,
    )?;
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

fn ensure_radio_system(image: Option<&str>) -> Result<DockerRadioSystem, CommandError> {
    let system = radio_system()?;
    ensure_docker_radio_system(&system, image)?;
    Ok(system)
}

fn ensure_docker_radio_system(
    system: &DockerRadioSystem,
    image: Option<&str>,
) -> Result<(), CommandError> {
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
    Ok(())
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

fn hub_json<T: Serialize>(
    system: &impl spacesuit_runtime::HubAdministration,
    action: &'static str,
    body: Option<&T>,
) -> Result<HubAdminResponse, CommandError> {
    retry_reconciliation(|| {
        let body = match body {
            Some(value) => Zeroizing::new(
                serde_json::to_vec(value)
                    .map_err(|_| HostControlError::provider_contract_mismatch())?,
            ),
            None => Zeroizing::new(Vec::new()),
        };
        let response = system.exchange_hub(action, body)?;
        if response.len() > MAX_ADMIN_RESPONSE_BYTES {
            return Err(HostControlError::backend_failure(false).into());
        }
        serde_json::from_slice(&response)
            .map_err(|_| HostControlError::backend_failure(false).into())
    })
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
        environment::EnvironmentInstanceId,
        host_control::{HostControlError, Id},
        operations::OperationsStore,
        runtime_control::RuntimeControllerQuota,
    };
    use spacesuit_provider_docker::RuntimeServiceStatus;
    use spacesuit_radio::{
        DriverArchitecture, HubAdminFailure, HubAdminResponse, HubAdminResult, HubEnvironmentRoute,
        HubEnvironmentSessionRoute, RadioId, accepted_driver_compatibility,
    };
    use spacesuit_runtime::ControllerAdminResponse;

    use super::{
        EnsureCommand, HubQuiescenceAttemptError, NotificationPolicyArgument, RadioAction,
        ReconciliationTransport, RemoteLifecycleAction, RemoteLifecycleCommand,
        RetainedRadioRouteExpectation, decode_environment_route_response,
        enabled_controller_reconciliation_transport, environment_credential_ref, hub_is_busy,
        reconcile_recorded_project_controls, removal_active_credential, require_accepted_action,
        require_unchanged_recovery_route, required_reconciliation_transport,
        retained_radio_credential, retry_hub_quiescence, retry_reconciliation,
        route_for_registration, route_registration_retry_fence,
        validate_environment_unregistration_route, validated_runtime_controller_project_quota,
        with_installation_mutation_lock_from_store,
    };
    use crate::commands::{Cli, CommandError};

    #[test]
    fn kubernetes_cleanup_uses_only_the_closed_controller_transport() {
        // TC-CON-HOST-CONTROL-001 / TC-CON-BACKEND-KUBERNETES-001:
        // after closing admission, both lifecycle and administration requests
        // must reach the one-shot owner of the same retained Controller state.
        use spacesuit_core::{
            process::SupervisedProcessOutcome,
            runtime_control::{RuntimeControllerControlRequest, RuntimeControllerControlResponse},
        };
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdministration};
        use zeroize::Zeroizing;

        struct Transport(RefCell<Vec<&'static str>>);
        impl ControllerAdministration for Transport {
            type ResourceSet = spacesuit_provider_kubernetes::KubernetesResourceSet;

            fn controller_request(
                &self,
                _: &RuntimeControllerControlRequest,
            ) -> Result<RuntimeControllerControlResponse, HostControlError> {
                self.0.borrow_mut().push("live-control");
                Err(HostControlError::backend_failure(false))
            }

            fn controller_request_once(
                &self,
                _: &RuntimeControllerControlRequest,
            ) -> Result<RuntimeControllerControlResponse, HostControlError> {
                self.0.borrow_mut().push("closed-control");
                Err(HostControlError::backend_failure(false))
            }

            fn exchange_administration(
                &self,
                _: Zeroizing<Vec<u8>>,
                one_shot: bool,
            ) -> Result<SupervisedProcessOutcome, HostControlError> {
                self.0.borrow_mut().push(if one_shot {
                    "closed-admin"
                } else {
                    "live-admin"
                });
                Err(HostControlError::backend_failure(false))
            }
        }

        let transport = Transport(RefCell::new(Vec::new()));
        for (mode, expected) in [
            (
                ReconciliationTransport::Socket,
                ["live-control", "live-admin"],
            ),
            (
                ReconciliationTransport::OneShot,
                ["closed-control", "closed-admin"],
            ),
        ] {
            transport.0.borrow_mut().clear();
            let owner = super::ControllerReconciliation {
                system: &transport,
                transport: mode,
            };
            assert!(
                owner
                    .controller_request(&RuntimeControllerControlRequest::Health)
                    .is_err()
            );
            assert!(
                owner
                    .controller_admin(&ControllerAdminRequest::Inventory)
                    .is_err()
            );
            assert_eq!(*transport.0.borrow(), expected);
        }
    }

    #[test]
    fn status_defaults_to_human_and_preserves_explicit_json() {
        let response = spacesuit_radio::HubAdminResponse {
            ok: true,
            result: Some(spacesuit_radio::HubAdminResult::Status {
                status: spacesuit_radio::HubStatus {
                    ready: true,
                    enabled: true,
                    panic_locked: false,
                    provider_count: 1,
                    project_count: 2,
                    environment_count: 0,
                    thread_count: 0,
                    attachment_count: 0,
                    outbox_count: 0,
                },
            }),
            error: None,
        };
        for (args, machine) in [
            (vec!["spacesuit", "radio", "status"], false),
            (
                vec!["spacesuit", "radio", "status", "--format", "json"],
                true,
            ),
        ] {
            let crate::commands::Command::Radio(command) =
                Cli::try_parse_from(args).unwrap().command.unwrap()
            else {
                panic!("expected radio")
            };
            let RadioAction::Status(command) = command.action else {
                panic!("expected status")
            };
            let text = super::render_status(&response, command.format).unwrap();
            if machine {
                assert_eq!(
                    serde_json::from_str::<serde_json::Value>(&text).unwrap(),
                    serde_json::to_value(&response).unwrap()
                );
            } else {
                assert!(text.starts_with("Radio Hub is healthy."));
                assert!(text.contains("Projects: 2. Environments: 0."));
            }
        }
    }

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
        assert!(!RadioAction::Status(super::StatusCommand::default()).requires_installation_lock());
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
            required_reconciliation_transport(RuntimeServiceStatus::Stopped).unwrap(),
            ReconciliationTransport::OneShot
        );
        assert_eq!(
            required_reconciliation_transport(RuntimeServiceStatus::Absent).unwrap(),
            ReconciliationTransport::OneShot
        );
        assert!(required_reconciliation_transport(RuntimeServiceStatus::Unhealthy).is_err());
        assert_eq!(
            enabled_controller_reconciliation_transport(RuntimeServiceStatus::Absent).unwrap(),
            None
        );
        assert_eq!(
            enabled_controller_reconciliation_transport(RuntimeServiceStatus::Stopped).unwrap(),
            Some(ReconciliationTransport::OneShot)
        );
    }

    fn retained_route_fixture() -> HubEnvironmentRoute {
        let project_id = RadioId::new("project-1").unwrap();
        let environment_id = RadioId::new("environment-1").unwrap();
        let credential_ref = RadioId::new("credential-1").unwrap();
        let plan_fingerprint = Digest::of_text("retained-plan");
        HubEnvironmentRoute {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
            session_name: Some(EnvironmentInstanceId::default()),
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
        }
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
    fn discovered_process_reuses_its_route_despite_independently_stale_counters() {
        let mut expected = retained_route_expectation();
        expected.maximum_environment_generation = 1;
        expected.maximum_process_generation = Some(5);
        let mut route = retained_route_fixture();
        route.environment_generation = 2;
        for route_process in [4, 5, 9] {
            route.app_server_process_generation = route_process;
            assert_eq!(
                super::discovered_radio_route(&expected, "developer", Some(&route)).unwrap(),
                (2, Some(route.session.credential_ref.clone()))
            );
        }
        for field in ["project", "environment", "host", "user", "instance"] {
            let mut crossed = route.clone();
            let foreign = RadioId::new("foreign").unwrap();
            match field {
                "project" => crossed.project_id = foreign,
                "environment" => crossed.environment_id = foreign,
                "host" => crossed.session.host = foreign,
                "user" => crossed.session.user = foreign,
                "instance" => crossed.app_server_instance_id = foreign,
                _ => unreachable!(),
            }
            assert!(
                super::discovered_radio_route(&expected, "developer", Some(&crossed)).is_err(),
                "{field}"
            );
        }
    }

    // TC-CON-HOST-CONTROL-001: recovery consumes one exact validated route
    // observation, even when a failed launch already recorded a newer plan.
    #[test]
    fn local_app_server_recovery_rejects_a_changed_route_snapshot() {
        let expected = retained_route_fixture();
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
        let mut route = retained_route_fixture();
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
        let mut route = retained_route_fixture();
        let previous = route.session.credential_ref.clone();
        let next = RadioId::new("credential-2").unwrap();
        route.session.credential_ref = next.clone();
        assert_eq!(
            removal_active_credential(Some(&route), &next, Some(&previous)).unwrap(),
            next
        );

        assert_eq!(
            removal_active_credential(None, &next, Some(&previous)).unwrap(),
            next
        );
        assert!(
            removal_active_credential(
                Some(&route),
                &RadioId::new("credential-3").unwrap(),
                Some(&RadioId::new("credential-4").unwrap()),
            )
            .is_err()
        );
    }

    #[test]
    fn exact_route_retry_preserves_its_fence_and_changed_content_advances_it() {
        let current = retained_route_fixture();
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
        let current = retained_route_fixture();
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

    // TC-CON-HOST-CONTROL-002: quiescence cannot act on a crossed or newer route.
    #[test]
    fn recreated_compute_requires_a_prior_exact_route_before_retirement() {
        let route = retained_route_fixture();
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
        let mut route = retained_route_fixture();
        route.plan_fingerprint = Digest::of_text("newer-local-plan");
        route.session.host = RadioId::new("replacement-container").unwrap();
        let mut expectation = retained_route_expectation();
        expectation.maximum_process_generation = None;
        let credential = retained_radio_credential(&expectation, Some(&route)).unwrap();

        assert_eq!(credential, None);
    }

    #[test]
    fn retained_lifecycle_route_reuses_credentials_for_the_same_generation() {
        let mut route = retained_route_fixture();
        route.environment_generation = 2;
        route.app_server_process_generation = 2;
        let credential =
            retained_radio_credential(&retained_route_expectation(), Some(&route)).unwrap();

        assert_eq!(credential, Some(RadioId::new("credential-1").unwrap()));
    }

    #[test]
    fn retained_lifecycle_route_rejects_crossed_or_ahead_state() {
        let route = retained_route_fixture();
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
        let mut route = retained_route_fixture();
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
                ControllerAdminResponse::InstallationQuota { quota }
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
                ControllerAdminResponse::InstallationQuota { quota: invalid }
            )
            .is_err()
        );
    }
}
