use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{ChildStdin, ChildStdout},
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use jiff::Timestamp;
use serde_json::{Value, json};
use spacesuit_core::configuration::{Digest, StatuslineConfiguration};
use spacesuit_provider_docker::{
    AppServerProcess, DockerFoundationProvider, DockerProxyConnection, DockerResourceSet,
};
use tungstenite::{
    Error as WebSocketError, Message, client::client_with_config, protocol::WebSocketConfig,
};

use crate::{
    AcceptedDriverCompatibility, ApprovalDecision, BoundedText, CollectedResultFile,
    DriverAttachmentInput, DriverCommand, DriverCommandEnvelope, DriverControlState, DriverEvent,
    DriverEventEnvelope, DriverPreflightErrorCode, DriverPreflightRejection, DriverQuestionAnswer,
    DriverServerRequestState, DriverTerminalErrorCode, DriverTerminalOutcome, DriverThreadBinding,
    InteractiveQuestion, MediaClass, OpaqueRef, OutboundAttachment, QuestionResponseMode,
    RadioError, RadioErrorCode, RadioId, RadioTimestamp, RequestUserInputCapability,
    ResultArtifactSource, TurnTarget, result::ResultStaging,
};

const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const ENVIRONMENT_ATTACHMENT_ROOT: &str = "/run/spacesuit/radio/inbox/";
const ENVIRONMENT_RESULT_ROOT: &str = "/run/spacesuit/radio/outbox/";
const MAX_STATUSLINE_ITEMS: usize = 32;
const MAX_STATUS_VALUE_CHARACTERS: usize = 128;

/// Bounded, non-secret status information read from the running app-server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverStatusHandshake {
    statusline_items: Option<Vec<String>>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    approval_policy: Option<String>,
    sandbox_mode: Option<String>,
    codex_release: String,
}

impl DriverStatusHandshake {
    fn from_config_read(result: &Value, codex_release: String) -> Result<Self, RadioError> {
        let config = result
            .get("config")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverIncompatible,
                    false,
                    "app-server config handshake is malformed",
                )
            })?;
        let statusline_items = match config.get("tui") {
            None | Some(Value::Null) => None,
            Some(Value::Object(tui)) => match tui.get("status_line") {
                None | Some(Value::Null) => None,
                Some(Value::Array(items)) => Some(parse_statusline_items(items)?),
                Some(_) => {
                    return Err(driver_error(
                        RadioErrorCode::DriverIncompatible,
                        false,
                        "app-server statusline handshake is malformed",
                    ));
                }
            },
            Some(_) => {
                return Err(driver_error(
                    RadioErrorCode::DriverIncompatible,
                    false,
                    "app-server TUI configuration is malformed",
                ));
            }
        };
        Ok(Self {
            statusline_items,
            model: optional_status_text(config.get("model"))?,
            reasoning_effort: optional_status_text(config.get("model_reasoning_effort"))?,
            approval_policy: optional_status_text(config.get("approval_policy"))?,
            sandbox_mode: optional_status_text(config.get("sandbox_mode"))?,
            codex_release,
        })
    }

    /// Render the effective Slack statusline. An explicit Slack selection wins;
    /// otherwise the container's effective Codex selection is used.
    pub fn render_statusline(
        &self,
        slack_override: Option<&StatuslineConfiguration>,
    ) -> Result<Option<BoundedText>, RadioError> {
        if slack_override.is_some_and(|selection| !selection.enabled) {
            return Ok(None);
        }
        let items = slack_override
            .and_then(|selection| selection.items.as_deref())
            .or(self.statusline_items.as_deref());
        let Some(items) = items else {
            return Ok(None);
        };
        validate_statusline_item_text(items)?;
        let mut values = Vec::new();
        for item in items {
            let value = match item.as_str() {
                "model" | "model-name" => self.model.clone(),
                "model-with-reasoning" => match (&self.model, &self.reasoning_effort) {
                    (Some(model), Some(effort)) => Some(format!("{model} {effort}")),
                    (Some(model), None) => Some(model.clone()),
                    (None, Some(effort)) => Some(effort.clone()),
                    (None, None) => None,
                },
                "reasoning" => self.reasoning_effort.clone(),
                "current-dir" | "project" | "project-root" => Some("/workspace".to_owned()),
                "permissions" => self
                    .sandbox_mode
                    .as_ref()
                    .map(|mode| format!("sandbox:{mode}")),
                "approval-mode" => self
                    .approval_policy
                    .as_ref()
                    .map(|policy| format!("approval:{policy}")),
                "codex-version" => Some(format!("Codex {}", self.codex_release)),
                _ => None,
            };
            if let Some(value) = value
                && !values.contains(&value)
            {
                values.push(value);
            }
        }
        if values.is_empty() {
            Ok(None)
        } else {
            BoundedText::new(values.join(" · ")).map(Some)
        }
    }
}

fn optional_status_text(value: Option<&Value>) -> Result<Option<String>, RadioError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let value = value.as_str().ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server status handshake value is malformed",
        )
    })?;
    if value.is_empty()
        || value.chars().count() > MAX_STATUS_VALUE_CHARACTERS
        || value.chars().any(char::is_control)
    {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server status handshake value is outside its bound",
        ));
    }
    Ok(Some(value.to_owned()))
}

fn parse_statusline_items(items: &[Value]) -> Result<Vec<String>, RadioError> {
    if items.len() > MAX_STATUSLINE_ITEMS {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server statusline handshake exceeds its item bound",
        ));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let item = optional_status_text(Some(item))?.ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server statusline handshake contains an empty item",
            )
        })?;
        parsed.push(item);
    }
    Ok(parsed)
}

fn validate_statusline_item_text(items: &[String]) -> Result<(), RadioError> {
    if items.len() > MAX_STATUSLINE_ITEMS
        || items.iter().any(|item| {
            item.is_empty()
                || item.chars().count() > MAX_STATUS_VALUE_CHARACTERS
                || item.chars().any(char::is_control)
        })
    {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "Slack statusline selection is outside its bound",
        ));
    }
    Ok(())
}

fn driver_error(code: RadioErrorCode, retryable: bool, message: &'static str) -> RadioError {
    RadioError::new(code, retryable, message)
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ResolvedAttachment {
    descriptor: DriverAttachmentInput,
    environment_path: String,
}

/// Controller-owned lookup from opaque staged descriptors to fixed paths in
/// the managed environment. Provider input never selects either path.
pub trait StagedAttachmentResolver: Send {
    fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: String,
    ) -> Result<(), RadioError>;

    fn resolve(
        &self,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(String, MediaClass), RadioError>;

    fn remove(&mut self, owned_ref: &OpaqueRef);
}

#[derive(Default)]
pub struct MappedAttachmentResolver {
    values: BTreeMap<OpaqueRef, ResolvedAttachment>,
}

impl MappedAttachmentResolver {
    pub fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: impl Into<String>,
    ) -> Result<(), RadioError> {
        let environment_path = environment_path.into();
        validate_environment_attachment_path(&environment_path)?;
        let reference = descriptor.owned_ref.clone();
        let value = ResolvedAttachment {
            descriptor,
            environment_path,
        };
        if let Some(existing) = self.values.get(&reference) {
            return if existing == &value {
                Ok(())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "staged attachment reference was rebound",
                ))
            };
        }
        self.values.insert(reference, value);
        Ok(())
    }
}

impl StagedAttachmentResolver for MappedAttachmentResolver {
    fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: String,
    ) -> Result<(), RadioError> {
        Self::bind(self, descriptor, environment_path)
    }

    fn resolve(
        &self,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(String, MediaClass), RadioError> {
        let resolved = self.values.get(&descriptor.owned_ref).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "staged attachment reference is not controller-owned",
            )
        })?;
        if resolved.descriptor != *descriptor {
            return Err(driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "staged attachment descriptor changed after binding",
            ));
        }
        validate_environment_attachment_path(&resolved.environment_path)?;
        Ok((
            resolved.environment_path.clone(),
            resolved.descriptor.media_class,
        ))
    }

    fn remove(&mut self, owned_ref: &OpaqueRef) {
        self.values.remove(owned_ref);
    }
}

