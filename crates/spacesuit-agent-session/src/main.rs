#![forbid(unsafe_code)]

use std::{io, path::PathBuf};

use clap::Parser;
use spacesuit_agent_session::{
    AgentSessionIdentity, AppServerPoll, AppServerPort, Identifier, OwnedFileStore, SessionEngine,
    SessionError, SessionErrorCode,
};

#[derive(Debug, Parser)]
#[command(name = "spacesuit-agent-session")]
#[command(about = "Restricted stdin/stdout bridge to one existing Spacesuit app-server")]
struct Arguments {
    #[arg(long)]
    project_id: String,
    #[arg(long)]
    environment_id: String,
    #[arg(long)]
    app_server_id: String,
    #[arg(long)]
    environment_generation: u64,
    #[arg(long)]
    app_server_socket: PathBuf,
    #[arg(long)]
    inbox_root: PathBuf,
    #[arg(long)]
    outbox_root: PathBuf,
}

fn main() {
    let arguments = match Arguments::try_parse() {
        Ok(arguments) => arguments,
        Err(_) => {
            eprintln!("SES_FRAME");
            std::process::exit(64);
        }
    };
    if let Err(error) = run(arguments) {
        // The forced-command process exposes only the stable code. It never
        // echoes protocol bodies, paths, identities, or diagnostic details.
        eprintln!("{}", error.code());
        std::process::exit(1);
    }
}

fn run(arguments: Arguments) -> Result<(), SessionError> {
    let identity = AgentSessionIdentity::new(
        Identifier::new(arguments.project_id)?,
        Identifier::new(arguments.environment_id)?,
        Identifier::new(arguments.app_server_id)?,
        arguments.environment_generation,
    )?;
    let files = OwnedFileStore::open(arguments.inbox_root, arguments.outbox_root)?;
    let port = PlatformAppServerPort::new(arguments.app_server_socket);
    let mut engine = SessionEngine::new(identity, fresh_connection_generation()?, port, files)?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    engine.serve(stdin.lock(), stdout.lock())
}

fn fresh_connection_generation() -> Result<u64, SessionError> {
    let mut bytes = [0_u8; 8];
    getrandom::getrandom(&mut bytes).map_err(|_| {
        SessionError::new(
            SessionErrorCode::Identity,
            false,
            "connection generation entropy is unavailable",
        )
    })?;
    let generation = u64::from_be_bytes(bytes);
    if generation == 0 {
        return fresh_connection_generation();
    }
    Ok(generation)
}

#[cfg(unix)]
struct PlatformAppServerPort {
    path: PathBuf,
    socket: Option<tungstenite::WebSocket<std::os::unix::net::UnixStream>>,
}

#[cfg(unix)]
impl PlatformAppServerPort {
    fn new(path: PathBuf) -> Self {
        Self { path, socket: None }
    }

    fn socket(
        &mut self,
    ) -> Result<&mut tungstenite::WebSocket<std::os::unix::net::UnixStream>, SessionError> {
        if self.socket.is_none() {
            use std::os::unix::fs::FileTypeExt as _;

            let path = std::fs::canonicalize(&self.path).map_err(|_| app_server_error())?;
            let metadata = std::fs::symlink_metadata(&path).map_err(|_| app_server_error())?;
            if metadata.file_type().is_symlink() || !metadata.file_type().is_socket() {
                return Err(SessionError::new(
                    SessionErrorCode::AppServer,
                    false,
                    "explicit app-server path does not resolve to a Unix socket",
                ));
            }
            let stream =
                std::os::unix::net::UnixStream::connect(&path).map_err(|_| app_server_error())?;
            let configuration = tungstenite::protocol::WebSocketConfig::default()
                .max_frame_size(Some(spacesuit_agent_session::APP_SERVER_FRAME_MAX))
                .max_message_size(Some(spacesuit_agent_session::APP_SERVER_FRAME_MAX));
            let (socket, _) = tungstenite::client::client_with_config(
                "ws://spacesuit-app-server/",
                stream,
                Some(configuration),
            )
            .map_err(|_| app_server_error())?;
            socket
                .get_ref()
                .set_nonblocking(true)
                .map_err(|_| app_server_error())?;
            self.socket = Some(socket);
        }
        self.socket.as_mut().ok_or_else(app_server_error)
    }
}

#[cfg(unix)]
impl AppServerPort for PlatformAppServerPort {
    fn send(&mut self, frame: &[u8]) -> Result<(), SessionError> {
        let text = String::from_utf8(frame.to_vec()).map_err(|_| {
            SessionError::new(
                SessionErrorCode::Frame,
                false,
                "app-server JSON frame is not UTF-8",
            )
        })?;
        self.socket()?
            .send(tungstenite::Message::Text(text.into()))
            .map_err(|_| app_server_error())
    }

