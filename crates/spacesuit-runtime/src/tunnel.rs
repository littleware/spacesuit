use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use getrandom::getrandom;
use serde_json::Value;
use spacesuit_core::codex::{
    CodexError, CodexErrorCode, RemoteSetup, RemoteSetupRequest, RemoteSetupStep, RemoteSetupUpdate,
};
use spacesuit_core::{codex::ArgumentPassthrough, process::NativeCommand};
use tungstenite::{
    Error as WebSocketError, Message, accept_hdr_with_config,
    client::client_with_config,
    error::ProtocolError,
    handshake::server::{ErrorResponse, Request, Response},
    http::StatusCode,
    protocol::WebSocketConfig,
};
use zeroize::Zeroize;

use spacesuit_core::{
    backend::{RuntimeConnection, RuntimeProvider, RuntimeResources, RuntimeTransportAccess},
    codex::AppServerProcess,
};
use spacesuit_provider_docker::DockerResourceSet;

pub const REMOTE_AUTH_TOKEN_ENV: &str = "SPACESUIT_CODEX_REMOTE_TOKEN";
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_CONCURRENT_REMOTE_CLIENTS: usize = 16;

/// Perform a bounded sequence on the already running authoritative app-server.
/// Responses can contain credentials: callers must only display explicitly selected fields.
pub fn app_server_requests<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    requests: &[(&str, Value)],
) -> Result<Vec<Value>, CodexError> {
    app_server_requests_bounded(provider, resources, process, requests, MAX_FRAME_BYTES)
}

pub(crate) fn app_server_requests_bounded<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    requests: &[(&str, Value)],
    maximum_frame_bytes: usize,
) -> Result<Vec<Value>, CodexError> {
    with_app_server_socket(
        provider,
        resources,
        process,
        maximum_frame_bytes,
        |socket| {
            requests
                .iter()
                .enumerate()
                .map(|(index, (method, params))| {
                    request_response(socket, index + 1, method, params)
                })
                .collect()
        },
    )
}

/// A bounded group of official administrative requests over one connection.
/// The caller consumes only selected metadata; no general protocol proxy or
/// model turn is introduced for Controller update observations.
pub fn app_server_session<P: RuntimeProvider + ?Sized, T>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    operation: impl FnOnce(
        &mut dyn FnMut(&str, &Value) -> Result<Value, CodexError>,
    ) -> Result<T, CodexError>,
) -> Result<T, CodexError> {
    with_app_server_socket(provider, resources, process, MAX_FRAME_BYTES, |socket| {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut id = 0;
        operation(&mut |method, params| {
            id += 1;
            request_response_until(socket, id, method, params, deadline)
        })
    })
}

/// Drive guided setup on one connection so login notifications cannot be lost
/// between requests. Only selected private updates are passed to the owner UI.
pub fn pair_remote<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    new_device: bool,
    mut display: impl FnMut(RemoteSetupUpdate) -> Result<(), CodexError>,
) -> Result<(), CodexError> {
    with_app_server_socket(provider, resources, process, MAX_FRAME_BYTES, |socket| {
        let (mut setup, first) = RemoteSetup::start(new_device, Instant::now());
        let outcome = drive_remote_setup(socket, &mut setup, first, &mut display);
        if outcome.is_err()
            && let Some(cancel) = setup.cancel()
        {
            // Do not wait for cancellation or retry a lost request. The login ID
            // came only from this connection's successful login/start response.
            let _ = socket.send(Message::Text(
                serde_json::json!({
                    "id":"spacesuit-remote-cancel", "method":cancel.method, "params":cancel.params,
                })
                .to_string()
                .into(),
            ));
        }
        outcome
    })
}

fn drive_remote_setup(
    socket: &mut tungstenite::WebSocket<ProxyStream>,
    setup: &mut RemoteSetup,
    first: RemoteSetupRequest,
    display: &mut impl FnMut(RemoteSetupUpdate) -> Result<(), CodexError>,
) -> Result<(), CodexError> {
    let mut step = RemoteSetupStep::Request(first);
    let mut request_id = 0_u32;
    let mut pending_id = None;
    loop {
        match step {
            RemoteSetupStep::Request(request) => {
                request_id = request_id
                    .checked_add(1)
                    .ok_or_else(|| transport_error("Remote setup request limit reached"))?;
                pending_id = Some(request_id);
                socket
                    .send(Message::Text(
                        serde_json::json!({
                            "id":request_id,"method":request.method,"params":request.params,
                        })
                        .to_string()
                        .into(),
                    ))
                    .map_err(|_| transport_error("Remote setup request could not be sent"))?;
            }
            RemoteSetupStep::Update(update) => display(update)?,
            RemoteSetupStep::Waiting => {}
        }
        if !setup.pending() {
            return Ok(());
        }
        setup.check_deadline(Instant::now())?;
        socket.get_mut().deadline = Some(setup.deadline());
        let frame = socket.read().map_err(|_| transport_error("Remote setup timed out or disconnected. Request setup again; your workspace and tasks are preserved"))?;
        step = RemoteSetupStep::Waiting;
        if let Message::Text(text) = frame {
            let value: Value = serde_json::from_str(&text)
                .map_err(|_| transport_error("Remote setup response is invalid"))?;
            if pending_id
                .is_some_and(|id| value.get("id").and_then(Value::as_u64) == Some(u64::from(id)))
                && value.get("method").is_none()
            {
                pending_id = None;
                step = setup.response(&value, Instant::now())?;
            } else if value.get("method").is_some() && value.get("id").is_none() {
                step = setup.notification(&value, Instant::now())?;
            }
        }
    }
}

fn with_app_server_socket<P: RuntimeProvider + ?Sized, T>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &AppServerProcess,
    maximum_frame_bytes: usize,
    operation: impl FnOnce(&mut tungstenite::WebSocket<ProxyStream>) -> Result<T, CodexError>,
) -> Result<T, CodexError> {
    let mut connection = provider
        .open_transport(resources, process, RuntimeTransportAccess::New)
        .map_err(|_| transport_error("the running app-server is unavailable"))?;
    let stdin = connection
        .take_stdin()
        .ok_or_else(|| transport_error("app-server proxy stdin is unavailable"))?;
    let stdout = connection
        .take_stdout()
        .ok_or_else(|| transport_error("app-server proxy stdout is unavailable"))?;
    let stderr = connection
        .take_stderr()
        .ok_or_else(|| transport_error("app-server proxy stderr is unavailable"))?;
    let (sender, receiver) = mpsc::sync_channel(8);
    let stdout_worker = thread::spawn(move || read_chunks(stdout, sender));
    let stderr_worker = thread::spawn(move || drain(stderr));
    let mut stream = ProxyStream::new(stdin, receiver);
    stream.deadline = Some(Instant::now() + Duration::from_secs(30));
    let outcome = (|| {
        let (mut socket, _) = client_with_config(
            "ws://spacesuit-app-server/",
            stream,
            Some(
                websocket_config()
                    .max_message_size(Some(maximum_frame_bytes))
                    .max_frame_size(Some(maximum_frame_bytes)),
            ),
        )
        .map_err(|_| transport_error("app-server WebSocket handshake failed"))?;
        request_response(
            &mut socket,
            0,
            "initialize",
            &serde_json::json!({
                "clientInfo":{"name":"spacesuit-remote", "version":env!("CARGO_PKG_VERSION")},
                "capabilities":{"experimentalApi":true}
            }),
        )?;
        socket
            .send(Message::Text(
                serde_json::json!({"method":"initialized"})
                    .to_string()
                    .into(),
            ))
            .map_err(|_| transport_error("app-server initialization failed"))?;
        operation(&mut socket)
    })();
    connection.terminate();
    let _ = stdout_worker.join();
    let _ = stderr_worker.join();
    outcome
}

fn request_response(
    socket: &mut tungstenite::WebSocket<ProxyStream>,
    id: usize,
    method: &str,
    params: &Value,
) -> Result<Value, CodexError> {
    request_response_until(
        socket,
        id,
        method,
        params,
        Instant::now() + Duration::from_secs(30),
    )
}

fn request_response_until(
    socket: &mut tungstenite::WebSocket<ProxyStream>,
    id: usize,
    method: &str,
    params: &Value,
    deadline: Instant,
) -> Result<Value, CodexError> {
    if Instant::now() >= deadline {
        return Err(transport_error("app-server request deadline elapsed"));
    }
    socket.get_mut().deadline = Some(deadline);
    socket
        .send(Message::Text(
            serde_json::json!({"id":id,"method":method,"params":params})
                .to_string()
                .into(),
        ))
        .map_err(|_| transport_error("app-server request failed"))?;
    loop {
        let frame = socket
            .read()
            .map_err(|_| transport_error("app-server response timed out or disconnected"))?;
        if let Message::Text(text) = frame {
            let response: Value = serde_json::from_str(&text)
                .map_err(|_| transport_error("app-server response is invalid"))?;
            if response.get("id") != Some(&serde_json::json!(id)) {
                continue;
            }
            if let Some(error) = response.get("error") {
                return Err(spacesuit_core::codex::remote_control_error(error));
            }
            return response
                .get("result")
                .cloned()
                .ok_or_else(|| transport_error("app-server result is missing"));
        }
    }
}

struct SecretToken(String);

enum ConnectionWorkerFailure {
    Local,
    Shared(CodexError),
}

type ConnectionWorker = JoinHandle<Result<(), ConnectionWorkerFailure>>;