fn validate_environment_attachment_path(path: &str) -> Result<(), RadioError> {
    let valid = path.starts_with(ENVIRONMENT_ATTACHMENT_ROOT)
        && path.len() <= 4096
        && !path.contains(['\0', '\\'])
        && path
            .split('/')
            .all(|component| component != "." && component != "..");
    if valid {
        Ok(())
    } else {
        Err(driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "staged attachment path is outside the controlled environment root",
        ))
    }
}

fn environment_attachment_path(owned_ref: &OpaqueRef) -> Result<String, RadioError> {
    let digest = Digest::of_text(owned_ref.as_str());
    let component = digest.as_str().strip_prefix("sha256:").ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "attachment identity digest is invalid",
        )
    })?;
    let path = format!("{ENVIRONMENT_ATTACHMENT_ROOT}{component}");
    validate_environment_attachment_path(&path)?;
    Ok(path)
}

fn environment_result_path(
    job_id: &RadioId,
    binding_id: &RadioId,
    plan_fingerprint: &Digest,
) -> Result<String, RadioError> {
    let digest = Digest::of_json(&json!({
        "jobId": job_id,
        "bindingId": binding_id,
        "planFingerprint": plan_fingerprint,
    }))
    .map_err(|_| {
        driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "result-drop identity could not be canonicalized",
        )
    })?;
    let component = digest.as_str().strip_prefix("sha256:").ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "result-drop identity digest is invalid",
        )
    })?;
    Ok(format!("{ENVIRONMENT_RESULT_ROOT}{component}"))
}

enum WirePoll {
    Message(Value),
    Idle,
    Closed,
}

trait AppServerWire: Send {
    fn send(&mut self, value: &Value) -> Result<(), RadioError>;
    fn poll(&mut self) -> Result<WirePoll, RadioError>;

    fn stage_attachment(
        &mut self,
        _host_staging_root: &Path,
        _source_path: &Path,
        _target_path: &str,
        _expected_digest: &Digest,
        _expected_byte_length: u64,
    ) -> Result<(), RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot stage attachments",
        ))
    }

    fn remove_attachment(&mut self, _target_path: &str) -> Result<(), RadioError> {
        Ok(())
    }

    fn prepare_result_drop(&mut self, _target_path: &str) -> Result<(), RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot prepare a result drop",
        ))
    }

    fn collect_result_files(
        &mut self,
        _target_path: &str,
    ) -> Result<Vec<CollectedResultFile>, RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot collect result files",
        ))
    }

    fn remove_result_drop(&mut self, _target_path: &str) -> Result<(), RadioError> {
        Ok(())
    }
}

struct DockerAppServerWire {
    provider: DockerFoundationProvider,
    resources: DockerResourceSet,
    socket: tungstenite::WebSocket<ProxyStream>,
    connection: DockerProxyConnection,
    stdout_worker: Option<JoinHandle<()>>,
    stderr_worker: Option<JoinHandle<()>>,
}

impl DockerAppServerWire {
    fn connect(
        mut provider: DockerFoundationProvider,
        resources: &DockerResourceSet,
        process: &AppServerProcess,
    ) -> Result<Self, RadioError> {
        let mut connection =
            provider
                .open_app_server_proxy(resources, process)
                .map_err(|failure| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        failure.retryable,
                        "app-server exec/attach bridge could not open",
                    )
                })?;
        let stdin = connection.take_stdin().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server proxy stdin is unavailable",
            )
        })?;
        let stdout = connection.take_stdout().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server proxy stdout is unavailable",
            )
        })?;
        let stderr = connection.take_stderr().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server proxy stderr is unavailable",
            )
        })?;
        let (sender, receiver) = mpsc::sync_channel(8);
        let stdout_worker = thread::Builder::new()
            .name("spacesuit-radio-app-server-output".to_owned())
            .spawn(move || read_chunks(stdout, sender))
            .map_err(|_| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    true,
                    "app-server output worker could not start",
                )
            })?;
        let stderr_worker = thread::Builder::new()
            .name("spacesuit-radio-app-server-errors".to_owned())
            .spawn(move || drain(stderr))
            .map_err(|_| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    true,
                    "app-server error worker could not start",
                )
            })?;
        let stream = ProxyStream::new(stdin, receiver);
        let (mut socket, _) = client_with_config(
            "ws://spacesuit-app-server/",
            stream,
            Some(websocket_config()),
        )
        .map_err(|_| {
            driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server proxy WebSocket handshake failed",
            )
        })?;
        socket.get_mut().set_nonblocking();
        Ok(Self {
            provider,
            resources: resources.clone(),
            socket,
            connection,
            stdout_worker: Some(stdout_worker),
            stderr_worker: Some(stderr_worker),
        })
    }
}

impl AppServerWire for DockerAppServerWire {
    fn send(&mut self, value: &Value) -> Result<(), RadioError> {
        let payload = serde_json::to_string(value).map_err(|_| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request could not be encoded",
            )
        })?;
        if payload.len() > MAX_FRAME_BYTES {
            return Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request exceeds its frame bound",
            ));
        }
        self.socket
            .send(Message::Text(payload.into()))
            .map_err(|_| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    true,
                    "app-server request could not be sent",
                )
            })
    }

    fn poll(&mut self) -> Result<WirePoll, RadioError> {
        match self.socket.read() {
            Ok(Message::Text(text)) => {
                if text.len() > MAX_FRAME_BYTES {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "app-server response exceeds its frame bound",
                    ));
                }
                serde_json::from_str(text.as_str())
                    .map(WirePoll::Message)
                    .map_err(|_| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "app-server response is not valid JSON",
                        )
                    })
            }
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {
                self.socket.flush().map_err(|_| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server control frame could not be flushed",
                    )
                })?;
                Ok(WirePoll::Idle)
            }
            Ok(Message::Binary(_)) => Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server sent an unsupported binary frame",
            )),
            Ok(Message::Close(_))
            | Err(WebSocketError::ConnectionClosed | WebSocketError::AlreadyClosed) => {
                Ok(WirePoll::Closed)
            }
            Err(WebSocketError::Io(error))
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                if self
                    .connection
                    .try_wait()
                    .map_err(|_| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            true,
                            "app-server proxy process state is unavailable",
                        )
                    })?
                    .is_some()
                {
                    Ok(WirePoll::Closed)
                } else {
                    Ok(WirePoll::Idle)
                }
            }
            Err(_) => Err(driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server transport failed",
            )),
        }
    }

    fn stage_attachment(
        &mut self,
        host_staging_root: &Path,
        source_path: &Path,
        target_path: &str,
        expected_digest: &Digest,
        expected_byte_length: u64,
    ) -> Result<(), RadioError> {
        self.provider
            .publish_controller_data_file(
                &self.resources,
                host_staging_root,
                source_path,
                target_path,
                expected_digest,
                expected_byte_length,
            )
            .map_err(|failure| {
                driver_error(
                    RadioErrorCode::DriverEnforcement,
                    failure.retryable,
                    "controller attachment could not be staged in the managed environment",
                )
            })
    }

    fn remove_attachment(&mut self, target_path: &str) -> Result<(), RadioError> {
        self.provider
            .remove_controller_data_file(&self.resources, target_path)
            .map_err(|failure| {
                driver_error(
                    RadioErrorCode::DriverEnforcement,
                    failure.retryable,
                    "controller attachment could not be removed from the managed environment",
                )
            })
    }

    fn prepare_result_drop(&mut self, target_path: &str) -> Result<(), RadioError> {
        self.provider
            .prepare_controller_result_drop(&self.resources, target_path)
            .map_err(|failure| {
                driver_error(
                    RadioErrorCode::DriverEnforcement,
                    failure.retryable,
                    "controller result drop could not be prepared in the managed environment",
                )
            })
    }

    fn collect_result_files(
        &mut self,
        target_path: &str,
    ) -> Result<Vec<CollectedResultFile>, RadioError> {
        self.provider
            .collect_controller_result_files(
                &self.resources,
                target_path,
                crate::MAX_RESULT_FILES,
                crate::MAX_RESULT_FILE_BYTES,
                crate::MAX_AGGREGATE_RESULT_BYTES,
            )
            .map_err(|failure| {
                driver_error(
                    RadioErrorCode::ProviderAttachment,
                    failure.retryable,
                    "controller result drop failed bounded validation",
                )
            })
            .map(|files| {
                files
                    .into_iter()
                    .map(|file| CollectedResultFile {
                        display_name: file.display_name,
                        bytes: file.bytes,
                        content_digest: file.content_digest,
                    })
                    .collect()
            })
    }

    fn remove_result_drop(&mut self, target_path: &str) -> Result<(), RadioError> {
        self.provider
            .remove_controller_result_drop(&self.resources, target_path)
            .map_err(|failure| {
                driver_error(
                    RadioErrorCode::DriverEnforcement,
                    failure.retryable,
                    "controller result drop could not be removed",
                )
            })
    }
}

