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
use spacesuit_core::host_control::HostControlErrorCode;
#[cfg(unix)]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlFailure, RuntimeControllerControlResponse,
    read_bounded_runtime_controller_json,
};
#[cfg(unix)]
use spacesuit_provider_docker::{
    DockerControllerAdminRequest, DockerControllerAdminResponse, DockerRuntimeControllerService,
    DockerTarget,
};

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
    Serve {
        #[command(flatten)]
        runtime: RuntimeArguments,
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
        #[arg(long, default_value = DEFAULT_ADMIN_SOCKET)]
        admin_socket: PathBuf,
    },
    Health {
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
    },
    Request {
        #[arg(long, default_value = DEFAULT_CONTROL_SOCKET)]
        socket: PathBuf,
    },
    Admin {
        #[arg(long, default_value = DEFAULT_ADMIN_SOCKET)]
        socket: PathBuf,
    },
    /// Execute one administrative operation directly against retained state.
    AdminOnce {
        #[command(flatten)]
        runtime: RuntimeArguments,
    },
    /// Execute one lifecycle request directly against retained state.
    RequestOnce {
        #[command(flatten)]
        runtime: RuntimeArguments,
    },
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
        Command::Serve {
            runtime,
            socket,
            admin_socket,
        } => serve(ServeConfiguration {
            runtime: runtime.resolve()?,
            socket,
            admin_socket,
        }),
        Command::Health { socket } => health(socket),
        Command::Request { socket } => control_request(socket),
        Command::Admin { socket } => admin(socket),
        Command::AdminOnce { runtime } => admin_once(runtime.resolve()?),
        Command::RequestOnce { runtime } => request_once(runtime.resolve()?),
    }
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
    server::serve(configuration)
}

#[cfg(unix)]
fn open_service(
    configuration: RuntimeConfiguration,
) -> Result<DockerRuntimeControllerService, HostControlError> {
    let target = DockerTarget::new_for_host_endpoint(
        configuration.product,
        configuration.context,
        configuration.endpoint_kind,
    )?;
    DockerRuntimeControllerService::open_mounted_engine(
        configuration.state_root,
        configuration.runtime_id,
        configuration.quota,
        target,
    )
}