impl Drop for SecretToken {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

pub struct RemoteTunnel<R: RuntimeResources = DockerResourceSet> {
    endpoint: String,
    token: Arc<SecretToken>,
    host_workspace: PathBuf,
    shutdown: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<CodexError>>>,
    native_attachment: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    provider: Arc<Mutex<Box<dyn RuntimeProvider<ResourceSet = R>>>>,
    resources: Arc<R>,
    process: Arc<Mutex<AppServerProcess>>,
}

pub use spacesuit_core::backend::RuntimeExit as RemoteClientExit;

impl<R: RuntimeResources> RemoteTunnel<R> {
    pub fn start(
        mut provider: impl RuntimeProvider<ResourceSet = R> + 'static,
        resources: R,
        process: AppServerProcess,
        host_workspace: PathBuf,
    ) -> Result<Self, CodexError> {
        if !process.running {
            return Err(transport_error(
                "the app-server is not ready for a Remote tunnel",
            ));
        }
        if !host_workspace.is_absolute() || !host_workspace.is_dir() {
            return Err(transport_error(
                "the native host workspace is unavailable for Remote path metadata",
            ));
        }
        provider
            .validate_transport(&resources, &process)
            .map_err(|_| transport_error("the app-server Remote target is not verified"))?;
        Self::bind(provider, resources, process, host_workspace, None)
    }

    /// Rebind an existing authenticated route. The provider authenticates the
    /// recorded boot again on each connection; this never opens an admission.
    pub fn resume(
        provider: impl RuntimeProvider<ResourceSet = R> + 'static,
        resources: R,
        process: AppServerProcess,
        host_workspace: PathBuf,
        endpoint: &str,
        token: &str,
    ) -> Result<Self, CodexError> {
        validate_remote_endpoint(endpoint)?;
        if !provider.retained_transport_matches(&resources, &process)
            || !host_workspace.is_absolute()
            || !host_workspace.is_dir()
            || token.len() < 32
            || token.len() > 256
            || !token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        {
            return Err(transport_error("the saved Remote route is invalid"));
        }
        Self::bind(
            provider,
            resources,
            process,
            host_workspace,
            Some((endpoint, token)),
        )
    }

    fn bind(
        provider: impl RuntimeProvider<ResourceSet = R> + 'static,
        resources: R,
        process: AppServerProcess,
        host_workspace: PathBuf,
        recorded: Option<(&str, &str)>,
    ) -> Result<Self, CodexError> {
        let bind_address = match recorded {
            Some((endpoint, _)) => endpoint
                .strip_prefix("ws://")
                .and_then(|address| address.parse::<std::net::SocketAddr>().ok())
                .ok_or_else(|| transport_error("the saved Remote address is invalid"))?,
            None => SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0).into(),
        };
        let listener = TcpListener::bind(bind_address)
            .map_err(|_| transport_error("host-loopback Remote bind failed"))?;
        listener
            .set_nonblocking(true)
            .map_err(|_| transport_error("host-loopback Remote bind could not be bounded"))?;
        let address = listener
            .local_addr()
            .map_err(|_| transport_error("host-loopback Remote address is unavailable"))?;
        if !address.ip().is_loopback() {
            return Err(transport_error(
                "Remote transport unexpectedly bound outside host loopback",
            ));
        }
        let token = Arc::new(SecretToken(match recorded {
            Some((_, token)) => token.to_owned(),
            None => generate_token()?,
        }));
        let shutdown = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let native_attachment = Arc::new(AtomicBool::new(false));
        let worker_attachment = Arc::clone(&native_attachment);
        let worker_token = Arc::clone(&token);
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_failure = Arc::clone(&failure);
        let worker_host_workspace = host_workspace.clone();
        let provider = Arc::new(Mutex::new(
            Box::new(provider) as Box<dyn RuntimeProvider<ResourceSet = R>>
        ));
        let resources = Arc::new(resources);
        let process = Arc::new(Mutex::new(process));
        let worker_provider = Arc::clone(&provider);
        let worker_resources = Arc::clone(&resources);
        let worker_process = Arc::clone(&process);
        let worker = thread::Builder::new()
            .name("spacesuit-codex-remote".to_owned())
            .spawn(move || {
                if let Err(error) = accept_loop(
                    listener,
                    worker_provider,
                    worker_resources,
                    worker_process,
                    worker_host_workspace,
                    worker_token,
                    worker_shutdown,
                    worker_attachment,
                ) && let Ok(mut slot) = worker_failure.lock()
                {
                    *slot = Some(error);
                }
            })
            .map_err(|_| transport_error("Remote tunnel worker could not start"))?;
        Ok(Self {
            endpoint: format!("ws://{address}"),
            token,
            host_workspace,
            shutdown,
            failure,
            native_attachment,
            worker: Some(worker),
            provider,
            resources,
            process,
        })
    }

    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    #[must_use]
    pub fn auth_token(&self) -> &str {
        &self.token.0
    }

    pub fn check_health(&self) -> Result<(), CodexError> {
        match self.failure.lock() {
            Ok(guard) => guard.clone().map_or(Ok(()), Err),
            Err(_) => Err(transport_error("Remote tunnel health is unavailable")),
        }
    }

    /// Keep the listener, client token, and admission owner while replacing
    /// the exact app-server used by subsequent authenticated connections.
    pub fn retarget(&self, successor: AppServerProcess) -> Result<(), CodexError> {
        self.check_health()?;
        let mut current = self
            .process
            .lock()
            .map_err(|_| transport_error("the Remote target is unavailable"))?;
        require_process_successor(&current, &successor)?;
        self.provider
            .lock()
            .map_err(|_| transport_error("the Remote provider is unavailable"))?
            .validate_transport(&self.resources, &successor)
            .map_err(|_| transport_error("the successor Remote target is not verified"))?;
        *current = successor;
        Ok(())
    }

    pub fn run_native_client(
        &self,
        native_client: &Path,
        arguments: &ArgumentPassthrough,
    ) -> Result<RemoteClientExit, CodexError> {
        self.check_health()?;
        self.native_attachment.store(false, Ordering::Release);
        let exit = run_native_remote_client(
            native_client,
            &self.host_workspace,
            self.endpoint(),
            self.auth_token(),
            arguments,
        )?;
        self.check_health()?;
        Ok(exit)
    }

    /// A correlated initialize and thread start/resume/fork succeeded on this route.
    #[must_use]
    pub fn native_attachment_observed(&self) -> bool {
        self.native_attachment.load(Ordering::Acquire)
    }
}

fn require_process_successor(
    current: &AppServerProcess,
    successor: &AppServerProcess,
) -> Result<(), CodexError> {
    if !successor.running
        || successor.process_generation <= current.process_generation
        || successor.primary_container_id != current.primary_container_id
        || successor.app_server_instance_id != current.app_server_instance_id
        || successor.runtime_digest != current.runtime_digest
    {
        return Err(transport_error(
            "the Remote target is not the same environment's later app-server process",
        ));
    }
    Ok(())
}

/// Run the official native Codex client against an already-owned host-loopback
/// tunnel. Persistent network-controlled launches keep that tunnel in the
/// per-project controller process; the bearer token never appears in argv.
pub fn run_native_remote_client(
    native_client: &Path,
    host_workspace: &Path,
    endpoint: &str,
    auth_token: &str,
    arguments: &ArgumentPassthrough,
) -> Result<RemoteClientExit, CodexError> {
    let native_client = native_client
        .canonicalize()
        .map_err(|_| integrity_error("native Codex client is unavailable"))?;
    if !native_client.is_file() {
        return Err(integrity_error("native Codex client is not a regular file"));
    }
    if !host_workspace.is_absolute() || !host_workspace.is_dir() {
        return Err(integrity_error(
            "native Codex client project directory is unavailable",
        ));
    }
    validate_remote_endpoint(endpoint)?;
    if auth_token.len() < 32
        || auth_token.len() > 256
        || !auth_token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(integrity_error("Remote bearer token is invalid"));
    }
    let mut command = NativeCommand::new(native_client.as_os_str())
        .map_err(|_| transport_error("native Codex client command is invalid"))?
        .args([
            "--remote",
            endpoint,
            "--remote-auth-token-env",
            REMOTE_AUTH_TOKEN_ENV,
            "-C",
            "/workspace",
        ])
        .args(arguments.arguments())
        .env(REMOTE_AUTH_TOKEN_ENV, auth_token)
        .current_dir(host_workspace);
    for name in [
        "PATH",
        "PATHEXT",
        "SystemRoot",
        "USERPROFILE",
        "HOME",
        "CODEX_HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "TERM",
        "COLORTERM",
        "WT_SESSION",
        "TEMP",
        "TMP",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    let exit_code = command
        .run_inherited()
        .map_err(|_| transport_error("native Codex Remote client failed to run"))?;
    Ok(RemoteClientExit { exit_code })
}

fn validate_remote_endpoint(endpoint: &str) -> Result<(), CodexError> {
    let address = endpoint
        .strip_prefix("ws://")
        .and_then(|value| value.parse::<std::net::SocketAddr>().ok())
        .filter(|address| address.ip().is_loopback() && address.port() != 0);
    if address.is_some() {
        Ok(())
    } else {
        Err(integrity_error(
            "Remote endpoint is not an exact host-loopback WebSocket address",
        ))
    }
}