impl Drop for DockerAppServerWire {
    fn drop(&mut self) {
        let _ = self.socket.close(None);
        self.connection.terminate();
        if let Some(worker) = self.stdout_worker.take() {
            let _ = worker.join();
        }
        if let Some(worker) = self.stderr_worker.take() {
            let _ = worker.join();
        }
    }
}

fn read_chunks(mut input: ChildStdout, sender: SyncSender<Result<Vec<u8>, ()>>) {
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

fn drain(mut input: impl Read) {
    let mut buffer = [0_u8; 8192];
    while input.read(&mut buffer).is_ok_and(|count| count != 0) {}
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

#[derive(Clone)]
struct ActiveDriverTurn {
    command_id: RadioId,
    thread_ref: OpaqueRef,
    thread_generation: u64,
    target: TurnTarget,
    next_event_sequence: u64,
}

#[derive(Clone)]
enum PendingRequestKind {
    CommandApproval,
    FileApproval,
    RequestUserInput { question_ids: BTreeSet<RadioId> },
}

#[derive(Clone)]
struct PendingRequest {
    upstream_id: Value,
    kind: PendingRequestKind,
    target: TurnTarget,
}

#[derive(Clone)]
struct SeenCommand {
    content_digest: Digest,
    immediate_events: Vec<DriverEventEnvelope>,
}

/// The native trusted-host client for the pinned official app-server. Raw
/// frames remain transient and private to this type.
pub struct NativeCodexDriver {
    wire: Box<dyn AppServerWire>,
    compatibility: AcceptedDriverCompatibility,
    compatibility_digest: Digest,
    process: AppServerProcess,
    resources: DockerResourceSet,
    attachments: Box<dyn StagedAttachmentResolver>,
    result_staging: ResultStaging,
    result_drops: BTreeMap<RadioId, String>,
    next_request_id: u64,
    active: Option<ActiveDriverTurn>,
    pending: BTreeMap<OpaqueRef, PendingRequest>,
    buffered_events: VecDeque<DriverEventEnvelope>,
    seen_commands: BTreeMap<RadioId, SeenCommand>,
    status_handshake: Option<DriverStatusHandshake>,
    #[cfg(test)]
    test_result_root: Option<PathBuf>,
}

impl NativeCodexDriver {
    #[must_use]
    pub const fn request_user_input_qualified(&self) -> bool {
        matches!(
            self.compatibility.request_user_input_capability(),
            RequestUserInputCapability::G1rAccepted
        )
    }

    #[must_use]
    pub const fn status_handshake(&self) -> Option<&DriverStatusHandshake> {
        self.status_handshake.as_ref()
    }

    pub fn stage_attachment(
        &mut self,
        source: &Path,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(), RadioError> {
        let host_staging_root = source
            .parent()
            .and_then(Path::parent)
            .filter(|root| root.is_absolute())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverAuthority,
                    false,
                    "host attachment source is outside its staging layout",
                )
            })?;
        let environment_path = environment_attachment_path(&descriptor.owned_ref)?;
        self.wire.stage_attachment(
            host_staging_root,
            source,
            &environment_path,
            &descriptor.content_digest,
            descriptor.byte_length,
        )?;
        self.attachments.bind(descriptor.clone(), environment_path)
    }

    pub fn remove_staged_attachment(&mut self, owned_ref: &OpaqueRef) -> Result<(), RadioError> {
        let environment_path = environment_attachment_path(owned_ref)?;
        self.wire.remove_attachment(&environment_path)?;
        self.attachments.remove(owned_ref);
        Ok(())
    }

    pub fn prepare_result_drop(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
        binding_id: &RadioId,
        plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        let target = environment_result_path(job_id, binding_id, plan_fingerprint)?;
        if let Some(existing) = self.result_drops.get(command_id) {
            return if existing == &target {
                Ok(())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver command result drop was rebound",
                ))
            };
        }
        self.wire.prepare_result_drop(&target)?;
        self.result_drops.insert(command_id.clone(), target);
        Ok(())
    }

    pub fn collect_result_artifacts(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
    ) -> Result<Vec<OutboundAttachment>, RadioError> {
        let Some(target) = self.result_drops.get(command_id).cloned() else {
            return Ok(Vec::new());
        };
        let result = self
            .wire
            .collect_result_files(&target)
            .and_then(|files| self.result_staging.store(job_id, files));
        let cleanup = self.wire.remove_result_drop(&target);
        self.result_drops.remove(command_id);
        match (result, cleanup) {
            (Ok(files), Ok(())) => Ok(files),
            (Err(error), _) => Err(error),
            (Ok(files), Err(error)) => {
                let _ = self.result_staging.cleanup(&files);
                Err(error)
            }
        }
    }

    pub fn discard_result_drop(&mut self, command_id: &RadioId) -> Result<(), RadioError> {
        let Some(target) = self.result_drops.remove(command_id) else {
            return Ok(());
        };
        self.wire.remove_result_drop(&target)
    }

    pub fn result_artifact_sources(
        &self,
        descriptors: &[OutboundAttachment],
    ) -> Result<Vec<ResultArtifactSource>, RadioError> {
        descriptors
            .iter()
            .map(|descriptor| self.result_staging.resolve(descriptor))
            .collect()
    }

    pub fn cleanup_result_artifacts(
        &mut self,
        descriptors: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        self.result_staging.cleanup(descriptors)
    }

    pub fn reconcile_result_artifacts(
        &mut self,
        retained: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        self.result_staging.reconcile(retained)
    }

    pub fn connect_docker(
        provider: DockerFoundationProvider,
        resources: DockerResourceSet,
        process: AppServerProcess,
        compatibility: AcceptedDriverCompatibility,
        attachments: Box<dyn StagedAttachmentResolver>,
        result_staging_root: PathBuf,
    ) -> Result<Self, RadioError> {
        if compatibility.runtime_digest != process.runtime_digest
            || !process.running
            || process.process_generation == 0
            || process.primary_container_id != resources.container_ownership.resource_id
        {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server process does not match accepted driver compatibility",
            ));
        }
        let compatibility_digest = compatibility.digest()?;
        let wire = DockerAppServerWire::connect(provider, &resources, &process)?;
        let mut value = Self {
            wire: Box::new(wire),
            compatibility,
            compatibility_digest,
            process,
            resources,
            attachments,
            result_staging: ResultStaging::open(result_staging_root)?,
            result_drops: BTreeMap::new(),
            next_request_id: 1,
            active: None,
            pending: BTreeMap::new(),
            buffered_events: VecDeque::new(),
            seen_commands: BTreeMap::new(),
            status_handshake: None,
            #[cfg(test)]
            test_result_root: None,
        };
        value.initialize()?;
        Ok(value)
    }

    fn initialize(&mut self) -> Result<(), RadioError> {
        let experimental = self.compatibility.request_user_input_capability()
            == RequestUserInputCapability::G1rAccepted;
        let result = self.request(
            "initialize",
            json!({
                "clientInfo": {
                    "name": "spacesuit-radio",
                    "title": "Spacesuit Radio",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "capabilities": {
                    "experimentalApi": experimental,
                    "requestAttestation": false,
                    "mcpServerOpenaiFormElicitation": false,
                    "optOutNotificationMethods": [],
                    "extensions": null
                }
            }),
        )?;
        if result.get("platformFamily").and_then(Value::as_str) != Some("unix")
            || result.get("platformOs").and_then(Value::as_str) != Some("linux")
        {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server initialized with an incompatible platform identity",
            ));
        }
        self.wire.send(&json!({ "method": "initialized" }))?;
        let config = self.request(
            "config/read",
            json!({"includeLayers": false, "cwd": "/workspace"}),
        )?;
        self.status_handshake = Some(DriverStatusHandshake::from_config_read(
            &config,
            self.compatibility.runtime_version.clone(),
        )?);
        Ok(())
    }

    pub fn dispatch(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
        let command_id = envelope.command_id.clone();
        match self.dispatch_inner(envelope) {
            Ok(events) => Ok(events),
            Err(error) => Err(preflight_rejection(command_id, &error)),
        }
    }

    fn dispatch_inner(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, RadioError> {
        if let Some(seen) = self.seen_commands.get(&envelope.idempotency_key) {
            return if seen.content_digest == envelope.content_digest {
                Ok(seen.immediate_events.clone())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver idempotency key was reused with different content",
                ))
            };
        }
        self.validate_binding(&envelope.binding)?;
        let idempotency_key = envelope.idempotency_key.clone();
        let content_digest = envelope.content_digest.clone();
        let events = match &envelope.command {
            DriverCommand::StartTurn { .. } => self.start_or_resume(&envelope, true)?,
            DriverCommand::ResumeTurn { .. } => self.start_or_resume(&envelope, false)?,
            DriverCommand::SteerTurn { target, text } => {
                vec![self.steer(&envelope.command_id, target, text)?]
            }
            DriverCommand::InterruptTurn { target } => {
                vec![self.interrupt(&envelope.command_id, target)?]
            }
            DriverCommand::ResolveInnerApproval {
                target,
                request_ref,
                decision,
            } => {
                vec![self.resolve_approval(&envelope.command_id, target, request_ref, *decision)?]
            }
            DriverCommand::ResolveRequestUserInput {
                target,
                request_ref,
                answers,
            } => vec![self.resolve_request_user_input(
                &envelope.command_id,
                target,
                request_ref,
                answers,
            )?],
        };
        self.seen_commands.insert(
            idempotency_key,
            SeenCommand {
                content_digest,
                immediate_events: events.clone(),
            },
        );
        Ok(events)
    }

    fn validate_binding(&self, binding: &DriverThreadBinding) -> Result<(), RadioError> {
        binding.controller_lease().validate()?;
        if binding.compatibility_digest() != &self.compatibility_digest
            || binding.app_server_process_generation() != self.process.process_generation
            || binding.app_server_instance_id().as_str()
                != self.process.app_server_instance_id.as_str()
            || binding.environment_id().as_str() != self.resources.environment_id.as_str()
            || binding.primary_container_id().as_str()
                != self.resources.container_ownership.resource_id.as_str()
        {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "driver binding does not match the connected app-server",
            ));
        }
        Ok(())
    }

    fn start_or_resume(
        &mut self,
        envelope: &DriverCommandEnvelope,
        start: bool,
    ) -> Result<Vec<DriverEventEnvelope>, RadioError> {
        if self.active.is_some() || !self.pending.is_empty() {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "a driver turn or server request is already active",
            ));
        }
        let thread_ref = if start {
            let response = self.request(
                "thread/start",
                json!({
                    "cwd": "/workspace",
                    "approvalPolicy": "never",
                    "sandbox": "danger-full-access",
                    "ephemeral": false
                }),
            )?;
            opaque_at(
                &response,
                "/thread/id",
                "thread/start omitted its thread identity",
            )?
        } else {
            let expected = envelope.binding.thread_ref().ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "resume command omitted its thread identity",
                )
            })?;
            let response = self.request(
                "thread/resume",
                json!({
                    "threadId": expected.as_str(),
                    "cwd": "/workspace",
                    "approvalPolicy": "never",
                    "sandbox": "danger-full-access"
                }),
            )?;
            let observed = opaque_at(
                &response,
                "/thread/id",
                "thread/resume omitted its thread identity",
            )?;
            if &observed != expected {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread/resume returned a different thread identity",
                ));
            }
            observed
        };

        let input = self.turn_input(&envelope.command_id, &envelope.command)?;
        let response = self.request(
            "turn/start",
            json!({
                "threadId": thread_ref.as_str(),
                "clientUserMessageId": envelope.command_id.as_str(),
                "input": input,
                "cwd": "/workspace",
                "approvalPolicy": "never",
                "sandboxPolicy": {
                    "type": "dangerFullAccess"
                }
            }),
        )?;
        let turn_ref = opaque_at(
            &response,
            "/turn/id",
            "turn/start omitted its turn identity",
        )?;
        let generation = envelope
            .expected_thread_generation
            .checked_add(1)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread generation overflowed",
                )
            })?;
        let target = TurnTarget::new(turn_ref, generation)?;
        self.active = Some(ActiveDriverTurn {
            command_id: envelope.command_id.clone(),
            thread_ref: thread_ref.clone(),
            thread_generation: generation,
            target: target.clone(),
            next_event_sequence: 0,
        });
        Ok(vec![self.event_for_active(DriverEvent::Accepted {
            turn: target,
        })?])
    }

    fn turn_input(
        &self,
        command_id: &RadioId,
        command: &DriverCommand,
    ) -> Result<Vec<Value>, RadioError> {
        let (text, attachments) = command.turn_input().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "driver command has no turn input",
            )
        })?;
        let mut input = Vec::with_capacity(2 + attachments.len());
        if let Some(text) = text {
            input.push(json!({ "type": "text", "text": text.as_str() }));
        }
        for descriptor in attachments {
            let (path, media_class) = self.attachments.resolve(descriptor)?;
            match media_class {
                MediaClass::Image => {
                    input.push(json!({ "type": "localImage", "path": path }));
                }
                MediaClass::Text
                | MediaClass::Document
                | MediaClass::ArchiveOpaque
                | MediaClass::Other => {
                    let note = format!(
                        "Controller-staged untrusted attachment `{}` is available at `{path}`.",
                        descriptor.display_name
                    );
                    input.push(json!({ "type": "text", "text": BoundedText::new(note)?.as_str() }));
                }
            }
        }
        if let Some(path) = self.result_drops.get(command_id) {
            let note = format!(
                "Spacesuit controller result drop: only when the owner requests file artifacts, write direct regular files (no directories or links) beneath `{path}`. Limits: 10 files, 100 MiB each, 250 MiB total. This controller-selected path grants no other authority."
            );
            input.push(json!({ "type": "text", "text": BoundedText::new(note)?.as_str() }));
        }
        Ok(input)
    }

    fn steer(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        text: &BoundedText,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if !self.target_is_active(target) {
            return self.event_for_active_with_command(
                command_id.clone(),
                DriverEvent::ControlResult {
                    target: target.clone(),
                    state: DriverControlState::Stale,
                },
            );
        }
        let thread_ref = self.active_thread_ref()?;
        let response = self.request(
            "turn/steer",
            json!({
                "threadId": thread_ref.as_str(),
                "clientUserMessageId": command_id.as_str(),
                "input": [{"type": "text", "text": text.as_str()}],
                "expectedTurnId": target.turn_ref.as_str()
            }),
        );
        let state = match response {
            Ok(value)
                if value.get("turnId").and_then(Value::as_str)
                    == Some(target.turn_ref.as_str()) =>
            {
                DriverControlState::Applied
            }
            Ok(_) => DriverControlState::Stale,
            Err(_) => DriverControlState::Refused,
        };
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ControlResult {
                target: target.clone(),
                state,
            },
        )
    }

    fn interrupt(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if !self.target_is_active(target) {
            return self.event_for_active_with_command(
                command_id.clone(),
                DriverEvent::ControlResult {
                    target: target.clone(),
                    state: DriverControlState::Stale,
                },
            );
        }
        let thread_ref = self.active_thread_ref()?;
        let state = if self
            .request(
                "turn/interrupt",
                json!({
                    "threadId": thread_ref.as_str(),
                    "turnId": target.turn_ref.as_str()
                }),
            )
            .is_ok()
        {
            DriverControlState::Applied
        } else {
            DriverControlState::Refused
        };
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ControlResult {
                target: target.clone(),
                state,
            },
        )
    }

    fn resolve_approval(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        decision: ApprovalDecision,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let Some(pending) = self.pending.remove(request_ref) else {
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        if pending.target != *target {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let wire_decision = match decision {
            ApprovalDecision::ApproveWithinFrozenPlan => "accept",
            ApprovalDecision::Deny => "decline",
        };
        let result = match pending.kind {
            PendingRequestKind::CommandApproval | PendingRequestKind::FileApproval => {
                json!({ "decision": wire_decision })
            }
            PendingRequestKind::RequestUserInput { .. } => {
                self.pending.insert(request_ref.clone(), pending);
                return self.server_request_result(
                    command_id,
                    target,
                    request_ref,
                    DriverServerRequestState::Stale,
                );
            }
        };
        self.wire
            .send(&json!({ "id": pending.upstream_id, "result": result }))?;
        self.server_request_result(
            command_id,
            target,
            request_ref,
            if decision == ApprovalDecision::Deny {
                DriverServerRequestState::Denied
            } else {
                DriverServerRequestState::Applied
            },
        )
    }

    fn resolve_request_user_input(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        answers: &[DriverQuestionAnswer],
    ) -> Result<DriverEventEnvelope, RadioError> {
        let Some(pending) = self.pending.remove(request_ref) else {
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        if pending.target != *target {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let PendingRequestKind::RequestUserInput { question_ids } = &pending.kind else {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        let supplied: BTreeSet<_> = answers
            .iter()
            .map(|answer| answer.question_id.clone())
            .collect();
        if &supplied != question_ids {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let answer_map: serde_json::Map<String, Value> = answers
            .iter()
            .map(|answer| {
                (
                    answer.question_id.as_str().to_owned(),
                    json!({
                        "answers": answer.values.iter().map(BoundedText::as_str).collect::<Vec<_>>()
                    }),
                )
            })
            .collect();
        self.wire.send(&json!({
            "id": pending.upstream_id,
            "result": { "answers": answer_map }
        }))?;
        self.server_request_result(
            command_id,
            target,
            request_ref,
            DriverServerRequestState::Applied,
        )
    }

    fn server_request_result(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        state: DriverServerRequestState,
    ) -> Result<DriverEventEnvelope, RadioError> {
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ServerRequestResult {
                target: target.clone(),
                request_ref: request_ref.clone(),
                state,
            },
        )
    }

    #[must_use]
    fn target_is_active(&self, target: &TurnTarget) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.target == *target)
    }

    fn active_thread_ref(&self) -> Result<OpaqueRef, RadioError> {
        self.active
            .as_ref()
            .map(|active| active.thread_ref.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "there is no active driver turn",
                )
            })
    }

    /// Return one normalized event without blocking. Raw frames never escape.
    pub fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
        if let Some(event) = self.buffered_events.pop_front() {
            return Ok(Some(event));
        }
        match self.wire.poll()? {
            WirePoll::Idle => Ok(None),
            WirePoll::Closed => Err(driver_error(
                RadioErrorCode::DriverSession,
                true,
                "app-server transport closed",
            )),
            WirePoll::Message(value) => self.process_unsolicited(value),
        }
    }

    fn process_unsolicited(
        &mut self,
        value: Value,
    ) -> Result<Option<DriverEventEnvelope>, RadioError> {
        if value.get("method").is_some() && value.get("id").is_some() {
            return self.process_server_request(value).map(Some);
        }
        let Some(method) = value.get("method").and_then(Value::as_str) else {
            return Ok(None);
        };
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "item/agentMessage/delta" => {
                self.require_active_identity(&params)?;
                let delta = params.get("delta").and_then(Value::as_str).ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "agent progress omitted its text",
                    )
                })?;
                let target = self.active_target()?;
                self.event_for_active(DriverEvent::Progress {
                    target,
                    text: BoundedText::new(delta.to_owned())?,
                })
                .map(Some)
            }
            "turn/completed" => self.terminal_event(&params).map(Some),
            "error" => {
                self.require_active_identity(&params)?;
                if params
                    .get("willRetry")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    return Ok(None);
                }
                let target = self.active_target()?;
                let text = params
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("The official Codex turn failed.");
                let event = self.event_for_active(DriverEvent::Terminal {
                    target,
                    outcome: DriverTerminalOutcome::Failed,
                    text: bounded_or_static(text, "The official Codex turn failed."),
                    error_code: Some(DriverTerminalErrorCode::Terminal),
                })?;
                self.active = None;
                Ok(Some(event))
            }
            _ => Ok(None),
        }
    }

    fn terminal_event(&mut self, params: &Value) -> Result<DriverEventEnvelope, RadioError> {
        self.require_terminal_identity(params)?;
        let status = params
            .pointer("/turn/status")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverTerminal,
                    false,
                    "terminal turn omitted its status",
                )
            })?;
        let target = self.active_target()?;
        let final_text = params
            .pointer("/turn/items")
            .and_then(Value::as_array)
            .and_then(|items| {
                items.iter().rev().find_map(|item| {
                    (item.get("type").and_then(Value::as_str) == Some("agentMessage"))
                        .then(|| item.get("text").and_then(Value::as_str))
                        .flatten()
                })
            });
        let (outcome, error_code, fallback) = match status {
            "completed" => (
                DriverTerminalOutcome::Succeeded,
                None,
                "The official Codex turn completed without a text response.",
            ),
            "interrupted" => (
                DriverTerminalOutcome::Interrupted,
                None,
                "The official Codex turn was interrupted.",
            ),
            "failed" => (
                DriverTerminalOutcome::Failed,
                Some(DriverTerminalErrorCode::Terminal),
                "The official Codex turn failed.",
            ),
            _ => {
                return Err(driver_error(
                    RadioErrorCode::DriverTerminal,
                    false,
                    "terminal turn has an invalid status",
                ));
            }
        };
        let text = final_text
            .or_else(|| {
                params
                    .pointer("/turn/error/message")
                    .and_then(Value::as_str)
            })
            .unwrap_or(fallback);
        let event = self.event_for_active(DriverEvent::Terminal {
            target,
            outcome,
            text: bounded_or_static(text, fallback),
            error_code,
        })?;
        self.active = None;
        self.pending.clear();
        Ok(event)
    }

    fn process_server_request(&mut self, value: Value) -> Result<DriverEventEnvelope, RadioError> {
        let method = value.get("method").and_then(Value::as_str).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request omitted its method",
            )
        })?;
        let upstream_id = value.get("id").cloned().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request omitted its identity",
            )
        })?;
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        self.require_active_identity(&params)?;
        let target = self.active_target()?;
        let request_ref = opaque_request_ref(&upstream_id, method, &target)?;
        match method {
            "item/commandExecution/requestApproval" => {
                if params.get("additionalPermissions").is_some_and(not_null)
                    || params
                        .get("proposedExecpolicyAmendment")
                        .is_some_and(not_null)
                    || params
                        .get("proposedNetworkPolicyAmendments")
                        .is_some_and(not_null)
                {
                    self.wire.send(&json!({
                        "id": upstream_id,
                        "result": { "decision": "decline" }
                    }))?;
                    return self.event_for_active(DriverEvent::ServerRequestResult {
                        target,
                        request_ref,
                        state: DriverServerRequestState::Denied,
                    });
                }
                let text = approval_text(&params);
                self.pending.insert(
                    request_ref.clone(),
                    PendingRequest {
                        upstream_id,
                        kind: PendingRequestKind::CommandApproval,
                        target: target.clone(),
                    },
                );
                self.event_for_active(DriverEvent::InnerApprovalRequest {
                    target,
                    request_ref,
                    text,
                })
            }
            "item/fileChange/requestApproval" => {
                if params.get("grantRoot").is_some_and(not_null) {
                    self.wire.send(&json!({
                        "id": upstream_id,
                        "result": { "decision": "decline" }
                    }))?;
                    return self.event_for_active(DriverEvent::ServerRequestResult {
                        target,
                        request_ref,
                        state: DriverServerRequestState::Denied,
                    });
                }
                self.pending.insert(
                    request_ref.clone(),
                    PendingRequest {
                        upstream_id,
                        kind: PendingRequestKind::FileApproval,
                        target: target.clone(),
                    },
                );
                self.event_for_active(DriverEvent::InnerApprovalRequest {
                    target,
                    request_ref,
                    text: approval_text(&params),
                })
            }
            "item/tool/requestUserInput" => {
                let retained_id = upstream_id.clone();
                match self.request_user_input(upstream_id, params, request_ref, target.clone()) {
                    Ok(event) => Ok(event),
                    Err(_) => self.fail_request_user_input(retained_id, target),
                }
            }
            _ => {
                self.wire.send(&json!({
                    "id": upstream_id,
                    "error": {
                        "code": -32601,
                        "message": "unsupported app-server request"
                    }
                }))?;
                self.event_for_active(DriverEvent::ServerRequestResult {
                    target,
                    request_ref,
                    state: DriverServerRequestState::Unsupported,
                })
            }
        }
    }

    fn request_user_input(
        &mut self,
        upstream_id: Value,
        params: Value,
        request_ref: OpaqueRef,
        target: TurnTarget,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if self.compatibility.request_user_input_capability()
            != RequestUserInputCapability::G1rAccepted
        {
            return self.fail_request_user_input(upstream_id, target);
        }
        let questions = params
            .get("questions")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::Unsupported,
                    false,
                    "requestUserInput omitted its questions",
                )
            })?;
        if !(1..=32).contains(&questions.len()) {
            return Err(driver_error(
                RadioErrorCode::Unsupported,
                false,
                "requestUserInput question count is outside its bound",
            ));
        }
        let mut normalized = Vec::with_capacity(questions.len());
        let mut question_ids = BTreeSet::new();
        for question in questions {
            if question
                .get("isSecret")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Err(driver_error(
                    RadioErrorCode::Unsupported,
                    false,
                    "secret requestUserInput cannot be presented through Radio",
                ));
            }
            let id = RadioId::new(
                question
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::Unsupported,
                            false,
                            "requestUserInput question omitted its identity",
                        )
                    })?
                    .to_owned(),
            )?;
            if !question_ids.insert(id.clone()) {
                return Err(driver_error(
                    RadioErrorCode::Unsupported,
                    false,
                    "requestUserInput repeated a question identity",
                ));
            }
            let text = BoundedText::new(
                question
                    .get("question")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::Unsupported,
                            false,
                            "requestUserInput question omitted its text",
                        )
                    })?
                    .to_owned(),
            )?;
            let options = question
                .get("options")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .map(|option| {
                            BoundedText::new(
                                option
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .ok_or_else(|| {
                                        driver_error(
                                            RadioErrorCode::Unsupported,
                                            false,
                                            "requestUserInput option omitted its label",
                                        )
                                    })?
                                    .to_owned(),
                            )
                        })
                        .collect::<Result<Vec<_>, RadioError>>()
                })
                .transpose()?
                .unwrap_or_default();
            if options.len() > 20 {
                return Err(driver_error(
                    RadioErrorCode::Unsupported,
                    false,
                    "requestUserInput option count is outside its bound",
                ));
            }
            normalized.push(InteractiveQuestion {
                question_id: id,
                text,
                response_mode: if options.is_empty() {
                    QuestionResponseMode::FreeText
                } else {
                    QuestionResponseMode::SingleChoice
                },
                options,
            });
        }
        self.pending.insert(
            request_ref.clone(),
            PendingRequest {
                upstream_id,
                kind: PendingRequestKind::RequestUserInput { question_ids },
                target: target.clone(),
            },
        );
        self.event_for_active(DriverEvent::RequestUserInput {
            target,
            request_ref,
            questions: normalized,
        })
    }

    fn fail_request_user_input(
        &mut self,
        upstream_id: Value,
        target: TurnTarget,
    ) -> Result<DriverEventEnvelope, RadioError> {
        self.wire.send(&json!({
            "id": upstream_id,
            "result": { "answers": {} }
        }))?;
        let thread_ref = self.active_thread_ref()?;
        self.send_unobserved_request(
            "turn/interrupt",
            json!({
                "threadId": thread_ref.as_str(),
                "turnId": target.turn_ref.as_str()
            }),
        )?;
        let event = self.event_for_active(DriverEvent::Terminal {
            target,
            outcome: DriverTerminalOutcome::Failed,
            text: BoundedText::new(
                "This pinned Codex app-server tuple cannot safely present requestUserInput.",
            )?,
            error_code: Some(DriverTerminalErrorCode::Unsupported),
        })?;
        self.active = None;
        Ok(event)
    }

    fn require_active_identity(&self, params: &Value) -> Result<(), RadioError> {
        let active = self.active.as_ref().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event has no active driver turn",
            )
        })?;
        if params.get("threadId").and_then(Value::as_str) != Some(active.thread_ref.as_str())
            || params.get("turnId").and_then(Value::as_str) != Some(active.target.turn_ref.as_str())
        {
            return Err(driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event targets a stale thread or turn",
            ));
        }
        Ok(())
    }

    fn require_terminal_identity(&self, params: &Value) -> Result<(), RadioError> {
        let active = self.active.as_ref().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event has no active driver turn",
            )
        })?;
        if params.get("threadId").and_then(Value::as_str) != Some(active.thread_ref.as_str())
            || params.pointer("/turn/id").and_then(Value::as_str)
                != Some(active.target.turn_ref.as_str())
        {
            return Err(driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server terminal targets a stale thread or turn",
            ));
        }
        Ok(())
    }

    fn active_target(&self) -> Result<TurnTarget, RadioError> {
        self.active
            .as_ref()
            .map(|active| active.target.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "there is no active driver turn",
                )
            })
    }

    fn event_for_active(&mut self, event: DriverEvent) -> Result<DriverEventEnvelope, RadioError> {
        let command_id = self
            .active
            .as_ref()
            .map(|active| active.command_id.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "driver event has no active command",
                )
            })?;
        self.event_for_active_with_command(command_id, event)
    }

    fn event_for_active_with_command(
        &mut self,
        command_id: RadioId,
        event: DriverEvent,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let active = self.active.as_mut().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "driver event has no active turn",
            )
        })?;
        let sequence = active.next_event_sequence;
        active.next_event_sequence =
            active.next_event_sequence.checked_add(1).ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver event sequence overflowed",
                )
            })?;
        DriverEventEnvelope::new(
            command_id,
            sequence,
            active.thread_ref.clone(),
            active.thread_generation,
            event,
            now(),
        )
    }

    fn request(&mut self, method: &'static str, params: Value) -> Result<Value, RadioError> {
        let id = self.next_wire_request_id()?;
        self.wire.send(&json!({
            "id": id,
            "method": method,
            "params": params
        }))?;
        let deadline = Instant::now() + RESPONSE_TIMEOUT;
        loop {
            match self.wire.poll()? {
                WirePoll::Idle if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(2));
                }
                WirePoll::Idle => {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server response timed out",
                    ));
                }
                WirePoll::Closed => {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server transport closed during a request",
                    ));
                }
                WirePoll::Message(value)
                    if value.get("id").and_then(Value::as_str) == Some(id.as_str()) =>
                {
                    if let Some(result) = value.get("result") {
                        return Ok(result.clone());
                    }
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "app-server rejected a driver request",
                    ));
                }
                WirePoll::Message(value) => {
                    if let Some(event) = self.process_unsolicited(value)? {
                        self.buffered_events.push_back(event);
                    }
                }
            }
        }
    }

    fn send_unobserved_request(
        &mut self,
        method: &'static str,
        params: Value,
    ) -> Result<(), RadioError> {
        let id = self.next_wire_request_id()?;
        self.wire.send(&json!({
            "id": id,
            "method": method,
            "params": params
        }))
    }

    fn next_wire_request_id(&mut self) -> Result<String, RadioError> {
        let id = format!("spacesuit-radio-{}", self.next_request_id);
        self.next_request_id = self.next_request_id.checked_add(1).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request identity overflowed",
            )
        })?;
        Ok(id)
    }

    #[cfg(test)]
    fn with_wire(
        wire: Box<dyn AppServerWire>,
        compatibility: AcceptedDriverCompatibility,
        compatibility_digest: Digest,
        process: AppServerProcess,
        resources: DockerResourceSet,
        attachments: Box<dyn StagedAttachmentResolver>,
    ) -> Self {
        let mut random = [0_u8; 8];
        getrandom::getrandom(&mut random).expect("test result staging randomness");
        let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let test_result_root =
            std::env::temp_dir().join(format!("spacesuit-radio-driver-{suffix}"));
        std::fs::create_dir(&test_result_root).expect("test result staging root");
        Self {
            wire,
            compatibility,
            compatibility_digest,
            process,
            resources,
            attachments,
            result_staging: ResultStaging::open(test_result_root.join("results"))
                .expect("test result staging"),
            result_drops: BTreeMap::new(),
            next_request_id: 1,
            active: None,
            pending: BTreeMap::new(),
            buffered_events: VecDeque::new(),
            seen_commands: BTreeMap::new(),
            status_handshake: None,
            test_result_root: Some(test_result_root),
        }
    }
}

