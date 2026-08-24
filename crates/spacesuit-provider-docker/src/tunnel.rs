use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    path::Path,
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
use spacesuit_core::codex::{CodexError, CodexErrorCode};
use spacesuit_core::{codex::ArgumentPassthrough, configuration::Digest, process::NativeCommand};
use tungstenite::{
    Error as WebSocketError, Message, accept_hdr_with_config,
    client::client_with_config,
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
    ) -> Result<Self, CodexError> {
        if !process.running {
            return Err(transport_error(
                "the app-server is not ready for a Remote tunnel",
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
        bridge(websocket, connection, shutdown)?;
    }
    Ok(())
}

fn bridge(
    mut websocket: tungstenite::WebSocket<TcpStream>,
    mut connection: DockerProxyConnection,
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
            match forward_server_frames(&mut websocket, &mut inner)? {
                ForwardState::Open => {}
                ForwardState::Closed => break,
            }
            match websocket.read() {
                Ok(Message::Text(value)) => {
                    require_bounded_frame(value.len())?;
                    inner
                        .send(Message::Text(value))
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
                    websocket
                        .flush()
                        .map_err(|_| transport_error("Remote control frame failed"))?;
                }
                Err(WebSocketError::Io(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) => {}
                Err(WebSocketError::ConnectionClosed | WebSocketError::AlreadyClosed) => break,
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
) -> Result<ForwardState, CodexError> {
    loop {
        match inner.read() {
            Ok(Message::Text(text)) => {
                require_bounded_frame(text.len())?;
                websocket
                    .send(Message::Text(text))
                    .map_err(|_| transport_error("Remote WebSocket send failed"))?;
            }
            Ok(Message::Binary(value)) => {
                require_bounded_frame(value.len())?;
                websocket
                    .send(Message::Binary(value))
                    .map_err(|_| transport_error("Remote WebSocket send failed"))?;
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
    use super::{constant_time_equal, generate_token};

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
}
