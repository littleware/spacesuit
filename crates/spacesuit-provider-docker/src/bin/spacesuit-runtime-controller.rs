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
    RuntimeControllerControlFailure, RuntimeControllerControlRequest,
    read_runtime_controller_frame, write_runtime_controller_frame,
};

#[cfg(unix)]
use spacesuit_core::host_control::HostControlErrorCode;
#[cfg(unix)]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlResponse, RuntimeControllerOutcome,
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

#[cfg(any(unix, test))]
fn try_admin_lock<T>(
    owner: &std::sync::Mutex<T>,
) -> Result<std::sync::MutexGuard<'_, T>, RuntimeControllerControlFailure> {
    owner
        .try_lock()
        .map_err(|_| RuntimeControllerControlFailure::Unavailable)
}

#[cfg(unix)]
fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    use std::{
        os::unix::{
            fs::{FileTypeExt as _, PermissionsExt as _},
            net::{UnixListener, UnixStream},
        },
        sync::{Arc, Mutex, mpsc},
        thread,
        time::Duration,
    };

    let service = open_service(configuration.runtime)?;
    // The socket volume itself is private to Hub and Controller. World mode
    // inside that volume lets the non-root Hub connect without inheriting the
    // engine socket's privileged group.
    let control = bind_socket(&configuration.socket, 0o711, 0o666)?;
    let admin = bind_socket(&configuration.admin_socket, 0o700, 0o600)?;
    let service = Arc::new(Mutex::new(service));
    let wake = Arc::new((Mutex::new(()), std::sync::Condvar::new()));
    let (failure_sender, failure_receiver) = mpsc::sync_channel(2);

    let control_service = Arc::clone(&service);
    let control_failure = failure_sender.clone();
    let control_wake = Arc::clone(&wake);
    thread::Builder::new()
        .name("spacesuit-controller-control".to_owned())
        .spawn(move || {
            loop {
                match control.accept() {
                    Ok((mut stream, _)) => {
                        if configure_stream(&stream).is_ok() {
                            let _ = handle_control(&control_service, &control_wake, &mut stream);
                        }
                    }
                    Err(error) => {
                        let _ = control_failure.send(error);
                        break;
                    }
                }
            }
        })?;

    let admin_service = Arc::clone(&service);
    let admin_failure = failure_sender.clone();
    let admin_wake = Arc::clone(&wake);
    thread::Builder::new()
        .name("spacesuit-controller-admin".to_owned())
        .spawn(move || {
            loop {
                match admin.accept() {
                    Ok((mut stream, _)) => {
                        if configure_stream(&stream).is_ok() {
                            let _ = handle_admin(&admin_service, &admin_wake, &mut stream);
                        }
                    }
                    Err(error) => {
                        let _ = admin_failure.send(error);
                        break;
                    }
                }
            }
        })?;
    drop(failure_sender);
    let mut recovery_cursor = None;
    let mut reported_recovery_failure = false;
    loop {
        match failure_receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(failure) => return Err(failure.into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("controller listener stopped unexpectedly").into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Ok(mut service) = service.try_lock() {
                    // A failure leaves exact durable progress for the next
                    // bounded tick; it never authorizes compute replacement.
                    let failed = match service.recover_next_environment(&mut recovery_cursor) {
                        Ok(Some(receipt))
                            if receipt.outcome == RuntimeControllerOutcome::Restarted =>
                        {
                            eprintln!(
                                "Restored retained client services for {}.",
                                receipt.environment_id
                            );
                            reported_recovery_failure = false;
                            false
                        }
                        Ok(Some(receipt)) => receipt.error_code.is_some(),
                        Ok(None) => false,
                        Err(_) => true,
                    };
                    if failed && !reported_recovery_failure {
                        eprintln!(
                            "Retained service recovery is blocked; inspect the affected environment."
                        );
                        reported_recovery_failure = true;
                    }
                }
            }
        }
    }

    fn configure_stream(stream: &UnixStream) -> io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))
    }

    fn bind_socket(
        path: &std::path::Path,
        parent_mode: u32,
        socket_mode: u32,
    ) -> io::Result<UnixListener> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "controller socket path must be absolute",
            ));
        }
        let parent = path.parent().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "controller socket has no parent",
            )
        })?;
        match std::fs::symlink_metadata(parent) {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "controller socket parent is not a regular directory",
                ));
            }
            Ok(_) => {
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(parent_mode))?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                std::fs::create_dir_all(parent)?;
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(parent_mode))?;
            }
            Err(error) => return Err(error),
        }
        match std::fs::symlink_metadata(path) {
            Ok(metadata) if metadata.file_type().is_socket() => match UnixStream::connect(path) {
                Ok(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::AddrInUse,
                        "controller socket already has a live listener",
                    ));
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
                    ) =>
                {
                    std::fs::remove_file(path)?;
                }
                Err(error) => return Err(error),
            },
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "controller socket path is occupied",
                ));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let listener = UnixListener::bind(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(socket_mode))?;
        Ok(listener)
    }

    fn handle_control(
        service: &Mutex<DockerRuntimeControllerService>,
        wake: &(Mutex<()>, std::sync::Condvar),
        stream: &mut UnixStream,
    ) -> io::Result<()> {
        let request: RuntimeControllerControlRequest =
            match read_runtime_controller_frame(&mut *stream) {
                Ok(request) => request,
                Err(_) => {
                    return write_runtime_controller_frame(
                        stream,
                        &RuntimeControllerControlResponse::Failed {
                            failure: RuntimeControllerControlFailure::Invalid,
                        },
                    );
                }
            };
        let mut service = match service.lock() {
            Ok(service) => service,
            Err(_) => {
                return write_runtime_controller_frame(
                    stream,
                    &RuntimeControllerControlResponse::Failed {
                        failure: RuntimeControllerControlFailure::Unavailable,
                    },
                );
            }
        };
        let response = control_response(&mut service, request);
        drop(service);
        if let Ok(_guard) = wake.0.lock() {
            wake.1.notify_all();
        }
        write_runtime_controller_frame(stream, &response)
    }

    fn handle_admin(
        service: &Arc<Mutex<DockerRuntimeControllerService>>,
        wake: &Arc<(Mutex<()>, std::sync::Condvar)>,
        stream: &mut UnixStream,
    ) -> io::Result<()> {
        let request: DockerControllerAdminRequest =
            match read_runtime_controller_frame(&mut *stream) {
                Ok(request) => request,
                Err(_) => {
                    return write_runtime_controller_frame(
                        stream,
                        &DockerControllerAdminResponse::Failed {
                            failure: RuntimeControllerControlFailure::Invalid,
                        },
                    );
                }
            };
        let allow_delete = matches!(
            request,
            DockerControllerAdminRequest::WaitAndClaimHostOperation { .. }
        );
        if let DockerControllerAdminRequest::WaitAndClaimFreshLaunch {
            runtime_id,
            host_id,
            host_generation,
        }
        | DockerControllerAdminRequest::WaitAndClaimHostOperation {
            runtime_id,
            host_id,
            host_generation,
        } = request
        {
            let admission = try_admin_lock(service).and_then(|mut owner| {
                (if allow_delete {
                    owner.begin_host_wait(&runtime_id, &host_id, host_generation)
                } else {
                    owner.begin_fresh_wait(&runtime_id, &host_id, host_generation)
                })
                .map_err(|error| classify_error(&error))
            });
            let wait_lease = match admission {
                Ok(lease) => lease,
                Err(failure) => {
                    return write_runtime_controller_frame(
                        stream,
                        &DockerControllerAdminResponse::Failed { failure },
                    );
                }
            };
            let waiting_stream = stream.try_clone();
            let wait_service = Arc::clone(service);
            let wait_wake = Arc::clone(wake);
            let spawned = waiting_stream.and_then(|mut waiting_stream| {
                thread::Builder::new()
                    .name("spacesuit-controller-fresh-wait".to_owned())
                    .spawn(move || {
                        use std::io::Read as _;
                        let deadline = std::time::Instant::now() + Duration::from_secs(90);
                        let mut response = DockerControllerAdminResponse::FreshEmpty;
                        let connected = waiting_stream.set_nonblocking(true).is_ok();
                        while connected && std::time::Instant::now() < deadline {
                            match waiting_stream.read(&mut [0_u8; 1]) {
                                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                                _ => break,
                            }
                            let Ok(wake_guard) = wait_wake.0.lock() else {
                                break;
                            };
                            if let Ok(mut owner) = try_admin_lock(&wait_service) {
                                if allow_delete {
                                    match owner.claim_delete(&runtime_id, &host_id, host_generation)
                                    {
                                        Ok(Some(claim)) => {
                                            response = DockerControllerAdminResponse::DeleteClaim {
                                                claim: Box::new(claim),
                                            };
                                            break;
                                        }
                                        Ok(None) => {}
                                        Err(error) => {
                                            response = DockerControllerAdminResponse::Failed {
                                                failure: classify_error(&error),
                                            };
                                            break;
                                        }
                                    }
                                }
                                match owner.claim_fresh_launch(
                                    &runtime_id,
                                    &host_id,
                                    host_generation,
                                ) {
                                    Ok(Some(claim)) => {
                                        response = DockerControllerAdminResponse::FreshClaim {
                                            claim: Box::new(claim),
                                        };
                                        break;
                                    }
                                    Ok(None) => {
                                        if owner
                                            .capability_snapshot()
                                            .ok()
                                            .and_then(|snapshot| snapshot.fresh_host)
                                            .is_none_or(|host| {
                                                host.host_id != host_id
                                                    || host.host_generation != host_generation
                                                    || !host.available
                                            })
                                        {
                                            break;
                                        }
                                    }
                                    Err(error) => {
                                        response = DockerControllerAdminResponse::Failed {
                                            failure: classify_error(&error),
                                        };
                                        break;
                                    }
                                }
                            }
                            let remaining =
                                deadline.saturating_duration_since(std::time::Instant::now());
                            let _ = wait_wake.1.wait_timeout(
                                wake_guard,
                                remaining.min(Duration::from_millis(100)),
                            );
                        }
                        drop(wait_lease);
                        let _ = waiting_stream.set_nonblocking(false);
                        let _ = write_runtime_controller_frame(&mut waiting_stream, &response);
                    })
            });
            spawned?;
            return Ok(());
        }
        let mut service = match try_admin_lock(service) {
            Ok(service) => service,
            Err(failure) => {
                return write_runtime_controller_frame(
                    stream,
                    &DockerControllerAdminResponse::Failed { failure },
                );
            }
        };
        let response = admin_response(&mut service, request);
        drop(service);
        if let Ok(_guard) = wake.0.lock() {
            wake.1.notify_all();
        }
        write_runtime_controller_frame(stream, &response)
    }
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
        read_bounded_runtime_controller_json(io::stdin().lock())?;
    let response = admin_response(&mut open_service(configuration)?, request);
    write_one_shot_response(
        &response,
        matches!(response, DockerControllerAdminResponse::Failed { .. }),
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
    if matches!(response, DockerControllerAdminResponse::Failed { .. }) {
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

#[cfg(test)]
mod tests {
    use std::{io::Cursor, sync::Mutex};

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

    #[test]
    fn busy_admin_owner_returns_unavailable_without_waiting() {
        let owner = Mutex::new(());
        let _active_mutation = owner.lock().unwrap();
        assert_eq!(
            try_admin_lock(&owner).unwrap_err(),
            RuntimeControllerControlFailure::Unavailable
        );
    }
}