#[cfg(test)]
impl Drop for NativeCodexDriver {
    fn drop(&mut self) {
        if let Some(root) = self.test_result_root.take() {
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

fn opaque_at(value: &Value, pointer: &str, message: &'static str) -> Result<OpaqueRef, RadioError> {
    OpaqueRef::new(
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .ok_or_else(|| driver_error(RadioErrorCode::DriverSession, false, message))?
            .to_owned(),
    )
}

fn opaque_request_ref(
    upstream_id: &Value,
    method: &str,
    target: &TurnTarget,
) -> Result<OpaqueRef, RadioError> {
    let digest = Digest::of_json(&json!({
        "upstreamId": upstream_id,
        "method": method,
        "target": target,
    }))
    .map_err(|_| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "app-server request identity could not be canonicalized",
        )
    })?;
    OpaqueRef::new(format!("server-request-{}", digest.as_str()))
}

fn approval_text(params: &Value) -> BoundedText {
    let text = params
        .get("reason")
        .and_then(Value::as_str)
        .or_else(|| params.get("command").and_then(Value::as_str))
        .unwrap_or("Codex requests approval for an action within the frozen plan.");
    bounded_or_static(
        text,
        "Codex requests approval for an action within the frozen plan.",
    )
}

fn bounded_or_static(value: &str, fallback: &'static str) -> BoundedText {
    BoundedText::new(value.to_owned())
        .unwrap_or_else(|_| BoundedText::new(fallback).expect("static fallback is bounded"))
}

fn not_null(value: &Value) -> bool {
    !value.is_null()
}

fn now() -> RadioTimestamp {
    RadioTimestamp::new(Timestamp::now().to_string())
        .expect("jiff always formats a valid timestamp")
}

fn preflight_rejection(command_id: RadioId, error: &RadioError) -> DriverPreflightRejection {
    let error_code = match error.code {
        RadioErrorCode::DriverIncompatible => DriverPreflightErrorCode::Incompatible,
        RadioErrorCode::DriverSession => DriverPreflightErrorCode::Session,
        RadioErrorCode::Unsupported => DriverPreflightErrorCode::Unsupported,
        RadioErrorCode::DriverAuthority | RadioErrorCode::Authority => {
            DriverPreflightErrorCode::Authority
        }
        RadioErrorCode::DriverConflict | RadioErrorCode::Conflict => {
            DriverPreflightErrorCode::Conflict
        }
        RadioErrorCode::DriverEnforcement | RadioErrorCode::PlanDrift => {
            DriverPreflightErrorCode::Enforcement
        }
        RadioErrorCode::DriverHandoff | RadioErrorCode::Lease => DriverPreflightErrorCode::Handoff,
        _ => DriverPreflightErrorCode::Session,
    };
    DriverPreflightRejection::new(
        command_id,
        error_code,
        BoundedText::new(error.message()).expect("static driver error is bounded"),
        now(),
    )
    .expect("static driver rejection is canonical")
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};
    use spacesuit_core::{
        configuration::Digest,
        host_control::{Id, OwnershipProof},
    };
    use spacesuit_provider_docker::{
        AppServerProcess, ContainerImage, DockerEngineAuthorityRequest, DockerResourceSet,
    };

