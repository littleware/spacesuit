use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::ChildStdin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use getrandom::getrandom;
use serde_json::Value;
use spacesuit_core::codex::{CodexError, CodexErrorCode};
use spacesuit_core::{codex::ArgumentPassthrough, configuration::Digest, process::NativeCommand};
use tungstenite::{
    Error as WebSocketError, Message, accept_hdr_with_config,
    client::client_with_config,
    error::ProtocolError,
    handshake::server::{ErrorResponse, Request, Response},
    http::StatusCode,
    protocol::WebSocketConfig,
};
use zeroize::Zeroize;

use crate::{AppServerProcess, DockerFoundationProvider, DockerProxyConnection, DockerResourceSet};

pub const REMOTE_AUTH_TOKEN_ENV: &str = "SPACESUIT_CODEX_REMOTE_TOKEN";
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

struct SecretToken(String);

impl Drop for SecretToken {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

pub struct RemoteTunnel {
    endpoint: String,
    token: Arc<SecretToken>,
    shutdown: Arc<AtomicBool>,
    failure: Arc<Mutex<Option<CodexError>>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RemoteClientExit {
    pub exit_code: Option<i32>,
}

impl RemoteTunnel {
    pub fn start(
        provider: DockerFoundationProvider,
        resources: DockerResourceSet,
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
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))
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
        let token = Arc::new(SecretToken(generate_token()?));
        let shutdown = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let worker_token = Arc::clone(&token);
        let worker_shutdown = Arc::clone(&shutdown);
        let worker_failure = Arc::clone(&failure);
        let worker = thread::Builder::new()
            .name("spacesuit-codex-remote".to_owned())
            .spawn(move || {
                if let Err(error) = accept_loop(
                    listener,
                    provider,
                    resources,
                    process,
                    &host_workspace,
                    worker_token,
                    &worker_shutdown,
                ) && let Ok(mut slot) = worker_failure.lock()
                {
                    *slot = Some(error);
                }
            })
            .map_err(|_| transport_error("Remote tunnel worker could not start"))?;
        Ok(Self {
            endpoint: format!("ws://{address}"),
            token,
            shutdown,
            failure,
            worker: Some(worker),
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

    pub fn run_native_client(
        &self,
        cache_root: &Path,
        native_client: &Path,
        expected_digest: &Digest,
        arguments: &ArgumentPassthrough,
    ) -> Result<RemoteClientExit, CodexError> {
        let cache_root = cache_root
            .canonicalize()
            .map_err(|_| integrity_error("native Codex cache root is unavailable"))?;
        let native_client = native_client
            .canonicalize()
            .map_err(|_| integrity_error("native Codex client is unavailable"))?;
        if !native_client.starts_with(cache_root)
            || !native_client.is_file()
            || super::provider::digest_file(&native_client).as_ref() != Ok(expected_digest)
        {
            return Err(integrity_error(
                "native Codex client no longer matches its verified cache identity",
            ));
        }
        self.check_health()?;
        let mut command = NativeCommand::new(native_client.as_os_str())
            .map_err(|_| transport_error("native Codex client command is invalid"))?
            .args([
                "--remote",
                self.endpoint(),
                "--remote-auth-token-env",
                REMOTE_AUTH_TOKEN_ENV,
                "--dangerously-bypass-approvals-and-sandbox",
                "-C",
                "/workspace",
            ])
            .args(arguments.arguments())
            .env(REMOTE_AUTH_TOKEN_ENV, self.auth_token());
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "USERPROFILE",
            "HOME",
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
        self.check_health()?;
        Ok(RemoteClientExit { exit_code })
    }
}

impl Drop for RemoteTunnel {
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
fn accept_loop(
    listener: TcpListener,
    mut provider: DockerFoundationProvider,
    resources: DockerResourceSet,
    process: AppServerProcess,
    host_workspace: &Path,
    token: Arc<SecretToken>,
    shutdown: &AtomicBool,
) -> Result<(), CodexError> {
    while !shutdown.load(Ordering::Acquire) {
        let stream = match listener.accept() {
            Ok((stream, peer)) if peer.ip().is_loopback() => stream,
            Ok(_) => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(_) => return Err(transport_error("Remote tunnel accept failed")),
        };
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .map_err(|_| transport_error("Remote handshake timeout could not be set"))?;
        let expected = Arc::clone(&token);
        let callback = move |request: &Request, response: Response| {
            let authorized = request
                .headers()
                .get("authorization")
                .and_then(|value| value.to_str().ok())
                .is_some_and(|value| {
                    let provided = value.strip_prefix("Bearer ").unwrap_or_default();
                    constant_time_equal(provided.as_bytes(), expected.0.as_bytes())
                });
            if authorized {
                Ok(response)
            } else {
                Err(unauthorized_response())
            }
        };
        let mut websocket = match accept_hdr_with_config(stream, callback, Some(websocket_config()))
        {
            Ok(websocket) => websocket,
            Err(_) if shutdown.load(Ordering::Acquire) => break,
            Err(_) => continue,
        };
        websocket
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(20)))
            .map_err(|_| transport_error("Remote transport timeout could not be set"))?;
        let connection = provider
            .open_app_server_proxy(&resources, &process)
            .map_err(|_| transport_error("in-container app-server proxy could not attach"))?;
        bridge(websocket, connection, host_workspace, shutdown)?;
    }
    Ok(())
}

fn bridge(
    mut websocket: tungstenite::WebSocket<TcpStream>,
    mut connection: DockerProxyConnection,
    host_workspace: &Path,
    shutdown: &AtomicBool,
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
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            match forward_server_frames(&mut websocket, &mut inner, host_workspace)? {
                ForwardState::Open => {}
                ForwardState::Closed => break,
            }
            match websocket.read() {
                Ok(Message::Text(value)) => {
                    require_bounded_frame(value.len())?;
                    let message = normalize_client_metadata(value.as_str())?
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
    host_workspace: &Path,
) -> Result<ForwardState, CodexError> {
    loop {
        match inner.read() {
            Ok(Message::Text(text)) => {
                require_bounded_frame(text.len())?;
                let message = normalize_server_metadata(text.as_str(), host_workspace)?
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

const PATH_METADATA_METHODS: &[&str] =
    &["thread/start", "thread/resume", "thread/fork", "turn/start"];

fn normalize_client_metadata(input: &str) -> Result<Option<String>, CodexError> {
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
    let Some(params) = message.get_mut("params").and_then(Value::as_object_mut) else {
        return Ok(None);
    };

    let cwd_needs_translation = params
        .get("cwd")
        .and_then(Value::as_str)
        .is_some_and(is_windows_absolute_path);
    let roots_need_translation = match params.get("runtimeWorkspaceRoots") {
        None | Some(Value::Null) => false,
        Some(Value::Array(roots)) => roots
            .iter()
            .any(|root| root.as_str().is_some_and(is_windows_absolute_path)),
        Some(_) => {
            return Err(incompatible_path_metadata());
        }
    };
    if !cwd_needs_translation && !roots_need_translation {
        return Ok(None);
    }
    if !PATH_METADATA_METHODS.contains(&method.as_str()) {
        return Err(incompatible_path_metadata());
    }

    if cwd_needs_translation {
        params.insert("cwd".to_owned(), Value::String("/workspace".to_owned()));
    }
    if roots_need_translation {
        let roots = params
            .get("runtimeWorkspaceRoots")
            .and_then(Value::as_array)
            .ok_or_else(incompatible_path_metadata)?;
        if roots.iter().any(|root| {
            root.as_str()
                .is_none_or(|root| !is_windows_absolute_path(root) && !is_workspace_path(root))
        }) {
            return Err(incompatible_path_metadata());
        }
        params.insert(
            "runtimeWorkspaceRoots".to_owned(),
            Value::Array(vec![Value::String("/workspace".to_owned())]),
        );
    }

    serde_json::to_string(&message)
        .map(Some)
        .map_err(|_| incompatible_path_metadata())
}

fn normalize_server_metadata(
    input: &str,
    host_workspace: &Path,
) -> Result<Option<String>, CodexError> {
    let host_workspace = host_workspace.to_string_lossy();
    if !is_windows_absolute_path(&host_workspace) {
        return Ok(None);
    }
    let Ok(mut message) = serde_json::from_str::<Value>(input) else {
        return Ok(None);
    };
    let mut changed = false;
    for envelope in ["result", "params"] {
        let Some(value) = message.get_mut(envelope).and_then(Value::as_object_mut) else {
            continue;
        };
        changed |= normalize_thread_response(value, &host_workspace)?;
    }
    if !changed {
        return Ok(None);
    }
    serde_json::to_string(&message)
        .map(Some)
        .map_err(|_| incompatible_path_metadata())
}

fn normalize_thread_response(
    value: &mut serde_json::Map<String, Value>,
    host_workspace: &str,
) -> Result<bool, CodexError> {
    let mut changed = normalize_workspace_path_field(value, "cwd", host_workspace)?;
    changed |= normalize_workspace_roots(value, host_workspace)?;
    if let Some(thread) = value.get_mut("thread").and_then(Value::as_object_mut) {
        changed |= normalize_workspace_path_field(thread, "cwd", host_workspace)?;
    }
    if let Some(threads) = value.get_mut("threads").and_then(Value::as_array_mut) {
        for thread in threads {
            if let Some(thread) = thread.as_object_mut() {
                changed |= normalize_workspace_path_field(thread, "cwd", host_workspace)?;
            }
        }
    }
    Ok(changed)
}

fn normalize_workspace_path_field(
    value: &mut serde_json::Map<String, Value>,
    field: &str,
    host_workspace: &str,
) -> Result<bool, CodexError> {
    let Some(path) = value.get_mut(field) else {
        return Ok(false);
    };
    let Some(path_value) = path.as_str() else {
        return Err(incompatible_path_metadata());
    };
    let Some(mapped) = map_workspace_path(path_value, host_workspace) else {
        return Ok(false);
    };
    *path = Value::String(mapped);
    Ok(true)
}

fn normalize_workspace_roots(
    value: &mut serde_json::Map<String, Value>,
    host_workspace: &str,
) -> Result<bool, CodexError> {
    let Some(roots) = value.get_mut("runtimeWorkspaceRoots") else {
        return Ok(false);
    };
    let Some(roots) = roots.as_array_mut() else {
        return Err(incompatible_path_metadata());
    };
    let mut changed = false;
    for root in roots {
        let Some(root_value) = root.as_str() else {
            return Err(incompatible_path_metadata());
        };
        if let Some(mapped) = map_workspace_path(root_value, host_workspace) {
            *root = Value::String(mapped);
            changed = true;
        }
    }
    Ok(changed)
}

fn map_workspace_path(value: &str, host_workspace: &str) -> Option<String> {
    let suffix = value.strip_prefix("/workspace")?;
    if !suffix.is_empty() && !suffix.starts_with('/') {
        return None;
    }
    let suffix = suffix.trim_start_matches('/');
    if suffix.is_empty() {
        return Some(host_workspace.to_owned());
    }
    Some(format!(
        "{}\\{}",
        host_workspace.trim_end_matches(['\\', '/']),
        suffix.replace('/', "\\")
    ))
}

fn is_windows_absolute_path(value: &str) -> bool {
    let bytes = value.as_bytes();
    (bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/'))
        || value.starts_with(r"\\")
}

fn is_workspace_path(value: &str) -> bool {
    value == "/workspace" || value.starts_with("/workspace/")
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
    stdin: ChildStdin,
    stdout: Receiver<Result<Vec<u8>, ()>>,
    buffered: Vec<u8>,
    offset: usize,
    nonblocking: bool,
}

impl ProxyStream {
    fn new(stdin: ChildStdin, stdout: Receiver<Result<Vec<u8>, ()>>) -> Self {
        Self {
            stdin,
            stdout,
            buffered: Vec::new(),
            offset: 0,
            nonblocking: false,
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

#[cfg(test)]
mod tests {
    use super::{
        constant_time_equal, generate_token, normalize_client_metadata, normalize_server_metadata,
        remote_client_disconnected,
    };
    use spacesuit_core::codex::CodexErrorCode;
    use std::{io, path::Path};
    use tungstenite::{Error as WebSocketError, error::ProtocolError};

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
    fn cross_platform_workspace_metadata_is_normalized_without_touching_input() {
        let input = r#"{"id":2,"method":"thread/start","params":{"cwd":"C:\\project","runtimeWorkspaceRoots":["C:\\project"],"developerInstructions":"keep C:\\literal unchanged"}}"#;
        let output = normalize_client_metadata(input).unwrap().unwrap();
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
    fn compatible_or_content_only_messages_remain_byte_opaque() {
        for input in [
            r#"{"id":2,"method":"thread/start","params":{"cwd":"/workspace","runtimeWorkspaceRoots":["/workspace"]}}"#,
            r#"{"id":3,"method":"turn/steer","params":{"input":[{"type":"text","text":"C:\\prompt"}]}}"#,
        ] {
            assert_eq!(normalize_client_metadata(input).unwrap(), None);
        }
    }

    #[test]
    fn unknown_cross_platform_path_surface_fails_closed() {
        let error = normalize_client_metadata(
            r#"{"id":9,"method":"future/start","params":{"runtimeWorkspaceRoots":["C:\\project"]}}"#,
        )
        .unwrap_err();
        assert_eq!(error.code, CodexErrorCode::Incompatible);
    }

    #[test]
    fn linux_thread_paths_are_virtualized_for_a_windows_client() {
        let input = r#"{"id":2,"result":{"cwd":"/workspace","runtimeWorkspaceRoots":["/workspace","/workspace/sub"],"thread":{"id":"thread-1","cwd":"/workspace/sub","preview":"leave /workspace in content"}}}"#;
        let output = normalize_server_metadata(input, Path::new(r"C:\project"))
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
    fn server_paths_remain_opaque_for_a_posix_client() {
        let input = r#"{"id":2,"result":{"cwd":"/workspace"}}"#;
        assert_eq!(
            normalize_server_metadata(input, Path::new("/host/project")).unwrap(),
            None
        );
    }
}
