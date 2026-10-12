use std::{fmt, net::SocketAddr, path::PathBuf};

use serde::{Deserialize, Serialize};
use spacesuit_core::{configuration::Digest, runtime_control::private_tls::ControlTlsIdentity};

#[cfg(any(unix, test))]
use spacesuit_core::runtime_control::{
    RuntimeControllerCapabilitySnapshot, RuntimeControllerControlFailure,
    RuntimeControllerControlResponse, RuntimeControllerReceipt, RuntimeControllerRemoteReceipt,
    RuntimeControllerRequest,
};

#[cfg(unix)]
use spacesuit_core::runtime_control::{
    RuntimeControllerControlRequest, RuntimeControllerRemoteRequest,
};

#[cfg(unix)]
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    os::unix::net::UnixStream,
    time::Duration,
};

#[cfg(unix)]
use spacesuit_core::runtime_control::{
    read_runtime_controller_frame, write_runtime_controller_frame,
};

pub const DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET: &str =
    "/run/spacesuit/runtime-controller/control.sock";

#[cfg(unix)]
const HEALTH_IO_TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(unix)]
const LIFECYCLE_IO_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeControllerClientErrorCode {
    Configuration,
    Unavailable,
    OutcomeUnknown,
    Protocol,
    Rejected,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeControllerClientError {
    pub code: RuntimeControllerClientErrorCode,
    pub retryable: bool,
    message: &'static str,
}

impl RuntimeControllerClientError {
    const fn new(
        code: RuntimeControllerClientErrorCode,
        retryable: bool,
        message: &'static str,
    ) -> Self {
        Self {
            code,
            retryable,
            message,
        }
    }

    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for RuntimeControllerClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl std::error::Error for RuntimeControllerClientError {}

/// Client for the provider-neutral Runtime Controller control endpoint shared
/// privately by Hub and Controller. It has no profile-registration authority.
#[derive(Clone, Eq, PartialEq)]
pub struct RuntimeControllerClient {
    endpoint: Endpoint,
}

#[derive(Clone, Eq, PartialEq)]
enum Endpoint {
    Socket(PathBuf),
    PrivateTls {
        address: SocketAddr,
        identity: ControlTlsIdentity,
        directory: PathBuf,
    },
}

impl fmt::Debug for RuntimeControllerClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.endpoint {
            Endpoint::Socket(_) => "RuntimeControllerClient(unix-socket)",
            Endpoint::PrivateTls { .. } => "RuntimeControllerClient(private-tls)",
        })
    }
}

impl Default for RuntimeControllerClient {
    fn default() -> Self {
        Self {
            endpoint: Endpoint::Socket(DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET.into()),
        }
    }
}

impl RuntimeControllerClient {
    pub fn new(socket: impl Into<PathBuf>) -> Result<Self, RuntimeControllerClientError> {
        let socket = socket.into();
        if !socket.is_absolute() || socket.as_os_str().len() > 4_096 {
            return Err(RuntimeControllerClientError::new(
                RuntimeControllerClientErrorCode::Configuration,
                false,
                "Runtime Controller socket path is invalid",
            ));
        }
        Ok(Self {
            endpoint: Endpoint::Socket(socket),
        })
    }

    pub fn private_tls(
        address: SocketAddr,
        installation: &Digest,
        directory: PathBuf,
    ) -> Result<Self, RuntimeControllerClientError> {
        if address.port() == 0 || !directory.is_absolute() || directory.as_os_str().len() > 4_096 {
            return Err(RuntimeControllerClientError::new(
                RuntimeControllerClientErrorCode::Configuration,
                false,
                "Runtime Controller TLS endpoint is invalid",
            ));
        }
        Ok(Self {
            endpoint: Endpoint::PrivateTls {
                address,
                identity: ControlTlsIdentity::new(installation),
                directory,
            },
        })
    }

    /// Confirms that the endpoint speaks this binary's exact provider-neutral
    /// control contract and returns its current bounded lifecycle authority.
    #[cfg(unix)]
    pub fn health(
        &self,
    ) -> Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerClientError> {
        validate_health_response(self.exchange(&RuntimeControllerControlRequest::Health)?)
    }

