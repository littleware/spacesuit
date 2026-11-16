use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use clap::{Args, ValueEnum};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{
        LaunchProgressObserver, LaunchStage, ProviderKind, RuntimeProvider, RuntimeResources,
        RuntimeTarget,
    },
    configuration::{Digest, ProjectConfigurationOverrides},
    host_control::{HostControlError, Id},
    operations::{ContractRecordReference, EnvironmentSetGuard, LifecycleState, OperationsStore},
};
use spacesuit_provider_docker::{AppServerProcess, CodexRuntimeIdentity};

use crate::commands::{CommandError, radio, remote, runtime};

use super::{ProjectOverrideArguments, SessionArguments, controller, desktop_ssh, native_client};

#[path = "launch_progress.rs"]
mod progress;
use progress::LaunchProgress;

#[derive(Clone, Debug, Default, Eq, PartialEq, Args)]
pub struct LaunchCommand {
    /// Exact initialized project root; omission discovers the nearest ancestor.
    #[arg(
        long = "project",
        value_name = "PATH",
        value_parser = super::super::native_path::parse
    )]
    project_root: Option<PathBuf>,

    /// Launch the saved project without a local checkout or input capture.
    #[arg(long, value_name = "PROJECT_ID", value_parser = crate::commands::fresh::parse_id,
        conflicts_with_all = ["project_root", "rebuild", "repo", "repository_ref", "branch", "overlay_path", "assignments"])]
    registered_project: Option<Id>,

    /// Rebuild the Compose project image once before launching.
    #[arg(long)]
    rebuild: bool,

    /// Connect the official native Codex CLI after the environment is ready.
    #[arg(short = 'c', long)]
    connect: bool,

    /// Wait until Codex, SSH and configured client services are ready.
    #[arg(long)]
    wait_ready: bool,

    /// Set up Codex Remote after launch without asking; reuse existing pairing.
    #[arg(long, conflicts_with = "launch_format")]
    pair: bool,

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
    pub registered_project: Option<Id>,
    pub overrides: ProjectOverrideArguments,
    pub rebuild: bool,
    pub connect: bool,
    pub wait_ready: bool,
    pub pair: bool,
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

    pub(crate) fn unavailable(error: Option<&CommandError>) -> Self {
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

    pub(crate) const fn ready() -> Self {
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

    fn from_registration(result: Result<radio::RemoteLifecycleRegistration, CommandError>) -> Self {
        match result {
            Ok(radio::RemoteLifecycleRegistration::Disabled) => Self::disabled(),
            Ok(radio::RemoteLifecycleRegistration::Stopped) => Self::unavailable(None),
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

impl LaunchedProject {
    pub(crate) fn retry_fresh_registration(&mut self) -> Result<bool, CommandError> {
        let _environment_set = match self.active.lock_fresh_registration() {
            Ok(guard) => guard,
            Err(error) => {
                self.radio = RadioLaunchStatus::unavailable(Some(&error));
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(Some(&error));
                return Ok(false);
            }
        };
        self.retry_fresh_registration_locked()
    }

    pub(super) fn retry_fresh_registration_locked(&mut self) -> Result<bool, CommandError> {
        let Some(pending) = self.active.fresh_registration().cloned() else {
            self.radio = RadioLaunchStatus::ready();
            self.remote_lifecycle = RemoteLifecycleLaunchStatus::ready();
            return Ok(true);
        };
        match pending.register(&mut self.active) {
            Ok(radio::RemoteLifecycleRegistration::Ready) => {
                self.radio = RadioLaunchStatus::ready();
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::ready();
                Ok(true)
            }
            result => {
                let error = result.err();
                self.radio = RadioLaunchStatus::unavailable(error.as_ref());
                self.remote_lifecycle = RemoteLifecycleLaunchStatus::unavailable(error.as_ref());
                Ok(false)
            }
        }
    }
}

pub(crate) struct PreparedProject {
    pub canonical_root: PathBuf,
    pub configuration: spacesuit_core::configuration::ConfigurationDocument,
    pub fresh: Option<crate::commands::fresh::FreshOperation>,
}

impl LaunchCommand {
    #[must_use]
    pub fn normalize(self) -> LaunchRequest {
        LaunchRequest {
            project_root: self.project_root,
            registered_project: self.registered_project,
            overrides: self.overrides,
            rebuild: self.rebuild,
            connect: self.connect,
            wait_ready: self.wait_ready,
            pair: self.pair,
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
        let mut progress =
            LaunchProgress::start(request.output_format == LaunchOutputFormat::Human);
        if let Some(project) = &request.registered_project {
            return run_registered_launch(project, &request, &mut progress);
        }
        let project_root = resolve_project_root(request.project_root.as_deref())?;
        let overrides = request.overrides.resolve(&project_root);
        let prepared = prepare_project(&project_root, &overrides)?;
        runtime::validate_activation_configuration(&prepared.configuration, request.rebuild)?;
        let host_workspace = prepared.canonical_root.clone();
        let statusline = prepared.configuration.codex_statusline();
        let native_client = request
            .connect
            .then(|| {
                progress.stage(LaunchStage::PreparingClient);
                native_client::prepare(
                    prepared.configuration.codex_configuration(),
                    statusline,
                    &request.codex_arguments,
                )
            })
            .transpose()?;
        progress.stage(LaunchStage::CheckingRuntime);
        if let Some(runtime) = runtime::kubernetes::for_configuration(&prepared.configuration)? {
            desktop_ssh::reconcile();
            let root = prepared.canonical_root.clone();
            let project = Id::new(prepared.configuration.project_id())?;
            progress.stage(LaunchStage::PreparingWorkspace);
            let (environment, provider, identity) = launch_kubernetes_environment(
                prepared,
                &request.environment_instance,
                request.rebuild,
                &runtime,
                request.wait_for_services(),
            )?;
            let selector = super::ssh_prepare::ConnectionSelector::new(
                &root,
                project,
                environment.resources().environment_id().clone(),
                request.environment_instance.clone(),
            )?;
            let mut pairing = request.pairing();
            let environment = match environment {
                runtime::LaunchCompletion::Workspace(workspace) => {
                    desktop_ssh::declare_pending_kubernetes(
                        &identity,
                        &selector,
                        &workspace.resources,
                    )?;
                    let Some(environment) = finish_workspace_launch(
                        workspace,
                        &identity,
                        &request,
                        &mut progress,
                        await_kubernetes_workspace,
                    )?
                    else {
                        return Ok(());
                    };
                    pairing = remote::LaunchPairing::Accepted;
                    environment
                }
                runtime::LaunchCompletion::Ready(environment) => environment,
            };
            progress.stage(LaunchStage::RegisteringClients);
            let launched = register_kubernetes_clients(environment, provider, identity, &selector)?;
            progress.stop();
            return finish_runtime_launch(
                launched,
                &request,
                pairing,
                native_client.as_ref(),
                host_workspace,
            );
        }
        if prepared.configuration.network_control_enabled() {
            runtime::validate_project_radio_relaunch_transition(
                &prepared.configuration,
                &request.environment_instance,
            )?;
            desktop_ssh::reconcile();
            progress.stage(LaunchStage::PreparingWorkspace);
            let controller = controller::ensure(
                &prepared,
                &overrides,
                &request.environment_instance,
                request.rebuild,
            )?;
            progress.stop();
            if request.can_offer_pairing() {
                let attempt = (|| {
                    if request.pair || !remote::pairing_was_offered(controller.resources())? {
                        let mut provider = controller.provider()?;
                        if remote::pair_on_launch(
                            &mut provider,
                            controller.resources(),
                            controller.process(),
                            request.pairing(),
                            request.connect,
                        )? {
                            controller.record_remote_pairing_offer()?;
                        }
                    }
                    Ok(())
                })();
                finish_pairing_attempt(attempt, request.pair)?;
            }
            if let Some(native_client) = &native_client {
                return native_client.run_with_controller(&controller, &host_workspace);
            }
            return render_launch_result(
                controller.resources(),
                ProviderKind::Docker,
                &controller.resources().container_name,
                controller.runtime(),
                controller.process(),
                controller.desktop_ssh(),
                controller.radio_status().clone(),
                controller.remote_lifecycle_status().clone(),
                controller.codex_update().cloned(),
                controller.environment_instance_id().clone(),
                controller.environment_generation(),
                request.output_format,
            );
        }
        desktop_ssh::reconcile();
        let root = prepared.canonical_root.clone();
        let (environment, identity) = launch_runtime_environment(
            prepared,
            &request.environment_instance,
            request.rebuild,
            request.wait_for_services(),
            progress.observer(),
        )?;
        let provider = spacesuit_provider_docker::DockerFoundationProvider::new(
            runtime::selected_docker_target()?,
        );
        let selector = super::ssh_prepare::ConnectionSelector::new(
            &root,
            environment.resources().project_id().clone(),
            environment.resources().environment_id().clone(),
            request.environment_instance.clone(),
        )?;
        let mut pairing = request.pairing();
        let environment = match environment {
            runtime::LaunchCompletion::Workspace(workspace) => {
                desktop_ssh::declare_pending_docker(
                    &identity,
                    &selector,
                    provider.target(),
                    &workspace.resources,
                )?;
                let Some(environment) = finish_workspace_launch(
                    workspace,
                    &identity,
                    &request,
                    &mut progress,
                    await_docker_workspace,
                )?
                else {
                    return Ok(());
                };
                pairing = remote::LaunchPairing::Accepted;
                environment
            }
            runtime::LaunchCompletion::Ready(environment) => environment,
        };
        progress.stage(LaunchStage::RegisteringClients);
        let launched = register_docker_clients(environment, provider, identity, &selector)?;
        progress.stop();
        finish_runtime_launch(
            launched,
            &request,
            pairing,
            native_client.as_ref(),
            host_workspace,
        )
    }
}

pub(crate) fn launch_registered_environment(
    project: &Id,
    instance: &spacesuit_core::environment::EnvironmentInstanceId,
    wait_for_services: bool,
    progress: Option<spacesuit_core::backend::LaunchProgressObserver>,
) -> Result<(runtime::NativeEnvironment, desktop_ssh::DesktopSshIdentity), CommandError> {
    LaunchStage::PreparingClient.report(progress.as_ref());
    let mut timing =
        spacesuit_core::backend::RuntimePhaseTiming::new(project, "native.launch-identity");
    let environment = Id::new(spacesuit_core::environment::derive_environment_id(
        project.as_str(),
        instance,
    )?)?;
    let identity = {
        let store = OperationsStore::for_current_user()?;
        let _environment_set = super::lock_environment_set(&store)?;
        desktop_ssh::prepare_identity(project.as_str(), instance, &environment)?
    };
    let public_key = std::str::from_utf8(identity.public_key())
        .map_err(|_| HostControlError::provider_contract_mismatch())?
        .trim()
        .to_owned();
    timing.next("native.launch-runtime");
    Ok((
        runtime::launch_registered(project, instance, public_key, wait_for_services, progress)?,
        identity,
    ))
}

fn run_registered_launch(
    project: &Id,
    request: &LaunchRequest,
    progress: &mut LaunchProgress,
) -> Result<(), CommandError> {
    let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
        project,
        "native.launch-local-preparation",
    );
    let workspace = std::env::current_dir()
        .map_err(|_| HostControlError::invalid("current directory is unavailable"))?;
    let mut native_client = request
        .connect
        .then(|| native_client::prepare(None, None, &request.codex_arguments))
        .transpose()?;
    timing.next("native.launch-request");
    let (launched, identity) = launch_registered_environment(
        project,
        &request.environment_instance,
        request.wait_for_services(),
        progress.observer(),
    )?;
    timing.next("native.launch-client-publication");
    let environment_id = Id::new(spacesuit_core::environment::derive_environment_id(
        project.as_str(),
        &request.environment_instance,
    )?)?;
    let selector = super::ssh_prepare::ConnectionSelector::registered(
        project.clone(),
        environment_id,
        request.environment_instance.clone(),
    )?;
    match launched {
        runtime::NativeEnvironment::Docker(launched) => {
            let runtime::NativeLaunch {
                environment,
                provider,
            } = *launched;
            let mut pairing = request.pairing();
            let environment = match environment {
                runtime::LaunchCompletion::Workspace(workspace) => {
                    desktop_ssh::declare_pending_docker(
                        &identity,
                        &selector,
                        provider.target(),
                        &workspace.resources,
                    )?;
                    let Some(environment) = finish_workspace_launch(
                        workspace,
                        &identity,
                        request,
                        progress,
                        await_docker_workspace,
                    )?
                    else {
                        return Ok(());
                    };
                    pairing = remote::LaunchPairing::Accepted;
                    environment
                }
                runtime::LaunchCompletion::Ready(environment) => environment,
            };
            if let Some(client) = native_client.as_mut() {
                client.apply_registered_configuration(&environment, &request.codex_arguments)?;
            }
            progress.stage(LaunchStage::RegisteringClients);
            let launched = register_docker_clients(environment, provider, identity, &selector)?;
            progress.stop();
            finish_runtime_launch(
                launched,
                request,
                pairing,
                native_client.as_ref(),
                workspace,
            )
        }
        runtime::NativeEnvironment::Kubernetes(launched) => {
            let runtime::NativeLaunch {
                environment,
                provider,
            } = *launched;
            let mut pairing = request.pairing();
            let environment = match environment {
                runtime::LaunchCompletion::Workspace(workspace) => {
                    desktop_ssh::declare_pending_kubernetes(
                        &identity,
                        &selector,
                        &workspace.resources,
                    )?;
                    let Some(environment) = finish_workspace_launch(
                        workspace,
                        &identity,
                        request,
                        progress,
                        await_kubernetes_workspace,
                    )?
                    else {
                        return Ok(());
                    };
                    pairing = remote::LaunchPairing::Accepted;
                    environment
                }
                runtime::LaunchCompletion::Ready(environment) => environment,
            };
            if let Some(client) = native_client.as_mut() {
                client.apply_registered_configuration(&environment, &request.codex_arguments)?;
            }
            progress.stage(LaunchStage::RegisteringClients);
            let launched = register_kubernetes_clients(environment, provider, identity, &selector)?;
            progress.stop();
            finish_runtime_launch(
                launched,
                request,
                pairing,
                native_client.as_ref(),
                workspace,
            )
        }
    }
}

fn finish_workspace_launch<R: RuntimeResources>(
    workspace: spacesuit_runtime::WorkspaceReady<R>,
    identity: &desktop_ssh::DesktopSshIdentity,
    request: &LaunchRequest,
    progress: &mut LaunchProgress,
    await_ready: impl FnOnce(
        &spacesuit_runtime::WorkspaceReady<R>,
        Option<&LaunchProgressObserver>,
    ) -> Result<spacesuit_runtime::LaunchedEnvironment<R>, CommandError>,
) -> Result<Option<spacesuit_runtime::LaunchedEnvironment<R>>, CommandError> {
    progress.stage(LaunchStage::RegisteringClients);
    let mut clients = register_clients(
        identity,
        identity.host_alias(),
        workspace.resources.project_id().as_str(),
        &request.environment_instance,
    )?;
    let observation = progress.observer();
    if let Some(environment) = complete_pending_launch(
        request.can_offer_pairing() && !clients.pairing_offered,
        progress,
        || {
            let offer = (|| -> Result<bool, CommandError> {
                let accepted = remote::offer_pairing()?;
                clients.pairing_offered = true;
                identity.record_pairing_offered(&clients)?;
                Ok(accepted)
            })();
            Ok(offer.unwrap_or_else(|error| {
                eprintln!(
                    "Remote pairing could not be offered: {error}. You can retry with spacesuit remote pair."
                );
                false
            }))
        },
        || await_ready(&workspace, observation.as_ref()),
    )? {
        return Ok(Some(environment));
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct WorkspaceResult<'a> {
        kind: &'a str,
        state: &'a str,
        services: &'a str,
        environment_instance: &'a spacesuit_core::environment::EnvironmentInstanceId,
        environment_id: &'a Id,
        environment_generation: u64,
        launch_id: &'a Id,
        desktop_ssh_host: &'a str,
    }
    let result = WorkspaceResult {
        kind: "launch",
        state: "workspace-ready",
        services: "pending",
        environment_instance: &request.environment_instance,
        environment_id: workspace.resources.environment_id(),
        environment_generation: workspace.environment_generation,
        launch_id: &workspace.receipt.idempotency_key,
        desktop_ssh_host: identity.host_alias(),
    };
    match request.output_format {
        LaunchOutputFormat::Json => println!(
            "{}",
            serde_json::to_string(&result).expect("workspace result serializes")
        ),
        LaunchOutputFormat::Human => println!(
            "Spacesuit workspace is ready; client services are starting.\n  Project: {}\n  Session: {}\n  Desktop/Remote SSH: {} (waits for services)\n  Use launch --wait-ready to wait for full readiness, or status to inspect progress.",
            workspace.resources.project_id(),
            request.environment_instance,
            identity.host_alias(),
        ),
    }
    Ok(None)
}

fn complete_pending_launch<T>(
    offer_eligible: bool,
    progress: &mut LaunchProgress,
    offer: impl FnOnce() -> Result<bool, CommandError>,
    await_ready: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Option<T>, CommandError> {
    progress.stop();
    if offer_eligible && offer()? {
        progress.stage(LaunchStage::WaitingForServices);
        progress.resume();
        await_ready().map(Some)
    } else {
        Ok(None)
    }
}

fn await_workspace_services<C: spacesuit_runtime::ControllerAdministration>(
    system: &C,
    workspace: &spacesuit_runtime::WorkspaceReady<C::ResourceSet>,
    progress: Option<&LaunchProgressObserver>,
) -> Result<spacesuit_runtime::LaunchedEnvironment<C::ResourceSet>, CommandError> {
    runtime::await_launch_completion(
        system,
        workspace.receipt.idempotency_key.clone(),
        workspace.resources.environment_id().clone(),
        spacesuit_runtime::ControllerAdminResponse::Launch {
            receipt: workspace.receipt.clone(),
            connection: None,
        },
        true,
        progress,
    )?
    .ready()
}

fn await_docker_workspace(
    workspace: &spacesuit_runtime::WorkspaceReady,
    progress: Option<&LaunchProgressObserver>,
) -> Result<spacesuit_runtime::LaunchedEnvironment, CommandError> {
    await_workspace_services(
        &runtime::system_for_project(workspace.resources.project_id())?,
        workspace,
        progress,
    )
}

fn await_kubernetes_workspace(
    workspace: &spacesuit_runtime::WorkspaceReady<
        spacesuit_provider_kubernetes::KubernetesResourceSet,
    >,
    progress: Option<&LaunchProgressObserver>,
) -> Result<
    spacesuit_runtime::LaunchedEnvironment<spacesuit_provider_kubernetes::KubernetesResourceSet>,
    CommandError,
> {
    let runtime = runtime::kubernetes::for_project(workspace.resources.project_id())?
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    await_workspace_services(
        &spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?,
        workspace,
        progress,
    )
}

fn register_clients(
    identity: &desktop_ssh::DesktopSshIdentity,
    host_alias: &str,
    project: &str,
    instance: &spacesuit_core::environment::EnvironmentInstanceId,
) -> Result<desktop_ssh::ClientRegistration, CommandError> {
    let mut clients = identity.client_registration()?;
    let label = if instance.is_default() {
        project.to_owned()
    } else {
        format!("{project} ({instance})")
    };
    let previous = clients.declaration.clone();
    super::desktop_project::register_connection(
        host_alias,
        &label,
        previous.as_ref(),
        |declaration| {
            clients.declaration = Some(declaration);
            identity.record_client_registration(&clients)
        },
    )?;
    Ok(clients)
}

fn finish_runtime_launch<P: RuntimeProvider + 'static>(
    mut launched: RuntimeLaunchedProject<P>,
    request: &LaunchRequest,
    pairing: remote::LaunchPairing,
    native_client: Option<&native_client::PreparedNativeClient>,
    host_workspace: PathBuf,
) -> Result<(), CommandError> {
    if request.can_offer_pairing() {
        let attempt = (|| {
            if (pairing != remote::LaunchPairing::Offer || !launched.clients.pairing_offered)
                && remote::pair_on_launch(
                    &mut launched.provider,
                    &launched.environment.resources,
                    &launched.environment.process,
                    pairing,
                    request.connect,
                )?
            {
                launched.clients.pairing_offered = true;
                launched
                    .identity
                    .record_pairing_offered(&launched.clients)?;
            }
            Ok(())
        })();
        finish_pairing_attempt(attempt, request.pair)?;
    }
    if let Some(native_client) = native_client {
        let observation = native_client.observation(&launched.environment)?;
        let attached = native_client.run_with_environment(
            launched.provider,
            launched.environment.resources,
            launched.environment.process,
            host_workspace,
        )?;
        if attached && native_client.unchanged(&observation)? {
            let store = OperationsStore::for_current_user()?;
            let _guard = super::lock_environment_set(&store)?;
            let mut clients = launched.identity.client_registration()?;
            clients.native_client = Some(observation);
            launched.identity.record_client_registration(&clients)?;
        }
        return Ok(());
    }
    render_launch_result(
        &launched.environment.resources,
        launched.provider.target().provider(),
        &launched.physical_name,
        &launched.environment.runtime,
        &launched.environment.process,
        &launched.desktop_ssh,
        launched.radio,
        RemoteLifecycleLaunchStatus::ready(),
        launched.environment.last_launch_codex_update.clone(),
        request.environment_instance.clone(),
        launched.environment.environment_generation,
        request.output_format,
    )
}

/// Host-only client connections. Resource ownership remains in the Controller.
pub(crate) struct RuntimeLaunchedProject<
    P: RuntimeProvider = spacesuit_provider_docker::DockerFoundationProvider,
> {
    pub environment: spacesuit_runtime::LaunchedEnvironment<P::ResourceSet>,
    pub provider: P,
    physical_name: String,
    desktop_ssh: desktop_ssh::DesktopSshRegistration,
    identity: desktop_ssh::DesktopSshIdentity,
    clients: desktop_ssh::ClientRegistration,
    radio: RadioLaunchStatus,
}

/// Prepare this host's SSH identity and request runtime-owned launch. This
/// does not register a Desktop connection or attach an interactive client.
pub(crate) fn launch_runtime_environment(
    prepared: PreparedProject,
    instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
    wait_for_services: bool,
    progress: Option<spacesuit_core::backend::LaunchProgressObserver>,
) -> Result<
    (
        runtime::LaunchCompletion<spacesuit_provider_docker::DockerResourceSet>,
        desktop_ssh::DesktopSshIdentity,
    ),
    CommandError,
> {
    LaunchStage::PreparingClient.report(progress.as_ref());
    let project = prepared.configuration.project_id();
    let environment_id = Id::new(spacesuit_core::environment::derive_environment_id(
        project, instance,
    )?)?;
    let identity = {
        let store = OperationsStore::for_current_user()?;
        let _environment_set = super::lock_environment_set(&store)?;
        desktop_ssh::prepare_identity(project, instance, &environment_id)?
    };
    let public_key = std::str::from_utf8(identity.public_key())
        .map_err(|_| HostControlError::provider_contract_mismatch())?
        .trim()
        .to_owned();
    let environment = runtime::launch_through_runtime(
        &prepared.canonical_root,
        prepared.configuration,
        instance.clone(),
        rebuild,
        public_key,
        wait_for_services,
        progress,
    )?;
    Ok((environment, identity))
}

fn register_docker_clients(
    environment: spacesuit_runtime::LaunchedEnvironment,
    provider: spacesuit_provider_docker::DockerFoundationProvider,
    identity: desktop_ssh::DesktopSshIdentity,
    selector: &super::ssh_prepare::ConnectionSelector,
) -> Result<RuntimeLaunchedProject, CommandError> {
    let desktop_ssh = desktop_ssh::register(&identity, environment.ssh.clone(), Some(selector))?;
    identity.record_container(provider.target(), &environment.resources)?;
    let clients = register_clients(
        &identity,
        desktop_ssh.host_alias(),
        selector.project_id.as_str(),
        &selector.session,
    )?;
    let radio_enabled = environment.ssh.radio_endpoint.is_some();
    Ok(RuntimeLaunchedProject {
        physical_name: environment.resources.container_name.clone(),
        environment,
        provider,
        desktop_ssh,
        identity,
        clients,
        radio: if radio_enabled {
            RadioLaunchStatus::ready()
        } else {
            RadioLaunchStatus::disabled()
        },
    })
}

pub(crate) fn launch_kubernetes_environment(
    prepared: PreparedProject,
    instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
    runtime: &spacesuit_core::operations::NamedRuntime<
        spacesuit_provider_kubernetes::KubernetesTarget,
    >,
    wait_for_services: bool,
) -> Result<
    (
        runtime::LaunchCompletion<spacesuit_provider_kubernetes::KubernetesResourceSet>,
        spacesuit_provider_kubernetes::KubernetesRuntimeProvider,
        desktop_ssh::DesktopSshIdentity,
    ),
    CommandError,
> {
    let project = prepared.configuration.project_id().to_owned();
    let environment_id = Id::new(spacesuit_core::environment::derive_environment_id(
        &project, instance,
    )?)?;
    let identity = {
        let store = OperationsStore::for_current_user()?;
        let _environment_set = super::lock_environment_set(&store)?;
        desktop_ssh::prepare_identity(&project, instance, &environment_id)?
    };
    let public_key = std::str::from_utf8(identity.public_key())
        .map_err(|_| HostControlError::provider_contract_mismatch())?
        .trim()
        .to_owned();
    let (environment, provider) = runtime::kubernetes::launch(
        &prepared.canonical_root,
        prepared.configuration,
        runtime,
        instance.clone(),
        rebuild,
        public_key,
        wait_for_services,
    )?;
    Ok((environment, provider, identity))
}

fn register_kubernetes_clients(
    environment: spacesuit_runtime::LaunchedEnvironment<
        spacesuit_provider_kubernetes::KubernetesResourceSet,
    >,
    provider: spacesuit_provider_kubernetes::KubernetesRuntimeProvider,
    identity: desktop_ssh::DesktopSshIdentity,
    selector: &super::ssh_prepare::ConnectionSelector,
) -> Result<
    RuntimeLaunchedProject<spacesuit_provider_kubernetes::KubernetesRuntimeProvider>,
    CommandError,
> {
    let mut timing = spacesuit_core::backend::RuntimePhaseTiming::new(
        &selector.project_id,
        "native.client-ownership-lock",
    );
    let _environment_set = desktop_ssh::lock_kubernetes_registration(&environment.resources)?;
    timing.next("native.client-ssh-registration");
    let desktop_ssh = desktop_ssh::register_kubernetes(
        &identity,
        environment.ssh.clone(),
        selector,
        &environment.resources,
    )?;
    timing.next("native.client-desktop-registration");
    let clients = register_clients(
        &identity,
        desktop_ssh.host_alias(),
        selector.project_id.as_str(),
        &selector.session,
    )?;
    timing.next("native.client-result");
    let radio_enabled = environment.ssh.radio_endpoint.is_some();
    let physical_name = environment
        .resources
        .handles()
        .iter()
        .find(|handle| {
            handle.kind == spacesuit_provider_kubernetes::ResourceKind::Pod
                && handle.scope == spacesuit_provider_kubernetes::ResourceScope::Compute
        })
        .ok_or_else(HostControlError::provider_contract_mismatch)?
        .name
        .as_str()
        .to_owned();
    Ok(RuntimeLaunchedProject {
        environment,
        provider,
        physical_name,
        desktop_ssh,
        identity,
        clients,
        radio: if radio_enabled {
            RadioLaunchStatus::ready()
        } else {
            RadioLaunchStatus::disabled()
        },
    })
}

impl LaunchRequest {
    fn pairing(&self) -> remote::LaunchPairing {
        if self.pair {
            remote::LaunchPairing::Explicit
        } else {
            remote::LaunchPairing::Offer
        }
    }

    fn wait_for_services(&self) -> bool {
        self.wait_ready || self.connect || self.pair
    }

    fn can_offer_pairing(&self) -> bool {
        let (stdin_terminal, stdout_terminal) = remote::interactive_terminal();
        remote::launch_pairing_eligible(
            self.pair,
            false,
            self.output_format == LaunchOutputFormat::Human,
            stdin_terminal,
            stdout_terminal,
        )
    }
}

fn finish_pairing_attempt(
    result: Result<(), CommandError>,
    explicit: bool,
) -> Result<(), CommandError> {
    match result {
        Err(error) if !explicit => {
            eprintln!("The environment is ready, but Remote pairing was not completed: {error}");
            Ok(())
        }
        result => result,
    }
}

#[allow(clippy::too_many_arguments)]
fn render_launch_result<R: RuntimeResources>(
    resources: &R,
    provider: ProviderKind,
    physical_name: &str,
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
    let (interface, version, kind) = match provider {
        ProviderKind::Docker => (
            "IFC-BACKEND-DOCKER-PROVIDER-001",
            "4.0.0",
            "docker-resource-set",
        ),
        ProviderKind::Kubernetes => (
            "IFC-BACKEND-KUBERNETES-PROVIDER-001",
            "1.0.0",
            "kubernetes-resource-set",
        ),
    };
    let resource_record = ContractRecordReference::new(
        interface,
        version,
        kind,
        resources.primary_ownership().resource_id.as_str(),
        resource_digest,
    )?;
    let result = LaunchResult {
        kind: LaunchResultKind::Launch,
        environment_instance,
        environment_id: resources.environment_id().clone(),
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
            human_launch_result_for(
                &result,
                resources.project_id(),
                physical_name,
                if provider == ProviderKind::Kubernetes {
                    "Pod"
                } else {
                    "Container"
                }
            )
        ),
        LaunchOutputFormat::Json => println!(
            "{}",
            serde_json::to_string(&result).expect("the typed launch result always serializes")
        ),
    }
    Ok(())
}

#[cfg(test)]
fn human_launch_result(result: &LaunchResult, project: &Id, container: &str) -> String {
    human_launch_result_for(result, project, container, "Container")
}

fn human_launch_result_for(
    result: &LaunchResult,
    project: &Id,
    container: &str,
    kind: &str,
) -> String {
    let mut lines = vec![
        "Spacesuit environment is ready.".to_owned(),
        format!("  Project: {project}"),
        format!("  Session: {}", result.environment_instance),
        format!("  {kind}: {container}"),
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
    ];
    if let Some(update) = &result.codex_update {
        use spacesuit_runtime::codex_update::CodexUpdateDisposition;
        let status = match update.disposition {
            CodexUpdateDisposition::Current => "current",
            CodexUpdateDisposition::Updated => "updated",
            CodexUpdateDisposition::Deferred => "deferred",
        };
        lines.push(format!(
            "  Last launch Codex update: {}",
            human_status(status, update.reason.as_deref())
        ));
    }
    lines.join("\n")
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
        fresh: None,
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
    let store = OperationsStore::for_current_user()?;
    let environment_set = super::lock_environment_set(&store)?;
    activate_prepared_project_locked(&environment_set, prepared, environment_instance, rebuild)
}

pub(crate) fn activate_prepared_project_locked(
    environment_set: &EnvironmentSetGuard,
    mut prepared: PreparedProject,
    environment_instance: &spacesuit_core::environment::EnvironmentInstanceId,
    rebuild: bool,
) -> Result<LaunchedProject, CommandError> {
    desktop_ssh::reconcile_locked(environment_set);
    if let Some(fresh) = &prepared.fresh {
        prepared = fresh.prepare()?;
    }
    let collaboration_configuration = prepared.configuration.clone();
    let radio_configuration = prepared
        .configuration
        .radio_enabled()
        .then(|| prepared.configuration.clone());
    let private_control_ingress =
        radio::private_control_ingress_for_activation(radio_configuration.is_some())?;
    std::env::set_current_dir(&prepared.canonical_root)
        .map_err(|_| HostControlError::invalid("project root cannot be selected"))?;
    let mut active = runtime::activate_fresh_or_retained_locked(
        environment_set,
        &prepared.canonical_root,
        prepared.configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
        prepared.fresh,
    )?;
    let runtime = active.activate_codex_runtime()?;
    let clients = activate_clients(
        &mut active,
        radio_configuration.as_ref(),
        &runtime,
        Some(&prepared.canonical_root),
    )?;
    let mut launched = LaunchedProject {
        active,
        runtime,
        process: clients.process,
        desktop_ssh: clients.desktop_ssh,
        radio: clients.radio,
        remote_lifecycle: clients.remote_lifecycle,
    };
    if launched.active.fresh_registration().is_some() {
        let _ = launched.retry_fresh_registration_locked()?;
    }
    let system = radio::radio_system()?;
    if system.runtime_controller_status()?
        == spacesuit_provider_docker::RuntimeServiceStatus::Healthy
    {
        crate::commands::collaboration::configure(&system, &collaboration_configuration)?;
    } else if collaboration_configuration.collaboration().enabled {
        return Err(HostControlError::backend_rejected(
            "collaboration requires the registered runtime Controller",
        )
        .into());
    }
    Ok(launched)
}

/// The existing official-client endpoints for one realized app-server.
pub(crate) struct CodexClientConnections {
    pub process: AppServerProcess,
    pub desktop_ssh: desktop_ssh::DesktopSshRegistration,
    pub radio: RadioLaunchStatus,
    pub remote_lifecycle: RemoteLifecycleLaunchStatus,
}

impl CodexClientConnections {
    pub(crate) fn require_ready(&self) -> Result<(), CommandError> {
        if !self.process.running
            || (self.radio != RadioLaunchStatus::ready()
                && self.radio != RadioLaunchStatus::disabled())
            || (self.remote_lifecycle != RemoteLifecycleLaunchStatus::ready()
                && self.remote_lifecycle != RemoteLifecycleLaunchStatus::disabled())
        {
            return Err(HostControlError::invalid(
                "Codex authentication was published but client reconnection is incomplete; run spacesuit launch before retrying",
            ).into());
        }
        Ok(())
    }
}

pub(crate) fn activate_clients(
    active: &mut runtime::ActiveDockerEnvironment,
    radio_configuration: Option<&spacesuit_core::configuration::ConfigurationDocument>,
    runtime: &CodexRuntimeIdentity,
    project_root: Option<&Path>,
) -> Result<CodexClientConnections, CommandError> {
    let project = active.resources.owner_id.as_str().to_owned();
    if let Some(configuration) = radio_configuration {
        radio::ensure_project_for_launch(configuration, &project)?;
    }
    activate_environment_clients(active, radio_configuration, runtime, project_root)
}

// Authentication refresh reuses existing project setup; launch uses the
// wrapper above after its current authority check.
pub(super) fn activate_environment_clients(
    active: &mut runtime::ActiveDockerEnvironment,
    radio_configuration: Option<&spacesuit_core::configuration::ConfigurationDocument>,
    runtime: &CodexRuntimeIdentity,
    project_root: Option<&Path>,
) -> Result<CodexClientConnections, CommandError> {
    let project = active.resources.owner_id.as_str().to_owned();
    let (process, remote_reconciliation) =
        match active.discover_running_app_server(&runtime.runtime_digest)? {
            Some(process) => {
                let route = if radio_configuration.is_some() {
                    radio::reconcile_session_route(&project, active)?
                } else {
                    radio::RemoteLifecycleReconciliation::default()
                };
                (process, route)
            }
            None => {
                // Starting a missing process changes runtime state. Connecting to
                // an existing one above never consults lifecycle registration.
                let reconciliation = if radio_configuration.is_some() {
                    radio::reconcile_remote_lifecycle(&project, active)?
                } else {
                    radio::reconcile_remote_only_lifecycle(active)?
                };
                let process = active.start_app_server_with_generation(
                    runtime.runtime_digest.clone(),
                    reconciliation.app_server_process_generation,
                    |active| reconciliation.prepare_local_app_server_start(active),
                )?;
                (process, reconciliation)
            }
        };
    let identity = desktop_ssh::prepare_identity(
        &project,
        active.environment_instance_id(),
        &active.resources.environment_id,
    )?;
    enum RadioPreparation {
        Disabled,
        Ready(radio::RadioEnvironmentCredential),
    }

    let mut radio_preparation = match radio_configuration.as_ref() {
        None => RadioPreparation::Disabled,
        Some(configuration) => {
            // Finish the journaled replacement even if rollback replaced
            // compute again before registration settled. Its public key is
            // installed with the current environment generation below.
            let pending_credential = active
                .launch_radio_credential_ref()
                .map(|id| spacesuit_radio::RadioId::new(id.as_str().to_owned()))
                .transpose()?;
            let credential_ref = radio::owned_environment_credential_ref(
                &active.resources.environment_id,
                active.environment_generation(),
                pending_credential
                    .as_ref()
                    .or(remote_reconciliation.retained_credential_ref.as_ref()),
            )?;
            let retained = active
                .current_radio_credential_ref()
                .is_some_and(|id| id.as_str() == credential_ref.as_str())
                || remote_reconciliation.retained_credential_ref.as_ref() == Some(&credential_ref);
            active.record_radio_credential_ref(Id::new(credential_ref.as_str().to_owned())?)?;
            match radio::prepare_environment_credential(
                configuration,
                &credential_ref,
                retained,
                None,
            )? {
                Some(credential) => {
                    if credential.credential_ref != credential_ref {
                        active.record_radio_credential_repair(
                            &Id::new(credential_ref.as_str().to_owned())?,
                            Id::new(credential.credential_ref.as_str().to_owned())?,
                        )?;
                    }
                    RadioPreparation::Ready(credential)
                }
                None => return Err(HostControlError::backend_failure(false).into()),
            }
        }
    };
    let mut ready = match &radio_preparation {
        RadioPreparation::Ready(credential) => active.start_environment_ssh(
            &process,
            identity.public_key(),
            Some((&credential.public_key, active.environment_generation())),
        )?,
        RadioPreparation::Disabled => active.start_desktop_ssh(&process, identity.public_key())?,
    };
    if let RadioPreparation::Ready(credential) = &mut radio_preparation {
        let configuration =
            radio_configuration.ok_or_else(|| HostControlError::backend_failure(false))?;
        let checked = radio::prepare_environment_credential(
            configuration,
            &credential.credential_ref,
            true,
            Some(&ready),
        )?
        .ok_or_else(|| HostControlError::backend_failure(false))?;
        if checked.credential_ref != credential.credential_ref
            || checked.public_key != credential.public_key
        {
            if checked.credential_ref != credential.credential_ref {
                active.record_radio_credential_repair(
                    &Id::new(credential.credential_ref.as_str())?,
                    Id::new(checked.credential_ref.as_str())?,
                )?;
            }
            ready = active.start_environment_ssh(
                &process,
                identity.public_key(),
                Some((&checked.public_key, active.environment_generation())),
            )?;
            *credential = checked;
        }
    }
    let selector = project_root
        .map(|root| {
            super::ssh_prepare::ConnectionSelector::new(
                root,
                active.resources.owner_id.clone(),
                active.resources.environment_id.clone(),
                active.environment_instance_id().clone(),
            )
        })
        .transpose()?;
    let desktop_ssh = desktop_ssh::register(&identity, ready.clone(), selector.as_ref())?;
    let project_label = if active.environment_instance_id().is_default() {
        project.clone()
    } else {
        format!("{project} ({})", active.environment_instance_id().as_str())
    };
    active.register_remote_project(&process, &project_label)?;
    super::desktop_project::register(desktop_ssh.host_alias(), &project_label, active)?;
    let (radio, remote_lifecycle) = match radio_preparation {
        RadioPreparation::Disabled => (
            RadioLaunchStatus::disabled(),
            RemoteLifecycleLaunchStatus::from_registration(
                radio::register_remote_only_lifecycle_profile(
                    &project,
                    active,
                    &process,
                    identity.public_key(),
                    &ready,
                    runtime,
                ),
            ),
        ),
        RadioPreparation::Ready(credential) if active.fresh_claim().is_some() => {
            active.record_fresh_registration(crate::commands::fresh::FreshRegistration {
                credential,
                desktop_public_key: identity.public_key().to_vec(),
                ssh: ready.clone(),
                runtime: runtime.clone(),
                process: process.clone(),
            })?;
            (
                RadioLaunchStatus::unavailable(None),
                RemoteLifecycleLaunchStatus::unavailable(None),
            )
        }
        RadioPreparation::Ready(credential) => {
            let prior_environment_generation = active.environment_generation();
            let remote_lifecycle = radio::register_remote_lifecycle_profile(
                &credential,
                &project,
                active,
                &process,
                identity.public_key(),
                &ready,
                runtime,
            );
            if active.environment_generation() != prior_environment_generation {
                ready = active.start_environment_ssh(
                    &process,
                    identity.public_key(),
                    Some((&credential.public_key, active.environment_generation())),
                )?;
            }
            radio::register_environment(
                &credential,
                &project,
                &active.resources.environment_id,
                active.environment_instance_id(),
                active.environment_generation(),
                active.plan_fingerprint(),
                runtime,
                &process,
                &ready,
                active.environment_instance_id().is_default(),
            )?;
            if remote_lifecycle.is_ok()
                && let Some(retired) = active.superseded_radio_credential_ref().cloned()
                && radio::retire_superseded_environment_credential(
                    &project,
                    &active.resources.environment_id,
                    active.environment_generation(),
                    &credential.credential_ref,
                    &retired,
                )?
            {
                active.complete_radio_credential_replacement(
                    &retired,
                    &Id::new(credential.credential_ref.as_str().to_owned())?,
                )?;
            }
            (
                RadioLaunchStatus::ready(),
                RemoteLifecycleLaunchStatus::from_registration(remote_lifecycle),
            )
        }
    };
    Ok(CodexClientConnections {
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
    fn native_launch_defaults_to_workspace_and_explicit_client_options_wait_for_services() {
        use clap::Parser;
        #[derive(Parser)]
        struct Arguments {
            #[command(flatten)]
            launch: super::LaunchCommand,
        }
        for (arguments, waits) in [
            (vec!["spacesuit"], false),
            (vec!["spacesuit", "--wait-ready"], true),
            (vec!["spacesuit", "--connect"], true),
            (vec!["spacesuit", "--pair"], true),
            (vec!["spacesuit", "--format", "json"], false),
        ] {
            let request = Arguments::try_parse_from(arguments)
                .unwrap()
                .launch
                .normalize();
            assert_eq!(request.wait_for_services(), waits);
        }
    }

    #[test]
    fn pending_launch_waits_only_after_an_eligible_offer_is_accepted() {
        use std::cell::RefCell;

        for (eligible, answer, expected) in [
            (true, true, vec!["offer", "ready"]),
            (true, false, vec!["offer"]),
            (false, true, Vec::new()),
        ] {
            let events = RefCell::new(Vec::new());
            let mut progress = super::LaunchProgress::start(false);
            let ready = super::complete_pending_launch(
                eligible,
                &mut progress,
                || {
                    events.borrow_mut().push("offer");
                    Ok(answer)
                },
                || {
                    events.borrow_mut().push("ready");
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(events.into_inner(), expected);
            assert_eq!(ready.is_some(), eligible && answer);
        }
    }

    #[test]
    fn accepted_pending_launch_queries_original_operation_and_propagates_failure() {
        use spacesuit_core::runtime_control::{
            RuntimeControllerControlFailure, RuntimeControllerControlRequest,
            RuntimeControllerControlResponse,
        };
        use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
        use std::cell::RefCell;

        struct Administration(RefCell<Vec<ControllerAdminRequest>>);
        impl spacesuit_runtime::ControllerAdministration for Administration {
            type ResourceSet = spacesuit_provider_docker::DockerResourceSet;

            fn controller_request(
                &self,
                _: &RuntimeControllerControlRequest,
            ) -> Result<RuntimeControllerControlResponse, HostControlError> {
                unreachable!()
            }

            fn controller_request_once(
                &self,
                _: &RuntimeControllerControlRequest,
            ) -> Result<RuntimeControllerControlResponse, HostControlError> {
                unreachable!()
            }

            fn exchange_administration(
                &self,
                _: zeroize::Zeroizing<Vec<u8>>,
                _: bool,
            ) -> Result<spacesuit_core::process::SupervisedProcessOutcome, HostControlError>
            {
                unreachable!()
            }

            fn controller_admin(
                &self,
                request: &ControllerAdminRequest,
            ) -> Result<ControllerAdminResponse, HostControlError> {
                self.0.borrow_mut().push(request.clone());
                Ok(ControllerAdminResponse::Failed {
                    failure: RuntimeControllerControlFailure::Unavailable,
                })
            }
        }

        let key = Id::new("original-launch").unwrap();
        let environment = Id::new("environment-1").unwrap();
        let receipt = serde_json::from_value(json!({
            "contractVersion": spacesuit_core::runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION,
            "operation": "create-fresh-environment", "idempotencyKey": key,
            "runtimeId": "runtime-1", "projectId": "project-1", "outcome": "pending",
            "creationIdempotencyKey": key, "operationId": "operation-1",
            "environmentId": environment,
        }))
        .unwrap();
        let system = Administration(RefCell::new(Vec::new()));
        let mut progress = super::LaunchProgress::start(false);
        let result = super::complete_pending_launch(
            true,
            &mut progress,
            || Ok(true),
            || {
                super::runtime::await_runtime_launch(
                    &system,
                    key.clone(),
                    environment,
                    ControllerAdminResponse::Launch {
                        receipt,
                        connection: None,
                    },
                )
            },
        );
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("failed-unavailable")
        );
        assert_eq!(system.0.borrow().len(), 1);
        assert!(matches!(
            &system.0.borrow()[0],
            ControllerAdminRequest::QueryLaunch { idempotency_key, observe_progress: false } if idempotency_key == &key
        ));
    }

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
                radio::RemoteLifecycleRegistration::Stopped,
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