#[cfg(unix)]
fn control_response(
    service: &mut DockerRuntimeControllerService,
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
fn admin_response(
    service: &mut DockerRuntimeControllerService,
    request: DockerControllerAdminRequest,
) -> DockerControllerAdminResponse {
    match request {
        DockerControllerAdminRequest::CodexUpdateStatus {
            project_id,
            environment_id,
        } => match service.codex_update_status(&project_id, &environment_id) {
            Ok(status) => DockerControllerAdminResponse::CodexUpdateStatus { status },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::UpdateCodex { request } => {
            match service.update_codex(request) {
                Ok(response) => response,
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::RefreshAuthentication {
            request,
            authentication,
        } => match service.refresh_authentication(request, authentication) {
            Ok(response) => response,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::RemoveComponents { request, preview } => {
            match service.remove_components(request, preview) {
                Ok(response) => response,
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::PreviewRemoval {
            operation,
            project_id,
            environment_id,
            components,
        } => match service.removal_preview(operation, &project_id, &environment_id, components) {
            Ok(preview) => preview,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::ExportSource {
            project_id,
            environment_id,
        } => match service.export_source(&project_id, &environment_id) {
            Ok(source) => source,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::InspectEnvironment {
            project_id,
            environment_id,
        } => match service.inspect_environment(&project_id, &environment_id) {
            Ok(state) => DockerControllerAdminResponse::EnvironmentInspection {
                state: Box::new(state),
            },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::SyncGenerated {
            request,
            configuration_digest,
            files,
        } => match service.sync_generated(request, configuration_digest, files) {
            Ok(response) => response,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::InspectPolicy {
            project_id,
            environment_id,
        } => match service.inspect_policy(&project_id, &environment_id) {
            Ok(observation) => DockerControllerAdminResponse::PolicyObservation {
                observation: Box::new(observation),
            },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::Inventory => match service.inventory() {
            Ok(inventory) => inventory,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::EnvironmentConnection {
            project_id,
            environment_id,
        } => match service.environment_connection(&project_id, &environment_id) {
            Ok(connection) => DockerControllerAdminResponse::EnvironmentConnection {
                connection: Box::new(connection),
            },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::RecreateEnvironment {
            request,
            preview,
            configuration_digest,
        } => match service.recreate_environment(request, preview, configuration_digest) {
            Ok(response) => response,
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::LaunchPrepared { launch } => {
            match service.launch_prepared(*launch) {
                Ok(receipt) => DockerControllerAdminResponse::Launch {
                    receipt,
                    connection: None,
                },
                Err(error) => project_admin_failure(&error),
            }
        }
        DockerControllerAdminRequest::QueryLaunch { idempotency_key } => {
            match service.query_launch(&idempotency_key) {
                Ok(response) => response,
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::CheckProjectName {
            project_id,
            identity,
        } => match service.check_project_name(&project_id, &identity) {
            Ok(()) => DockerControllerAdminResponse::ProjectNameAvailable,
            Err(error) => project_admin_failure(&error),
        },
        DockerControllerAdminRequest::ConfigureCollaboration {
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
        DockerControllerAdminRequest::RegisterProject { project } => {
            match service.register_project(*project) {
                Ok(project) => DockerControllerAdminResponse::ProjectRegistered { project },
                Err(error) => project_admin_failure(&error),
            }
        }
        DockerControllerAdminRequest::ListProjects => match service.registered_projects() {
            Ok(projects) => DockerControllerAdminResponse::Projects { projects },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::UnregisterProject { project_id } => {
            match service.unregister_project(&project_id) {
                Ok(()) => DockerControllerAdminResponse::ProjectUnregistered { project_id },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }

        DockerControllerAdminRequest::RegisterFreshHost { registration } => {
            let runtime_id = registration.runtime_id.clone();
            let host_id = registration.host_id.clone();
            let host_generation = registration.host_generation;
            match service.register_fresh_host(registration) {
                Ok(()) => DockerControllerAdminResponse::FreshHostRegistered {
                    runtime_id,
                    host_id,
                    host_generation,
                },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::RevokeFreshHost {
            runtime_id,
            host_id,
            host_generation,
        } => match service.revoke_fresh_host(&runtime_id, &host_id, host_generation) {
            Ok(()) => DockerControllerAdminResponse::FreshHostRevoked {
                runtime_id,
                host_id,
                host_generation,
            },
            Err(error) => DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            },
        },
        DockerControllerAdminRequest::CompleteFreshLaunch { fence, result } => {
            match service.complete_fresh_launch(fence, result) {
                Ok(receipt) => DockerControllerAdminResponse::FreshCompleted { receipt },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::CompleteDeleteEnvironment { fence, result } => {
            match service.complete_delete(&fence, result) {
                Ok(receipt) => DockerControllerAdminResponse::DeleteCompleted { receipt },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
        | DockerControllerAdminRequest::WaitAndClaimHostOperation { .. } => {
            DockerControllerAdminResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            }
        }
        DockerControllerAdminRequest::QueryInstallationQuota => {
            DockerControllerAdminResponse::InstallationQuota {
                quota: service.installation_quota(),
            }
        }
        DockerControllerAdminRequest::ReconcileEnvironment {
            plan_fingerprint,
            project_quota,
            environment_generation,
            readiness,
            resources,
        } => {
            let app_server_process_generation = readiness.app_server_process_generation;
            match service.reconcile_environment(
                plan_fingerprint,
                project_quota,
                environment_generation,
                readiness,
                *resources,
            ) {
                Ok(profile) => DockerControllerAdminResponse::Registered {
                    profile_id: profile.profile_id,
                    profile_generation: profile.generation,
                    app_server_process_generation,
                },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::ImportEnvironment {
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
                Ok(()) => DockerControllerAdminResponse::Registered {
                    profile_id,
                    profile_generation,
                    app_server_process_generation,
                },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::ReleaseEnvironment {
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
                Ok(_) => DockerControllerAdminResponse::Released {
                    runtime_id,
                    project_id,
                    environment_id,
                    environment_generation,
                },
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::UnregisterEnvironment {
            runtime_id,
            project_id,
            environment_id,
            fences,
        } => {
            match service.unregister_environment(&runtime_id, &project_id, &environment_id, &fences)
            {
                Ok(removed) => DockerControllerAdminResponse::Unregistered {
                    runtime_id,
                    project_id,
                    environment_id,
                    fences,
                    removed,
                },
                Err(error) => DockerControllerAdminResponse::Failed {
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
fn request_once(configuration: RuntimeConfiguration) -> Result<(), Box<dyn Error>> {
    let request: RuntimeControllerControlRequest =
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let response = control_response(&mut open_service(configuration)?, request);
    write_one_shot_response(
        &response,
        matches!(response, RuntimeControllerControlResponse::Failed { .. }),
        "runtime controller rejected the request",
    )
}

#[cfg(not(unix))]
fn request_once(_configuration: RuntimeConfiguration) -> Result<(), Box<dyn Error>> {
    Err("the runtime controller executable must run in its Linux container".into())
}

#[cfg(unix)]
fn admin_once(configuration: RuntimeConfiguration) -> Result<(), Box<dyn Error>> {
    let request: DockerControllerAdminRequest =
        spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
            io::stdin().lock(),
        )?;
    let response = admin_response(&mut open_service(configuration)?, request);
    write_one_shot_response(
        &response,
        matches!(
            response,
            DockerControllerAdminResponse::Failed { .. }
                | DockerControllerAdminResponse::ProjectNameConflict
        ),
        "runtime controller rejected the local registration",
    )
}

#[cfg(not(unix))]
fn admin_once(_configuration: RuntimeConfiguration) -> Result<(), Box<dyn Error>> {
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
fn admin(socket: PathBuf) -> Result<(), Box<dyn Error>> {
    use std::{net::Shutdown, os::unix::net::UnixStream};

    let request: DockerControllerAdminRequest =
        spacesuit_core::runtime_control::read_bounded_runtime_controller_admin_json(
            io::stdin().lock(),
        )?;
    let mut stream = UnixStream::connect(socket)?;
    spacesuit_core::runtime_control::write_runtime_controller_admin_frame(&mut stream, &request)?;
    // A waiting worker keeps the write half open so the service can observe
    // disconnects without adding a heartbeat protocol or an extra listener.
    if !matches!(
        request,
        DockerControllerAdminRequest::WaitAndClaimFreshLaunch { .. }
            | DockerControllerAdminRequest::WaitAndClaimHostOperation { .. }
    ) {
        stream.shutdown(Shutdown::Write)?;
    }
    let response: DockerControllerAdminResponse = read_runtime_controller_frame(&mut stream)?;
    serde_json::to_writer(io::stdout().lock(), &response)?;
    io::stdout().lock().write_all(b"\n")?;
    if matches!(
        response,
        DockerControllerAdminResponse::Failed { .. }
            | DockerControllerAdminResponse::ProjectNameConflict
    ) {
        Err("runtime controller rejected the local registration".into())
    } else {
        Ok(())
    }
}

#[cfg(not(unix))]
fn admin(_socket: PathBuf) -> Result<(), Box<dyn Error>> {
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
fn project_admin_failure(error: &HostControlError) -> DockerControllerAdminResponse {
    if error.code == HostControlErrorCode::Conflict {
        DockerControllerAdminResponse::ProjectNameConflict
    } else {
        DockerControllerAdminResponse::Failed {
            failure: classify_error(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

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
}