impl<R: RuntimeResources> Drop for RemoteTunnel<R> {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(address) = self.endpoint.strip_prefix("ws://") {
            let _ = TcpStream::connect(address);
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[allow(clippy::result_large_err)] // Required by tungstenite's server callback signature.
#[allow(clippy::too_many_arguments)]
fn accept_loop<R: RuntimeResources>(
    listener: TcpListener,
    provider: Arc<Mutex<Box<dyn RuntimeProvider<ResourceSet = R>>>>,
    resources: Arc<R>,
    process: Arc<Mutex<AppServerProcess>>,
    host_workspace: PathBuf,
    token: Arc<SecretToken>,
    shutdown: Arc<AtomicBool>,
    native_attachment: Arc<AtomicBool>,
) -> Result<(), CodexError> {
    let host_workspace = Arc::new(host_workspace);
    serve_accepted_connections(listener, Arc::clone(&shutdown), move |stream| {
        let provider = Arc::clone(&provider);
        let resources = Arc::clone(&resources);
        let process = Arc::clone(&process);
        let token = Arc::clone(&token);
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_workspace = Arc::clone(&host_workspace);
        let worker_attachment = Arc::clone(&native_attachment);
        let worker = thread::Builder::new()
            .name("spacesuit-codex-remote-client".to_owned())
            .spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .map_err(|_| ConnectionWorkerFailure::Local)?;
                let callback = move |request: &Request, response: Response| {
                    let authorized = request
                        .headers()
                        .get("authorization")
                        .and_then(|value| value.to_str().ok())
                        .is_some_and(|value| {
                            let provided = value.strip_prefix("Bearer ").unwrap_or_default();
                            constant_time_equal(provided.as_bytes(), token.0.as_bytes())
                        });
                    if authorized {
                        Ok(response)
                    } else {
                        Err(unauthorized_response())
                    }
                };
                let mut websocket =
                    match accept_hdr_with_config(stream, callback, Some(websocket_config())) {
                        Ok(websocket) => websocket,
                        Err(_) => return Ok(()),
                    };
                websocket
                    .get_mut()
                    .set_read_timeout(Some(Duration::from_millis(20)))
                    .map_err(|_| ConnectionWorkerFailure::Local)?;
                let attached_process = process
                    .lock()
                    .map_err(|_| ConnectionWorkerFailure::Local)?
                    .clone();
                let connection = provider
                    .lock()
                    .map_err(|_| {
                        ConnectionWorkerFailure::Shared(transport_error(
                            "app-server proxy provider is unavailable",
                        ))
                    })?
                    .open_transport(
                        &resources,
                        &attached_process,
                        RuntimeTransportAccess::Retained,
                    )
                    .map_err(|_| ConnectionWorkerFailure::Local)?;
                bridge(
                    websocket,
                    connection,
                    &worker_workspace,
                    worker_attachment,
                    || {
                        worker_shutdown.load(Ordering::Acquire)
                            || process.lock().map_or(true, |current| {
                                current.process_generation != attached_process.process_generation
                            })
                    },
                )
                .map_err(|_| ConnectionWorkerFailure::Local)
            })
            .map_err(|_| transport_error("Remote tunnel client worker could not start"))?;
        Ok(Some(worker))
    })
}

fn serve_accepted_connections<F>(
    listener: TcpListener,
    shutdown: Arc<AtomicBool>,
    mut establish: F,
) -> Result<(), CodexError>
where
    F: FnMut(TcpStream) -> Result<Option<ConnectionWorker>, CodexError>,
{
    let mut workers = Vec::new();
    let outcome = loop {
        if let Err(error) = reap_finished_workers(&mut workers) {
            break Err(error);
        }
        if shutdown.load(Ordering::Acquire) {
            break Ok(());
        }
        let stream = match listener.accept() {
            Ok((stream, peer)) if peer.ip().is_loopback() => stream,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(_) => break Err(transport_error("Remote tunnel accept failed")),
        };
        if workers.len() >= MAX_CONCURRENT_REMOTE_CLIENTS {
            continue;
        }
        // Windows inherits the listener's nonblocking mode. Each connection
        // uses a bounded read timeout, while writes wait for client capacity.
        if stream.set_nonblocking(false).is_err() {
            continue;
        }
        match establish(stream) {
            Ok(Some(worker)) => workers.push(worker),
            Ok(None) => {}
            Err(error) => break Err(error),
        }
    };

    if outcome.is_err() {
        shutdown.store(true, Ordering::Release);
    }
    let cleanup = join_connection_workers(workers);
    outcome.and(cleanup)
}

fn reap_finished_workers(workers: &mut Vec<ConnectionWorker>) -> Result<(), CodexError> {
    let mut index = 0;
    while index < workers.len() {
        if workers[index].is_finished() {
            let worker = workers.swap_remove(index);
            join_connection_worker(worker)?;
        } else {
            index += 1;
        }
    }
    Ok(())
}

fn join_connection_workers(workers: Vec<ConnectionWorker>) -> Result<(), CodexError> {
    let mut failure = None;
    for worker in workers {
        if let Err(error) = join_connection_worker(worker)
            && failure.is_none()
        {
            failure = Some(error);
        }
    }
    failure.map_or(Ok(()), Err)
}

fn join_connection_worker(worker: ConnectionWorker) -> Result<(), CodexError> {
    match worker.join() {
        Ok(Ok(())) | Ok(Err(ConnectionWorkerFailure::Local)) | Err(_) => Ok(()),
        Ok(Err(ConnectionWorkerFailure::Shared(error))) => Err(error),
    }
}