    /// Sends one closed lifecycle request and rejects crossed, stale, or
    /// operation-mismatched receipts before returning them to Hub.
    #[cfg(unix)]
    pub fn request(
        &self,
        request: RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, RuntimeControllerClientError> {
        request.validate().map_err(|_| invalid_contract())?;
        let response = self.exchange(&RuntimeControllerControlRequest::Runtime {
            request: Box::new(RuntimeControllerRemoteRequest::Retained(request.clone())),
        })?;
        validate_runtime_response(&request, response)
    }

    #[cfg(unix)]
    pub(crate) fn fresh_request(
        &self,
        request: RuntimeControllerRemoteRequest,
    ) -> Result<RuntimeControllerRemoteReceipt, RuntimeControllerClientError> {
        if matches!(request, RuntimeControllerRemoteRequest::Retained(_)) {
            return Err(invalid_contract());
        }
        request.validate().map_err(|_| invalid_contract())?;
        let response = self.exchange(&RuntimeControllerControlRequest::Runtime {
            request: Box::new(request.clone()),
        })?;
        match response {
            RuntimeControllerControlResponse::Runtime { receipt } => {
                receipt
                    .validate_for_request(&request)
                    .map_err(|_| outcome_unknown())?;
                Ok(*receipt)
            }
            RuntimeControllerControlResponse::Failed { .. }
            | RuntimeControllerControlResponse::Healthy { .. } => Err(outcome_unknown()),
        }
    }

    #[cfg(unix)]
    fn exchange(
        &self,
        request: &RuntimeControllerControlRequest,
    ) -> Result<RuntimeControllerControlResponse, RuntimeControllerClientError> {
        let timeout = Some(request_timeout(request));
        match &self.endpoint {
            Endpoint::Socket(socket) => {
                let stream = UnixStream::connect(socket).map_err(|_| unavailable())?;
                configure_io_timeout(&stream, request)?;
                exchange_frames(request, stream, |stream| stream.shutdown(Shutdown::Write))
            }
            Endpoint::PrivateTls {
                address,
                identity,
                directory,
            } => {
                use spacesuit_core::runtime_control::private_tls::{
                    ControlTlsMaterial, ControlTlsRole,
                };
                let material =
                    ControlTlsMaterial::load_projected(directory).map_err(|_| unavailable())?;
                let socket = TcpStream::connect_timeout(address, HEALTH_IO_TIMEOUT)
                    .map_err(|_| unavailable())?;
                // Authentication failure is known to precede lifecycle delivery.
                let stream = material
                    .connect(identity, ControlTlsRole::Hub, socket, HEALTH_IO_TIMEOUT)
                    .map_err(|_| unavailable())?;
                stream
                    .sock
                    .set_read_timeout(timeout)
                    .map_err(|_| unavailable())?;
                stream
                    .sock
                    .set_write_timeout(timeout)
                    .map_err(|_| unavailable())?;
                exchange_frames(request, stream, |stream| {
                    stream.conn.send_close_notify();
                    stream.flush()
                })
            }
        }
    }
}

#[cfg(unix)]
fn request_timeout(request: &RuntimeControllerControlRequest) -> Duration {
    match request {
        RuntimeControllerControlRequest::Health => HEALTH_IO_TIMEOUT,
        RuntimeControllerControlRequest::Runtime { .. } => LIFECYCLE_IO_TIMEOUT,
    }
}

#[cfg(unix)]
fn configure_io_timeout(
    stream: &UnixStream,
    request: &RuntimeControllerControlRequest,
) -> Result<(), RuntimeControllerClientError> {
    let timeout = Some(request_timeout(request));
    stream
        .set_read_timeout(timeout)
        .map_err(|_| unavailable())?;
    stream.set_write_timeout(timeout).map_err(|_| unavailable())
}

#[cfg(unix)]
fn exchange_frames<S: Read + Write>(
    request: &RuntimeControllerControlRequest,
    mut stream: S,
    finish_request: impl FnOnce(&mut S) -> io::Result<()>,
) -> Result<RuntimeControllerControlResponse, RuntimeControllerClientError> {
    let lifecycle = matches!(request, RuntimeControllerControlRequest::Runtime { .. });
    write_runtime_controller_frame(&mut stream, request)
        .and_then(|()| finish_request(&mut stream))
        .map_err(|_| {
            if lifecycle {
                outcome_unknown()
            } else {
                unavailable()
            }
        })?;
    read_runtime_controller_frame(stream).map_err(|_| {
        if lifecycle {
            outcome_unknown()
        } else {
            RuntimeControllerClientError::new(
                RuntimeControllerClientErrorCode::Protocol,
                true,
                "Runtime Controller returned an invalid response",
            )
        }
    })
}

#[cfg(any(unix, test))]
fn validate_health_response(
    response: RuntimeControllerControlResponse,
) -> Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerClientError> {
    match response {
        RuntimeControllerControlResponse::Healthy { capability } => {
            capability.validate().map_err(|_| invalid_contract())?;
            Ok(*capability)
        }
        RuntimeControllerControlResponse::Failed { failure } => Err(rejected(failure)),
        RuntimeControllerControlResponse::Runtime { .. } => Err(RuntimeControllerClientError::new(
            RuntimeControllerClientErrorCode::Protocol,
            false,
            "Runtime Controller health contract is incompatible",
        )),
    }
}

#[cfg(any(unix, test))]
fn validate_runtime_response(
    request: &RuntimeControllerRequest,
    response: RuntimeControllerControlResponse,
) -> Result<RuntimeControllerReceipt, RuntimeControllerClientError> {
    match response {
        RuntimeControllerControlResponse::Runtime { receipt } => {
            let RuntimeControllerRemoteReceipt::Retained(receipt) = *receipt else {
                return Err(outcome_unknown());
            };
            receipt
                .validate_for_request(request)
                .map_err(|_| outcome_unknown())?;
            Ok(receipt)
        }
        RuntimeControllerControlResponse::Failed { .. } => Err(outcome_unknown()),
        RuntimeControllerControlResponse::Healthy { .. } => Err(outcome_unknown()),
    }
}

#[cfg(any(unix, test))]
const fn invalid_contract() -> RuntimeControllerClientError {
    RuntimeControllerClientError::new(
        RuntimeControllerClientErrorCode::Protocol,
        false,
        "Runtime Controller response does not match its request",
    )
}

#[cfg(any(unix, test))]
const fn unavailable() -> RuntimeControllerClientError {
    RuntimeControllerClientError::new(
        RuntimeControllerClientErrorCode::Unavailable,
        true,
        "Runtime Controller is unavailable",
    )
}

#[cfg(any(unix, test))]
const fn outcome_unknown() -> RuntimeControllerClientError {
    RuntimeControllerClientError::new(
        RuntimeControllerClientErrorCode::OutcomeUnknown,
        true,
        "Runtime Controller lifecycle request outcome is unknown",
    )
}

#[cfg(any(unix, test))]
const fn rejected(failure: RuntimeControllerControlFailure) -> RuntimeControllerClientError {
    match failure {
        RuntimeControllerControlFailure::Invalid => RuntimeControllerClientError::new(
            RuntimeControllerClientErrorCode::Rejected,
            false,
            "Runtime Controller rejected the request",
        ),
        RuntimeControllerControlFailure::Unavailable => unavailable(),
    }
}

#[cfg(test)]
mod tests {
    use spacesuit_core::{
        configuration::Digest,
        host_control::Id,
        runtime_control::{
            RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerEnvironmentCapability,
            RuntimeControllerOperation, RuntimeControllerOutcome, RuntimeControllerQuota,
        },
    };