    use super::{
        AppServerWire, MappedAttachmentResolver, NativeCodexDriver, StagedAttachmentResolver,
        StatuslineConfiguration, WirePoll,
    };
    use crate::{
        AcceptedDriverCompatibility, BoundedText, DriverArchitecture, DriverCommand,
        DriverCommandEnvelope, DriverControllerLease, DriverEvent, DriverThreadBinding,
        NewDriverThreadBinding, OpaqueRef, RadioError, RadioId, RadioTimestamp,
        RequestUserInputCapability,
    };

    #[derive(Default)]
    struct FakeState {
        inbound: VecDeque<Value>,
        outbound: Vec<Value>,
    }

    struct FakeWire(Arc<Mutex<FakeState>>);

    impl AppServerWire for FakeWire {
        fn send(&mut self, value: &Value) -> Result<(), RadioError> {
            self.0.lock().unwrap().outbound.push(value.clone());
            Ok(())
        }

        fn poll(&mut self) -> Result<WirePoll, RadioError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .inbound
                .pop_front()
                .map_or(WirePoll::Idle, WirePoll::Message))
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn digest(value: &str) -> Digest {
        Digest::of_json(&json!(value)).unwrap()
    }

    fn compatibility() -> AcceptedDriverCompatibility {
        AcceptedDriverCompatibility::new(
            "0.150.0",
            digest("runtime"),
            DriverArchitecture::LinuxAmd64,
            RequestUserInputCapability::UnsupportedFailVisible,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap()
    }

    fn ownership(id: &str) -> OwnershipProof {
        OwnershipProof {
            owner_id: Id::new("owner-1").unwrap(),
            resource_id: Id::new(id).unwrap(),
            provider_id: Id::new("docker-provider-1").unwrap(),
            creation_nonce: Id::new("creation-1").unwrap(),
            receipt_digest: digest(id),
        }
    }

    fn resources() -> DockerResourceSet {
        DockerResourceSet {
            target_fingerprint: digest("target"),
            owner_id: Id::new("owner-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            workspace_id: Id::new("workspace-1").unwrap(),
            creation_nonce: Id::new("creation-1").unwrap(),
            image: ContainerImage::new(format!("example.invalid/image@sha256:{}", "a".repeat(64)))
                .unwrap(),
            runtime_user: Id::new("1000:1000").unwrap(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            network_access: Default::default(),
            runtime_security: Default::default(),
            runtime_resources: None,
            gpus: vec![],
            projection_mounts: vec![],
            projection_environment: vec![],
            volume_name: "spacesuit-volume".to_owned(),
            codex_session_volume_name: "spacesuit-codex-session".to_owned(),
            container_name: "spacesuit-container".to_owned(),
            volume_ownership: ownership("volume-1"),
            codex_session_volume_ownership: ownership("codex-session-volume-1"),
            container_ownership: ownership("container-1"),
            network_name: None,
            network_ownership: None,
            private_engine: None,
            running: true,
        }
    }

    fn process() -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: Id::new("app-server-1").unwrap(),
            process_generation: 1,
            primary_container_id: Id::new("container-1").unwrap(),
            socket_path: "/workspace/.codex/app-server.sock".to_owned(),
            pid: Some(42),
            running: true,
            runtime_digest: digest("runtime"),
        }
    }

    fn binding(compatibility: &AcceptedDriverCompatibility) -> NewDriverThreadBinding {
        NewDriverThreadBinding::new(
            id("binding-1"),
            id("project-1"),
            id("environment-1"),
            id("container-1"),
            id("app-server-1"),
            1,
            digest("plan"),
            compatibility.digest().unwrap(),
            DriverControllerLease::radio(id("lease-1"), 1).unwrap(),
        )
        .unwrap()
    }

    fn driver(
        inbound: Vec<Value>,
    ) -> (
        NativeCodexDriver,
        Arc<Mutex<FakeState>>,
        NewDriverThreadBinding,
    ) {
        let compatibility = compatibility();
        let binding = binding(&compatibility);
        let state = Arc::new(Mutex::new(FakeState {
            inbound: inbound.into(),
            outbound: vec![],
        }));
        let wire = Box::new(FakeWire(Arc::clone(&state)));
        let driver = NativeCodexDriver::with_wire(
            wire,
            compatibility.clone(),
            compatibility.digest().unwrap(),
            process(),
            resources(),
            Box::<MappedAttachmentResolver>::default() as Box<dyn StagedAttachmentResolver>,
        );
        (driver, state, binding)
    }

    #[test]
    fn initialize_negotiates_the_pinned_linux_surface() {
        let inbound = vec![
            json!({
                "id":"spacesuit-radio-1",
                "result": {
                    "userAgent": "codex_cli_rs/0.150.0",
                    "codexHome": "/workspace/.codex",
                    "platformFamily": "unix",
                    "platformOs": "linux"
                }
            }),
            json!({
                "id":"spacesuit-radio-2",
                "result": {
                    "config": {
                        "model": "gpt-test",
                        "model_reasoning_effort": "high",
                        "approval_policy": "never",
                        "sandbox_mode": "danger-full-access",
                        "tui": {"status_line": ["model-with-reasoning", "current-dir", "codex-version"]}
                    },
                    "origins": {}
                }
            }),
        ];
        let (mut driver, state, _) = driver(inbound);
        driver.initialize().unwrap();
        let statusline = driver
            .status_handshake()
            .unwrap()
            .render_statusline(None)
            .unwrap()
            .unwrap();
        assert_eq!(
            statusline.as_str(),
            "gpt-test high · /workspace · Codex 0.150.0"
        );
        let override_statusline = driver
            .status_handshake()
            .unwrap()
            .render_statusline(Some(&StatuslineConfiguration {
                enabled: true,
                items: Some(vec!["codex-version".to_owned()]),
            }))
            .unwrap()
            .unwrap();
        assert_eq!(override_statusline.as_str(), "Codex 0.150.0");
        assert!(
            driver
                .status_handshake()
                .unwrap()
                .render_statusline(Some(&StatuslineConfiguration {
                    enabled: false,
                    items: None,
                }))
                .unwrap()
                .is_none()
        );
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[0]["method"], "initialize");
        assert_eq!(sent[0]["params"]["capabilities"]["experimentalApi"], false);
        assert_eq!(sent[1], json!({"method":"initialized"}));
        assert_eq!(sent[2]["method"], "config/read");
        assert_eq!(sent[2]["params"]["cwd"], "/workspace");
        assert_eq!(sent[2]["params"]["includeLayers"], false);
    }