fn bridge(
    mut websocket: tungstenite::WebSocket<TcpStream>,
    mut connection: Box<dyn RuntimeConnection>,
    host_workspace: &Path,
    native_attachment: Arc<AtomicBool>,
    should_close: impl Fn() -> bool,
) -> Result<(), CodexError> {
    let stdin = connection
        .take_stdin()
        .ok_or_else(|| transport_error("app-server proxy stdin is unavailable"))?;
    let stdout = connection
        .take_stdout()
        .ok_or_else(|| transport_error("app-server proxy stdout is unavailable"))?;
    let stderr = connection
        .take_stderr()
        .ok_or_else(|| transport_error("app-server proxy stderr is unavailable"))?;
    let (sender, receiver) = mpsc::sync_channel(8);
    let stdout_worker = thread::spawn(move || read_chunks(stdout, sender));
    let stderr_worker = thread::spawn(move || drain(stderr));
    let mut metadata_normalizer = PathMetadataNormalizer::new(host_workspace);
    metadata_normalizer.native_attachment = native_attachment;

    let proxy_stream = ProxyStream::new(stdin, receiver);
    let inner = client_with_config(
        "ws://spacesuit-app-server/",
        proxy_stream,
        Some(websocket_config()),
    )
    .map(|(websocket, _)| websocket)
    .map_err(|_| transport_error("app-server proxy WebSocket handshake failed"));

    let outcome = inner.and_then(|mut inner| {
        inner.get_mut().set_nonblocking();
        loop {
            if should_close() {
                let _ = websocket.close(None);
                break;
            }
            match forward_server_frames(&mut websocket, &mut inner, &mut metadata_normalizer)? {
                ForwardState::Open => {}
                ForwardState::Closed => break,
            }
            match websocket.read() {
                Ok(Message::Text(value)) => {
                    require_bounded_frame(value.len())?;
                    let message = metadata_normalizer
                        .normalize_client_metadata(value.as_str())?
                        .map_or(Message::Text(value), |value| Message::Text(value.into()));
                    inner
                        .send(message)
                        .map_err(|_| transport_error("app-server proxy send failed"))?;
                }
                Ok(Message::Binary(value)) => {
                    require_bounded_frame(value.len())?;
                    inner
                        .send(Message::Binary(value))
                        .map_err(|_| transport_error("app-server proxy send failed"))?;
                }
                Ok(Message::Close(frame)) => {
                    let _ = inner.close(frame);
                    break;
                }
                Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {
                    if let Err(error) = websocket.flush() {
                        if remote_client_disconnected(&error) {
                            break;
                        }
                        return Err(transport_error("Remote control frame failed"));
                    }
                }
                Err(WebSocketError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(error) if remote_client_disconnected(&error) => break,
                Err(_) => return Err(transport_error("Remote WebSocket stream failed")),
            }
            if connection
                .try_wait()
                .map_err(|_| transport_error("app-server proxy status failed"))?
                .is_some()
            {
                break;
            }
        }
        Ok(())
    });

    connection.terminate();
    let _ = stdout_worker.join();
    let _ = stderr_worker.join();
    outcome
}

enum ForwardState {
    Open,
    Closed,
}

fn forward_server_frames(
    websocket: &mut tungstenite::WebSocket<TcpStream>,
    inner: &mut tungstenite::WebSocket<ProxyStream>,
    metadata_normalizer: &mut PathMetadataNormalizer,
) -> Result<ForwardState, CodexError> {
    loop {
        match inner.read() {
            Ok(Message::Text(text)) => {
                require_bounded_frame(text.len())?;
                let message = metadata_normalizer
                    .normalize_server_metadata(text.as_str())?
                    .map_or(Message::Text(text), |text| Message::Text(text.into()));
                if let Err(error) = websocket.send(message) {
                    return if remote_client_disconnected(&error) {
                        Ok(ForwardState::Closed)
                    } else {
                        Err(transport_error("Remote WebSocket send failed"))
                    };
                }
            }
            Ok(Message::Binary(value)) => {
                require_bounded_frame(value.len())?;
                if let Err(error) = websocket.send(Message::Binary(value)) {
                    return if remote_client_disconnected(&error) {
                        Ok(ForwardState::Closed)
                    } else {
                        Err(transport_error("Remote WebSocket send failed"))
                    };
                }
            }
            Ok(Message::Close(frame)) => {
                let _ = websocket.close(frame);
                return Ok(ForwardState::Closed);
            }
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {
                inner
                    .flush()
                    .map_err(|_| transport_error("app-server control frame failed"))?;
            }
            Err(WebSocketError::Io(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(ForwardState::Open);
            }
            Err(WebSocketError::ConnectionClosed | WebSocketError::AlreadyClosed) => {
                return Ok(ForwardState::Closed);
            }
            Err(_) => return Err(transport_error("app-server proxy receive failed")),
        }
    }
}

fn require_bounded_frame(length: usize) -> Result<(), CodexError> {
    if length > MAX_FRAME_BYTES {
        return Err(transport_error("Remote client frame exceeded its bound"));
    }
    Ok(())
}

const MAX_PENDING_METADATA_REQUESTS: usize = 256;
const MAX_REQUEST_ID_BYTES: usize = 256;
const VIRTUAL_LINUX_ROOT_COMPONENT: &str = ".spacesuit-remote-linux-root";

type PathPattern = &'static [&'static str];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PathTranslationMode {
    Unknown,
    PassThrough,
    WindowsToLinux,
}

struct PathMetadataNormalizer {
    host_workspace: String,
    virtual_linux_root: String,
    windows_client: bool,
    mode: PathTranslationMode,
    pending_requests: HashMap<String, String>,
    native_attachment: Arc<AtomicBool>,
}

impl PathMetadataNormalizer {
    fn new(host_workspace: &Path) -> Self {
        let host_workspace = host_workspace
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_owned();
        let windows_client = is_windows_absolute_path(&host_workspace);
        let virtual_linux_root = if windows_client {
            format!("{host_workspace}\\{VIRTUAL_LINUX_ROOT_COMPONENT}")
        } else {
            String::new()
        };
        Self {
            host_workspace,
            virtual_linux_root,
            windows_client,
            mode: PathTranslationMode::Unknown,
            pending_requests: HashMap::new(),
            native_attachment: Arc::new(AtomicBool::new(false)),
        }
    }

    fn normalize_client_metadata(&mut self, input: &str) -> Result<Option<String>, CodexError> {
        let Ok(mut message) = serde_json::from_str::<Value>(input) else {
            return Ok(None);
        };
        let Some(method) = message
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return Ok(None);
        };
        let request_id = message.get("id").map(request_id_key).transpose()?;
        let patterns = client_request_path_patterns(&method);
        let mut changed = false;
        if let Some(params) = message.get_mut("params") {
            changed =
                translate_path_patterns(params, patterns, |path| self.translate_client_path(path))?;
            if patterns.is_empty()
                && contains_common_cross_platform_path(params, |path| {
                    self.client_path_requires_translation(path)
                })?
            {
                return Err(incompatible_path_metadata());
            }
        }
        let output = if changed {
            Some(serde_json::to_string(&message).map_err(|_| incompatible_path_metadata())?)
        } else {
            None
        };
        if let Some(request_id) = request_id {
            self.record_pending_request(request_id, method)?;
        }
        Ok(output)
    }

    fn normalize_server_metadata(&mut self, input: &str) -> Result<Option<String>, CodexError> {
        let Ok(mut message) = serde_json::from_str::<Value>(input) else {
            return Ok(None);
        };
        let mut attached = false;
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let (patterns, envelope) = if let Some(method) = method.as_deref() {
            (server_message_path_patterns(method), "params")
        } else {
            let Some(request_id) = message.get("id").map(request_id_key).transpose()? else {
                return Ok(None);
            };
            let Some(method) = self.pending_requests.remove(&request_id) else {
                return Ok(None);
            };
            if message.get("error").is_some() {
                return Ok(None);
            }
            if method == "initialize" {
                let result = message
                    .get("result")
                    .ok_or_else(incompatible_path_metadata)?;
                self.observe_initialize(result)?;
            }
            if self.mode != PathTranslationMode::Unknown
                && matches!(
                    method.as_str(),
                    "thread/start" | "thread/resume" | "thread/fork"
                )
                && message
                    .pointer("/result/thread/id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| !id.is_empty())
            {
                attached = true;
            }
            let patterns = server_response_path_patterns(&method);
            (patterns, "result")
        };

        let Some(value) = message.get_mut(envelope) else {
            return Ok(None);
        };
        let changed =
            translate_path_patterns(value, patterns, |path| self.translate_server_path(path))?;
        if patterns.is_empty()
            && contains_common_cross_platform_path(value, |path| {
                self.server_path_requires_translation(path)
            })?
        {
            return Err(incompatible_path_metadata());
        }
        if attached {
            self.native_attachment.store(true, Ordering::Release);
        }
        if !changed {
            return Ok(None);
        }
        serde_json::to_string(&message)
            .map(Some)
            .map_err(|_| incompatible_path_metadata())
    }

    fn observe_initialize(&mut self, result: &Value) -> Result<(), CodexError> {
        let result = result.as_object().ok_or_else(incompatible_path_metadata)?;
        let platform_family = result
            .get("platformFamily")
            .and_then(Value::as_str)
            .ok_or_else(incompatible_path_metadata)?;
        let platform_os = result
            .get("platformOs")
            .and_then(Value::as_str)
            .ok_or_else(incompatible_path_metadata)?;
        let observed = if !self.windows_client {
            PathTranslationMode::PassThrough
        } else {
            match (platform_family, platform_os) {
                ("unix", "linux") => PathTranslationMode::WindowsToLinux,
                ("windows", "windows") => PathTranslationMode::PassThrough,
                _ => return Err(incompatible_path_metadata()),
            }
        };
        if self.mode != PathTranslationMode::Unknown && self.mode != observed {
            return Err(incompatible_path_metadata());
        }
        self.mode = observed;
        Ok(())
    }

    fn record_pending_request(
        &mut self,
        request_id: String,
        method: String,
    ) -> Result<(), CodexError> {
        if self.pending_requests.len() >= MAX_PENDING_METADATA_REQUESTS
            || self.pending_requests.contains_key(&request_id)
        {
            return Err(incompatible_path_metadata());
        }
        self.pending_requests.insert(request_id, method);
        Ok(())
    }

    fn translate_client_path(&self, value: &str) -> Result<Option<String>, CodexError> {
        match self.mode {
            PathTranslationMode::PassThrough => Ok(None),
            PathTranslationMode::Unknown => {
                if self.windows_client && is_windows_absolute_path(value) {
                    Err(incompatible_path_metadata())
                } else {
                    Ok(None)
                }
            }
            PathTranslationMode::WindowsToLinux => {
                if let Some(suffix) = windows_path_suffix(value, &self.virtual_linux_root) {
                    return map_virtual_suffix_to_linux(&suffix).map(Some);
                }
                if let Some(suffix) = windows_path_suffix(value, &self.host_workspace) {
                    return map_workspace_suffix_to_linux(&suffix).map(Some);
                }
                if is_windows_absolute_path(value) {
                    return Err(incompatible_path_metadata());
                }
                if is_normalized_posix_absolute_path(value) {
                    return Ok(None);
                }
                Err(incompatible_path_metadata())
            }
        }
    }

    fn translate_server_path(&self, value: &str) -> Result<Option<String>, CodexError> {
        match self.mode {
            PathTranslationMode::PassThrough => Ok(None),
            PathTranslationMode::Unknown => {
                if self.windows_client && is_normalized_posix_absolute_path(value) {
                    Err(incompatible_path_metadata())
                } else {
                    Ok(None)
                }
            }
            PathTranslationMode::WindowsToLinux => {
                if is_windows_absolute_path(value) {
                    return Ok(None);
                }
                if !is_normalized_posix_absolute_path(value) {
                    return Err(incompatible_path_metadata());
                }
                if let Some(suffix) = value.strip_prefix("/workspace")
                    && (suffix.is_empty() || suffix.starts_with('/'))
                {
                    return Ok(Some(join_windows_path(&self.host_workspace, suffix)));
                }
                Ok(Some(join_windows_path(&self.virtual_linux_root, value)))
            }
        }
    }

    fn client_path_requires_translation(&self, value: &str) -> bool {
        self.windows_client
            && self.mode != PathTranslationMode::PassThrough
            && is_windows_absolute_path(value)
    }

    fn server_path_requires_translation(&self, value: &str) -> bool {
        self.mode == PathTranslationMode::WindowsToLinux && is_normalized_posix_absolute_path(value)
    }
}

fn request_id_key(value: &Value) -> Result<String, CodexError> {
    match value {
        Value::String(value) if value.len() <= MAX_REQUEST_ID_BYTES => Ok(format!("s:{value}")),
        Value::Number(value) => Ok(format!("n:{value}")),
        _ => Err(incompatible_path_metadata()),
    }
}

fn translate_path_patterns(
    value: &mut Value,
    patterns: &[PathPattern],
    translate: impl Fn(&str) -> Result<Option<String>, CodexError> + Copy,
) -> Result<bool, CodexError> {
    let mut changed = false;
    for pattern in patterns {
        changed |= translate_path_pattern(value, pattern, translate)?;
    }
    Ok(changed)
}

fn translate_path_pattern(
    value: &mut Value,
    pattern: &[&str],
    translate: impl Fn(&str) -> Result<Option<String>, CodexError> + Copy,
) -> Result<bool, CodexError> {
    if pattern.is_empty() {
        return match value {
            Value::Null => Ok(false),
            Value::String(path) => {
                let Some(mapped) = translate(path)? else {
                    return Ok(false);
                };
                *path = mapped;
                Ok(true)
            }
            _ => Err(incompatible_path_metadata()),
        };
    }
    if value.is_null() {
        return Ok(false);
    }
    let (segment, remaining) = pattern.split_first().expect("pattern is not empty");
    if *segment == "*" {
        let mut changed = false;
        match value {
            Value::Array(values) => {
                for value in values {
                    changed |= translate_path_pattern(value, remaining, translate)?;
                }
            }
            Value::Object(values) => {
                for value in values.values_mut() {
                    changed |= translate_path_pattern(value, remaining, translate)?;
                }
            }
            _ => return Err(incompatible_path_metadata()),
        }
        return Ok(changed);
    }
    let object = value
        .as_object_mut()
        .ok_or_else(incompatible_path_metadata)?;
    let Some(value) = object.get_mut(*segment) else {
        return Ok(false);
    };
    translate_path_pattern(value, remaining, translate)
}

fn contains_common_cross_platform_path(
    value: &Value,
    requires_translation: impl Fn(&str) -> bool,
) -> Result<bool, CodexError> {
    let Some(object) = value.as_object() else {
        return Ok(false);
    };
    if object
        .get("cwd")
        .and_then(Value::as_str)
        .is_some_and(&requires_translation)
    {
        return Ok(true);
    }
    let Some(roots) = object.get("runtimeWorkspaceRoots") else {
        return Ok(false);
    };
    let roots = roots.as_array().ok_or_else(incompatible_path_metadata)?;
    Ok(roots
        .iter()
        .filter_map(Value::as_str)
        .any(requires_translation))
}

fn client_request_path_patterns(method: &str) -> &'static [PathPattern] {
    match method {
        "thread/start" | "turn/start" => &[
            &["cwd"],
            &["environments", "*", "cwd"],
            &["environments", "*", "runtimeWorkspaceRoots", "*"],
            &["runtimeWorkspaceRoots", "*"],
            &["sandboxPolicy", "writableRoots", "*"],
        ],
        "thread/resume" | "thread/fork" => &[&["cwd"], &["runtimeWorkspaceRoots", "*"]],
        "thread/settings/update" | "command/exec" => {
            &[&["cwd"], &["sandboxPolicy", "writableRoots", "*"]]
        }
        "thread/list"
        | "permissionProfile/list"
        | "windowsSandbox/setupStart"
        | "process/spawn"
        | "config/read" => &[&["cwd"]],
        "skills/list"
        | "hooks/list"
        | "plugin/list"
        | "plugin/search"
        | "plugin/installed"
        | "externalAgentConfig/detect" => &[&["cwds", "*"]],
        "project/create" | "project/import" | "project/update" => &[&["roots", "*", "path"]],
        "skills/extraRoots/set" => &[&["extraRoots", "*"]],
        "plugin/read" | "plugin/install" => &[&["marketplacePath"]],
        "plugin/share/save" => &[&["pluginPath"]],
        "fs/readFile"
        | "fs/writeFile"
        | "fs/createDirectory"
        | "fs/getMetadata"
        | "fs/readDirectory"
        | "fs/remove"
        | "fs/watch"
        | "skills/config/write" => &[&["path"]],
        "fs/copy" => &[&["sourcePath"], &["destinationPath"]],
        _ => &[],
    }
}

