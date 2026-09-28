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

#[cfg(any(unix, test))]
use spacesuit_core::host_control::HostControlErrorCode;
#[cfg(unix)]
use spacesuit_core::runtime_control::RuntimeControllerControlResponse;
#[cfg(any(unix, test))]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlFailure, read_bounded_runtime_controller_json,
};
#[cfg(any(unix, test))]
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
    if request.validate().is_err() {
        return RuntimeControllerControlResponse::Failed {
            failure: RuntimeControllerControlFailure::Invalid,
        };
    }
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
            let now_ms = match u64::try_from(jiff::Timestamp::now().as_millisecond()) {
                Ok(now) => now,
                Err(_) => {
                    return RuntimeControllerControlResponse::Failed {
                        failure: RuntimeControllerControlFailure::Unavailable,
                    };
                }
            };
            match service.handle_remote(*request, now_ms) {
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

#[cfg(any(unix, test))]
fn admin_response(
    service: &mut DockerRuntimeControllerService,
    request: DockerControllerAdminRequest,
) -> DockerControllerAdminResponse {
    match request {
        DockerControllerAdminRequest::DescribeRuntimeEnvironment {
            runtime_id,
            project_id,
            environment_id,
        } => service
            .describe_runtime_environment(&runtime_id, &project_id, &environment_id)
            .map(
                |description| DockerControllerAdminResponse::RuntimeEnvironment {
                    description: Box::new(description),
                },
            )
            .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            }),
        DockerControllerAdminRequest::PreviewRuntimeRemoval {
            operation,
            runtime_id,
            project_id,
            environment_id,
            scopes,
        } => service
            .preview_runtime_removal(operation, &runtime_id, &project_id, &environment_id, scopes)
            .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            }),
        DockerControllerAdminRequest::RemoveRuntimeComponents { request, preview } => service
            .remove_runtime_components(request, *preview)
            .map(
                |(receipt, result)| DockerControllerAdminResponse::RuntimeComponentsRemoved {
                    receipt,
                    result,
                },
            )
            .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            }),
        DockerControllerAdminRequest::AttachRuntimeClient { request } => service
            .prepare_client_attachment(&request)
            .and_then(|job| {
                let connection =
                    spacesuit_provider_docker::DockerFoundationProvider::new_for_mounted_engine(
                        service.runtime_target().clone(),
                    )
                    .attach_runtime_client(&job)?;
                service.complete_client_attachment(&job, connection)
            })
            .map(|connection| DockerControllerAdminResponse::RuntimeClient {
                connection: Box::new(connection),
            })
            .unwrap_or_else(|error| DockerControllerAdminResponse::Failed {
                failure: classify_error(&error),
            }),
        DockerControllerAdminRequest::LaunchRuntime { request } => {
            let now_ms = match u64::try_from(jiff::Timestamp::now().as_millisecond()) {
                Ok(now) => now,
                Err(_) => {
                    return DockerControllerAdminResponse::RuntimeLaunchFailed {
                        reason:
                            spacesuit_core::runtime_control::RuntimeLaunchReason::RuntimeUnavailable,
                    };
                }
            };
            match service.admit_native_runtime_launch(request, now_ms) {
                Ok(receipt) => DockerControllerAdminResponse::RuntimeLaunch { receipt },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::RuntimeLaunchStatus { request } => {
            match service.native_runtime_launch_status(&request) {
                Ok(receipt) => DockerControllerAdminResponse::RuntimeLaunch { receipt },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::CancelRuntimeLaunch { request } => {
            match service.cancel_native_runtime_launch(&request) {
                Ok(receipt) => DockerControllerAdminResponse::RuntimeLaunch { receipt },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::RemoveRuntimeLaunch {
            runtime_id,
            project_id,
            operation_id,
            idempotency_key,
        } => {
            let result = u64::try_from(jiff::Timestamp::now().as_millisecond())
                .map_err(|_| {
                    spacesuit_core::runtime_control::RuntimeLaunchReason::RuntimeUnavailable
                })
                .and_then(|now| {
                    service.remove_native_runtime_launch(
                        &runtime_id,
                        &project_id,
                        &operation_id,
                        idempotency_key,
                        now,
                    )
                });
            match result {
                Ok(receipt) => DockerControllerAdminResponse::RuntimeLaunch { receipt },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::RuntimeMaintenanceResult { request } => {
            match service.runtime_maintenance_result(&request) {
                Ok(result) => DockerControllerAdminResponse::RuntimeMaintenance { result },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::PrepareRuntimeMaintenance {
            runtime_id,
            project_id,
            environment_id,
            idempotency_key,
            maintenance,
        } => {
            match service.prepare_runtime_maintenance(
                &runtime_id,
                &project_id,
                &environment_id,
                idempotency_key,
                maintenance,
            ) {
                Ok((request, definition, plan_fingerprint)) => {
                    DockerControllerAdminResponse::RuntimeMaintenancePrepared {
                        request,
                        definition: Box::new(definition),
                        plan_fingerprint,
                    }
                }
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::RetryRuntimeLaunch { request } => {
            let now_ms = match u64::try_from(jiff::Timestamp::now().as_millisecond()) {
                Ok(now) => now,
                Err(_) => {
                    return DockerControllerAdminResponse::RuntimeLaunchFailed {
                        reason:
                            spacesuit_core::runtime_control::RuntimeLaunchReason::RuntimeUnavailable,
                    };
                }
            };
            match service.retry_native_runtime_launch(&request, now_ms) {
                Ok(receipt) => DockerControllerAdminResponse::RuntimeLaunch { receipt },
                Err(reason) => DockerControllerAdminResponse::RuntimeLaunchFailed { reason },
            }
        }
        DockerControllerAdminRequest::ProjectStatus(request) => {
            match service.project_status(&request) {
                Ok(status) => DockerControllerAdminResponse::ProjectStatus(status),
                Err(error) => DockerControllerAdminResponse::Failed {
                    failure: classify_error(&error),
                },
            }
        }
        DockerControllerAdminRequest::BeginProjectPublication(request) => {
            publication_response(service.begin_project_publication(request))
        }
        DockerControllerAdminRequest::WriteProjectPublication(request) => {
            publication_response(service.write_project_publication(&request))
        }
        DockerControllerAdminRequest::CommitProjectPublication(request) => {
            publication_response(service.commit_project_publication(&request))
        }
        DockerControllerAdminRequest::AbortProjectPublication(request) => {
            publication_response(service.abort_project_publication(&request))
        }
        DockerControllerAdminRequest::UnregisterProject(request) => {
            match service.unregister_project(&request) {
                Ok(receipt) => DockerControllerAdminResponse::ProjectUnregistered(receipt),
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
        DockerControllerAdminRequest::QueryInstallationQuota {} => {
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
        spacesuit_core::runtime_control::read_runtime_controller_json_with_limit(
            io::stdin().lock(),
            spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_REQUEST_BYTES,
        )?;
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
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let response = admin_response(&mut open_service(configuration)?, request);
    write_one_shot_response(
        &response,
        matches!(
            response,
            DockerControllerAdminResponse::Failed { .. }
                | DockerControllerAdminResponse::RuntimeLaunchFailed { .. }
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
        spacesuit_core::runtime_control::read_runtime_controller_json_with_limit(
            io::stdin().lock(),
            spacesuit_core::runtime_control::MAX_RUNTIME_CONTROLLER_REQUEST_BYTES,
        )?;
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
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let mut stream = UnixStream::connect(socket)?;
    write_runtime_controller_frame(&mut stream, &request)?;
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
            | DockerControllerAdminResponse::RuntimeLaunchFailed { .. }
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

#[cfg(any(unix, test))]
fn classify_error(error: &HostControlError) -> RuntimeControllerControlFailure {
    if error.code == HostControlErrorCode::InvalidRequest {
        RuntimeControllerControlFailure::Invalid
    } else {
        RuntimeControllerControlFailure::Unavailable
    }
}

#[cfg(any(unix, test))]
fn publication_response(
    result: Result<spacesuit_core::runtime_control::PublicationReceipt, HostControlError>,
) -> DockerControllerAdminResponse {
    match result {
        Ok(receipt) => DockerControllerAdminResponse::ProjectPublication(receipt),
        Err(error) => DockerControllerAdminResponse::Failed {
            failure: classify_error(&error),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    // TC-CON-HOST-CONTROL-003/C09 and TC-SEC-HOST-CONTROL-001/S01-S05.
    // Exercise the same framed private decoder and dispatch used by the Unix
    // server, on a disposable state root. No engine or user installation.
    fn publication_exchange(
        service: &mut DockerRuntimeControllerService,
        value: &serde_json::Value,
    ) -> serde_json::Value {
        let json = serde_json::to_vec(value).unwrap();
        let request: DockerControllerAdminRequest =
            read_bounded_runtime_controller_json(Cursor::new(json)).unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), *value);
        let mut frame = Vec::new();
        write_runtime_controller_frame(&mut frame, &request).unwrap();
        assert!(
            read_runtime_controller_frame::<RuntimeControllerControlRequest>(Cursor::new(&frame))
                .is_err()
        );
        assert!(
            serde_json::from_value::<spacesuit_core::runtime_control::RuntimeControllerRemoteRequest>(
                value.clone()
            ).is_err()
        );
        let request = read_runtime_controller_frame(Cursor::new(frame)).unwrap();
        let response = admin_response(service, request);
        let mut frame = Vec::new();
        write_runtime_controller_frame(&mut frame, &response).unwrap();
        let response: DockerControllerAdminResponse =
            read_runtime_controller_frame(Cursor::new(frame)).unwrap();
        serde_json::to_value(response).unwrap()
    }

    struct PublicationFixture(PathBuf);

    impl PublicationFixture {
        fn new() -> Self {
            let mut random = [0; 16];
            getrandom::getrandom(&mut random).unwrap();
            let digest = spacesuit_core::configuration::Digest::of_bytes(&random);
            let path = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "spacesuit-publication-admin-{}",
                &digest.as_str()[7..]
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn open(&self) -> DockerRuntimeControllerService {
            DockerRuntimeControllerService::open_mounted_engine(
                &self.0,
                Id::new("runtime").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 4,
                    max_running_environments: 4,
                },
                DockerTarget::new_for_host_endpoint(
                    DockerProduct::DockerDesktop,
                    "default",
                    DockerEndpointKind::UnixSocket,
                )
                .unwrap(),
            )
            .unwrap()
        }
    }

    impl Drop for PublicationFixture {
        fn drop(&mut self) {
            assert_eq!(
                self.0.parent().unwrap(),
                std::env::temp_dir().canonicalize().unwrap()
            );
            assert!(
                self.0
                    .file_name()
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .starts_with("spacesuit-publication-admin-")
            );
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn publication_private_transport_commits_and_replays_without_engine_effects() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use serde_json::json;
        use spacesuit_core::{
            configuration::{ConfigurationDocument, Digest},
            projections::projection_target_claims,
        };

        let fixture = PublicationFixture::new();
        let mut service = fixture.open();
        let status = json!({"contractVersion":"5.0.0", "operation":"project-status",
            "runtimeId":"runtime", "projectId":"project", "idempotencyKey":"observe"});
        assert!(publication_exchange(&mut service, &status)["capability"].is_null());
        let document = ConfigurationDocument::from_yaml_bytes(br#"{"schema_version":"1","project":{"name":"project"},"workspace":{"mode":"local-only"}}"#).unwrap();
        let claim = projection_target_claims(&document).unwrap().remove(0);
        let input = b"approval_policy = 'never'\n";
        let definition = serde_json::to_vec(&json!({
            "runtimeId":"runtime", "projectId":"project", "configuration":document.runtime_configuration().unwrap(),
            "imageIdentity":Digest::of_text("synthetic-image"), "platform":"linux/amd64",
            "projectQuota":{"maxEnvironments":2,"maxRunningEnvironments":2},"liveBindings":[],
            "projections":[{"projectionId":"codex-configuration","mechanism":"context","outputs":[{
                "delivery":"file","target":claim.normalized_target,"permissions":384,"sourceVersion":"auth-source-00000000000000000000000000000000",
                "reference":{"runtimeId":"runtime","projectId":"project","objectId":"config","consumer":"workspace","targetClaimId":claim.claim_id,"kind":"copied"}
            }]}]
        })).unwrap();
        let begin = json!({"contractVersion":"5.0.0","operation":"begin-project-publication",
            "runtimeId":"runtime","projectId":"project","idempotencyKey":"begin","expectedRevision":null,
            "declaredBytes":definition.len()+input.len(), "objects":[
                {"objectId":"definition","kind":"definition","byteLength":definition.len(),"consumer":"controller","digest":Digest::of_bytes(&definition)},
                {"objectId":"config","kind":"input","byteLength":input.len(),"consumer":"workspace","digest":Digest::of_bytes(input)}]});
        let staged = publication_exchange(&mut service, &begin);
        assert_eq!(staged["outcome"], "staged");
        for (object, bytes) in [
            ("definition", definition.as_slice()),
            ("config", input.as_slice()),
        ] {
            let write = json!({"contractVersion":"5.0.0","operation":"write-project-publication",
                "runtimeId":"runtime","projectId":"project","publicationId":staged["publicationId"],"objectId":object,"offset":0,"bytes":STANDARD.encode(bytes)});
            assert_eq!(
                publication_exchange(&mut service, &write)["outcome"],
                "written"
            );
        }
        let commit = json!({"contractVersion":"5.0.0","operation":"commit-project-publication",
            "runtimeId":"runtime","projectId":"project","publicationId":staged["publicationId"],"idempotencyKey":"commit",
            "expectedRevision":null,"mode":"publish-latest","definitionObjectId":"definition"});
        let committed = publication_exchange(&mut service, &commit);
        assert_eq!(committed["outcome"], "committed");
        assert_eq!(committed["definitionRevision"], 1);
        drop(service);
        let mut service = fixture.open();
        assert_eq!(publication_exchange(&mut service, &commit), committed);
        let observed = publication_exchange(&mut service, &status);
        assert_eq!(observed["kind"], "project-status");
        assert_eq!(observed["capability"]["definitionRevision"], 1);
        assert_eq!(observed["capability"]["launchable"], false);
        assert!(
            service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(service.capability_snapshot().unwrap().fresh_host.is_none());
        let mut second = begin;
        second["idempotencyKey"] = json!("abortable");
        second["expectedRevision"] = json!(1);
        let staged = publication_exchange(&mut service, &second);
        let abort = json!({"contractVersion":"5.0.0","operation":"abort-project-publication",
            "runtimeId":"runtime","projectId":"project","publicationId":staged["publicationId"],"idempotencyKey":"abort"});
        assert_eq!(
            publication_exchange(&mut service, &abort)["outcome"],
            "aborted"
        );
        let state: serde_json::Value = serde_json::from_slice(
            &std::fs::read(fixture.0.join("controller/controller-state.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(state["projects"]["project"]["revision"], 1);
        let unregister = json!({"contractVersion":"5.0.0","operation":"unregister-project",
            "runtimeId":"runtime","projectId":"project","idempotencyKey":"unregister"});
        for (field, value) in [
            ("kind", json!("query-installation-quota")),
            ("purge", json!(true)),
        ] {
            let mut widened = unregister.clone();
            widened[field] = value;
            assert!(serde_json::from_value::<DockerControllerAdminRequest>(widened).is_err());
        }
        let receipt = publication_exchange(&mut service, &unregister);
        assert_eq!(receipt["kind"], "project-unregistered");
        assert_eq!(receipt["idempotencyKey"], "unregister");
        assert_eq!(
            std::fs::read_dir(fixture.0.join("controller/publication-inputs"))
                .unwrap()
                .count(),
            0
        );
        drop(service);
        let mut service = fixture.open();
        assert_eq!(publication_exchange(&mut service, &unregister), receipt);
        assert_eq!(publication_exchange(&mut service, &commit), committed);
        assert!(publication_exchange(&mut service, &status)["capability"].is_null());
        let state: serde_json::Value = serde_json::from_slice(
            &std::fs::read(fixture.0.join("controller/controller-state.json")).unwrap(),
        )
        .unwrap();
        assert!(state.get("projects").is_none());
    }

    #[test]
    fn publication_private_transport_rejects_widened_frames_and_redacts_uploads() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use serde_json::json;
        use spacesuit_core::configuration::Digest;

        let fixture = PublicationFixture::new();
        let mut service = fixture.open();
        let secret = b"synthetic-secret-no-logging";
        let begin = json!({"contractVersion":"5.0.0","operation":"begin-project-publication",
            "runtimeId":"runtime","projectId":"project","idempotencyKey":"begin","expectedRevision":null,
            "declaredBytes":secret.len()+2,"objects":[
                {"objectId":"definition","kind":"definition","byteLength":2,"consumer":"controller","digest":Digest::of_bytes(b"{}")},
                {"objectId":"secret","kind":"credential","byteLength":secret.len(),"consumer":"workspace"}]});
        let staged = publication_exchange(&mut service, &begin);
        let write = json!({"contractVersion":"5.0.0","operation":"write-project-publication",
            "runtimeId":"runtime","projectId":"project","publicationId":staged["publicationId"],
            "objectId":"secret","offset":0,"bytes":STANDARD.encode(secret)});
        let typed: DockerControllerAdminRequest = serde_json::from_value(write.clone()).unwrap();
        assert!(!format!("{typed:?}").contains(&STANDARD.encode(secret)));
        for (field, value) in [
            ("kind", json!("query-installation-quota")),
            ("sourcePath", json!("/private/secret")),
            ("command", json!("anything")),
        ] {
            let mut widened = write.clone();
            widened[field] = value;
            assert!(serde_json::from_value::<DockerControllerAdminRequest>(widened).is_err());
        }
        let mut oversized = write.clone();
        oversized["bytes"] = json!(STANDARD.encode(vec![0; 65537]));
        assert!(serde_json::from_value::<DockerControllerAdminRequest>(oversized).is_err());
        let mut crossed = write.clone();
        crossed["projectId"] = json!("other");
        assert_eq!(
            publication_exchange(&mut service, &crossed),
            json!({"kind":"failed","failure":"invalid"})
        );
        let response = publication_exchange(&mut service, &write);
        assert_eq!(response["outcome"], "written");
        assert!(!response.to_string().contains("synthetic-secret"));
        let abort = json!({"contractVersion":"5.0.0","operation":"abort-project-publication",
            "runtimeId":"runtime","projectId":"project","publicationId":staged["publicationId"],"idempotencyKey":"abort"});
        assert_eq!(
            publication_exchange(&mut service, &abort)["outcome"],
            "aborted"
        );
        assert_eq!(
            std::fs::read_dir(fixture.0.join("controller/publication-inputs"))
                .unwrap()
                .count(),
            0
        );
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
}