    // TC-ACC-CODEX-002: direct start, progress, and terminal correlation.
    #[test]
    fn starts_turn_and_normalizes_progress_and_terminal() {
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":"019c1234-1234-7000-8000-123456789abc"}}}),
            json!({"id":"spacesuit-radio-2","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
            json!({"method":"item/agentMessage/delta","params":{"threadId":"019c1234-1234-7000-8000-123456789abc","turnId":"019c1234-1234-7000-8000-abcdefabcdef","itemId":"item-1","delta":"working"}}),
            json!({"method":"turn/completed","params":{"threadId":"019c1234-1234-7000-8000-123456789abc","turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef","status":"completed","items":[{"type":"agentMessage","id":"item-2","text":"done"}]}}}),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let envelope = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverThreadBinding::New(binding),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        let accepted = driver.dispatch(envelope).unwrap();
        assert!(matches!(accepted[0].event, DriverEvent::Accepted { .. }));
        assert!(matches!(
            driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Progress { .. }
        ));
        assert!(matches!(
            driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Terminal { .. }
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[0]["method"], "thread/start");
        assert_eq!(sent[0]["params"]["approvalPolicy"], "never");
        assert_eq!(sent[1]["method"], "turn/start");
    }

    #[test]
    fn stale_control_never_reaches_app_server() {
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":"019c1234-1234-7000-8000-123456789abc"}}}),
            json!({"id":"spacesuit-radio-2","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverThreadBinding::New(binding.clone()),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        driver.dispatch(start).unwrap();
        let existing = crate::ExistingDriverThreadBinding::from_new(
            binding,
            OpaqueRef::new("019c1234-1234-7000-8000-123456789abc").unwrap(),
            1,
        )
        .unwrap();
        let stale = crate::TurnTarget::new(
            OpaqueRef::new("019c1234-1234-7000-8000-deadbeefdead").unwrap(),
            1,
        )
        .unwrap();
        let steer = DriverCommandEnvelope::new(
            id("command-2"),
            id("idempotency-2"),
            1,
            DriverThreadBinding::Existing(existing),
            DriverCommand::SteerTurn {
                target: stale,
                text: BoundedText::new("steer").unwrap(),
            },
        )
        .unwrap();
        let event = driver.dispatch(steer).unwrap();
        assert!(matches!(
            event[0].event,
            DriverEvent::ControlResult {
                state: crate::DriverControlState::Stale,
                ..
            }
        ));
        assert_eq!(state.lock().unwrap().outbound.len(), 2);
    }

    #[test]
    fn unqualified_request_user_input_fails_visible_and_interrupts() {
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":"019c1234-1234-7000-8000-123456789abc"}}}),
            json!({"id":"spacesuit-radio-2","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
            json!({
                "id": 77,
                "method": "item/tool/requestUserInput",
                "params": {
                    "threadId": "019c1234-1234-7000-8000-123456789abc",
                    "turnId": "019c1234-1234-7000-8000-abcdefabcdef",
                    "itemId": "item-1",
                    "questions": [{
                        "id": "question-1",
                        "header": "Choice",
                        "question": "Continue?",
                        "options": null
                    }],
                    "isBlocking": true
                }
            }),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverThreadBinding::New(binding),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        driver.dispatch(start).unwrap();
        let event = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            event.event,
            DriverEvent::Terminal {
                outcome: crate::DriverTerminalOutcome::Failed,
                error_code: Some(crate::DriverTerminalErrorCode::Unsupported),
                ..
            }
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[2], json!({"id":77,"result":{"answers":{}}}));
        assert_eq!(sent[3]["method"], "turn/interrupt");
    }
}