#[allow(clippy::too_many_lines)]
fn server_response_path_patterns(method: &str) -> &'static [PathPattern] {
    match method {
        "initialize" => &[&["codexHome"]],
        "thread/start" | "thread/fork" => &[
            &["cwd"],
            &["runtimeWorkspaceRoots", "*"],
            &["sandbox", "writableRoots", "*"],
            &["thread", "cwd"],
            &["thread", "turns", "*", "items", "*", "savedPath"],
        ],
        "thread/resume" => &[
            &["cwd"],
            &["initialTurnsPage", "data", "*", "items", "*", "savedPath"],
            &["runtimeWorkspaceRoots", "*"],
            &["sandbox", "writableRoots", "*"],
            &["thread", "cwd"],
            &["thread", "turns", "*", "items", "*", "savedPath"],
        ],
        "thread/metadata/update"
        | "thread/unarchive"
        | "thread/rollback"
        | "thread/revert"
        | "thread/read" => &[
            &["thread", "cwd"],
            &["thread", "turns", "*", "items", "*", "savedPath"],
        ],
        "thread/list" => &[
            &["data", "*", "cwd"],
            &["data", "*", "turns", "*", "items", "*", "savedPath"],
        ],
        "thread/search" => &[
            &["data", "*", "thread", "cwd"],
            &[
                "data",
                "*",
                "thread",
                "turns",
                "*",
                "items",
                "*",
                "savedPath",
            ],
        ],
        "thread/turns/list" => &[&["data", "*", "items", "*", "savedPath"]],
        "thread/items/list" | "thread/timeline/list" => &[&["data", "*", "item", "savedPath"]],
        "thread/queue/start" | "turn/start" | "review/start" => {
            &[&["turn", "items", "*", "savedPath"]]
        }
        "skills/list" => &[
            &["data", "*", "cwd"],
            &["data", "*", "skills", "*", "path"],
            &["data", "*", "skills", "*", "interface", "iconSmall"],
            &["data", "*", "skills", "*", "interface", "iconLarge"],
        ],
        "hooks/list" => &[&["data", "*", "hooks", "*", "sourcePath"]],
        "project/list" => &[&["data", "*", "roots", "*", "path"]],
        "project/read" | "project/create" | "project/import" | "project/update" => {
            &[&["project", "roots", "*", "path"]]
        }
        "marketplace/add" | "marketplace/remove" => &[&["installedRoot"]],
        "marketplace/upgrade" => &[&["upgradedRoots", "*"]],
        "plugin/list" | "plugin/installed" => &[
            &["marketplaceLoadErrors", "*", "marketplacePath"],
            &["marketplaces", "*", "path"],
            &["marketplaces", "*", "plugins", "*", "source", "path"],
            &[
                "marketplaces",
                "*",
                "plugins",
                "*",
                "interface",
                "composerIcon",
            ],
            &["marketplaces", "*", "plugins", "*", "interface", "logo"],
            &["marketplaces", "*", "plugins", "*", "interface", "logoDark"],
            &[
                "marketplaces",
                "*",
                "plugins",
                "*",
                "interface",
                "screenshots",
                "*",
            ],
        ],
        "plugin/search" => &[
            &["data", "*", "marketplacePath"],
            &["data", "*", "plugin", "source", "path"],
            &["data", "*", "plugin", "interface", "composerIcon"],
            &["data", "*", "plugin", "interface", "logo"],
            &["data", "*", "plugin", "interface", "logoDark"],
            &["data", "*", "plugin", "interface", "screenshots", "*"],
        ],
        "plugin/read" => &[
            &["plugin", "marketplacePath"],
            &["plugin", "skills", "*", "path"],
            &["plugin", "skills", "*", "interface", "iconSmall"],
            &["plugin", "skills", "*", "interface", "iconLarge"],
            &["plugin", "summary", "source", "path"],
            &["plugin", "summary", "interface", "composerIcon"],
            &["plugin", "summary", "interface", "logo"],
            &["plugin", "summary", "interface", "logoDark"],
            &["plugin", "summary", "interface", "screenshots", "*"],
        ],
        "plugin/share/list" => &[
            &["data", "*", "localPluginPath"],
            &["data", "*", "plugin", "source", "path"],
            &["data", "*", "plugin", "interface", "composerIcon"],
            &["data", "*", "plugin", "interface", "logo"],
            &["data", "*", "plugin", "interface", "logoDark"],
            &["data", "*", "plugin", "interface", "screenshots", "*"],
        ],
        "plugin/share/checkout" => &[&["marketplacePath"], &["pluginPath"]],
        "fs/watch" => &[&["path"]],
        "config/read" => &[
            &["layers", "*", "name", "dotCodexFolder"],
            &["layers", "*", "name", "file"],
            &["origins", "*", "name", "dotCodexFolder"],
            &["origins", "*", "name", "file"],
        ],
        "config/value/write" | "config/batchWrite" => &[
            &["filePath"],
            &[
                "overriddenMetadata",
                "overridingLayer",
                "name",
                "dotCodexFolder",
            ],
            &["overriddenMetadata", "overridingLayer", "name", "file"],
        ],
        _ => &[],
    }
}

fn server_message_path_patterns(method: &str) -> &'static [PathPattern] {
    match method {
        "thread/started" => &[
            &["thread", "cwd"],
            &["thread", "turns", "*", "items", "*", "savedPath"],
        ],
        "thread/settings/updated" => &[
            &["threadSettings", "cwd"],
            &["threadSettings", "sandboxPolicy", "writableRoots", "*"],
        ],
        "turn/started" | "turn/completed" => &[&["turn", "items", "*", "savedPath"]],
        "hook/started" | "hook/completed" => &[&["run", "sourcePath"]],
        "item/started" | "item/completed" => &[&["item", "savedPath"]],
        "item/autoApprovalReview/started" | "item/autoApprovalReview/completed" => {
            &[&["action", "cwd"], &["action", "files", "*"]]
        }
        "fs/changed" => &[&["changedPaths", "*"]],
        "item/commandExecution/requestApproval" | "item/permissions/requestApproval" => &[&["cwd"]],
        _ => &[],
    }
}

