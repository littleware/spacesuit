use std::{error::Error, path::PathBuf};

#[cfg(unix)]
use std::io::{self, Write};

use clap::{Args, Parser, Subcommand};
use spacesuit_core::{
    host_control::{HostControlError, Id},
    runtime_control::RuntimeControllerQuota,
};
use spacesuit_provider_docker::{DockerEndpointKind, DockerProduct};

#[cfg(any(unix, test))]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlRequest, read_runtime_controller_frame, write_runtime_controller_frame,
};

#[cfg(unix)]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlFailure, RuntimeControllerControlResponse,
    read_bounded_runtime_controller_json,
};
#[cfg(unix)]
use spacesuit_core::{backend::RuntimeResources, host_control::HostControlErrorCode};
#[cfg(unix)]
use spacesuit_provider_docker::DockerTarget;
#[cfg(unix)]
use spacesuit_runtime::{
    ControllerAdminRequest, ControllerAdminResponse, RuntimeControllerService,
};

#[cfg(any(unix, test))]
const SERVICE_RECOVERY_IDLE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
#[cfg(any(unix, test))]
const PROTECTION_IDLE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(unix)]
const MAINTENANCE_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);
#[cfg(any(unix, test))]
const SERVICE_RECOVERY_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(100);

#[cfg(any(unix, test))]
struct QuietInterval {
    interval: std::time::Duration,
    due: std::time::Instant,
}

#[cfg(any(unix, test))]
impl QuietInterval {
    fn new(now: std::time::Instant, interval: std::time::Duration) -> Self {
        Self {
            interval,
            due: now + interval,
        }
    }

    fn reset(&mut self, now: std::time::Instant) {
        self.due = now + self.interval;
    }

    fn wait(&self, now: std::time::Instant, pending: bool) -> std::time::Duration {
        if pending {
            SERVICE_RECOVERY_POLL_INTERVAL
        } else {
            self.due.saturating_duration_since(now)
        }
    }
}

const DEFAULT_CONTROL_SOCKET: &str = "/run/spacesuit/runtime-controller/control.sock";
const DEFAULT_ADMIN_SOCKET: &str = "/run/spacesuit-runtime-controller-admin/admin.sock";
const DEFAULT_STATE_ROOT: &str = "/var/lib/spacesuit/runtime-controller";

#[derive(Debug, Parser)]
#[command(name = "spacesuit-runtime-controller")]
#[command(about = "Closed Spacesuit runtime lifecycle controller")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Finite publisher. The engine grants its source and destination mounts.
    #[command(hide = true)]
    AuthView {
        #[arg(value_parser = ["prepare", "publish", "clear"])]
        action: String,
    },
    /// Finite source helper; never opens Controller stores or listeners.
    #[command(hide = true)]
    SourceMaterialize {
        #[arg(long, value_parser = ["file", "directory"])]
        kind: String,
        #[arg(long)]
        digest: Option<String>,
        #[arg(value_parser = ["inspect", "seed", "refresh", "view-inspect", "view-seed", "view-refresh"])]
        action: String,
    },
    /// Fixed node-local namespace engine entrypoints.
    NetworkEngine {
        #[command(subcommand)]
        command: NetworkEngineCommand,
    },
    /// Fixed per-environment resolver/gateway entrypoints.
    PolicyServices {
        #[arg(value_parser = ["serve", "request", "health"])]
        action: String,
    },
    Serve {
        #[command(flatten)]
        runtime: RuntimeArguments,
        /// Generated cluster deployment mounted into the installed Controller.
        #[arg(long, conflicts_with_all = ["runtime_id", "product", "context", "endpoint_kind", "max_environments", "max_running_environments"])]
        deployment: Option<PathBuf>,
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
        #[arg(long, default_value = DEFAULT_ADMIN_SOCKET)]
        admin_socket: PathBuf,
    },
    Health {
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
        #[arg(long, conflicts_with = "socket")]
        admin_socket: Option<PathBuf>,
        /// Also require an authenticated response from the installed Hub.
        #[arg(long, requires = "admin_socket")]
        deployment: Option<PathBuf>,
    },
    Request {
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
    },
    Admin {
        #[arg(long, default_value = DEFAULT_ADMIN_SOCKET)]
        socket: PathBuf,
        /// Select the installed provider's request and response types.
        #[arg(long)]
        deployment: Option<PathBuf>,
    },
    /// Execute one administrative operation directly against retained state.
    AdminOnce {
        #[command(flatten)]
        runtime: RuntimeArguments,
        #[arg(long, conflicts_with_all = ["runtime_id", "product", "context", "endpoint_kind", "max_environments", "max_running_environments"])]
        deployment: Option<PathBuf>,
    },
    /// Execute one lifecycle request directly against retained state.
    RequestOnce {
        #[command(flatten)]
        runtime: RuntimeArguments,
        #[arg(long, conflicts_with_all = ["runtime_id", "product", "context", "endpoint_kind", "max_environments", "max_running_environments"])]
        deployment: Option<PathBuf>,
    },
    /// Hold the installed Pod for owner-executed one-shot cleanup, with no server.
    #[command(hide = true)]
    Maintenance,
}

#[derive(Debug, Subcommand)]
enum NetworkEngineCommand {
    Serve,
    Connect {
        #[arg(long)]
        container_id: String,
    },
    Health,
    InstallProfile,
    RemoveNodeFiles,
}