    fn poll(&mut self) -> Result<AppServerPoll, SessionError> {
        loop {
            match self.socket()?.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    return Ok(AppServerPoll::Message(text.as_bytes().to_vec()));
                }
                Ok(tungstenite::Message::Close(_)) => return Ok(AppServerPoll::Closed),
                Ok(tungstenite::Message::Ping(payload)) => {
                    self.socket()?
                        .send(tungstenite::Message::Pong(payload))
                        .map_err(|_| app_server_error())?;
                }
                Ok(tungstenite::Message::Pong(_) | tungstenite::Message::Frame(_)) => {}
                Ok(tungstenite::Message::Binary(_)) => {
                    return Err(SessionError::new(
                        SessionErrorCode::AppServer,
                        false,
                        "app-server sent an unsupported binary frame",
                    ));
                }
                Err(tungstenite::Error::Io(error))
                    if error.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    return Ok(AppServerPoll::Idle);
                }
                Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                    return Ok(AppServerPoll::Closed);
                }
                Err(_) => return Err(app_server_error()),
            }
        }
    }
}

#[cfg(unix)]
fn app_server_error() -> SessionError {
    SessionError::new(
        SessionErrorCode::AppServer,
        true,
        "exact app-server transport is unavailable",
    )
}

#[cfg(not(unix))]
struct PlatformAppServerPort;

#[cfg(not(unix))]
impl PlatformAppServerPort {
    fn new(_path: PathBuf) -> Self {
        Self
    }
}

#[cfg(not(unix))]
impl AppServerPort for PlatformAppServerPort {
    fn send(&mut self, _frame: &[u8]) -> Result<(), SessionError> {
        Err(SessionError::new(
            SessionErrorCode::AppServer,
            false,
            "the agent-session binary requires the Linux project image",
        ))
    }

    fn poll(&mut self) -> Result<AppServerPoll, SessionError> {
        self.send(&[])?;
        unreachable!("unsupported platform always returns an error")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::{
        fs,
        os::unix::{fs::symlink, net::UnixListener},
        thread,
        time::{Duration, Instant},
    };

    use super::{AppServerPoll, AppServerPort, PlatformAppServerPort, SessionErrorCode};

    // TC-CON-ENVIRONMENT-002: connect to the configured endpoint, including
    // an official socket alias, and exchange actual WebSocket frames.
    #[test]
    fn configured_unix_socket_and_alias_exchange_frames_but_other_targets_fail() {
        struct Root(std::path::PathBuf);
        impl Drop for Root {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let mut nonce = [0_u8; 8];
        getrandom::getrandom(&mut nonce).unwrap();
        let path = std::env::temp_dir().join(format!("ss-{:x}", u64::from_ne_bytes(nonce)));
        fs::create_dir(&path).unwrap();
        let root = Root(path);

        for alias in [false, true] {
            let socket_path = root.0.join(if alias { "aliased" } else { "direct" });
            let listener = UnixListener::bind(&socket_path).unwrap();
            let endpoint = if alias {
                let link = root.0.join("link");
                symlink(&socket_path, &link).unwrap();
                link
            } else {
                socket_path
            };
            let server = thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut socket = tungstenite::accept(stream).unwrap();
                assert_eq!(socket.read().unwrap().into_text().unwrap(), r#"{"id":1}"#);
                socket
                    .send(tungstenite::Message::Text(
                        r#"{"id":1,"result":true}"#.into(),
                    ))
                    .unwrap();
            });
            let mut port = PlatformAppServerPort::new(endpoint);
            port.send(br#"{"id":1}"#).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                match port.poll().unwrap() {
                    AppServerPoll::Message(frame) => {
                        assert_eq!(frame, br#"{"id":1,"result":true}"#);
                        break;
                    }
                    AppServerPoll::Idle if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(1));
                    }
                    other => panic!("expected the server reply, got {other:?}"),
                }
            }
            server.join().unwrap();
        }

        fs::write(root.0.join("file"), b"not a socket").unwrap();
        symlink(root.0.join("file"), root.0.join("file-link")).unwrap();
        symlink(root.0.join("absent"), root.0.join("broken-link")).unwrap();
        for path in [
            root.0.clone(),
            root.0.join("file"),
            root.0.join("file-link"),
            root.0.join("broken-link"),
        ] {
            assert_eq!(
                PlatformAppServerPort::new(path)
                    .send(br#"{"id":1}"#)
                    .unwrap_err()
                    .code(),
                SessionErrorCode::AppServer
            );
        }
    }
}
