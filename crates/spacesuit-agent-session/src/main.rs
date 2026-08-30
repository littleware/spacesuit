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

            let metadata = std::fs::symlink_metadata(&self.path).map_err(|_| app_server_error())?;
            if metadata.file_type().is_symlink() || !metadata.file_type().is_socket() {
                return Err(SessionError::new(
                    SessionErrorCode::AppServer,
                    false,
                    "explicit app-server path is not a direct Unix socket",
                ));
            }
            let stream = std::os::unix::net::UnixStream::connect(&self.path)
                .map_err(|_| app_server_error())?;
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
