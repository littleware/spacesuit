use std::{error::Error, path::PathBuf};

#[cfg(unix)]
use std::io::{self, Write};

use clap::{Parser, Subcommand};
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
            state_root,
            runtime_id,
            product,
            context,
            endpoint_kind,
            max_environments,
            max_running_environments,
            socket,
            admin_socket,
        } => serve(ServeConfiguration {
            state_root,
            runtime_id: Id::new(runtime_id)?,
            product: parse_product(&product)?,
            context,
            endpoint_kind: parse_endpoint_kind(&endpoint_kind)?,
            quota: RuntimeControllerQuota {
                max_environments,
                max_running_environments,
            },
            socket,
            admin_socket,
        }),
        Command::Health { socket } => health(socket),
        Command::Request { socket } => control_request(socket),
        Command::Admin { socket } => admin(socket),
    }
}

struct ServeConfiguration {
    state_root: PathBuf,
    runtime_id: Id,
    product: DockerProduct,
    context: String,
    endpoint_kind: DockerEndpointKind,
    quota: RuntimeControllerQuota,
    socket: PathBuf,
    admin_socket: PathBuf,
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
fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    use std::{
        os::unix::{
            fs::{FileTypeExt as _, PermissionsExt as _},
            net::{UnixListener, UnixStream},
        },
        thread,
        time::Duration,
    };

    let target = DockerTarget::new_for_host_endpoint(
        configuration.product,
        configuration.context,
        configuration.endpoint_kind,
    )?;
    let mut service = DockerRuntimeControllerService::open_mounted_engine(
        configuration.state_root,
        configuration.runtime_id,
        configuration.quota,
        target,
    )?;
    // The socket volume itself is private to Hub and Controller. World mode
    // inside that volume lets the non-root Hub connect without inheriting the
    // engine socket's privileged group.
    let control = bind_socket(&configuration.socket, 0o711, 0o666)?;
    let admin = bind_socket(&configuration.admin_socket, 0o700, 0o600)?;
    control.set_nonblocking(true)?;
    admin.set_nonblocking(true)?;

    loop {
        let mut handled = false;
        match control.accept() {
            Ok((mut stream, _)) => {
                handled = true;
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                let _ = handle_control(&mut service, &mut stream);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
        match admin.accept() {
            Ok((mut stream, _)) => {
                handled = true;
                stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                let _ = handle_admin(&mut service, &mut stream);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
        if !handled {
            thread::sleep(Duration::from_millis(25));
        }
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
        service: &mut DockerRuntimeControllerService,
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
        let response = match request {
            RuntimeControllerControlRequest::Health => match service.capability_snapshot() {
                Ok(capability) => RuntimeControllerControlResponse::Healthy {
                    capability: Box::new(capability),
                },
                Err(error) => RuntimeControllerControlResponse::Failed {
                    failure: classify_error(&error),
                },
            },
            RuntimeControllerControlRequest::Runtime { request } => {
                match service.handle(*request) {
                    Ok(receipt) => RuntimeControllerControlResponse::Runtime {
                        receipt: Box::new(receipt),
                    },
                    Err(error) => RuntimeControllerControlResponse::Failed {
                        failure: classify_error(&error),
                    },
                }
            }
        };
        write_runtime_controller_frame(stream, &response)
    }

    fn handle_admin(
        service: &mut DockerRuntimeControllerService,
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
        let response = match request {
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
        };
        write_runtime_controller_frame(stream, &response)
    }
}

#[cfg(not(unix))]
fn serve(configuration: ServeConfiguration) -> Result<(), Box<dyn Error>> {
    let ServeConfiguration {
        state_root,
        runtime_id,
        product,
        context,
        endpoint_kind,
        quota,
        socket,
        admin_socket,
    } = configuration;
    drop((
        state_root,
        runtime_id,
        product,
        context,
        endpoint_kind,
        quota,
        socket,
        admin_socket,
    ));
    Err("the runtime controller executable must run in its Linux container".into())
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
    stream.shutdown(Shutdown::Write)?;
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
}