#[derive(Debug, Args)]
struct RuntimeArguments {
    #[arg(long, default_value = DEFAULT_STATE_ROOT)]
    state_root: PathBuf,
    #[arg(long, default_value = "local-runtime")]
    runtime_id: String,
    #[arg(long, default_value = "docker-desktop")]
    product: String,
    #[arg(long, default_value = "default")]
    context: String,
    #[arg(long, default_value = "unix-socket")]
    endpoint_kind: String,
    #[arg(long, default_value_t = 32)]
    max_environments: u32,
    #[arg(long, default_value_t = 16)]
    max_running_environments: u32,
}

fn main() {
    if let Err(error) = run(Cli::parse()) {
        eprintln!("spacesuit-runtime-controller: {error}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), Box<dyn Error>> {
    match cli.command {
        Command::SourceMaterialize {
            kind,
            digest,
            action,
        } => {
            use spacesuit_core::projections::{ProjectionEntryType, materialize::live};
            let kind = if kind == "file" {
                ProjectionEntryType::File
            } else {
                ProjectionEntryType::Directory
            };
            println!(
                "{}",
                live::run(&action, kind, digest.as_deref(), std::io::stdin().lock())?
            );
            Ok(())
        }
        Command::AuthView { action } => {
            use spacesuit_core::projections::materialize::auth_view::{self, Action};
            let action = match action.as_str() {
                "prepare" => Action::Prepare,
                "clear" => Action::Clear,
                "publish" => Action::Publish,
                _ => return Err("unknown credential publication action".into()),
            };
            auth_view::reconcile(
                auth_view::OUTPUT.as_ref(),
                auth_view::SOURCE.as_ref(),
                action,
            )?;
            Ok(())
        }
        Command::NetworkEngine { command } => network_engine(command),
        Command::PolicyServices { action } => policy_services(&action),
        Command::Serve {
            runtime,
            deployment,
            socket,
            admin_socket,
        } => match deployment {
            Some(deployment) => {
                serve_kubernetes(deployment, runtime.state_root, socket, admin_socket)
            }
            None => serve(ServeConfiguration {
                runtime: runtime.resolve()?,
                socket,
                admin_socket,
            }),
        },
        Command::Health {
            socket,
            admin_socket,
            deployment,
        } => {
            match admin_socket {
                Some(socket) => admin_health(socket)?,
                None => health(socket)?,
            }
            if let Some(path) = deployment {
                let deployment = read_deployment(&path)?;
                let material = spacesuit_core::runtime_control::private_tls::ControlTlsMaterial::load_projected(
                    std::path::Path::new(spacesuit_provider_kubernetes::CONTROL_TLS_DIRECTORY),
                )?;
                spacesuit_provider_kubernetes::HubControlClient::new(&deployment)?
                    .health(&material)?;
            }
            Ok(())
        }
        Command::Request { socket } => control_request(socket),
        Command::Admin { socket, deployment } => admin(socket, deployment),
        Command::AdminOnce {
            runtime,
            deployment,
        } => admin_once(runtime, deployment),
        Command::RequestOnce {
            runtime,
            deployment,
        } => request_once(runtime, deployment),
        Command::Maintenance => loop {
            // No listener, state writer, background recovery or launch admission.
            std::thread::park();
        },
    }
}

#[cfg(target_os = "linux")]
fn policy_services(action: &str) -> Result<(), Box<dyn Error>> {
    use spacesuit_provider_kubernetes::network::policy;
    match action {
        "serve" => policy::serve()?,
        "request" => {
            if policy::request()? == policy::PolicyRequestOutcome::TransportUnavailable {
                std::process::exit(policy::TRANSPORT_UNAVAILABLE_EXIT_CODE);
            }
        }
        "health" => policy::health()?,
        _ => unreachable!("clap validates the fixed action"),
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn policy_services(_: &str) -> Result<(), Box<dyn Error>> {
    Err("policy services require the installed Linux runtime".into())
}

#[cfg(target_os = "linux")]
fn network_engine(command: NetworkEngineCommand) -> Result<(), Box<dyn Error>> {
    use spacesuit_provider_kubernetes::network::engine;
    match command {
        NetworkEngineCommand::Serve => engine::serve()?,
        NetworkEngineCommand::Connect { container_id } => engine::connect(container_id)?,
        NetworkEngineCommand::Health => engine::health()?,
        NetworkEngineCommand::InstallProfile => engine::install_profile()?,
        NetworkEngineCommand::RemoveNodeFiles => engine::remove_node_files()?,
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn network_engine(_: NetworkEngineCommand) -> Result<(), Box<dyn Error>> {
    Err("the namespace engine requires Linux".into())
}

struct ServeConfiguration {
    runtime: RuntimeConfiguration,
    socket: PathBuf,
    admin_socket: PathBuf,
}

#[cfg_attr(not(unix), allow(dead_code))]
struct RuntimeConfiguration {
    state_root: PathBuf,
    runtime_id: Id,
    product: DockerProduct,
    context: String,
    endpoint_kind: DockerEndpointKind,
    quota: RuntimeControllerQuota,
}

impl RuntimeArguments {
    fn resolve(self) -> Result<RuntimeConfiguration, HostControlError> {
        Ok(RuntimeConfiguration {
            state_root: self.state_root,
            runtime_id: Id::new(self.runtime_id)?,
            product: parse_product(&self.product)?,
            context: self.context,
            endpoint_kind: parse_endpoint_kind(&self.endpoint_kind)?,
            quota: RuntimeControllerQuota {
                max_environments: self.max_environments,
                max_running_environments: self.max_running_environments,
            },
        })
    }
}

fn parse_product(value: &str) -> Result<DockerProduct, HostControlError> {
    match value {
        "docker-desktop" => Ok(DockerProduct::DockerDesktop),
        "orbstack" => Ok(DockerProduct::OrbStack),
        _ => Err(HostControlError::invalid(
            "runtime controller product is unsupported",
        )),
    }
}

fn parse_endpoint_kind(value: &str) -> Result<DockerEndpointKind, HostControlError> {
    match value {
        "unix-socket" => Ok(DockerEndpointKind::UnixSocket),
        "windows-named-pipe" => Ok(DockerEndpointKind::WindowsNamedPipe),
        _ => Err(HostControlError::invalid(
            "runtime controller host endpoint kind is unsupported",
        )),
    }
}

#[cfg(unix)]
#[path = "runtime_controller/server.rs"]
mod server;

#[cfg(unix)]
fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    server::serve(
        open_service(configuration.runtime)?,
        server::ControlEndpoint::Socket(configuration.socket),
        configuration.admin_socket,
    )
}

#[cfg(unix)]
fn open_service(
    configuration: RuntimeConfiguration,
) -> Result<RuntimeControllerService, HostControlError> {
    let target = DockerTarget::new_for_host_endpoint(
        configuration.product,
        configuration.context,
        configuration.endpoint_kind,
    )?;
    RuntimeControllerService::open(
        configuration.state_root,
        configuration.runtime_id,
        configuration.quota,
        Box::new(
            spacesuit_provider_docker::DockerFoundationProvider::new_for_mounted_engine(target),
        ),
    )
}

#[cfg(unix)]
fn serve_kubernetes(
    deployment_path: PathBuf,
    state_root: PathBuf,
    socket: PathBuf,
    admin_socket: PathBuf,
) -> Result<(), Box<dyn Error>> {
    let deployment = read_deployment(&deployment_path)?;
    let (mut service, client) = open_kubernetes_service(&deployment, state_root)?;
    let control = if deployment.radio_enabled {
        let acceptor = spacesuit_core::runtime_control::private_tls::ControlTlsAcceptor::default();
        service.maintain_control_tls(
            &deployment,
            &client,
            &acceptor,
            std::time::SystemTime::now(),
        )?;
        server::ControlEndpoint::PrivateTls {
            socket,
            address: std::net::SocketAddr::from((
                [0, 0, 0, 0],
                spacesuit_provider_kubernetes::CONTROL_PORT,
            )),
            acceptor,
            deployment: Box::new(deployment),
            client,
        }
    } else {
        server::ControlEndpoint::Socket(socket)
    };
    server::serve(service, control, admin_socket)
}

#[cfg(unix)]
fn open_kubernetes_service(
    deployment: &spacesuit_provider_kubernetes::Deployment,
    state_root: PathBuf,
) -> Result<
    (
        RuntimeControllerService<spacesuit_provider_kubernetes::KubernetesResourceSet>,
        spacesuit_provider_kubernetes::KubernetesClient,
    ),
    HostControlError,
> {
    use spacesuit_provider_kubernetes::{KubernetesClient, KubernetesRuntimeProvider};
    let client = KubernetesClient::in_cluster(deployment.runtime_id.clone())?;
    let provider = KubernetesRuntimeProvider::new(client.clone(), deployment.clone())?;
    let service = RuntimeControllerService::open(
        state_root,
        deployment.runtime_id.clone(),
        deployment.quotas,
        Box::new(provider),
    )?;
    Ok((service, client))
}

fn read_deployment(
    path: &std::path::Path,
) -> Result<spacesuit_provider_kubernetes::Deployment, Box<dyn Error>> {
    use std::io::Read;
    // One generated ConfigMap, bounded by the API object limit.
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err("generated deployment exceeds its bound".into());
    }
    let deployment: spacesuit_provider_kubernetes::Deployment = serde_json::from_slice(&bytes)?;
    deployment.validate()?;
    Ok(deployment)
}

#[cfg(not(unix))]
fn serve_kubernetes(
    _deployment: PathBuf,
    _state_root: PathBuf,
    _socket: PathBuf,
    _admin_socket: PathBuf,
) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller executable must run in its Linux container".into())
}

#[cfg(unix)]
fn control_response<R: RuntimeResources>(
    service: &mut RuntimeControllerService<R>,
    request: RuntimeControllerControlRequest,
) -> RuntimeControllerControlResponse {
    match request {
        RuntimeControllerControlRequest::Health => match service.capability_snapshot() {
            Ok(capability) => RuntimeControllerControlResponse::Healthy {
                capability: Box::new(capability),
            },
            Err(error) => RuntimeControllerControlResponse::Failed {
                failure: classify_error(&error),
            },
        },
        RuntimeControllerControlRequest::Runtime { request } => {
            match service.handle_remote(*request) {
                Ok(receipt) => RuntimeControllerControlResponse::Runtime {
                    receipt: Box::new(receipt),
                },
                Err(error) => RuntimeControllerControlResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
    }
}

#[cfg(unix)]
fn admin_response<R: RuntimeResources>(
    service: &mut RuntimeControllerService<R>,
    request: ControllerAdminRequest<R>,
) -> ControllerAdminResponse<R> {
    match request {
        ControllerAdminRequest::CodexUpdateStatus {
            project_id,
            environment_id,
        } => match service.codex_update_status(&project_id, &environment_id) {
            Ok(status) => ControllerAdminResponse::CodexUpdateStatus { status },
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::UpdateCodex { request } => match service.update_codex(request) {
            Ok(response) => response,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::RefreshAuthentication {
            request,
            authentication,
        } => match service.refresh_authentication(request, authentication) {
            Ok(response) => response,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::RemoveComponents { request, preview } => {
            match service.remove_components(request, preview) {
                Ok(response) => response,
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::PreviewRemoval {
            operation,
            project_id,
            environment_id,
            components,
        } => match service.removal_preview(operation, &project_id, &environment_id, components) {
            Ok(preview) => preview,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::ExportSource {
            project_id,
            environment_id,
        } => match service.export_source(&project_id, &environment_id) {
            Ok(source) => source,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::InspectEnvironment {
            project_id,
            environment_id,
        } => match service.inspect_environment(&project_id, &environment_id) {
            Ok(response) => response,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        // Lightweight status requires the serving Controller's publication;
        // a one-shot administration process cannot substitute for that owner.
        ControllerAdminRequest::EnvironmentStatus { .. } => ControllerAdminResponse::Failed {
            failure: RuntimeControllerControlFailure::Unavailable,
        },
        ControllerAdminRequest::SyncGenerated {
            request,
            configuration_digest,
            files,
        } => match service.sync_generated(request, configuration_digest, files) {
            Ok(response) => response,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::InspectPolicy {
            project_id,
            environment_id,
        } => match service.inspect_policy(&project_id, &environment_id) {
            Ok(observation) => ControllerAdminResponse::PolicyObservation {
                observation: Box::new(observation),
            },
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::Inventory => match service.inventory() {
            Ok(inventory) => inventory,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::EnvironmentConnection {
            project_id,
            environment_id,
        } => match service.environment_connection(&project_id, &environment_id) {
            Ok(connection) => ControllerAdminResponse::EnvironmentConnection {
                connection: Box::new(connection),
            },
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::RecreateEnvironment {
            request,
            preview,
            configuration_digest,
        } => match service.recreate_environment(request, preview, configuration_digest) {
            Ok(response) => response,
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::LaunchPrepared { launch, .. } => {
            match service.launch_prepared(*launch) {
                Ok(receipt) => ControllerAdminResponse::Launch {
                    receipt,
                    connection: None,
                },
                Err(error) => project_admin_failure(&error),
            }
        }
        ControllerAdminRequest::LaunchRegistered {
            project_id,
            environment_instance,
            idempotency_key,
            desktop_public_key,
            prepared_input_reference,
            ..
        } => {
            match service.launch_registered(
                project_id,
                environment_instance,
                idempotency_key,
                desktop_public_key,
                prepared_input_reference,
            ) {
                Ok(response) => response,
                Err(error) => project_admin_failure(&error),
            }
        }
        ControllerAdminRequest::ComparePreparedInputs {
            runtime_id,
            project_id,
            environment_instance,
            identity,
            auto_update,
            desktop_public_key,
            prepared_input_reference,
            nonsecret_input_fingerprint,
            private_input_digest,
        } => match service.compare_prepared_inputs(
            runtime_id,
            project_id,
            environment_instance,
            identity,
            auto_update,
            desktop_public_key,
            prepared_input_reference,
            spacesuit_core::projections::CurrentProjectionInputs {
                nonsecret_input_fingerprint,
                private_input_digest,
            },
        ) {
            Ok(response) => response,
            Err(error) => project_admin_failure(&error),
        },
        ControllerAdminRequest::OpenExec {
            runtime_id,
            project_id,
            environment_instance,
            desktop_public_key,
            selection,
        } => match service.open_exec(
            runtime_id,
            project_id,
            environment_instance,
            desktop_public_key,
            selection,
        ) {
            Ok(response) => response,
            Err(error) => project_admin_failure(&error),
        },
        ControllerAdminRequest::PendingWorkspace { .. } => {
            ControllerAdminResponse::NoPendingWorkspace
        }
        ControllerAdminRequest::QueryLaunch {
            idempotency_key, ..
        } => match service.query_launch(&idempotency_key) {
            Ok(response) => response,
            Err(error) => {
                let failure = classify_error(&error);
                let _ = writeln!(
                    io::stderr().lock(),
                    "spacesuit-diagnostic scope=query-launch category={:?} code={} retryable={} failure={failure:?} request={}",
                    error.category,
                    error.code,
                    error.retryable,
                    spacesuit_core::configuration::Digest::of_text(idempotency_key.as_str())
                );
                ControllerAdminResponse::Failed { failure }
            }
        },
        ControllerAdminRequest::CheckProjectName {
            project_id,
            identity,
        } => match service.check_project_name(&project_id, &identity) {
            Ok(()) => ControllerAdminResponse::ProjectNameAvailable,
            Err(error) => project_admin_failure(&error),
        },
        ControllerAdminRequest::ConfigureCollaboration {
            project_id,
            configuration_digest,
            configuration,
            bundle,
        } => {
            match service.configure_collaboration(
                &project_id,
                &configuration_digest,
                &configuration,
                bundle.as_deref(),
            ) {
                Ok(response) => response,
                Err(error) => project_admin_failure(&error),
            }
        }
        ControllerAdminRequest::RegisterProject { project } => {
            match service.register_project(*project) {
                Ok(project) => ControllerAdminResponse::ProjectRegistered { project },
                Err(error) => project_admin_failure(&error),
            }
        }
        ControllerAdminRequest::ListProjects => match service.registered_projects() {
            Ok(projects) => ControllerAdminResponse::Projects { projects },
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::UnregisterProject { project_id } => {
            match service.unregister_project(&project_id) {
                Ok(()) => ControllerAdminResponse::ProjectUnregistered { project_id },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }

        ControllerAdminRequest::RegisterFreshHost { registration } => {
            let runtime_id = registration.runtime_id.clone();
            let host_id = registration.host_id.clone();
            let host_generation = registration.host_generation;
            match service.register_fresh_host(registration) {
                Ok(()) => ControllerAdminResponse::FreshHostRegistered {
                    runtime_id,
                    host_id,
                    host_generation,
                },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::RevokeFreshHost {
            runtime_id,
            host_id,
            host_generation,
        } => match service.revoke_fresh_host(&runtime_id, &host_id, host_generation) {
            Ok(()) => ControllerAdminResponse::FreshHostRevoked {
                runtime_id,
                host_id,
                host_generation,
            },
            Err(error) => ControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        ControllerAdminRequest::CompleteFreshLaunch { fence, result } => {
            match service.complete_fresh_launch(fence, result) {
                Ok(receipt) => ControllerAdminResponse::FreshCompleted { receipt },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::CompleteDeleteEnvironment { fence, result } => {
            match service.complete_delete(&fence, result) {
                Ok(receipt) => ControllerAdminResponse::DeleteCompleted { receipt },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
        | ControllerAdminRequest::WaitAndClaimHostOperation { .. } => {
            ControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            }
        }
        ControllerAdminRequest::QueryInstallationQuota => {
            ControllerAdminResponse::InstallationQuota {
                quota: service.installation_quota(),
            }
        }
        ControllerAdminRequest::ReconcileEnvironment {
            plan_fingerprint,
            plan,
            project_quota,
            environment_generation,
            readiness,
            resources,
        } => {
            if plan.fingerprint() != &plan_fingerprint {
                return ControllerAdminResponse::Failed {
                    failure: RuntimeControllerControlFailure::Invalid,
                };
            }
            let app_server_process_generation = readiness.app_server_process_generation;
            match service.reconcile_environment(
                plan,
                project_quota,
                environment_generation,
                readiness,
                *resources,
            ) {
                Ok(profile) => ControllerAdminResponse::Registered {
                    profile_id: profile.profile_id,
                    profile_generation: profile.generation,
                    app_server_process_generation,
                },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::ImportEnvironment {
            profile,
            realization,
            environment_generation,
            readiness,
            resources,
        } => {
            let profile_id = profile.profile_id.clone();
            let profile_generation = profile.generation;
            let app_server_process_generation = readiness.app_server_process_generation;
            match service.import_environment(
                profile,
                realization,
                environment_generation,
                readiness,
                *resources,
            ) {
                Ok(()) => ControllerAdminResponse::Registered {
                    profile_id,
                    profile_generation,
                    app_server_process_generation,
                },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::ReleaseEnvironment {
            runtime_id,
            project_id,
            environment_id,
            environment_generation,
            resources,
        } => {
            match service.release_environment(
                &runtime_id,
                &project_id,
                &environment_id,
                environment_generation,
                &resources,
            ) {
                Ok(_) => ControllerAdminResponse::Released {
                    runtime_id,
                    project_id,
                    environment_id,
                    environment_generation,
                },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        ControllerAdminRequest::UnregisterEnvironment {
            runtime_id,
            project_id,
            environment_id,
            fences,
        } => {
            match service.unregister_environment(&runtime_id, &project_id, &environment_id, &fences)
            {
                Ok(removed) => ControllerAdminResponse::Unregistered {
                    runtime_id,
                    project_id,
                    environment_id,
                    fences,
                    removed,
                },
                Err(error) => ControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
    }
}

#[cfg(not(unix))]
fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    let ServeConfiguration {
        runtime,
        socket,
        admin_socket,
    } = configuration;
    drop((runtime, socket, admin_socket));
    Err("the runtime controller executable must run in its Linux container".into())
}

#[cfg(unix)]
fn request_once(
    runtime: RuntimeArguments,
    deployment: Option<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    let request: RuntimeControllerControlRequest =
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let response = match deployment {
        Some(path) => {
            let deployment = read_deployment(&path)?;
            let (mut service, _) = open_kubernetes_service(&deployment, runtime.state_root)?;
            control_response(&mut service, request)
        }
        None => control_response(&mut open_service(runtime.resolve()?)?, request),
    };
    write_one_shot_response(
        &response,
        matches!(response, RuntimeControllerControlResponse::Failed { .. }),
        "runtime controller rejected the request",
    )
}

#[cfg(not(unix))]
fn request_once(
    _runtime: RuntimeArguments,
    _deployment: Option<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller executable must run in its Linux container".into())
}

#[cfg(unix)]
fn admin_once(
    runtime: RuntimeArguments,
    deployment: Option<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    // Select the physical resource type before decoding the same closed protocol.
    match deployment {
        Some(path) => {
            let deployment = read_deployment(&path)?;
            admin_once_with(|| Ok(open_kubernetes_service(&deployment, runtime.state_root)?.0))
        }
        None => admin_once_with(|| open_service(runtime.resolve()?)),
    }
}

#[cfg(unix)]
fn admin_once_with<R: RuntimeResources>(
    open: impl FnOnce() -> Result<RuntimeControllerService<R>, HostControlError>,
) -> Result<(), Box<dyn Error>> {
    let request: ControllerAdminRequest<R> =
        spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
            io::stdin().lock(),
        )?;
    let response = admin_response(&mut open()?, request);
    write_one_shot_response(
        &response,
        matches!(
            response,
            ControllerAdminResponse::Failed { .. } | ControllerAdminResponse::ProjectNameConflict
        ),
        "runtime controller rejected the local registration",
    )
}

#[cfg(not(unix))]
fn admin_once(
    _runtime: RuntimeArguments,
    _deployment: Option<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller executable must run in its Linux container".into())
}

#[cfg(unix)]
fn write_one_shot_response<T: serde::Serialize>(
    response: &T,
    failed: bool,
    failure_message: &'static str,
) -> Result<(), Box<dyn Error>> {
    serde_json::to_writer(io::stdout().lock(), response)?;
    io::stdout().lock().write_all(b"\n")?;
    if failed {
        Err(failure_message.into())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn health(socket: PathBuf) -> Result<(), Box<dyn Error>> {
    use std::{net::Shutdown, os::unix::net::UnixStream};

    let mut stream = UnixStream::connect(socket)?;
    write_runtime_controller_frame(&mut stream, &RuntimeControllerControlRequest::Health)?;
    stream.shutdown(Shutdown::Write)?;
    let response: RuntimeControllerControlResponse = read_runtime_controller_frame(&mut stream)?;
    match response {
        RuntimeControllerControlResponse::Healthy { capability } => {
            capability.validate()?;
            Ok(())
        }
        RuntimeControllerControlResponse::Runtime { .. }
        | RuntimeControllerControlResponse::Failed { .. } => {
            Err("runtime controller health check failed".into())
        }
    }
}

#[cfg(not(unix))]
fn health(_socket: PathBuf) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller client requires Unix sockets".into())
}

#[cfg(unix)]
fn admin_health(socket: PathBuf) -> Result<(), Box<dyn Error>> {
    use spacesuit_core::runtime_control::{
        read_runtime_controller_admin_frame, write_runtime_controller_admin_frame,
    };
    use std::{net::Shutdown, os::unix::net::UnixStream, time::Duration};

    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let request: ControllerAdminRequest = ControllerAdminRequest::QueryInstallationQuota;
    write_runtime_controller_admin_frame(&mut stream, &request)?;
    stream.shutdown(Shutdown::Write)?;
    let response: ControllerAdminResponse = read_runtime_controller_admin_frame(&mut stream)?;
    if let ControllerAdminResponse::InstallationQuota { quota } = response {
        quota.validate()?;
        Ok(())
    } else {
        Err("runtime controller private administration is unavailable".into())
    }
}

#[cfg(not(unix))]
fn admin_health(_socket: PathBuf) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller client requires Unix sockets".into())
}

#[cfg(unix)]
fn control_request(socket: PathBuf) -> Result<(), Box<dyn Error>> {
    use std::{net::Shutdown, os::unix::net::UnixStream};

    let request: RuntimeControllerControlRequest =
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let mut stream = UnixStream::connect(socket)?;
    write_runtime_controller_frame(&mut stream, &request)?;
    stream.shutdown(Shutdown::Write)?;
    let response: RuntimeControllerControlResponse = read_runtime_controller_frame(&mut stream)?;
    serde_json::to_writer(io::stdout().lock(), &response)?;
    io::stdout().lock().write_all(b"\n")?;
    if matches!(response, RuntimeControllerControlResponse::Failed { .. }) {
        Err("runtime controller rejected the request".into())
    } else {
        Ok(())
    }
}

#[cfg(not(unix))]
fn control_request(_socket: PathBuf) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller client requires Unix sockets".into())
}

#[cfg(unix)]
fn admin(socket: PathBuf, deployment: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    match deployment {
        Some(path) => {
            read_deployment(&path)?;
            admin_for::<spacesuit_provider_kubernetes::KubernetesResourceSet>(socket)
        }
        None => admin_for::<spacesuit_provider_docker::DockerResourceSet>(socket),
    }
}

#[cfg(unix)]
fn admin_for<R: RuntimeResources>(socket: PathBuf) -> Result<(), Box<dyn Error>> {
    use std::{net::Shutdown, os::unix::net::UnixStream};

    let request: ControllerAdminRequest<R> =
        spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
            io::stdin().lock(),
        )?;
    let mut stream = UnixStream::connect(socket)?;
    spacesuit_core::runtime_control::write_runtime_controller_admin_frame(&mut stream, &request)?;
    // A waiting caller keeps the write half open so the service can observe
    // disconnects without adding a heartbeat protocol or an extra listener.
    if !matches!(
        request,
        ControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
            | ControllerAdminRequest::WaitAndClaimHostOperation { .. }
            | ControllerAdminRequest::LaunchPrepared { .. }
            | ControllerAdminRequest::LaunchRegistered { .. }
    ) {
        stream.shutdown(Shutdown::Write)?;
    }
    let response = read_admin_terminal_response(&mut stream, &request, &mut io::stderr().lock())?;
    serde_json::to_writer(io::stdout().lock(), &response)?;
    io::stdout().lock().write_all(b"\n")?;
    if matches!(
        response,
        ControllerAdminResponse::Failed { .. } | ControllerAdminResponse::ProjectNameConflict
    ) {
        Err("runtime controller rejected the local registration".into())
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn read_admin_terminal_response<R: RuntimeResources>(
    stream: &mut impl io::Read,
    request: &ControllerAdminRequest<R>,
    stderr: &mut impl io::Write,
) -> io::Result<ControllerAdminResponse<R>> {
    use spacesuit_core::runtime_control::{FreshOutcome, FreshReceipt};
    let expected = match request {
        ControllerAdminRequest::LaunchPrepared {
            launch,
            observe_progress: true,
            ..
        } => Some((
            &launch.idempotency_key,
            launch.project.configuration.project_id(),
            &launch.environment_instance,
            Some(&launch.project.runtime_id),
        )),
        ControllerAdminRequest::LaunchRegistered {
            idempotency_key,
            project_id,
            environment_instance,
            observe_progress: true,
            ..
        } => Some((
            idempotency_key,
            project_id.as_str(),
            environment_instance,
            None,
        )),
        _ => None,
    };
    let mut admitted: Option<FreshReceipt> = None;
    loop {
        let response: ControllerAdminResponse<R> = read_runtime_controller_frame(&mut *stream)?;
        let (
            Some((key, project, instance, runtime)),
            ControllerAdminResponse::LaunchProgress { receipt, progress },
        ) = (expected, &response)
        else {
            // QueryLaunch intentionally returns its single observation on stdout.
            return Ok(response);
        };
        receipt.validate().map_err(io::Error::other)?;
        let environment = spacesuit_core::environment::derive_environment_id(project, instance)
            .map_err(io::Error::other)?;
        if receipt.outcome != FreshOutcome::Pending
            || &receipt.idempotency_key != key
            || receipt.project_id.as_str() != project
            || receipt.environment_id.as_ref().map(Id::as_str) != Some(environment.as_str())
            || runtime.is_some_and(|runtime| runtime != &receipt.runtime_id)
            || admitted
                .as_ref()
                .is_some_and(|admitted| admitted != receipt)
            || progress.is_some_and(|progress| !progress.is_valid())
        {
            return Err(io::Error::other(
                "launch progress does not match the admitted operation",
            ));
        }
        admitted.get_or_insert_with(|| receipt.clone());
        // No receipt fields or raw provider bytes enter stderr. Display failure
        // does not replace the launch's terminal result. The matched native
        // supervisor drains this pipe; its nonblocking observer stores a sample
        // while terminal rendering runs separately.
        let _ = (|| -> io::Result<()> {
            stderr.write_all(
                spacesuit_provider_docker::radio_system::CONTROLLER_LAUNCH_PROGRESS_PREFIX,
            )?;
            serde_json::to_writer(&mut *stderr, progress)?;
            stderr.write_all(b"\n")?;
            stderr.flush()
        })();
    }
}

#[cfg(not(unix))]
fn admin(_socket: PathBuf, _deployment: Option<PathBuf>) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller client requires Unix sockets".into())
}

#[cfg(unix)]
fn classify_error(error: &HostControlError) -> RuntimeControllerControlFailure {
    if error.code == HostControlErrorCode::InvalidRequest {
        RuntimeControllerControlFailure::Invalid
    } else {
        RuntimeControllerControlFailure::Unavailable
    }
}

#[cfg(unix)]
fn project_admin_failure<R: RuntimeResources>(
    error: &HostControlError,
) -> ControllerAdminResponse<R> {
    if error.code == HostControlErrorCode::Conflict {
        ControllerAdminResponse::ProjectNameConflict
    } else {
        ControllerAdminResponse::Failed {
            failure: classify_error(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn observation_parameters() -> (std::time::Duration, std::time::Duration) {
        let specification = include_str!(
            "../../../../spec/modules/host-control/specs/SPEC-HOST-CONTROL-009-RUNTIME-CONTROLLER.md"
        );
        let seconds = |name: &str| {
            specification
                .lines()
                .find_map(|line| line.strip_prefix(name))
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        };
        (
            std::time::Duration::from_secs(seconds("retained_service_detection_quiet_seconds:")),
            std::time::Duration::from_secs(seconds("security_observation_quiet_seconds:")),
        )
    }

    #[test]
    fn retained_detection_uses_canonical_quiet_boundaries_and_independent_security() {
        let (d, security) = observation_parameters();
        assert_eq!(SERVICE_RECOVERY_IDLE_INTERVAL, d);
        assert_eq!(PROTECTION_IDLE_INTERVAL, security);
        let now = std::time::Instant::now();
        let delta = std::time::Duration::from_millis(1);
        let testcase = include_str!(
            "../../../../spec/modules/host-control/testcases/contract/TC-CON-HOST-CONTROL-002.md"
        );
        let examples = testcase
            .split("| elapsed   | attempts |")
            .nth(1)
            .unwrap()
            .lines()
            .skip(1)
            .take_while(|line| line.trim().starts_with('|'));
        for example in examples {
            let columns = example.split('|').map(str::trim).collect::<Vec<_>>();
            let elapsed = match columns[1] {
                "D - delta" => d - delta,
                "D" => d,
                "D + delta" => d + delta,
                other => panic!("unknown canonical elapsed value: {other}"),
            };
            let expected: usize = columns[2].parse().unwrap();
            let schedule = QuietInterval::new(now, SERVICE_RECOVERY_IDLE_INTERVAL);
            assert_eq!(
                usize::from(schedule.wait(now + elapsed, false).is_zero()),
                expected
            );
        }
        let mut detection = QuietInterval::new(now, d);
        let mut protection = QuietInterval::new(now, security);
        assert!(!protection.wait(now + security - delta, false).is_zero());
        assert!(protection.wait(now + security, false).is_zero());
        assert!(!detection.wait(now + security, false).is_zero());
        // A blocked service observation polls without occupying the independent worker.
        assert_eq!(
            detection.wait(now + d, true),
            SERVICE_RECOVERY_POLL_INTERVAL
        );
        protection.reset(now + security);
        assert_eq!(detection.due, now + d);
        // Success, failure and stale discard all use the same completion reset.
        let completed = now + d + security;
        detection.reset(completed);
        assert!(!detection.wait(completed + d - delta, false).is_zero());
        assert!(detection.wait(completed + d, false).is_zero());
        let request_completed = completed + security;
        detection.reset(request_completed);
        assert_eq!(detection.due, request_completed + d);
    }

    #[test]
    fn framing_is_bounded_and_round_trips_a_closed_health_request() {
        let mut bytes = Vec::new();
        write_runtime_controller_frame(&mut bytes, &RuntimeControllerControlRequest::Health)
            .unwrap();
        let request: RuntimeControllerControlRequest =
            read_runtime_controller_frame(Cursor::new(bytes)).unwrap();
        assert!(matches!(request, RuntimeControllerControlRequest::Health));

        let oversized =
            (spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_FRAME_BYTES as u32 + 1)
                .to_be_bytes();
        assert!(
            read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(
                oversized
            ))
            .is_err()
        );
    }

    #[test]
    fn products_are_closed_to_the_supported_local_engines() {
        assert_eq!(
            parse_product("docker-desktop").unwrap(),
            DockerProduct::DockerDesktop
        );
        assert_eq!(parse_product("orbstack").unwrap(), DockerProduct::OrbStack);
        assert!(parse_product("remote-endpoint").is_err());
    }

    #[test]
    fn one_shot_commands_use_the_same_closed_runtime_arguments() {
        for command in ["admin-once", "request-once"] {
            let parsed = Cli::try_parse_from([
                "spacesuit-runtime-controller",
                command,
                "--runtime-id",
                "local-runtime",
                "--product",
                "docker-desktop",
                "--context",
                "default",
                "--endpoint-kind",
                "unix-socket",
            ]);
            assert!(parsed.is_ok(), "{command} did not parse");
        }
    }

    #[test]
    fn installed_peer_health_requires_the_private_administration_path() {
        assert!(
            Cli::try_parse_from([
                "spacesuit-runtime-controller",
                "health",
                "--admin-socket",
                DEFAULT_ADMIN_SOCKET,
                "--deployment",
                spacesuit_provider_kubernetes::DEPLOYMENT_FILE,
            ])
            .is_ok()
        );
        assert!(
            Cli::try_parse_from([
                "spacesuit-runtime-controller",
                "health",
                "--deployment",
                spacesuit_provider_kubernetes::DEPLOYMENT_FILE,
            ])
            .is_err()
        );
    }

    #[test]
    fn generated_kubernetes_deployment_selects_the_installed_target() {
        let parsed = Cli::try_parse_from([
            "spacesuit-runtime-controller",
            "serve",
            "--deployment",
            spacesuit_provider_kubernetes::DEPLOYMENT_FILE,
        ])
        .unwrap();
        assert!(matches!(
            parsed.command,
            Command::Serve {
                deployment: Some(_),
                ..
            }
        ));
        assert!(
            Cli::try_parse_from([
                "spacesuit-runtime-controller",
                "serve",
                "--deployment",
                "deployment.json",
                "--context",
                "another-target",
            ])
            .is_err()
        );
        for command in ["admin", "admin-once", "request-once"] {
            assert!(
                Cli::try_parse_from([
                    "spacesuit-runtime-controller",
                    command,
                    "--deployment",
                    "deployment.json",
                ])
                .is_ok()
            );
            assert!(
                Cli::try_parse_from([
                    "spacesuit-runtime-controller",
                    command,
                    "--deployment",
                    "deployment.json",
                    "--context",
                    "another-target",
                ])
                .is_err()
            );
        }
    }
}