    use super::*;

    fn id(value: &str) -> Id {
        Id::new(value).unwrap()
    }

    fn request() -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::RestartEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            creation_idempotency_key: None,
            idempotency_key: id("restart-1"),
            retain_state: None,
        }
    }

    fn receipt() -> RuntimeControllerReceipt {
        RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: id("restart-1"),
            outcome: RuntimeControllerOutcome::Restarted,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            environment_generation: Some(2),
            app_server_process_generation: Some(2),
            running: Some(true),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(Digest::of_text("owned")),
            error_code: None,
            retryable: None,
        }
    }

    fn capability() -> RuntimeControllerCapabilitySnapshot {
        RuntimeControllerCapabilitySnapshot {
            unfinished_launch: None,
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: id("runtime-1"),
            projects: Vec::new(),
            installation_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 1,
            },
            environments: vec![RuntimeControllerEnvironmentCapability {
                runtime_id: id("runtime-1"),
                project_id: id("project-1"),
                environment_id: id("env-project-1"),
                profile_id: id("profile-project-1"),
                profile_generation: 1,
                environment_generation: 1,
                app_server_process_generation: 1,
                running: true,
                restart_supported: true,
                delete_supported: false,
            }],
        }
    }

    #[test]
    fn health_returns_only_a_valid_exact_capability_snapshot() {
        assert_eq!(
            validate_health_response(RuntimeControllerControlResponse::Healthy {
                capability: Box::new(capability()),
            })
            .unwrap(),
            capability()
        );

        let mut incompatible = capability();
        incompatible.contract_version = "9.0.0".to_owned();
        assert!(
            validate_health_response(RuntimeControllerControlResponse::Healthy {
                capability: Box::new(incompatible),
            })
            .is_err()
        );

        let mut crossed = capability();
        crossed.environments[0].runtime_id = id("other-runtime");
        assert!(
            validate_health_response(RuntimeControllerControlResponse::Healthy {
                capability: Box::new(crossed),
            })
            .is_err()
        );
        assert!(
            validate_health_response(RuntimeControllerControlResponse::Runtime {
                receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(receipt())),
            })
            .is_err()
        );
    }

    #[test]
    fn runtime_response_distinguishes_a_known_result_from_an_unknown_outcome() {
        let request = request();
        assert!(
            validate_runtime_response(
                &request,
                RuntimeControllerControlResponse::Runtime {
                    receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(receipt())),
                },
            )
            .is_ok()
        );

        let mut crossed = receipt();
        crossed.idempotency_key = id("other-request");
        let error = validate_runtime_response(
            &request,
            RuntimeControllerControlResponse::Runtime {
                receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(crossed)),
            },
        )
        .unwrap_err();
        assert_eq!(error.code, RuntimeControllerClientErrorCode::OutcomeUnknown);
        assert!(error.retryable);

        let error = validate_runtime_response(
            &request,
            RuntimeControllerControlResponse::Healthy {
                capability: Box::new(capability()),
            },
        )
        .unwrap_err();
        assert_eq!(error.code, RuntimeControllerClientErrorCode::OutcomeUnknown);
        assert!(error.retryable);

        let failed_invalid = validate_runtime_response(
            &request,
            RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Invalid,
            },
        )
        .unwrap_err();
        assert_eq!(
            failed_invalid.code,
            RuntimeControllerClientErrorCode::OutcomeUnknown
        );
        assert!(failed_invalid.retryable);

        let failed_unavailable = validate_runtime_response(
            &request,
            RuntimeControllerControlResponse::Failed {
                failure: RuntimeControllerControlFailure::Unavailable,
            },
        )
        .unwrap_err();
        assert_eq!(
            failed_unavailable.code,
            RuntimeControllerClientErrorCode::OutcomeUnknown
        );
        assert!(failed_unavailable.retryable);
    }

    #[test]
    fn transport_errors_preserve_the_lifecycle_delivery_boundary() {
        let not_sent = unavailable();
        assert_eq!(not_sent.code, RuntimeControllerClientErrorCode::Unavailable);
        assert!(not_sent.retryable);

        let may_have_been_sent = outcome_unknown();
        assert_eq!(
            may_have_been_sent.code,
            RuntimeControllerClientErrorCode::OutcomeUnknown
        );
        assert!(may_have_been_sent.retryable);
    }

    #[test]
    fn remote_control_client_rejects_relative_socket_paths() {
        assert!(RuntimeControllerClient::new("relative.sock").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn unix_client_exchanges_health_and_exact_runtime_receipt() {
        use std::{
            fs,
            os::unix::net::UnixListener,
            sync::atomic::{AtomicU64, Ordering},
            thread,
        };

        static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);
        let socket = std::env::temp_dir().join(format!(
            "ss-rc-client-{}-{}.sock",
            std::process::id(),
            NEXT_SOCKET.fetch_add(1, Ordering::Relaxed)
        ));
        let listener = UnixListener::bind(&socket).unwrap();
        let expected_request = request();
        let server_request = expected_request.clone();
        let server = thread::spawn(move || {
            let (mut health, _) = listener.accept().unwrap();
            let health_request: RuntimeControllerControlRequest =
                read_runtime_controller_frame(&mut health).unwrap();
            assert_eq!(health_request, RuntimeControllerControlRequest::Health);
            write_runtime_controller_frame(
                &mut health,
                &RuntimeControllerControlResponse::Healthy {
                    capability: Box::new(capability()),
                },
            )
            .unwrap();

            let (mut runtime, _) = listener.accept().unwrap();
            let runtime_request: RuntimeControllerControlRequest =
                read_runtime_controller_frame(&mut runtime).unwrap();
            assert_eq!(
                runtime_request,
                RuntimeControllerControlRequest::Runtime {
                    request: Box::new(RuntimeControllerRemoteRequest::Retained(server_request)),
                }
            );
            write_runtime_controller_frame(
                &mut runtime,
                &RuntimeControllerControlResponse::Runtime {
                    receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(receipt())),
                },
            )
            .unwrap();
        });

        let client = RuntimeControllerClient::new(&socket).unwrap();
        assert_eq!(client.health().unwrap(), capability());
        assert_eq!(client.request(expected_request).unwrap(), receipt());
        server.join().unwrap();
        fs::remove_file(socket).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unix_client_bounds_health_and_lifecycle_io_separately() {
        use std::os::unix::net::UnixStream;

        // Keep both endpoints connected while configuring their socket options.
        let (health, _health_peer) = UnixStream::pair().unwrap();
        configure_io_timeout(&health, &RuntimeControllerControlRequest::Health).unwrap();
        assert_eq!(health.read_timeout().unwrap(), Some(HEALTH_IO_TIMEOUT));
        assert_eq!(health.write_timeout().unwrap(), Some(HEALTH_IO_TIMEOUT));

        let (lifecycle, _lifecycle_peer) = UnixStream::pair().unwrap();
        configure_io_timeout(
            &lifecycle,
            &RuntimeControllerControlRequest::Runtime {
                request: Box::new(RuntimeControllerRemoteRequest::Retained(request())),
            },
        )
        .unwrap();
        assert_eq!(
            lifecycle.read_timeout().unwrap(),
            Some(LIFECYCLE_IO_TIMEOUT)
        );
        assert_eq!(
            lifecycle.write_timeout().unwrap(),
            Some(LIFECYCLE_IO_TIMEOUT)
        );
        assert!(LIFECYCLE_IO_TIMEOUT > HEALTH_IO_TIMEOUT);
    }

    #[cfg(unix)]
    #[test]
    fn unix_client_distinguishes_not_connected_from_delivered_without_a_response() {
        use std::{
            fs,
            os::unix::net::UnixListener,
            sync::atomic::{AtomicU64, Ordering},
            thread,
        };

        static NEXT_SOCKET: AtomicU64 = AtomicU64::new(1);
        let socket = std::env::temp_dir().join(format!(
            "ss-rc-outcome-{}-{}.sock",
            std::process::id(),
            NEXT_SOCKET.fetch_add(1, Ordering::Relaxed)
        ));
        let client = RuntimeControllerClient::new(&socket).unwrap();
        let error = client.request(request()).unwrap_err();
        assert_eq!(error.code, RuntimeControllerClientErrorCode::Unavailable);

        let listener = UnixListener::bind(&socket).unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let received: RuntimeControllerControlRequest =
                read_runtime_controller_frame(&mut stream).unwrap();
            assert!(matches!(
                received,
                RuntimeControllerControlRequest::Runtime { .. }
            ));
        });

        let error = client.request(request()).unwrap_err();
        assert_eq!(error.code, RuntimeControllerClientErrorCode::OutcomeUnknown);
        assert!(error.retryable);
        server.join().unwrap();
        fs::remove_file(socket).unwrap();
    }
}