fn windows_path_suffix(value: &str, prefix: &str) -> Option<String> {
    let value = normalize_windows_path(value);
    let prefix = normalize_windows_path(prefix);
    if value.eq_ignore_ascii_case(&prefix) {
        return Some(String::new());
    }
    let prefix_length = prefix.len();
    if value.len() <= prefix_length
        || !value[..prefix_length].eq_ignore_ascii_case(&prefix)
        || value.as_bytes().get(prefix_length) != Some(&b'\\')
    {
        return None;
    }
    Some(value[prefix_length + 1..].to_owned())
}

fn normalize_windows_path(value: &str) -> String {
    let value = value.replace('/', "\\");
    if value.len() >= 8 && value[..8].eq_ignore_ascii_case(r"\\?\UNC\") {
        return format!(r"\\{}", &value[8..]);
    }
    if value.len() >= 4
        && (value[..4].eq_ignore_ascii_case(r"\\?\") || value[..4].eq_ignore_ascii_case(r"\??\"))
    {
        return value[4..].to_owned();
    }
    value
}

fn map_virtual_suffix_to_linux(suffix: &str) -> Result<String, CodexError> {
    if suffix.is_empty() {
        return Ok("/".to_owned());
    }
    validate_windows_suffix(suffix)?;
    Ok(format!("/{}", suffix.replace('\\', "/")))
}

fn map_workspace_suffix_to_linux(suffix: &str) -> Result<String, CodexError> {
    if suffix.is_empty() {
        return Ok("/workspace".to_owned());
    }
    validate_windows_suffix(suffix)?;
    Ok(format!("/workspace/{}", suffix.replace('\\', "/")))
}

fn validate_windows_suffix(suffix: &str) -> Result<(), CodexError> {
    if suffix.split('\\').any(|segment| {
        segment.is_empty() || matches!(segment, "." | "..") || segment.chars().any(char::is_control)
    }) {
        return Err(incompatible_path_metadata());
    }
    Ok(())
}

fn join_windows_path(prefix: &str, posix_suffix: &str) -> String {
    let suffix = posix_suffix.trim_start_matches('/');
    if suffix.is_empty() {
        return prefix.to_owned();
    }
    format!("{prefix}\\{}", suffix.replace('/', "\\"))
}

fn is_normalized_posix_absolute_path(value: &str) -> bool {
    if value == "/" {
        return true;
    }
    value.starts_with('/')
        && !value.contains('\\')
        && value[1..].split('/').all(|segment| {
            !segment.is_empty()
                && !matches!(segment, "." | "..")
                && !segment.chars().any(char::is_control)
        })
}

fn is_windows_absolute_path(value: &str) -> bool {
    let value = normalize_windows_path(value);
    let bytes = value.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/'))
        || value.starts_with(r"\\")
}

fn incompatible_path_metadata() -> CodexError {
    CodexError::new(
        CodexErrorCode::Incompatible,
        false,
        "Remote client path metadata cannot be mapped to the selected environment workspace",
    )
}

fn read_chunks(mut input: impl Read, sender: SyncSender<Result<Vec<u8>, ()>>) {
    loop {
        let mut chunk = vec![0_u8; 8192];
        match input.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                chunk.truncate(count);
                if sender.send(Ok(chunk)).is_err() {
                    break;
                }
            }
        }
    }
}

struct ProxyStream {
    stdin: Box<dyn Write + Send>,
    stdout: Receiver<Result<Vec<u8>, ()>>,
    buffered: Vec<u8>,
    offset: usize,
    nonblocking: bool,
    deadline: Option<Instant>,
}

impl ProxyStream {
    fn new(stdin: Box<dyn Write + Send>, stdout: Receiver<Result<Vec<u8>, ()>>) -> Self {
        Self {
            stdin,
            stdout,
            buffered: Vec::new(),
            offset: 0,
            nonblocking: false,
            deadline: None,
        }
    }

    fn set_nonblocking(&mut self) {
        self.nonblocking = true;
    }

    fn receive_chunk(&mut self) -> io::Result<bool> {
        let received = if self.nonblocking {
            match self.stdout.try_recv() {
                Ok(value) => Some(value),
                Err(TryRecvError::Empty) => {
                    return Err(io::Error::from(io::ErrorKind::WouldBlock));
                }
                Err(TryRecvError::Disconnected) => None,
            }
        } else if let Some(deadline) = self.deadline {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))?;
            match self.stdout.recv_timeout(remaining) {
                Ok(value) => Some(value),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    return Err(io::Error::from(io::ErrorKind::TimedOut));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => None,
            }
        } else {
            self.stdout.recv().ok()
        };
        match received {
            Some(Ok(chunk)) => {
                self.buffered = chunk;
                self.offset = 0;
                Ok(true)
            }
            Some(Err(())) => Err(io::Error::other("app-server proxy read failed")),
            None => Ok(false),
        }
    }
}

impl Read for ProxyStream {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }
        if self.offset == self.buffered.len() && !self.receive_chunk()? {
            return Ok(0);
        }
        let available = &self.buffered[self.offset..];
        let count = available.len().min(output.len());
        output[..count].copy_from_slice(&available[..count]);
        self.offset += count;
        if self.offset == self.buffered.len() {
            self.buffered.clear();
            self.offset = 0;
        }
        Ok(count)
    }
}

impl Write for ProxyStream {
    fn write(&mut self, input: &[u8]) -> io::Result<usize> {
        self.stdin.write(input)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stdin.flush()
    }
}

fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES))
}

fn remote_client_disconnected(error: &WebSocketError) -> bool {
    match error {
        WebSocketError::ConnectionClosed | WebSocketError::AlreadyClosed => true,
        WebSocketError::Protocol(ProtocolError::ResetWithoutClosingHandshake) => true,
        WebSocketError::Io(error) => matches!(
            error.kind(),
            io::ErrorKind::ConnectionAborted
                | io::ErrorKind::ConnectionReset
                | io::ErrorKind::BrokenPipe
                | io::ErrorKind::UnexpectedEof
        ),
        _ => false,
    }
}

fn drain(mut input: impl Read) {
    let mut buffer = [0_u8; 8192];
    while input.read(&mut buffer).is_ok_and(|count| count != 0) {}
}

fn generate_token() -> Result<String, CodexError> {
    let mut bytes = [0_u8; 32];
    getrandom(&mut bytes).map_err(|_| transport_error("Remote authentication token failed"))?;
    let mut value = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut value, "{byte:02x}")
            .map_err(|_| transport_error("Remote authentication token failed"))?;
    }
    Ok(value)
}

fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

fn unauthorized_response() -> ErrorResponse {
    tungstenite::http::Response::builder()
        .status(StatusCode::UNAUTHORIZED)
        .body(Some("unauthorized".to_owned()))
        .expect("static unauthorized response is valid")
}

fn transport_error(message: &'static str) -> CodexError {
    CodexError::new(CodexErrorCode::TransportLost, true, message)
}

fn integrity_error(message: &'static str) -> CodexError {
    CodexError::new(CodexErrorCode::IntegrityFailed, false, message)
}

/// Register the selected workspace through the existing Remote bootstrap
/// connection. The app-server owns the project; no local catalog is retained.
pub fn register_remote_project<P: spacesuit_core::backend::RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    process: &crate::AppServerProcess,
    label: &str,
) -> Result<(), spacesuit_core::host_control::HostControlError> {
    let failure = |error: CodexError| spacesuit_core::host_control::HostControlError {
        message: error.message().to_owned(),
        ..spacesuit_core::host_control::HostControlError::backend_failure(error.retryable)
    };
    with_app_server_socket(provider, resources, process, MAX_FRAME_BYTES, |socket| {
        let mut id = 0;
        Ok(spacesuit_core::codex::ensure_workspace_project(
            resources.environment_id(),
            label,
            |method, params| {
                id += 1;
                request_response(socket, id, method, &params).map_err(&failure)
            },
        ))
    })
    .map_err(failure)?
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_attachment_requires_correlated_initialization_and_successful_thread_operation() {
        use super::*;
        for operation in ["thread/start", "thread/resume", "thread/fork"] {
            let mut metadata = PathMetadataNormalizer::new(Path::new("/workspace"));
            let observed = Arc::clone(&metadata.native_attachment);
            let request =
                serde_json::json!({"id": 2, "method": operation, "params": {}}).to_string();
            let success = r#"{"id":2,"result":{"thread":{"id":"thread-a"}}}"#;
            metadata.normalize_client_metadata(&request).unwrap();
            metadata.normalize_server_metadata(success).unwrap();
            assert!(!observed.load(Ordering::Acquire));
            metadata
                .normalize_client_metadata(r#"{"id":1,"method":"initialize","params":{}}"#)
                .unwrap();
            metadata
                .normalize_server_metadata(
                    r#"{"id":1,"result":{"platformFamily":"unix","platformOs":"linux"}}"#,
                )
                .unwrap();
            metadata.normalize_server_metadata(success).unwrap();
            assert!(!observed.load(Ordering::Acquire), "uncorrelated response");
            metadata.normalize_client_metadata(&request).unwrap();
            metadata
                .normalize_server_metadata(r#"{"id":2,"error":{"code":-1}}"#)
                .unwrap();
            assert!(!observed.load(Ordering::Acquire), "failed operation");
            metadata.normalize_client_metadata(&request).unwrap();
            metadata
                .normalize_server_metadata(r#"{"id":2,"result":{}}"#)
                .unwrap();
            assert!(!observed.load(Ordering::Acquire), "missing thread");
            metadata.normalize_client_metadata(&request).unwrap();
            metadata.normalize_server_metadata(success).unwrap();
            assert!(observed.load(Ordering::Acquire));
        }
    }

    use super::{
        ConnectionWorkerFailure, PathMetadataNormalizer, constant_time_equal, generate_token,
        remote_client_disconnected, serve_accepted_connections,
    };
    use spacesuit_core::codex::CodexErrorCode;
    use std::{
        io::{self, Read, Write},
        net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicUsize, Ordering},
        },
        thread,
        time::Duration,
    };
    use tungstenite::{Error as WebSocketError, error::ProtocolError};

    // TC-ACC-HOST-CONTROL-001: refreshing authentication cannot retarget an
    // existing native listener to a crossed environment, runtime, or generation.
    #[test]
    fn remote_retarget_requires_the_same_owned_process_successor() {
        use spacesuit_core::{configuration::Digest, host_control::Id};
        let current = super::AppServerProcess {
            primary_container_id: Id::new("container-1").unwrap(),
            app_server_instance_id: Id::new("app-server-environment-1").unwrap(),
            process_generation: 3,
            socket_path: "/tmp/app-server-3.sock".to_owned(),
            pid: Some(100),
            running: true,
            runtime_digest: Digest::of_text("runtime"),
        };
        let next = super::AppServerProcess {
            process_generation: 4,
            socket_path: "/tmp/app-server-4.sock".to_owned(),
            pid: Some(200),
            ..current.clone()
        };
        assert!(super::require_process_successor(&current, &next).is_ok());
        for invalid in [
            current.clone(),
            super::AppServerProcess {
                process_generation: 2,
                ..next.clone()
            },
            super::AppServerProcess {
                running: false,
                ..next.clone()
            },
            super::AppServerProcess {
                primary_container_id: Id::new("container-2").unwrap(),
                ..next.clone()
            },
            super::AppServerProcess {
                app_server_instance_id: Id::new("app-server-environment-2").unwrap(),
                ..next.clone()
            },
            super::AppServerProcess {
                runtime_digest: Digest::of_text("different-runtime"),
                ..next.clone()
            },
        ] {
            assert!(super::require_process_successor(&current, &invalid).is_err());
        }
    }

    fn windows_linux_normalizer() -> PathMetadataNormalizer {
        let mut normalizer = PathMetadataNormalizer::new(Path::new(r"C:\project"));
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex-cli","version":"0.150.0"}}}"#,
                )
                .unwrap(),
            None
        );
        let output = normalizer
            .normalize_server_metadata(
                r#"{"id":1,"result":{"userAgent":"codex_cli_rs/0.150.0","platformFamily":"unix","platformOs":"linux","codexHome":"/home/developer/.codex"}}"#,
            )
            .unwrap()
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(
            value["result"]["codexHome"],
            r"C:\project\.spacesuit-remote-linux-root\home\developer\.codex"
        );
        normalizer
    }

    #[test]
    fn authentication_tokens_are_high_entropy_and_not_reused() {
        let first = generate_token().unwrap();
        let second = generate_token().unwrap();
        assert_eq!(first.len(), 64);
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, second);
        assert!(constant_time_equal(first.as_bytes(), first.as_bytes()));
        assert!(!constant_time_equal(first.as_bytes(), second.as_bytes()));
    }

    #[test]
    fn abrupt_remote_client_disconnects_remain_connection_local() {
        for error in [
            WebSocketError::ConnectionClosed,
            WebSocketError::AlreadyClosed,
            WebSocketError::Protocol(ProtocolError::ResetWithoutClosingHandshake),
            WebSocketError::Io(io::Error::from(io::ErrorKind::ConnectionAborted)),
            WebSocketError::Io(io::Error::from(io::ErrorKind::ConnectionReset)),
            WebSocketError::Io(io::Error::from(io::ErrorKind::BrokenPipe)),
            WebSocketError::Io(io::Error::from(io::ErrorKind::UnexpectedEof)),
        ] {
            assert!(remote_client_disconnected(&error));
        }
        assert!(!remote_client_disconnected(&WebSocketError::Io(
            io::Error::from(io::ErrorKind::PermissionDenied),
        )));
    }

    #[test]
    fn second_remote_connection_attaches_while_the_first_remains_active() {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(0));
        let server_shutdown = Arc::clone(&shutdown);
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_active = Arc::clone(&active);
        let server = thread::spawn(move || {
            serve_accepted_connections(listener, server_shutdown, move |mut stream| {
                let shutdown = Arc::clone(&worker_shutdown);
                let active = Arc::clone(&worker_active);
                let worker = thread::spawn(move || {
                    active.fetch_add(1, Ordering::AcqRel);
                    stream
                        .write_all(b"ready")
                        .map_err(|_| ConnectionWorkerFailure::Local)?;
                    while !shutdown.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(5));
                    }
                    active.fetch_sub(1, Ordering::AcqRel);
                    Ok(())
                });
                Ok(Some(worker))
            })
        });

        let mut first = TcpStream::connect(address).unwrap();
        first
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut first_ready = [0_u8; 5];
        first.read_exact(&mut first_ready).unwrap();
        assert_eq!(&first_ready, b"ready");

        let mut second = TcpStream::connect(address).unwrap();
        second
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut second_ready = [0_u8; 5];
        let second_result = second.read_exact(&mut second_ready);
        let active_while_both_connected = active.load(Ordering::Acquire);

        shutdown.store(true, Ordering::Release);
        let server_result = server.join().unwrap();

        assert!(second_result.is_ok());
        assert_eq!(&second_ready, b"ready");
        assert_eq!(active_while_both_connected, 2);
        server_result.unwrap();
        assert_eq!(active.load(Ordering::Acquire), 0);
    }

    // FR-CODEX-005-TRANSPORT: a slow reader must not lose a bounded response
    // because an accepted Windows socket inherited nonblocking writes.
    #[test]
    fn remote_response_waits_for_client_capacity() {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let worker_shutdown = Arc::clone(&shutdown);
        let server = thread::spawn(move || {
            serve_accepted_connections(listener, shutdown, move |mut stream| {
                let shutdown = Arc::clone(&worker_shutdown);
                Ok(Some(thread::spawn(move || {
                    stream
                        .set_write_timeout(Some(Duration::from_secs(10)))
                        .unwrap();
                    let result = stream.write_all(&vec![b'x'; super::MAX_FRAME_BYTES]);
                    shutdown.store(true, Ordering::Release);
                    result.map_err(|_| ConnectionWorkerFailure::Local)
                })))
            })
        });
        let mut client = TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        thread::sleep(Duration::from_millis(100));
        let mut response = vec![0; super::MAX_FRAME_BYTES];
        let received = client.read_exact(&mut response);
        server.join().unwrap().unwrap();
        received.unwrap();
        assert!(response.iter().all(|byte| *byte == b'x'));
    }

    #[test]
    fn one_remote_connection_failure_does_not_stop_later_clients() {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let ordinal = Arc::new(AtomicUsize::new(0));
        let server_shutdown = Arc::clone(&shutdown);
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_ordinal = Arc::clone(&ordinal);
        let server = thread::spawn(move || {
            serve_accepted_connections(listener, server_shutdown, move |mut stream| {
                let connection = worker_ordinal.fetch_add(1, Ordering::AcqRel);
                let shutdown = Arc::clone(&worker_shutdown);
                let worker = thread::spawn(move || {
                    if connection == 0 {
                        stream
                            .write_all(b"failed")
                            .map_err(|_| ConnectionWorkerFailure::Local)?;
                        return Err(ConnectionWorkerFailure::Local);
                    }
                    stream
                        .write_all(b"ready")
                        .map_err(|_| ConnectionWorkerFailure::Local)?;
                    while !shutdown.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Ok(())
                });
                Ok(Some(worker))
            })
        });

        let mut first = TcpStream::connect(address).unwrap();
        first
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut failed = [0_u8; 6];
        first.read_exact(&mut failed).unwrap();
        assert_eq!(&failed, b"failed");
        thread::sleep(Duration::from_millis(50));

        let mut second = TcpStream::connect(address).unwrap();
        second
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut ready = [0_u8; 5];
        let second_result = second.read_exact(&mut ready);

        shutdown.store(true, Ordering::Release);
        let server_result = server.join().unwrap();

        assert!(second_result.is_ok());
        assert_eq!(&ready, b"ready");
        assert_eq!(ordinal.load(Ordering::Acquire), 2);
        server_result.unwrap();
    }

    #[test]
    fn cross_platform_workspace_metadata_is_normalized_without_touching_input() {
        let mut normalizer = windows_linux_normalizer();
        let input = r#"{"id":2,"method":"thread/start","params":{"cwd":"C:\\project","runtimeWorkspaceRoots":["C:\\project"],"developerInstructions":"keep C:\\literal unchanged"}}"#;
        let output = normalizer
            .normalize_client_metadata(input)
            .unwrap()
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["params"]["cwd"], "/workspace");
        assert_eq!(
            value["params"]["runtimeWorkspaceRoots"],
            serde_json::json!(["/workspace"])
        );
        assert_eq!(
            value["params"]["developerInstructions"],
            r"keep C:\literal unchanged"
        );
    }

    #[test]
    fn extended_windows_paths_from_upstream_canonicalization_map_to_workspace() {
        let mut normalizer = windows_linux_normalizer();
        let output = normalizer
            .normalize_client_metadata(
                r#"{"id":"hooks","method":"hooks/list","params":{"cwds":["\\\\?\\C:\\project"]}}"#,
            )
            .unwrap()
            .unwrap();
        let output: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(output["params"]["cwds"], serde_json::json!(["/workspace"]));
    }

    #[test]
    fn compatible_or_content_only_messages_remain_byte_opaque() {
        let mut normalizer = windows_linux_normalizer();
        for input in [
            r#"{"id":2,"method":"thread/start","params":{"cwd":"/workspace","runtimeWorkspaceRoots":["/workspace"]}}"#,
            r#"{"id":3,"method":"turn/steer","params":{"input":[{"type":"text","text":"C:\\prompt"}]}}"#,
        ] {
            assert_eq!(normalizer.normalize_client_metadata(input).unwrap(), None);
        }
    }

    #[test]
    fn unknown_cross_platform_path_surface_fails_closed() {
        let mut normalizer = windows_linux_normalizer();
        let error = normalizer
            .normalize_client_metadata(
                r#"{"id":9,"method":"future/start","params":{"runtimeWorkspaceRoots":["C:\\project"]}}"#,
            )
            .unwrap_err();
        assert_eq!(error.code, CodexErrorCode::Incompatible);
    }

    #[test]
    fn linux_thread_paths_are_virtualized_for_a_windows_client() {
        let mut normalizer = windows_linux_normalizer();
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":2,"method":"thread/start","params":{"cwd":"/workspace"}}"#
                )
                .unwrap(),
            None
        );
        let input = r#"{"id":2,"result":{"cwd":"/workspace","runtimeWorkspaceRoots":["/workspace","/workspace/sub"],"thread":{"id":"thread-1","cwd":"/workspace/sub","preview":"leave /workspace in content"}}}"#;
        let output = normalizer
            .normalize_server_metadata(input)
            .unwrap()
            .unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["result"]["cwd"], r"C:\project");
        assert_eq!(
            value["result"]["runtimeWorkspaceRoots"],
            serde_json::json!([r"C:\project", r"C:\project\sub"])
        );
        assert_eq!(value["result"]["thread"]["cwd"], r"C:\project\sub");
        assert_eq!(
            value["result"]["thread"]["preview"],
            "leave /workspace in content"
        );
    }

    #[test]
    fn skills_paths_are_method_selected_and_round_trip_without_touching_content() {
        let mut normalizer = windows_linux_normalizer();
        let request = normalizer
            .normalize_client_metadata(
                r#"{"id":"skills","method":"skills/list","params":{"cwds":["C:\\project"]}}"#,
            )
            .unwrap()
            .unwrap();
        let request: serde_json::Value = serde_json::from_str(&request).unwrap();
        assert_eq!(request["params"]["cwds"], serde_json::json!(["/workspace"]));

        let response = normalizer
            .normalize_server_metadata(
                r#"{"id":"skills","result":{"data":[{"cwd":"/workspace","skills":[{"name":"sample","description":"leave /home/developer/.codex and C:\\prompt unchanged","path":"/home/developer/.codex/skills/sample/SKILL.md","interface":{"iconSmall":"/home/developer/.codex/skills/sample/icon.png","iconLarge":null}}],"errors":[]}]}}"#,
            )
            .unwrap()
            .unwrap();
        let response: serde_json::Value = serde_json::from_str(&response).unwrap();
        let skill = &response["result"]["data"][0]["skills"][0];
        assert_eq!(response["result"]["data"][0]["cwd"], r"C:\project");
        assert_eq!(
            skill["path"],
            r"C:\project\.spacesuit-remote-linux-root\home\developer\.codex\skills\sample\SKILL.md"
        );
        assert_eq!(
            skill["interface"]["iconSmall"],
            r"C:\project\.spacesuit-remote-linux-root\home\developer\.codex\skills\sample\icon.png"
        );
        assert_eq!(
            skill["description"],
            r"leave /home/developer/.codex and C:\prompt unchanged"
        );

        let write = normalizer
            .normalize_client_metadata(
                r#"{"id":3,"method":"skills/config/write","params":{"path":"C:\\project\\.spacesuit-remote-linux-root\\home\\developer\\.codex\\skills\\sample\\SKILL.md","enabled":false}}"#,
            )
            .unwrap()
            .unwrap();
        let write: serde_json::Value = serde_json::from_str(&write).unwrap();
        assert_eq!(
            write["params"]["path"],
            "/home/developer/.codex/skills/sample/SKILL.md"
        );
    }

    #[test]
    fn response_correlation_prevents_shape_based_rewriting() {
        let mut normalizer = windows_linux_normalizer();
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":7,"method":"model/list","params":{"includeHidden":false}}"#
                )
                .unwrap(),
            None
        );
        let response = r#"{"id":7,"result":{"data":[{"skills":[{"path":"/home/developer/.codex/skills/sample/SKILL.md"}]}]}}"#;
        assert_eq!(
            normalizer.normalize_server_metadata(response).unwrap(),
            None
        );
    }

    #[test]
    fn config_paths_are_translated_without_rewriting_config_values_or_keys() {
        let mut normalizer = windows_linux_normalizer();
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":"config","method":"config/read","params":{"cwd":"/workspace","includeLayers":true}}"#
                )
                .unwrap(),
            None
        );
        let response = normalizer
            .normalize_server_metadata(
                r#"{"id":"config","result":{"config":{"developer_instructions":"leave /home/developer/.codex unchanged","projects":{"/workspace":{"trust_level":"trusted"}}},"layers":[{"name":{"type":"sessionFlags"},"version":"1","config":{}},{"name":{"type":"user","file":"/home/developer/.codex/config.toml"},"version":"2","config":{}}],"origins":{"approval_policy":{"name":{"type":"project","dotCodexFolder":"/workspace/.codex"},"version":"3"}}}}"#,
            )
            .unwrap()
            .unwrap();
        let response: serde_json::Value = serde_json::from_str(&response).unwrap();
        assert_eq!(
            response["result"]["layers"][1]["name"]["file"],
            r"C:\project\.spacesuit-remote-linux-root\home\developer\.codex\config.toml"
        );
        assert_eq!(
            response["result"]["origins"]["approval_policy"]["name"]["dotCodexFolder"],
            r"C:\project\.codex"
        );
        assert_eq!(
            response["result"]["config"]["developer_instructions"],
            "leave /home/developer/.codex unchanged"
        );
        assert_eq!(
            response["result"]["config"]["projects"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            vec!["/workspace"]
        );
    }

    #[test]
    fn pending_command_approval_translates_cwd_without_changing_the_decision() {
        let mut normalizer = windows_linux_normalizer();
        let approval = serde_json::json!({
            "id": "approval-1",
            "method": "item/commandExecution/requestApproval",
            "params": {
                "threadId": "thread-1",
                "turnId": "turn-1",
                "itemId": "item-1",
                "command": "echo /workspace",
                "cwd": "/workspace",
                "reason": "Inspect /workspace without rewriting this text",
                "availableDecisions": ["accept", "decline"]
            }
        });
        let output = normalizer
            .normalize_server_metadata(&approval.to_string())
            .unwrap()
            .unwrap();
        let output: serde_json::Value = serde_json::from_str(&output).unwrap();
        let mut expected = approval;
        expected["params"]["cwd"] = serde_json::json!(r"C:\project");
        assert_eq!(output, expected);
        let decision = r#"{"id":"approval-1","result":{"decision":"decline"}}"#;
        assert_eq!(
            normalizer.normalize_client_metadata(decision).unwrap(),
            None
        );
    }

    #[test]
    fn unknown_correlated_path_surface_fails_closed() {
        let mut normalizer = windows_linux_normalizer();
        assert_eq!(
            normalizer
                .normalize_client_metadata(r#"{"id":8,"method":"future/list","params":{}}"#)
                .unwrap(),
            None
        );
        let error = normalizer
            .normalize_server_metadata(r#"{"id":8,"result":{"cwd":"/workspace"}}"#)
            .unwrap_err();
        assert_eq!(error.code, CodexErrorCode::Incompatible);
    }

    #[test]
    fn cross_platform_paths_require_the_initialize_handshake() {
        let mut normalizer = PathMetadataNormalizer::new(Path::new(r"C:\project"));
        let error = normalizer
            .normalize_client_metadata(
                r#"{"id":2,"method":"thread/start","params":{"cwd":"C:\\project"}}"#,
            )
            .unwrap_err();
        assert_eq!(error.code, CodexErrorCode::Incompatible);
    }

    #[test]
    fn server_paths_remain_opaque_for_a_posix_client() {
        let mut normalizer = PathMetadataNormalizer::new(Path::new("/host/project"));
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex-cli","version":"0.150.0"}}}"#,
                )
                .unwrap(),
            None
        );
        assert_eq!(
            normalizer
                .normalize_server_metadata(
                    r#"{"id":1,"result":{"userAgent":"codex_cli_rs/0.150.0","platformFamily":"unix","platformOs":"linux","codexHome":"/home/developer/.codex"}}"#,
                )
                .unwrap(),
            None
        );
        assert_eq!(
            normalizer
                .normalize_client_metadata(
                    r#"{"id":2,"method":"thread/start","params":{"cwd":"/workspace"}}"#
                )
                .unwrap(),
            None
        );
        assert_eq!(
            normalizer
                .normalize_server_metadata(r#"{"id":2,"result":{"cwd":"/workspace"}}"#)
                .unwrap(),
            None
        );
    }
}
