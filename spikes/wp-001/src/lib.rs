use anyhow::{Context, Result, anyhow, bail};
use generated::client_request::{ClientInfo, InitializeCapabilities, InitializeParams};
use generated::initialize_response::InitializeResponse;
use protocol::{
    ClientSuccessResponse, IncomingMessage, ObservedMethodInventory, ProtocolCodec, RequestId,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::client::{IntoClientRequest, client_with_config};
use tungstenite::http::header::AUTHORIZATION;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};
use url::{Host, Url};

pub const PROBE_SCHEMA: &str = "spacesuit.wp001.diagnostic-probe/v1";
pub const TUNNEL_ENDPOINT_SCHEMA: &str = "spacesuit.wp001.tunnel-endpoint/v1";
pub const MAX_PROTOCOL_MESSAGE_BYTES: usize = 256 * 1024;
pub const MAX_PROTOCOL_QUEUED_BYTES: usize = MAX_PROTOCOL_MESSAGE_BYTES;
pub const MAX_PREINITIALIZE_MESSAGES: u64 = 256;
pub const MAX_SCHEMA_FILE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_SCHEMA_TREE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_SCHEMA_ENTRIES: usize = 8192;
pub const MAX_SCHEMA_FILES: usize = 4096;

const MAX_STDERR_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_CLEANUP_RESERVE: Duration = Duration::from_millis(250);
const INITIALIZE_REQUEST_ID: i64 = 1;
const CLIENT_NAME: &str = "spacesuit-wp001-probe";
const SCHEMA_TREE_DOMAIN: &[u8] = b"spacesuit.wp001.schema-tree.v1\0";
const COMMAND_DOMAIN: &[u8] = b"spacesuit.wp001.command.v2\0";
const CHILD_EXIT_GRACE: Duration = Duration::from_millis(100);
#[cfg(windows)]
const WINDOWS_TRAMPOLINE_CONTROL_MAX_BYTES: usize = 4 * 1024 * 1024;
#[cfg(windows)]
const WINDOWS_TRAMPOLINE_COMMAND_MAX_ARGUMENTS: usize = 4096;
#[cfg(windows)]
const WINDOWS_TRAMPOLINE_COMMAND_MAX_WIDE_UNITS: usize = 1024 * 1024;
#[cfg(windows)]
const WINDOWS_TRAMPOLINE_GATE: u8 = 0x47;
#[cfg(windows)]
const WINDOWS_TRAMPOLINE_ACK: &[u8; 16] = b"SPACESUIT_JOB_V1";
const SAFE_CHILD_ENVIRONMENT: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SYSTEMROOT",
    "WINDIR",
    "ComSpec",
    "COMSPEC",
    "TEMP",
    "TMP",
    "TMPDIR",
    "LANG",
    "LC_ALL",
];
static CANCELLATION_REQUESTED: AtomicBool = AtomicBool::new(false);

pub mod generated;
pub(crate) mod protocol;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TransportKind {
    Stdio,
    Websocket,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeStatus {
    Passed,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelLoopbackFamily {
    Ipv4,
    Ipv6,
}

impl TunnelLoopbackFamily {
    fn bind_address(self) -> SocketAddr {
        match self {
            Self::Ipv4 => SocketAddr::from(([127, 0, 0, 1], 0)),
            Self::Ipv6 => SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], 0)),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Ipv4 => "ipv4",
            Self::Ipv6 => "ipv6",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HandshakeSummary {
    pub outcome: String,
    pub initialize_response_digest: String,
    pub notifications_before_initialize: u64,
    pub server_requests_before_initialize: u64,
    pub protocol_lines_observed: u64,
    pub elapsed_millis: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StreamSummary {
    pub byte_count: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProbeEvidence {
    pub schema: String,
    pub probe_id: String,
    pub cell_id: String,
    pub candidate_digest: String,
    pub collected_at: String,
    pub status: ProbeStatus,
    pub transport: TransportKind,
    pub command_digest: String,
    pub executable: Option<ExecutableIdentity>,
    pub process_location: String,
    pub runtime_version: String,
    pub runtime_asset_digest: String,
    pub runtime_binary_digest: String,
    pub generated_schema_digest: String,
    pub handshake: Option<HandshakeSummary>,
    pub stderr: Option<StreamSummary>,
    pub raw_protocol_persisted: bool,
    pub secret_value_persisted: bool,
    pub failure_code: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ProbeIdentity {
    pub probe_id: String,
    pub cell_id: String,
    pub candidate_digest: String,
    pub collected_at: String,
    pub process_location: String,
    pub runtime_version: String,
    pub runtime_asset_digest: String,
    pub runtime_binary_digest: String,
    pub generated_schema_digest: String,
}

impl ProbeIdentity {
    pub fn validate(&self) -> Result<()> {
        validate_identifier("probe-id", &self.probe_id)?;
        validate_identifier("cell-id", &self.cell_id)?;
        validate_digest("candidate-digest", &self.candidate_digest)?;
        validate_digest("runtime-asset-digest", &self.runtime_asset_digest)?;
        validate_digest("runtime-binary-digest", &self.runtime_binary_digest)?;
        validate_digest("generated-schema-digest", &self.generated_schema_digest)?;
        validate_utc_timestamp(&self.collected_at)?;
        if !matches!(
            self.process_location.as_str(),
            "diagnostic-container" | "fake-fixture"
        ) {
            bail!(
                "the low-level probe cannot assert primary-environment placement without a trusted backend proof"
            );
        }
        if self.runtime_version.len() > 64 {
            bail!("runtime-version is too long");
        }
        Version::parse(&self.runtime_version).context("runtime-version must be exact SemVer")?;
        if self.runtime_version != generated::CODEX_VERSION {
            bail!("runtime-version does not match the pinned generated protocol");
        }
        if self.generated_schema_digest != generated::SCHEMA_TREE_SHA256 {
            bail!("generated-schema-digest does not match the pinned generated protocol");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SchemaFileDigest {
    pub path: String,
    pub byte_count: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SchemaTreeDigest {
    pub schema: String,
    pub file_count: u64,
    pub byte_count: u64,
    pub sha256: String,
    pub files: Vec<SchemaFileDigest>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TunnelEndpointReceipt {
    pub schema: String,
    pub family: String,
    pub endpoint: String,
    pub command_digest: String,
    pub executable: ExecutableIdentity,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExecutableIdentity {
    pub path_digest: String,
    pub byte_count: u64,
    pub sha256: String,
}

struct ResolvedCommand {
    program: PathBuf,
    arguments: Vec<OsString>,
    executable: ExecutableIdentity,
    command_digest: String,
    opened_executable: File,
}

pub fn request_cancellation() {
    CANCELLATION_REQUESTED.store(true, Ordering::SeqCst);
}

fn ensure_not_cancelled() -> Result<()> {
    if CANCELLATION_REQUESTED.load(Ordering::SeqCst) {
        bail!("probe operation was cancelled");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
struct Deadline {
    started: Instant,
    work_end: Instant,
    end: Instant,
}

impl Deadline {
    fn new(timeout: Duration) -> Result<Self> {
        if timeout.is_zero() {
            bail!("probe timeout must be positive");
        }
        let started = Instant::now();
        let end = started
            .checked_add(timeout)
            .ok_or_else(|| anyhow!("probe timeout exceeds the platform clock range"))?;
        let cleanup_reserve = MAX_CLEANUP_RESERVE.min(timeout / 4);
        let work_end = end
            .checked_sub(cleanup_reserve)
            .ok_or_else(|| anyhow!("probe timeout cannot reserve cleanup time"))?;
        Ok(Self {
            started,
            work_end,
            end,
        })
    }

    fn remaining(self) -> Result<Duration> {
        Self::remaining_until(self.end)
    }

    fn remaining_work(self) -> Result<Duration> {
        Self::remaining_until(self.work_end)
    }

    fn remaining_until(end: Instant) -> Result<Duration> {
        let now = Instant::now();
        if now >= end {
            bail!("probe deadline expired");
        }
        Ok(end.duration_since(now))
    }

    fn elapsed_millis(self) -> u64 {
        self.started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
}

#[derive(Debug)]
struct ReaderCompletion {
    byte_count: u64,
    sha256: String,
}

#[derive(Clone, Copy, Debug, Default)]
struct HandshakeObservation {
    notifications: u64,
    server_requests: u64,
    lines: u64,
}

#[derive(Debug)]
struct TunnelCompletion {
    stderr: ReaderCompletion,
}

#[derive(Debug)]
enum ProtocolLine {
    Line(Vec<u8>),
    Eof,
    Error(&'static str),
}

struct ProtocolQueue {
    receiver: Receiver<ProtocolLine>,
    queued_bytes: Arc<AtomicUsize>,
}

impl ProtocolQueue {
    fn recv_until(&self, deadline: Deadline) -> Result<ProtocolLine> {
        loop {
            ensure_not_cancelled()?;
            let wait = Duration::from_millis(25).min(deadline.remaining_work()?);
            match self.receiver.recv_timeout(wait) {
                Ok(line) => {
                    if let ProtocolLine::Line(bytes) = &line {
                        self.queued_bytes.fetch_sub(bytes.len(), Ordering::SeqCst);
                    }
                    return Ok(line);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    bail!("app-server protocol reader disconnected")
                }
            }
        }
    }
}

pub struct OneShotRawTunnel {
    listener: TcpListener,
    connector_command: ResolvedCommand,
    excluded_child_environment: Option<OsString>,
    accept_deadline: Deadline,
    session_limit: TunnelSessionLimit,
    receipt: TunnelEndpointReceipt,
}

#[derive(Clone, Copy, Debug)]
enum TunnelSessionLimit {
    FromAccept(Duration),
    Shared(Deadline),
}

impl OneShotRawTunnel {
    pub fn bind(
        connector_command: &[OsString],
        family: TunnelLoopbackFamily,
        startup_timeout: Duration,
        session_timeout: Duration,
    ) -> Result<Self> {
        let accept_deadline = Deadline::new(startup_timeout)?;
        Self::bind_internal(
            connector_command,
            family,
            accept_deadline,
            TunnelSessionLimit::FromAccept(session_timeout),
            None,
        )
    }

    fn bind_internal(
        connector_command: &[OsString],
        family: TunnelLoopbackFamily,
        accept_deadline: Deadline,
        session_limit: TunnelSessionLimit,
        excluded_child_environment: Option<&OsStr>,
    ) -> Result<Self> {
        let connector_command = resolve_command(connector_command)?;
        if let TunnelSessionLimit::FromAccept(session_timeout) = session_limit {
            Deadline::new(session_timeout)?;
        }
        let listener = TcpListener::bind(family.bind_address())
            .with_context(|| format!("bind {} host-loopback raw tunnel", family.as_str()))?;
        let address = listener.local_addr().context("read raw tunnel address")?;
        let command_digest = connector_command.command_digest.clone();
        let executable = connector_command.executable.clone();
        Ok(Self {
            listener,
            connector_command,
            excluded_child_environment: excluded_child_environment.map(OsStr::to_os_string),
            accept_deadline,
            session_limit,
            receipt: TunnelEndpointReceipt {
                schema: TUNNEL_ENDPOINT_SCHEMA.to_owned(),
                family: family.as_str().to_owned(),
                endpoint: format!("ws://{address}"),
                command_digest,
                executable,
            },
        })
    }

    pub fn receipt(&self) -> &TunnelEndpointReceipt {
        &self.receipt
    }

    pub fn run(self) -> Result<StreamSummary> {
        let completion = run_connector_tunnel(
            self.listener,
            self.connector_command,
            self.excluded_child_environment,
            self.accept_deadline,
            self.session_limit,
        )?;
        Ok(StreamSummary {
            byte_count: completion.stderr.byte_count,
            sha256: completion.stderr.sha256,
        })
    }
}

fn protocol_codec(identity: &ProbeIdentity) -> Result<ProtocolCodec> {
    let compatibility = protocol::validate_preconnect(
        &identity.runtime_version,
        &identity.generated_schema_digest,
        generated::PROTOCOL_MAJOR,
        ObservedMethodInventory {
            client_requests: generated::CLIENT_REQUEST_METHODS,
            client_notifications: generated::CLIENT_NOTIFICATION_METHODS,
            server_requests: generated::SERVER_REQUEST_METHODS,
            server_notifications: generated::SERVER_NOTIFICATION_METHODS,
        },
    )?;
    ProtocolCodec::new(compatibility, MAX_PROTOCOL_MESSAGE_BYTES, 1024)
}

fn encode_initialize(codec: &mut ProtocolCodec) -> Result<Vec<u8>> {
    codec.encode_initialize(
        RequestId::Integer(INITIALIZE_REQUEST_ID),
        InitializeParams {
            capabilities: Some(InitializeCapabilities::default()),
            client_info: ClientInfo {
                name: CLIENT_NAME.to_owned(),
                title: Some("Spacesuit WP-001 probe".to_owned()),
                version: env!("CARGO_PKG_VERSION").to_owned(),
            },
        },
    )
}

fn validate_identifier(name: &str, value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 160 {
        bail!("{name} must contain 1 to 160 characters");
    }
    if !value.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/')
    }) {
        bail!("{name} contains a forbidden character");
    }
    Ok(())
}

pub fn validate_token_environment_name(environment_name: &str) -> Result<()> {
    if environment_name.is_empty()
        || environment_name.len() > 128
        || !environment_name.bytes().enumerate().all(|(index, byte)| {
            byte == b'_' || byte.is_ascii_alphabetic() || (index > 0 && byte.is_ascii_digit())
        })
    {
        bail!("token-env must be a bounded environment variable name");
    }
    let reserved = SAFE_CHILD_ENVIRONMENT.iter().any(|reserved| {
        #[cfg(windows)]
        {
            environment_name.eq_ignore_ascii_case(reserved)
        }
        #[cfg(unix)]
        {
            environment_name == *reserved
        }
    });
    if reserved {
        bail!("token-env must not name a reserved child-runtime environment variable");
    }
    Ok(())
}

fn validate_digest(name: &str, value: &str) -> Result<()> {
    let Some(hex_value) = value.strip_prefix("sha256:") else {
        bail!("{name} must use the sha256:<64-lowercase-hex> form");
    };
    if hex_value.len() != 64
        || !hex_value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        bail!("{name} must use the sha256:<64-lowercase-hex> form");
    }
    Ok(())
}

fn validate_utc_timestamp(value: &str) -> Result<()> {
    let bytes = value.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
        || !bytes
            .iter()
            .enumerate()
            .filter(|(index, _)| !matches!(index, 4 | 7 | 10 | 13 | 16 | 19))
            .all(|(_, byte)| byte.is_ascii_digit())
    {
        bail!("collected-at must use YYYY-MM-DDTHH:MM:SSZ");
    }
    let number = |start: usize, end: usize| -> u32 {
        bytes[start..end]
            .iter()
            .fold(0_u32, |value, digit| value * 10 + u32::from(digit - b'0'))
    };
    let year = number(0, 4);
    let month = number(5, 7);
    let day = number(8, 10);
    let hour = number(11, 13);
    let minute = number(14, 16);
    let second = number(17, 19);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    };
    if year == 0 || day == 0 || day > days || hour > 23 || minute > 59 || second > 59 {
        bail!("collected-at is not a valid UTC timestamp");
    }
    Ok(())
}

fn put_u64(hasher: &mut Sha256, value: u64) {
    hasher.update(value.to_be_bytes());
}

fn put_bytes(hasher: &mut Sha256, value: &[u8]) {
    put_u64(hasher, value.len() as u64);
    hasher.update(value);
}

pub fn command_digest(command: &[OsString]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(COMMAND_DOMAIN);
    #[cfg(unix)]
    hasher.update(b"unix-bytes\0");
    #[cfg(windows)]
    hasher.update(b"windows-utf16le\0");
    put_u64(&mut hasher, command.len() as u64);
    for argument in command {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            put_bytes(&mut hasher, argument.as_os_str().as_bytes());
        }
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStrExt;
            let units = argument.encode_wide().collect::<Vec<_>>();
            put_u64(&mut hasher, (units.len() * 2) as u64);
            for unit in units {
                hasher.update(unit.to_le_bytes());
            }
        }
    }
    format!("sha256:{}", hex::encode(hasher.finalize()))
}

fn put_os_str(hasher: &mut Sha256, value: &OsStr) {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        put_bytes(hasher, value.as_bytes());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let units = value.encode_wide().collect::<Vec<_>>();
        put_u64(hasher, (units.len() * 2) as u64);
        for unit in units {
            hasher.update(unit.to_le_bytes());
        }
    }
}

#[cfg(unix)]
fn executable_metadata_matches(opened: &File, path: &Path) -> Result<bool> {
    use std::os::unix::fs::MetadataExt;
    let opened = opened
        .metadata()
        .context("read opened executable identity")?;
    let path = fs::metadata(path).context("read executable path identity")?;
    Ok(opened.dev() == path.dev() && opened.ino() == path.ino() && path.is_file())
}

#[cfg(unix)]
fn schema_metadata_is_reparse(metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink()
}

#[cfg(windows)]
fn schema_metadata_is_reparse(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes()
        & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
        != 0
}

#[cfg(unix)]
fn metadata_same_file(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    left.dev() == right.dev() && left.ino() == right.ino()
}

#[cfg(windows)]
fn metadata_same_file(left: &fs::Metadata, right: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    left.creation_time() == right.creation_time()
        && left.last_write_time() == right.last_write_time()
        && left.file_size() == right.file_size()
}

#[cfg(unix)]
fn open_schema_file_no_follow(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
        .with_context(|| {
            format!(
                "open schema file without following links {}",
                path.display()
            )
        })
}

#[cfg(windows)]
fn open_schema_file_no_follow(path: &Path) -> Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .custom_flags(
            windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT
                | windows_sys::Win32::Storage::FileSystem::FILE_FLAG_SEQUENTIAL_SCAN,
        )
        .open(path)
        .with_context(|| {
            format!(
                "open schema file without traversing a reparse point {}",
                path.display()
            )
        })
}

#[cfg(windows)]
fn executable_metadata_matches(opened: &File, path: &Path) -> Result<bool> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };

    fn identity(file: &File) -> Result<(u32, u64)> {
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        let result = unsafe {
            GetFileInformationByHandle(
                file.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE,
                &mut information,
            )
        };
        if result == 0 {
            return Err(std::io::Error::last_os_error())
                .context("read opened executable file identity");
        }
        Ok((
            information.dwVolumeSerialNumber,
            (u64::from(information.nFileIndexHigh) << 32) | u64::from(information.nFileIndexLow),
        ))
    }

    let current = File::open(path).context("reopen executable path for identity verification")?;
    Ok(identity(opened)? == identity(&current)? && current.metadata()?.is_file())
}

fn resolve_command(command: &[OsString]) -> Result<ResolvedCommand> {
    resolve_command_with_deadline(command, None)
}

fn resolve_command_with_deadline(
    command: &[OsString],
    deadline: Option<Deadline>,
) -> Result<ResolvedCommand> {
    if let Some(deadline) = deadline {
        ensure_not_cancelled()?;
        deadline.remaining_work()?;
    }
    let (program, arguments) = command
        .split_first()
        .ok_or_else(|| anyhow!("probe command is empty"))?;
    let requested = Path::new(program);
    if !requested.is_absolute() {
        bail!("probe child executable must be an absolute path");
    }
    let program = requested
        .canonicalize()
        .context("resolve probe child executable")?;
    let mut opened_executable = File::open(&program).context("open probe child executable")?;
    let metadata = opened_executable
        .metadata()
        .context("read probe child executable metadata")?;
    if !metadata.is_file() {
        bail!("probe child executable is not a regular file");
    }
    if metadata.len() > MAX_EXECUTABLE_BYTES {
        bail!("probe child executable exceeds the diagnostic byte bound");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            bail!("probe child executable has no executable permission bit");
        }
    }
    let mut executable_hasher = Sha256::new();
    let mut observed = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        if let Some(deadline) = deadline {
            ensure_not_cancelled()?;
            deadline.remaining_work()?;
        }
        let count = opened_executable
            .read(&mut buffer)
            .context("hash probe child executable")?;
        if count == 0 {
            break;
        }
        observed = observed
            .checked_add(count as u64)
            .ok_or_else(|| anyhow!("probe child executable byte count overflow"))?;
        if observed > metadata.len() {
            bail!("probe child executable changed while hashing");
        }
        executable_hasher.update(&buffer[..count]);
    }
    if observed != metadata.len() || !executable_metadata_matches(&opened_executable, &program)? {
        bail!("probe child executable changed while binding its identity");
    }
    let executable = ExecutableIdentity {
        path_digest: {
            let mut hasher = Sha256::new();
            hasher.update(b"spacesuit.wp001.executable-path.v1\0");
            put_os_str(&mut hasher, program.as_os_str());
            format!("sha256:{}", hex::encode(hasher.finalize()))
        },
        byte_count: observed,
        sha256: format!("sha256:{}", hex::encode(executable_hasher.finalize())),
    };
    let mut digest = Sha256::new();
    digest.update(b"spacesuit.wp001.resolved-command.v1\0");
    put_os_str(&mut digest, program.as_os_str());
    put_u64(&mut digest, executable.byte_count);
    put_bytes(&mut digest, executable.sha256.as_bytes());
    put_u64(&mut digest, arguments.len() as u64);
    for argument in arguments {
        put_os_str(&mut digest, argument);
    }
    Ok(ResolvedCommand {
        program,
        arguments: arguments.to_vec(),
        executable,
        command_digest: format!("sha256:{}", hex::encode(digest.finalize())),
        opened_executable,
    })
}

fn digest_reader<R: Read>(mut reader: R) -> std::result::Result<ReaderCompletion, &'static str> {
    let mut hasher = Sha256::new();
    let mut byte_count = 0_u64;
    let mut buffer = [0_u8; 16 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                byte_count = byte_count
                    .checked_add(count as u64)
                    .ok_or("stderr byte count overflow")?;
                if byte_count > MAX_STDERR_BYTES {
                    return Err("stderr exceeds the WP-001 bound");
                }
                hasher.update(&buffer[..count]);
            }
            Err(_) => return Err("stderr read failed"),
        }
    }
    Ok(ReaderCompletion {
        byte_count,
        sha256: format!("sha256:{}", hex::encode(hasher.finalize())),
    })
}

fn spawn_digest_reader<R: Read + Send + 'static>(
    reader: R,
) -> Receiver<std::result::Result<ReaderCompletion, &'static str>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = sender.send(digest_reader(reader));
    });
    receiver
}

fn send_protocol_line(
    sender: &mpsc::SyncSender<ProtocolLine>,
    queued_bytes: &AtomicUsize,
    mut line: Vec<u8>,
) -> bool {
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    if line.is_empty() {
        return true;
    }
    let length = line.len();
    if queued_bytes
        .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |current| {
            current
                .checked_add(length)
                .filter(|next| *next <= MAX_PROTOCOL_QUEUED_BYTES)
        })
        .is_err()
    {
        let _ = sender.send(ProtocolLine::Error(
            "app-server protocol queue exceeds the WP-001 byte bound",
        ));
        return false;
    }
    if sender.send(ProtocolLine::Line(line)).is_err() {
        queued_bytes.fetch_sub(length, Ordering::SeqCst);
        return false;
    }
    true
}

fn spawn_protocol_reader<R: Read + Send + 'static>(reader: R) -> ProtocolQueue {
    let (sender, receiver) = mpsc::sync_channel(1);
    let queued_bytes = Arc::new(AtomicUsize::new(0));
    let worker_queued_bytes = Arc::clone(&queued_bytes);
    thread::spawn(move || {
        let mut reader = BufReader::with_capacity(16 * 1024, reader);
        let mut line = Vec::new();
        loop {
            let chunk = match reader.fill_buf() {
                Ok(chunk) => chunk,
                Err(_) => {
                    let _ = sender.send(ProtocolLine::Error("app-server stdout read failed"));
                    return;
                }
            };
            if chunk.is_empty() {
                if !line.is_empty() && !send_protocol_line(&sender, &worker_queued_bytes, line) {
                    return;
                }
                let _ = sender.send(ProtocolLine::Eof);
                return;
            }
            let newline = chunk.iter().position(|byte| *byte == b'\n');
            let count = newline.map_or(chunk.len(), |index| index + 1);
            if line.len().saturating_add(count) > MAX_PROTOCOL_MESSAGE_BYTES + 2 {
                let _ = sender.send(ProtocolLine::Error(
                    "app-server protocol message exceeds the WP-001 bound",
                ));
                return;
            }
            line.extend_from_slice(&chunk[..count]);
            reader.consume(count);
            if newline.is_some() {
                let complete = std::mem::take(&mut line);
                if !send_protocol_line(&sender, &worker_queued_bytes, complete) {
                    return;
                }
            }
        }
    });
    ProtocolQueue {
        receiver,
        queued_bytes,
    }
}

fn write_protocol_line(stdin: &mut ChildStdin, message: &[u8], deadline: Deadline) -> Result<()> {
    deadline.remaining_work()?;
    if message.is_empty() || message.len() > MAX_PROTOCOL_MESSAGE_BYTES {
        bail!("outbound protocol message is outside the configured byte bound");
    }
    stdin.write_all(message).context("write JSON-RPC message")?;
    stdin.write_all(b"\n").context("write JSON-RPC delimiter")?;
    stdin.flush().context("flush JSON-RPC message")?;
    deadline.remaining_work()?;
    Ok(())
}

fn require_bounded_text<'a>(field: &str, value: &'a str, maximum: usize) -> Result<&'a str> {
    if value.is_empty() || value.len() > maximum || value.chars().any(char::is_control) {
        bail!("initialize result field {field} is not bounded text");
    }
    Ok(value)
}

fn json_value_contains_secret(value: &Value, secret: &str) -> bool {
    match value {
        Value::String(text) => text.contains(secret),
        Value::Array(values) => values
            .iter()
            .any(|value| json_value_contains_secret(value, secret)),
        Value::Object(values) => values
            .iter()
            .any(|(key, value)| key.contains(secret) || json_value_contains_secret(value, secret)),
        Value::Null | Value::Bool(_) | Value::Number(_) => false,
    }
}

fn bytes_contain(whole: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && whole.windows(needle.len()).any(|window| window == needle)
}

fn ensure_serialized_value_excludes_secret(value: &Value, secret: &str) -> Result<()> {
    if secret.is_empty() {
        bail!("bearer token must be nonempty before secret scanning");
    }
    if json_value_contains_secret(value, secret) {
        bail!("diagnostic value failed the bearer-token exclusion scan");
    }
    let serialized = serde_json::to_vec(value).context("serialize value for bearer-token scan")?;
    if bytes_contain(&serialized, secret.as_bytes()) {
        bail!("serialized diagnostic failed the bearer-token exclusion scan");
    }
    Ok(())
}

pub fn prove_evidence_excludes_secret(
    evidence: &mut ProbeEvidence,
    bearer_token: Option<&str>,
) -> Result<()> {
    evidence.secret_value_persisted = true;
    if let Some(secret) = bearer_token {
        let value = serde_json::to_value(&*evidence)
            .context("serialize diagnostic for bearer-token scan")?;
        ensure_serialized_value_excludes_secret(&value, secret)?;
    }
    evidence.secret_value_persisted = false;
    if let Some(secret) = bearer_token {
        let value = serde_json::to_value(&*evidence)
            .context("serialize final diagnostic for bearer-token scan")?;
        if let Err(error) = ensure_serialized_value_excludes_secret(&value, secret) {
            evidence.secret_value_persisted = true;
            return Err(error);
        }
    }
    Ok(())
}

fn summarize_initialize_response(
    response: InitializeResponse,
    identity: &ProbeIdentity,
    forbidden_secret: Option<&str>,
    deadline: Deadline,
    observation: HandshakeObservation,
) -> Result<HandshakeSummary> {
    if forbidden_secret.is_some_and(|secret| {
        response.codex_home.0.contains(secret)
            || response.platform_family.contains(secret)
            || response.platform_os.contains(secret)
            || response.user_agent.contains(secret)
    }) {
        bail!("initialize response failed the bearer-token exclusion scan");
    }
    let codex_home = require_bounded_text("codexHome", &response.codex_home.0, 4096)?;
    if !codex_home.starts_with('/') || codex_home.contains('\\') {
        bail!("initialize codexHome is not an absolute environment path");
    }
    require_bounded_text("platformFamily", &response.platform_family, 64)?;
    require_bounded_text("platformOs", &response.platform_os, 64)?;
    let user_agent = require_bounded_text("userAgent", &response.user_agent, 1024)?;
    let expected = format!("{CLIENT_NAME}/{}", identity.runtime_version);
    if user_agent != expected
        && !user_agent
            .strip_prefix(&expected)
            .is_some_and(|suffix| suffix.starts_with(' '))
    {
        bail!("initialize userAgent does not match the pinned runtime version");
    }
    let initialize_response = serde_json::to_value(response)
        .expect("serializing a generated InitializeResponse cannot fail");
    if let Some(secret) = forbidden_secret {
        ensure_serialized_value_excludes_secret(&initialize_response, secret)
            .context("initialize response failed the bearer-token exclusion scan")?;
    }
    let bytes = serde_json::to_vec(&initialize_response)
        .expect("serializing a parsed JSON value cannot fail");
    Ok(HandshakeSummary {
        outcome: "result".to_owned(),
        initialize_response_digest: format!("sha256:{}", hex::encode(Sha256::digest(bytes))),
        notifications_before_initialize: observation.notifications,
        server_requests_before_initialize: observation.server_requests,
        protocol_lines_observed: observation.lines,
        elapsed_millis: deadline.elapsed_millis(),
    })
}

fn classify_until_initialize(
    message: &[u8],
    codec: &mut ProtocolCodec,
    identity: &ProbeIdentity,
    forbidden_secret: Option<&str>,
    deadline: Deadline,
    observation: &mut HandshakeObservation,
) -> Result<Option<HandshakeSummary>> {
    match codec.decode_incoming(message)? {
        IncomingMessage::Success {
            id: RequestId::Integer(INITIALIZE_REQUEST_ID),
            response: ClientSuccessResponse::Initialize(response),
        } => summarize_initialize_response(
            response,
            identity,
            forbidden_secret,
            deadline,
            *observation,
        )
        .map(Some),
        IncomingMessage::Success { .. } => bail!("unexpected typed initialize response"),
        IncomingMessage::Error { .. } => bail!("app-server rejected initialize"),
        IncomingMessage::ServerRequest { .. } => {
            observation.server_requests = observation
                .server_requests
                .checked_add(1)
                .ok_or_else(|| anyhow!("server-request count overflow"))?;
            if observation
                .notifications
                .saturating_add(observation.server_requests)
                > MAX_PREINITIALIZE_MESSAGES
            {
                bail!("too many messages before initialize response");
            }
            Ok(None)
        }
        IncomingMessage::ServerNotification(_) => {
            observation.notifications = observation
                .notifications
                .checked_add(1)
                .ok_or_else(|| anyhow!("notification count overflow"))?;
            if observation
                .notifications
                .saturating_add(observation.server_requests)
                > MAX_PREINITIALIZE_MESSAGES
            {
                bail!("too many messages before initialize response");
            }
            Ok(None)
        }
    }
}

fn environment_names_equal(left: &OsStr, right: &OsStr) -> bool {
    #[cfg(windows)]
    {
        left.to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    }
    #[cfg(unix)]
    {
        left == right
    }
}

fn safe_child_environment(command: &mut Command, excluded_environment: Option<&OsStr>) {
    command.env_clear();
    for name in SAFE_CHILD_ENVIRONMENT {
        if excluded_environment
            .is_some_and(|excluded| environment_names_equal(OsStr::new(name), excluded))
        {
            continue;
        }
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
}

#[cfg(unix)]
fn configure_process_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(unix)]
struct ProcessGroup {
    process_group: libc::pid_t,
}

#[cfg(unix)]
impl ProcessGroup {
    fn attach(child: &Child) -> Result<Self> {
        Ok(Self {
            process_group: child.id() as libc::pid_t,
        })
    }

    fn terminate(&self) -> Result<()> {
        let result = unsafe { libc::kill(-self.process_group, libc::SIGKILL) };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            Ok(())
        } else {
            Err(error).context("terminate probe process group")
        }
    }
}

#[cfg(windows)]
struct ProcessGroup {
    job: windows_sys::Win32::Foundation::HANDLE,
}

#[cfg(windows)]
impl ProcessGroup {
    fn create() -> Result<Self> {
        use windows_sys::Win32::Foundation::{
            GetHandleInformation, HANDLE_FLAG_INHERIT, SetHandleInformation,
        };
        use windows_sys::Win32::System::JobObjects::{
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };

        let job = unsafe {
            windows_sys::Win32::System::JobObjects::CreateJobObjectW(
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if job.is_null() {
            return Err(std::io::Error::last_os_error()).context("create probe job object");
        }
        let inheritance_cleared = unsafe { SetHandleInformation(job, HANDLE_FLAG_INHERIT, 0) };
        let mut handle_flags = 0_u32;
        let flags_read = unsafe { GetHandleInformation(job, &mut handle_flags) };
        if inheritance_cleared == 0 || flags_read == 0 || handle_flags & HANDLE_FLAG_INHERIT != 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(job);
            }
            return Err(error).context("make parent probe Job handle non-inheritable");
        }
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let configured = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if configured == 0 {
            let error = std::io::Error::last_os_error();
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(job);
            }
            return Err(error).context("configure probe job object");
        }
        Ok(Self { job })
    }

    fn assign(&self, child: &Child) -> Result<()> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        let assigned = unsafe {
            AssignProcessToJobObject(
                self.job,
                child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE,
            )
        };
        if assigned == 0 {
            return Err(std::io::Error::last_os_error())
                .context("assign trusted trampoline to probe Job object");
        }
        Ok(())
    }

    fn duplicate_query_handle_into(&self, child: &Child) -> Result<u64> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Foundation::DuplicateHandle;
        use windows_sys::Win32::System::SystemServices::JOB_OBJECT_QUERY;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        let mut remote_handle = std::ptr::null_mut();
        let duplicated = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                self.job,
                child.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE,
                &mut remote_handle,
                JOB_OBJECT_QUERY,
                0,
                0,
            )
        };
        if duplicated == 0 || remote_handle.is_null() {
            return Err(std::io::Error::last_os_error())
                .context("duplicate exact Job handle into trusted trampoline");
        }
        Ok(remote_handle as usize as u64)
    }

    fn terminate(&self) -> Result<()> {
        let terminated =
            unsafe { windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job, 137) };
        if terminated == 0 {
            Err(std::io::Error::last_os_error()).context("terminate probe job object")
        } else {
            Ok(())
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessGroup {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.job);
        }
    }
}

struct ManagedChild {
    child: Child,
    group: ProcessGroup,
}

impl ManagedChild {
    fn spawn(
        command_identity: &ResolvedCommand,
        excluded_environment: Option<&OsStr>,
        deadline: Deadline,
    ) -> Result<Self> {
        spawn_managed_child(command_identity, excluded_environment, deadline)
    }

    fn terminate_tree(&mut self) -> Result<()> {
        self.group.terminate()
    }
}

#[cfg(unix)]
fn spawn_managed_child(
    command_identity: &ResolvedCommand,
    excluded_environment: Option<&OsStr>,
    _deadline: Deadline,
) -> Result<ManagedChild> {
    if !executable_metadata_matches(
        &command_identity.opened_executable,
        &command_identity.program,
    )? {
        bail!("probe child executable identity changed before spawn");
    }
    let mut command = Command::new(&command_identity.program);
    command
        .args(&command_identity.arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    safe_child_environment(&mut command, excluded_environment);
    configure_process_group(&mut command);
    let mut child = command
        .spawn()
        .context("start resolved probe child executable")?;
    if !executable_metadata_matches(
        &command_identity.opened_executable,
        &command_identity.program,
    )? {
        let _ = child.kill();
        let _ = child.wait();
        bail!("probe child executable identity changed during spawn");
    }
    let group = match ProcessGroup::attach(&child) {
        Ok(group) => group,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    Ok(ManagedChild { child, group })
}

#[cfg(windows)]
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct WindowsTrampolineControl {
    job_handle: u64,
    command: Vec<Vec<u16>>,
    executable: ExecutableIdentity,
}

#[cfg(windows)]
fn validate_windows_trampoline_command(command: &[Vec<u16>]) -> Result<()> {
    if command.is_empty() {
        bail!("trusted trampoline command is empty");
    }
    if command.len() > WINDOWS_TRAMPOLINE_COMMAND_MAX_ARGUMENTS {
        bail!("trusted trampoline command has too many arguments");
    }
    let mut total_units = 0_usize;
    for value in command {
        if value.contains(&0) {
            bail!("trusted trampoline command contains an embedded null");
        }
        total_units = total_units
            .checked_add(value.len())
            .ok_or_else(|| anyhow!("trusted trampoline command length overflow"))?;
        if total_units > WINDOWS_TRAMPOLINE_COMMAND_MAX_WIDE_UNITS {
            bail!("trusted trampoline command exceeds its wide-character bound");
        }
    }
    Ok(())
}

#[cfg(windows)]
fn windows_trampoline_control(
    command_identity: &ResolvedCommand,
    remote_job_handle: u64,
) -> Result<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;

    let command = std::iter::once(command_identity.program.as_os_str())
        .chain(command_identity.arguments.iter().map(OsString::as_os_str))
        .map(|value| value.encode_wide().collect::<Vec<_>>())
        .collect::<Vec<_>>();
    validate_windows_trampoline_command(&command)?;
    let payload = serde_json::to_vec(&WindowsTrampolineControl {
        job_handle: remote_job_handle,
        command,
        executable: command_identity.executable.clone(),
    })
    .context("encode trusted trampoline control frame")?;
    if payload.len() > WINDOWS_TRAMPOLINE_CONTROL_MAX_BYTES {
        bail!("trusted trampoline control frame exceeds its byte bound");
    }
    let length = u32::try_from(payload.len()).context("encode trampoline frame length")?;
    let mut frame = Vec::with_capacity(1 + std::mem::size_of::<u32>() + payload.len());
    frame.push(WINDOWS_TRAMPOLINE_GATE);
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

#[cfg(windows)]
fn wait_for_pipe_result<T: Send + 'static>(
    receiver: Receiver<(T, Result<()>)>,
    deadline: Deadline,
    operation: &'static str,
) -> Result<T> {
    loop {
        ensure_not_cancelled()?;
        let wait = Duration::from_millis(25).min(deadline.remaining_work()?);
        match receiver.recv_timeout(wait) {
            Ok((value, result)) => {
                result.with_context(|| operation)?;
                return Ok(value);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("trusted trampoline pipe worker disconnected")
            }
        }
    }
}

#[cfg(windows)]
struct WindowsOwnedHandle(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for WindowsOwnedHandle {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn verify_windows_trampoline_job(remote_job_handle: u64) -> Result<()> {
    use windows_sys::Win32::Foundation::{
        GetHandleInformation, HANDLE_FLAG_INHERIT, SetHandleInformation,
    };
    use windows_sys::Win32::System::JobObjects::{
        JOB_OBJECT_LIMIT_BREAKAWAY_OK, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_BASIC_PROCESS_ID_LIST,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList,
        JobObjectExtendedLimitInformation, QueryInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;

    let raw_handle = usize::try_from(remote_job_handle)
        .context("exact trampoline Job handle does not fit this process")?;
    if raw_handle == 0 || raw_handle == usize::MAX {
        bail!("exact trampoline Job handle is invalid");
    }
    let job = WindowsOwnedHandle(raw_handle as windows_sys::Win32::Foundation::HANDLE);
    let inheritance_cleared = unsafe { SetHandleInformation(job.0, HANDLE_FLAG_INHERIT, 0) };
    if inheritance_cleared == 0 {
        return Err(std::io::Error::last_os_error())
            .context("make exact trampoline Job handle non-inheritable");
    }
    let mut handle_flags = 0_u32;
    let flags_read = unsafe { GetHandleInformation(job.0, &mut handle_flags) };
    if flags_read == 0 {
        return Err(std::io::Error::last_os_error())
            .context("read exact trampoline Job handle flags");
    }
    if handle_flags & HANDLE_FLAG_INHERIT != 0 {
        bail!("exact trampoline Job handle remained inheritable");
    }

    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    let mut returned = 0_u32;
    let queried = unsafe {
        QueryInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            std::ptr::from_mut(&mut limits).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            &mut returned,
        )
    };
    if queried == 0 {
        return Err(std::io::Error::last_os_error()).context("query exact trampoline Job limits");
    }
    if returned as usize != std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() {
        bail!("exact trampoline Job returned an unexpected limit record size");
    }
    let flags = limits.BasicLimitInformation.LimitFlags;
    if flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE == 0
        || flags & (JOB_OBJECT_LIMIT_BREAKAWAY_OK | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK) != 0
    {
        bail!("exact trampoline Job does not have the required containment limits");
    }

    const PROCESS_ID_CAPACITY: usize = 8;
    let required_bytes = std::mem::size_of::<JOBOBJECT_BASIC_PROCESS_ID_LIST>()
        + (PROCESS_ID_CAPACITY - 1) * std::mem::size_of::<usize>();
    let word_count = required_bytes.div_ceil(std::mem::size_of::<usize>());
    let mut process_storage = vec![0_usize; word_count];
    returned = 0;
    let queried = unsafe {
        QueryInformationJobObject(
            job.0,
            JobObjectBasicProcessIdList,
            process_storage.as_mut_ptr().cast(),
            (word_count * std::mem::size_of::<usize>()) as u32,
            &mut returned,
        )
    };
    if queried == 0 {
        return Err(std::io::Error::last_os_error())
            .context("query exact trampoline Job membership");
    }
    let process_list = unsafe {
        &*(process_storage
            .as_ptr()
            .cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>())
    };
    if process_list.NumberOfAssignedProcesses != 1 || process_list.NumberOfProcessIdsInList != 1 {
        bail!("exact trampoline Job membership is not the expected singleton");
    }
    let minimum_returned = std::mem::offset_of!(JOBOBJECT_BASIC_PROCESS_ID_LIST, ProcessIdList)
        + std::mem::size_of::<usize>();
    if (returned as usize) < minimum_returned
        || process_list.ProcessIdList[0] != unsafe { GetCurrentProcessId() } as usize
    {
        bail!("trusted trampoline is not a member of the exact Job object");
    }
    Ok(())
}

#[cfg(windows)]
fn read_windows_trampoline_control() -> Result<WindowsTrampolineControl> {
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    let mut gate = [0_u8; 1];
    stdin
        .read_exact(&mut gate)
        .context("read trusted trampoline assignment gate")?;
    if gate[0] != WINDOWS_TRAMPOLINE_GATE {
        bail!("trusted trampoline assignment gate was invalid");
    }
    let mut encoded_length = [0_u8; std::mem::size_of::<u32>()];
    stdin
        .read_exact(&mut encoded_length)
        .context("read trusted trampoline control-frame length")?;
    let length = u32::from_le_bytes(encoded_length) as usize;
    if length == 0 || length > WINDOWS_TRAMPOLINE_CONTROL_MAX_BYTES {
        bail!("trusted trampoline control-frame length is invalid");
    }
    let mut payload = vec![0_u8; length];
    stdin
        .read_exact(&mut payload)
        .context("read trusted trampoline control-frame payload")?;
    let control: WindowsTrampolineControl =
        serde_json::from_slice(&payload).context("decode trusted trampoline control frame")?;
    validate_windows_trampoline_command(&control.command)?;
    verify_windows_trampoline_job(control.job_handle)?;
    Ok(control)
}

#[cfg(windows)]
pub fn run_windows_job_trampoline() -> Result<bool> {
    use std::os::windows::ffi::OsStringExt;

    let control = read_windows_trampoline_control()?;
    let command = control
        .command
        .into_iter()
        .map(|value| OsString::from_wide(&value))
        .collect::<Vec<_>>();
    let resolved = resolve_command(&command).context("resolve trampoline target command")?;
    if resolved.executable != control.executable {
        bail!("trampoline target executable does not match its bound identity");
    }
    if !executable_metadata_matches(&resolved.opened_executable, &resolved.program)? {
        bail!("trampoline target executable identity changed before spawn");
    }

    {
        let stderr = std::io::stderr();
        let mut stderr = stderr.lock();
        stderr
            .write_all(WINDOWS_TRAMPOLINE_ACK)
            .and_then(|()| stderr.flush())
            .context("acknowledge trusted trampoline control frame")?;
    }

    let mut command = Command::new(&resolved.program);
    command
        .args(&resolved.arguments)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());
    safe_child_environment(&mut command, None);
    let mut child = command
        .spawn()
        .context("start trampoline target executable")?;
    if !executable_metadata_matches(&resolved.opened_executable, &resolved.program)? {
        let _ = child.kill();
        let _ = child.wait();
        bail!("trampoline target executable identity changed during spawn");
    }
    Ok(child
        .wait()
        .context("wait for trampoline target executable")?
        .success())
}

#[cfg(windows)]
fn send_windows_trampoline_control(
    stdin: ChildStdin,
    frame: Vec<u8>,
    deadline: Deadline,
) -> Result<ChildStdin> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut stdin = stdin;
        let result = stdin
            .write_all(&frame)
            .and_then(|()| stdin.flush())
            .context("write trusted trampoline control frame");
        let _ = sender.send((stdin, result));
    });
    wait_for_pipe_result(receiver, deadline, "send trusted trampoline control frame")
}

#[cfg(windows)]
fn receive_windows_trampoline_ack(
    stderr: std::process::ChildStderr,
    deadline: Deadline,
) -> Result<std::process::ChildStderr> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut stderr = stderr;
        let mut observed = [0_u8; WINDOWS_TRAMPOLINE_ACK.len()];
        let result = stderr
            .read_exact(&mut observed)
            .context("read trusted trampoline acknowledgement")
            .and_then(|()| {
                if observed == *WINDOWS_TRAMPOLINE_ACK {
                    Ok(())
                } else {
                    bail!("trusted trampoline acknowledgement was invalid")
                }
            });
        let _ = sender.send((stderr, result));
    });
    wait_for_pipe_result(
        receiver,
        deadline,
        "receive trusted trampoline acknowledgement",
    )
}

#[cfg(windows)]
fn spawn_managed_child(
    command_identity: &ResolvedCommand,
    excluded_environment: Option<&OsStr>,
    deadline: Deadline,
) -> Result<ManagedChild> {
    if !executable_metadata_matches(
        &command_identity.opened_executable,
        &command_identity.program,
    )? {
        bail!("probe child executable identity changed before trampoline launch");
    }
    let group = ProcessGroup::create()?;
    let current_executable = std::env::current_exe()
        .context("resolve trusted trampoline executable")?
        .canonicalize()
        .context("canonicalize trusted trampoline executable")?;
    let trampoline_command = vec![
        current_executable.into_os_string(),
        OsString::from("__windows-job-trampoline"),
    ];
    let trampoline_identity = resolve_command_with_deadline(&trampoline_command, Some(deadline))
        .context("bind trusted trampoline executable")?;
    if !executable_metadata_matches(
        &trampoline_identity.opened_executable,
        &trampoline_identity.program,
    )? {
        bail!("trusted trampoline executable identity changed before spawn");
    }
    let mut command = Command::new(&trampoline_identity.program);
    command
        .args(&trampoline_identity.arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    safe_child_environment(&mut command, excluded_environment);
    let mut child = command
        .spawn()
        .context("start trusted Windows Job trampoline")?;
    if !executable_metadata_matches(
        &trampoline_identity.opened_executable,
        &trampoline_identity.program,
    )? {
        let _ = child.kill();
        let _ = child.wait();
        bail!("trusted trampoline executable identity changed during spawn");
    }
    if let Err(error) = group.assign(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let mut managed = ManagedChild { child, group };
    let remote_job_handle = match managed.group.duplicate_query_handle_into(&managed.child) {
        Ok(handle) => handle,
        Err(error) => {
            terminate_and_reap(&mut managed, deadline)
                .context("clean up trusted trampoline after Job-handle duplication failed")?;
            return Err(error);
        }
    };
    let control = match windows_trampoline_control(command_identity, remote_job_handle) {
        Ok(control) => control,
        Err(error) => {
            terminate_and_reap(&mut managed, deadline)
                .context("clean up trusted trampoline after control encoding failed")?;
            return Err(error);
        }
    };
    let stdin = managed
        .child
        .stdin
        .take()
        .context("trusted trampoline stdin unavailable")?;
    let stderr = managed
        .child
        .stderr
        .take()
        .context("trusted trampoline stderr unavailable")?;
    let result = (|| -> Result<(ChildStdin, std::process::ChildStderr)> {
        let stdin = send_windows_trampoline_control(stdin, control, deadline)?;
        let stderr = receive_windows_trampoline_ack(stderr, deadline)?;
        Ok((stdin, stderr))
    })();
    match result {
        Ok((stdin, stderr)) => {
            managed.child.stdin = Some(stdin);
            managed.child.stderr = Some(stderr);
            Ok(managed)
        }
        Err(error) => {
            terminate_and_reap(&mut managed, deadline)
                .context("clean up failed trusted trampoline")?;
            Err(error)
        }
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        let _ = self.group.terminate();
        let _ = self.child.kill();
        let _ = self.child.try_wait();
    }
}

fn poll_child_until_internal(
    child: &mut Child,
    end: Instant,
    observe_cancellation: bool,
) -> Result<Option<ExitStatus>> {
    loop {
        if observe_cancellation {
            ensure_not_cancelled()?;
        }
        if let Some(status) = child.try_wait().context("poll probe child")? {
            return Ok(Some(status));
        }
        let now = Instant::now();
        if now >= end {
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(10).min(end.duration_since(now)));
    }
}

fn poll_child_until(child: &mut Child, end: Instant) -> Result<Option<ExitStatus>> {
    poll_child_until_internal(child, end, true)
}

fn terminate_and_reap(child: &mut ManagedChild, deadline: Deadline) -> Result<ExitStatus> {
    child.terminate_tree()?;
    poll_child_until_internal(&mut child.child, deadline.end, false)?
        .ok_or_else(|| anyhow!("probe child did not terminate before the deadline"))
}

fn finish_stdio_child(child: &mut ManagedChild, deadline: Deadline) -> Result<()> {
    let grace_end = Instant::now()
        .checked_add(CHILD_EXIT_GRACE)
        .map_or(deadline.end, |candidate| candidate.min(deadline.end));
    let status = match poll_child_until(&mut child.child, grace_end) {
        Ok(status) => status,
        Err(error) => {
            terminate_and_reap(child, deadline)
                .context("clean up app-server after cancellation")?;
            return Err(error);
        }
    };
    if let Some(status) = status {
        child.group.terminate()?;
        if status.success() {
            return Ok(());
        }
        bail!("app-server command exited unsuccessfully after initialize");
    }
    terminate_and_reap(child, deadline)?;
    Ok(())
}

fn recv_reader_completion(
    receiver: &Receiver<std::result::Result<ReaderCompletion, &'static str>>,
    deadline: Deadline,
) -> Result<ReaderCompletion> {
    if let Ok(result) = receiver.try_recv() {
        return result.map_err(anyhow::Error::msg);
    }
    loop {
        ensure_not_cancelled()?;
        let wait = Duration::from_millis(25).min(deadline.remaining()?);
        match receiver.recv_timeout(wait) {
            Ok(result) => return result.map_err(anyhow::Error::msg),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("stderr reader disconnected before completion")
            }
        }
    }
}

fn passed_evidence(
    identity: &ProbeIdentity,
    transport: TransportKind,
    command_digest: String,
    executable: Option<ExecutableIdentity>,
    handshake: HandshakeSummary,
    stderr: Option<ReaderCompletion>,
) -> ProbeEvidence {
    ProbeEvidence {
        schema: PROBE_SCHEMA.to_owned(),
        probe_id: identity.probe_id.clone(),
        cell_id: identity.cell_id.clone(),
        candidate_digest: identity.candidate_digest.clone(),
        collected_at: identity.collected_at.clone(),
        status: ProbeStatus::Passed,
        transport,
        command_digest,
        executable,
        process_location: identity.process_location.clone(),
        runtime_version: identity.runtime_version.clone(),
        runtime_asset_digest: identity.runtime_asset_digest.clone(),
        runtime_binary_digest: identity.runtime_binary_digest.clone(),
        generated_schema_digest: identity.generated_schema_digest.clone(),
        handshake: Some(handshake),
        stderr: stderr.map(|summary| StreamSummary {
            byte_count: summary.byte_count,
            sha256: summary.sha256,
        }),
        raw_protocol_persisted: false,
        secret_value_persisted: true,
        failure_code: None,
    }
}

pub fn run_stdio_probe(
    command: &[OsString],
    identity: &ProbeIdentity,
    timeout: Duration,
) -> Result<ProbeEvidence> {
    identity.validate()?;
    let resolved_command = resolve_command(command).context("resolve stdio probe command")?;
    let mut codec = protocol_codec(identity)?;
    let initialize = encode_initialize(&mut codec)?;
    let deadline = Deadline::new(timeout)?;
    let digest = resolved_command.command_digest.clone();
    let executable = resolved_command.executable.clone();
    let mut child = ManagedChild::spawn(&resolved_command, None, deadline)?;
    let mut stdin = child
        .child
        .stdin
        .take()
        .context("app-server stdin unavailable")?;
    let stdout = child
        .child
        .stdout
        .take()
        .context("app-server stdout unavailable")?;
    let stderr = child
        .child
        .stderr
        .take()
        .context("app-server stderr unavailable")?;
    let protocol = spawn_protocol_reader(stdout);
    let stderr_completion = spawn_digest_reader(stderr);

    let handshake_attempt = (|| -> Result<HandshakeSummary> {
        write_protocol_line(&mut stdin, &initialize, deadline)?;
        let mut observation = HandshakeObservation::default();
        let summary = loop {
            let item = protocol.recv_until(deadline)?;
            match item {
                ProtocolLine::Line(line) => {
                    observation.lines = observation
                        .lines
                        .checked_add(1)
                        .ok_or_else(|| anyhow!("protocol line count overflow"))?;
                    if let Some(summary) = classify_until_initialize(
                        &line,
                        &mut codec,
                        identity,
                        None,
                        deadline,
                        &mut observation,
                    )? {
                        break summary;
                    }
                }
                ProtocolLine::Eof => bail!("app-server stdout closed before initialize response"),
                ProtocolLine::Error(error) => bail!(error),
            }
        };
        let initialized = codec.encode_initialized()?;
        write_protocol_line(&mut stdin, &initialized, deadline)?;
        Ok(summary)
    })();
    drop(stdin);

    let handshake = match handshake_attempt {
        Ok(handshake) => handshake,
        Err(error) => {
            terminate_and_reap(&mut child, deadline)
                .context("clean up app-server after a failed initialize handshake")?;
            return Err(error);
        }
    };
    finish_stdio_child(&mut child, deadline)?;
    let stderr = recv_reader_completion(&stderr_completion, deadline)?;
    Ok(passed_evidence(
        identity,
        TransportKind::Stdio,
        digest,
        Some(executable),
        handshake,
        Some(stderr),
    ))
}

fn validate_loopback_websocket(url: &Url) -> Result<SocketAddr> {
    if url.scheme() != "ws" {
        bail!("WP-001 WebSocket probe requires ws:// loopback transport");
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        bail!("WebSocket URL must not contain credentials, query, or fragment");
    }
    let address: IpAddr = match url.host() {
        Some(Host::Ipv4(address)) => IpAddr::V4(address),
        Some(Host::Ipv6(address)) => IpAddr::V6(address),
        _ => bail!("WebSocket host must be a literal loopback address"),
    };
    if !address.is_loopback() {
        bail!("WebSocket host must be a literal loopback address");
    }
    let port = url
        .port()
        .ok_or_else(|| anyhow!("WebSocket URL must contain an explicit port"))?;
    Ok(SocketAddr::new(address, port))
}

fn set_stream_deadline(stream: &TcpStream, deadline: Deadline) -> Result<()> {
    let remaining = deadline.remaining()?;
    stream
        .set_read_timeout(Some(remaining))
        .context("set WebSocket read deadline")?;
    stream
        .set_write_timeout(Some(remaining))
        .context("set WebSocket write deadline")?;
    Ok(())
}

fn set_stream_work_deadline(stream: &TcpStream, deadline: Deadline) -> Result<()> {
    let remaining = deadline.remaining_work()?;
    stream
        .set_read_timeout(Some(remaining))
        .context("set WebSocket read deadline")?;
    stream
        .set_write_timeout(Some(remaining))
        .context("set WebSocket write deadline")?;
    Ok(())
}

struct StreamDeadlineGuard {
    cancel: mpsc::Sender<()>,
    worker: Option<thread::JoinHandle<()>>,
}

impl StreamDeadlineGuard {
    fn spawn(stream: &TcpStream, end: Instant) -> Result<Self> {
        let remaining = Deadline::remaining_until(end)?;
        let control = stream
            .try_clone()
            .context("clone stream for absolute deadline guard")?;
        let (cancel, receiver) = mpsc::channel();
        let worker = thread::spawn(move || {
            let started = Instant::now();
            loop {
                if CANCELLATION_REQUESTED.load(Ordering::SeqCst) {
                    let _ = control.shutdown(Shutdown::Both);
                    return;
                }
                let elapsed = started.elapsed();
                if elapsed >= remaining {
                    let _ = control.shutdown(Shutdown::Both);
                    return;
                }
                match receiver.recv_timeout(Duration::from_millis(25).min(remaining - elapsed)) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
        Ok(Self {
            cancel,
            worker: Some(worker),
        })
    }
}

impl Drop for StreamDeadlineGuard {
    fn drop(&mut self) {
        let _ = self.cancel.send(());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn close_websocket(socket: &mut WebSocket<TcpStream>, deadline: Deadline) -> Result<()> {
    set_stream_deadline(socket.get_ref(), deadline)?;
    socket
        .close(None)
        .context("start WebSocket close handshake")?;
    loop {
        set_stream_deadline(socket.get_ref(), deadline)?;
        match socket.read() {
            Ok(Message::Close(_)) => {
                set_stream_deadline(socket.get_ref(), deadline)?;
                socket.flush().context("flush WebSocket close response")?;
                return Ok(());
            }
            Ok(Message::Ping(data)) => {
                set_stream_deadline(socket.get_ref(), deadline)?;
                socket
                    .send(Message::Pong(data))
                    .context("answer WebSocket ping during close")?;
            }
            Ok(_) => continue,
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => {
                return Ok(());
            }
            Err(tungstenite::Error::Protocol(
                tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
            )) => return Ok(()),
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::BrokenPipe
                        | std::io::ErrorKind::ConnectionAborted
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::UnexpectedEof
                ) =>
            {
                return Ok(());
            }
            Err(error) => return Err(error).context("complete WebSocket close handshake"),
        }
    }
}

fn shutdown_websocket_transport(stream: &TcpStream) -> Result<()> {
    match stream.shutdown(Shutdown::Both) {
        Ok(()) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotConnected
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            Ok(())
        }
        Err(error) => Err(error).context("close WebSocket transport after the close handshake"),
    }
}

fn websocket_config() -> WebSocketConfig {
    WebSocketConfig::default()
        .read_buffer_size(16 * 1024)
        .write_buffer_size(16 * 1024)
        .max_write_buffer_size(256 * 1024)
        .max_message_size(Some(MAX_PROTOCOL_MESSAGE_BYTES))
        .max_frame_size(Some(MAX_PROTOCOL_MESSAGE_BYTES))
}

pub fn run_websocket_probe(
    url: &str,
    bearer_token: &str,
    identity: &ProbeIdentity,
    timeout: Duration,
) -> Result<ProbeEvidence> {
    identity.validate()?;
    let codec = protocol_codec(identity)?;
    let deadline = Deadline::new(timeout)?;
    run_websocket_probe_with_deadline(url, bearer_token, identity, codec, deadline)
}

fn run_websocket_probe_with_deadline(
    url: &str,
    bearer_token: &str,
    identity: &ProbeIdentity,
    mut codec: ProtocolCodec,
    deadline: Deadline,
) -> Result<ProbeEvidence> {
    identity.validate()?;
    if bearer_token.is_empty() || bearer_token.len() > 8192 {
        bail!("WebSocket bearer token must be bounded nonempty text");
    }
    let initialize = String::from_utf8(encode_initialize(&mut codec)?)
        .context("generated initialize request is not UTF-8")?;
    let parsed = Url::parse(url).context("parse WebSocket URL")?;
    let address = validate_loopback_websocket(&parsed)?;
    let mut request = parsed
        .as_str()
        .into_client_request()
        .context("construct WebSocket request")?;
    request.headers_mut().insert(
        AUTHORIZATION,
        format!("Bearer {bearer_token}")
            .parse()
            .context("construct bearer authorization header")?,
    );

    let stream = TcpStream::connect_timeout(&address, deadline.remaining_work()?)
        .context("connect validated loopback WebSocket address")?;
    stream
        .set_nodelay(true)
        .context("configure loopback WebSocket stream")?;
    set_stream_work_deadline(&stream, deadline)?;
    let work_guard = StreamDeadlineGuard::spawn(&stream, deadline.work_end)?;
    let (mut socket, _) = client_with_config(request, stream, Some(websocket_config()))
        .map_err(|_| anyhow!("authenticated loopback WebSocket handshake failed"))?;

    set_stream_work_deadline(socket.get_ref(), deadline)?;
    socket
        .send(Message::Text(initialize.into()))
        .context("send initialize request")?;
    let mut observation = HandshakeObservation::default();
    let handshake = loop {
        set_stream_work_deadline(socket.get_ref(), deadline)?;
        let message = socket.read().context("read WebSocket app-server message")?;
        let bytes = match message {
            Message::Text(text) => text.as_bytes().to_vec(),
            Message::Binary(_) => bail!("app-server emitted a binary JSON-RPC WebSocket frame"),
            Message::Ping(data) => {
                set_stream_work_deadline(socket.get_ref(), deadline)?;
                socket
                    .send(Message::Pong(data))
                    .context("answer WebSocket ping")?;
                continue;
            }
            Message::Pong(_) => continue,
            Message::Close(_) => bail!("WebSocket closed before initialize response"),
            _ => continue,
        };
        observation.lines = observation
            .lines
            .checked_add(1)
            .ok_or_else(|| anyhow!("WebSocket message count overflow"))?;
        if observation.lines > MAX_PREINITIALIZE_MESSAGES + 1 {
            bail!("too many WebSocket messages before initialize response");
        }
        if let Some(summary) = classify_until_initialize(
            &bytes,
            &mut codec,
            identity,
            Some(bearer_token),
            deadline,
            &mut observation,
        )? {
            break summary;
        }
    };
    let initialized = String::from_utf8(codec.encode_initialized()?)
        .context("generated initialized notification is not UTF-8")?;
    set_stream_work_deadline(socket.get_ref(), deadline)?;
    socket
        .send(Message::Text(initialized.into()))
        .context("send initialized notification")?;
    drop(work_guard);
    let close_guard = StreamDeadlineGuard::spawn(socket.get_ref(), deadline.end)?;
    close_websocket(&mut socket, deadline)?;
    drop(close_guard);
    shutdown_websocket_transport(socket.get_ref())?;
    Ok(passed_evidence(
        identity,
        TransportKind::Websocket,
        format!(
            "sha256:{}",
            hex::encode(Sha256::digest(b"authenticated-loopback-websocket-v2"))
        ),
        None,
        handshake,
        None,
    ))
}

fn accept_with_deadline(listener: &TcpListener, deadline: Deadline) -> Result<TcpStream> {
    listener
        .set_nonblocking(true)
        .context("make loopback tunnel listener nonblocking")?;
    loop {
        ensure_not_cancelled()?;
        match listener.accept() {
            Ok((stream, address)) => {
                if !address.ip().is_loopback() {
                    bail!("raw tunnel received a non-loopback client");
                }
                stream
                    .set_nonblocking(false)
                    .context("make accepted loopback tunnel stream blocking")?;
                set_stream_deadline(&stream, deadline)?;
                return Ok(stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                let remaining = deadline.remaining_work()?;
                thread::sleep(Duration::from_millis(10).min(remaining));
            }
            Err(error) => return Err(error).context("accept loopback tunnel client"),
        }
    }
}

fn spawn_client_to_connector(
    mut reader: TcpStream,
    mut writer: ChildStdin,
) -> Receiver<std::result::Result<u64, &'static str>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let result =
            std::io::copy(&mut reader, &mut writer).map_err(|_| "raw tunnel byte copy failed");
        let _ = writer.flush();
        drop(writer);
        let _ = sender.send(result);
    });
    receiver
}

fn spawn_connector_to_client<R: Read + Send + 'static>(
    mut reader: R,
    mut writer: TcpStream,
) -> Receiver<std::result::Result<u64, &'static str>> {
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let result =
            std::io::copy(&mut reader, &mut writer).map_err(|_| "raw tunnel byte copy failed");
        let _ = writer.flush();
        let _ = writer.shutdown(Shutdown::Write);
        let _ = sender.send(result);
    });
    receiver
}

fn recv_copy_completion(
    receiver: &Receiver<std::result::Result<u64, &'static str>>,
    deadline: Deadline,
) -> Result<u64> {
    if let Ok(result) = receiver.try_recv() {
        return result.map_err(anyhow::Error::msg);
    }
    loop {
        ensure_not_cancelled()?;
        let wait = Duration::from_millis(25).min(deadline.remaining()?);
        match receiver.recv_timeout(wait) {
            Ok(result) => return result.map_err(anyhow::Error::msg),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                bail!("raw tunnel copy worker disconnected")
            }
        }
    }
}

fn run_connector_tunnel(
    listener: TcpListener,
    connector_command: ResolvedCommand,
    excluded_child_environment: Option<OsString>,
    accept_deadline: Deadline,
    session_limit: TunnelSessionLimit,
) -> Result<TunnelCompletion> {
    let client = accept_with_deadline(&listener, accept_deadline)?;
    drop(listener);
    let deadline = match session_limit {
        TunnelSessionLimit::FromAccept(timeout) => Deadline::new(timeout)?,
        TunnelSessionLimit::Shared(deadline) => deadline,
    };
    ensure_not_cancelled()?;
    let mut child = ManagedChild::spawn(
        &connector_command,
        excluded_child_environment.as_deref(),
        deadline,
    )?;
    let child_stdin = child
        .child
        .stdin
        .take()
        .context("connector stdin unavailable")?;
    let child_stdout = child
        .child
        .stdout
        .take()
        .context("connector stdout unavailable")?;
    let child_stderr = child
        .child
        .stderr
        .take()
        .context("connector stderr unavailable")?;
    let client_read = client.try_clone().context("clone tunnel client stream")?;
    let client_control = client
        .try_clone()
        .context("clone tunnel client control stream")?;
    let client_write = client;

    let inbound = spawn_client_to_connector(client_read, child_stdin);
    let outbound = spawn_connector_to_client(BufReader::new(child_stdout), client_write);
    let stderr = spawn_digest_reader(child_stderr);

    let status = match poll_child_until(&mut child.child, deadline.work_end) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = client_control.shutdown(Shutdown::Both);
            terminate_and_reap(&mut child, deadline)
                .context("connector timed out and process-tree cleanup could not be proven")?;
            bail!("connector exceeded the raw tunnel session deadline");
        }
        Err(error) => {
            let _ = client_control.shutdown(Shutdown::Both);
            terminate_and_reap(&mut child, deadline)
                .context("connector failed and process-tree cleanup could not be proven")?;
            return Err(error);
        }
    };
    child.group.terminate()?;
    if !status.success() {
        let _ = client_control.shutdown(Shutdown::Both);
        bail!("connector exited unsuccessfully: {status}");
    }
    let result = (|| -> Result<ReaderCompletion> {
        recv_copy_completion(&outbound, deadline)?;
        let _ = client_control.shutdown(Shutdown::Read);
        recv_copy_completion(&inbound, deadline)?;
        recv_reader_completion(&stderr, deadline)
    })();
    let _ = client_control.shutdown(Shutdown::Both);
    let stderr = result?;
    Ok(TunnelCompletion { stderr })
}

pub fn run_tunneled_websocket_probe(
    connector_command: &[OsString],
    bearer_token: &str,
    token_environment_name: &str,
    identity: &ProbeIdentity,
    family: TunnelLoopbackFamily,
    timeout: Duration,
) -> Result<ProbeEvidence> {
    identity.validate()?;
    validate_token_environment_name(token_environment_name)?;
    let codec = protocol_codec(identity)?;
    let deadline = Deadline::new(timeout)?;
    let tunnel = OneShotRawTunnel::bind_internal(
        connector_command,
        family,
        deadline,
        TunnelSessionLimit::Shared(deadline),
        Some(OsStr::new(token_environment_name)),
    )?;
    let endpoint = tunnel.receipt().endpoint.clone();
    let connector_digest = tunnel.receipt().command_digest.clone();
    let connector_executable = tunnel.receipt().executable.clone();
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = sender.send(tunnel.run());
    });
    let probe_result =
        run_websocket_probe_with_deadline(&endpoint, bearer_token, identity, codec, deadline);
    let tunnel_result = match receiver.try_recv() {
        Ok(result) => result,
        Err(mpsc::TryRecvError::Empty) => receiver
            .recv_timeout(deadline.remaining()?)
            .map_err(|_| anyhow!("raw tunnel worker did not finish before the deadline"))?,
        Err(mpsc::TryRecvError::Disconnected) => bail!("raw tunnel worker disconnected"),
    };
    let stderr = tunnel_result?;
    let mut evidence = probe_result?;
    evidence.command_digest = connector_digest;
    evidence.executable = Some(connector_executable);
    evidence.stderr = Some(stderr);
    Ok(evidence)
}

pub fn schema_tree_digest(root: &Path) -> Result<SchemaTreeDigest> {
    let requested_root_metadata = fs::symlink_metadata(root)
        .with_context(|| format!("inspect schema root {}", root.display()))?;
    if schema_metadata_is_reparse(&requested_root_metadata) {
        bail!("schema root must not be a symbolic link or reparse point");
    }
    let root = root
        .canonicalize()
        .with_context(|| format!("resolve schema directory {}", root.display()))?;
    if !root.is_dir() {
        bail!("schema path is not a directory: {}", root.display());
    }
    let mut pending = vec![root.clone()];
    let mut paths: Vec<(String, PathBuf)> = Vec::new();
    let mut entries = 0_usize;
    while let Some(directory) = pending.pop() {
        let directory_metadata = fs::symlink_metadata(&directory)
            .with_context(|| format!("inspect schema directory {}", directory.display()))?;
        if schema_metadata_is_reparse(&directory_metadata) || !directory_metadata.is_dir() {
            bail!("schema directory changed type or became a reparse point");
        }
        for entry in fs::read_dir(&directory)
            .with_context(|| format!("read schema directory {}", directory.display()))?
        {
            entries = entries
                .checked_add(1)
                .ok_or_else(|| anyhow!("schema entry count overflow"))?;
            if entries > MAX_SCHEMA_ENTRIES {
                bail!("schema tree exceeds the entry bound");
            }
            let entry = entry.context("read schema directory entry")?;
            let file_type = entry.file_type().context("read schema entry type")?;
            let path = entry.path();
            let path_metadata = fs::symlink_metadata(&path)
                .with_context(|| format!("inspect schema entry {}", path.display()))?;
            if file_type.is_symlink() || schema_metadata_is_reparse(&path_metadata) {
                bail!(
                    "schema tree contains a symbolic link or reparse point: {}",
                    path.display()
                );
            }
            if file_type.is_dir() {
                pending.push(path);
                continue;
            }
            if !file_type.is_file() {
                bail!(
                    "schema tree contains a non-regular entry: {}",
                    path.display()
                );
            }
            if paths.len() >= MAX_SCHEMA_FILES {
                bail!("schema tree exceeds the file-count bound");
            }
            let relative = path
                .strip_prefix(&root)
                .expect("walked path must remain under canonical root");
            let mut components = Vec::new();
            for component in relative.components() {
                let value = component
                    .as_os_str()
                    .to_str()
                    .ok_or_else(|| anyhow!("schema path is not portable UTF-8"))?;
                if value.is_empty() || value.len() > 255 {
                    bail!("schema path component is outside the portable bound");
                }
                components.push(value);
            }
            let portable = components.join("/");
            if portable.is_empty() || portable.len() > 4096 {
                bail!("schema relative path is outside the portable bound");
            }
            paths.push((portable, path));
        }
    }
    paths.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
    if paths.is_empty() {
        bail!("schema tree is empty");
    }

    let mut aggregate = Sha256::new();
    aggregate.update(SCHEMA_TREE_DOMAIN);
    put_u64(&mut aggregate, paths.len() as u64);
    let mut files = Vec::with_capacity(paths.len());
    let mut tree_bytes = 0_u64;
    for (relative, path) in paths {
        let path_metadata = fs::symlink_metadata(&path)
            .with_context(|| format!("inspect schema file {}", path.display()))?;
        if schema_metadata_is_reparse(&path_metadata) || !path_metadata.is_file() {
            bail!(
                "schema file changed type before hashing: {}",
                path.display()
            );
        }
        let mut file = open_schema_file_no_follow(&path)?;
        let metadata = file
            .metadata()
            .with_context(|| format!("read schema metadata {}", path.display()))?;
        if !metadata.is_file()
            || schema_metadata_is_reparse(&metadata)
            || !metadata_same_file(&path_metadata, &metadata)
        {
            bail!(
                "schema entry changed type while hashing: {}",
                path.display()
            );
        }
        let length = metadata.len();
        if length > MAX_SCHEMA_FILE_BYTES {
            bail!("schema file exceeds the per-file bound: {}", path.display());
        }
        tree_bytes = tree_bytes
            .checked_add(length)
            .ok_or_else(|| anyhow!("schema tree byte count overflow"))?;
        if tree_bytes > MAX_SCHEMA_TREE_BYTES {
            bail!("schema tree exceeds the aggregate byte bound");
        }
        put_bytes(&mut aggregate, relative.as_bytes());
        put_u64(&mut aggregate, length);
        let mut file_digest = Sha256::new();
        let mut observed = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = file
                .read(&mut buffer)
                .with_context(|| format!("read schema file {}", path.display()))?;
            if count == 0 {
                break;
            }
            observed = observed
                .checked_add(count as u64)
                .ok_or_else(|| anyhow!("schema file byte count overflow"))?;
            if observed > length {
                bail!("schema file changed while hashing: {}", path.display());
            }
            aggregate.update(&buffer[..count]);
            file_digest.update(&buffer[..count]);
        }
        if observed != length {
            bail!("schema file changed while hashing: {}", path.display());
        }
        let after = file
            .metadata()
            .with_context(|| format!("recheck schema file {}", path.display()))?;
        if !metadata_same_file(&metadata, &after)
            || after.len() != length
            || metadata.modified().ok() != after.modified().ok()
        {
            bail!("schema file changed while hashing: {}", path.display());
        }
        files.push(SchemaFileDigest {
            path: relative,
            byte_count: length,
            sha256: format!("sha256:{}", hex::encode(file_digest.finalize())),
        });
    }
    Ok(SchemaTreeDigest {
        schema: "spacesuit.wp001.schema-tree/v1".to_owned(),
        file_count: files.len() as u64,
        byte_count: tree_bytes,
        sha256: format!("sha256:{}", hex::encode(aggregate.finalize())),
        files,
    })
}

pub struct JsonOutputReservation {
    target: PathBuf,
    temporary: PathBuf,
    file: Option<File>,
    published: bool,
}

impl Drop for JsonOutputReservation {
    fn drop(&mut self) {
        if !self.published {
            let _ = fs::remove_file(&self.temporary);
        }
    }
}

fn sync_parent_directory(parent: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        File::open(parent)
            .with_context(|| format!("open output directory {}", parent.display()))?
            .sync_all()
            .with_context(|| format!("sync output directory {}", parent.display()))?;
    }
    #[cfg(windows)]
    let _ = parent;
    Ok(())
}

pub fn reserve_json_output(path: &Path) -> Result<JsonOutputReservation> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("output path has no parent"))?;
    if !parent.is_dir() {
        bail!("output parent is not an existing directory");
    }
    match fs::symlink_metadata(path) {
        Ok(_) => bail!("output destination already exists"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("inspect output destination"),
    }
    let file_name = path
        .file_name()
        .ok_or_else(|| anyhow!("output path has no file name"))?;
    let mut temporary_name = OsString::from(".");
    temporary_name.push(file_name);
    temporary_name.push(".spacesuit-wp001-reservation");
    let temporary = parent.join(temporary_name);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .with_context(|| format!("reserve output destination {}", path.display()))?;
    Ok(JsonOutputReservation {
        target: path.to_path_buf(),
        temporary,
        file: Some(file),
        published: false,
    })
}

impl JsonOutputReservation {
    pub fn publish(mut self, value: &impl Serialize) -> Result<()> {
        let mut file = self
            .file
            .take()
            .ok_or_else(|| anyhow!("output reservation has already been consumed"))?;
        serde_json::to_writer_pretty(&mut file, value).context("serialize output JSON")?;
        file.write_all(b"\n").context("write final JSON newline")?;
        file.sync_all().context("sync output JSON")?;
        drop(file);
        fs::hard_link(&self.temporary, &self.target).with_context(|| {
            format!(
                "publish output without replacing an existing file {}",
                self.target.display()
            )
        })?;
        let parent = self
            .target
            .parent()
            .expect("reserved output target retains its parent");
        sync_parent_directory(parent)?;
        fs::remove_file(&self.temporary)
            .with_context(|| format!("remove output reservation {}", self.temporary.display()))?;
        self.published = true;
        Ok(())
    }
}

pub fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    reserve_json_output(path)?.publish(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> ProbeIdentity {
        ProbeIdentity {
            probe_id: "probe-1".to_owned(),
            cell_id: "fixture-cell".to_owned(),
            candidate_digest: format!("sha256:{}", "a".repeat(64)),
            collected_at: "2026-08-16T12:00:00Z".to_owned(),
            process_location: "fake-fixture".to_owned(),
            runtime_version: "0.147.0".to_owned(),
            runtime_asset_digest: format!("sha256:{}", "b".repeat(64)),
            runtime_binary_digest: format!("sha256:{}", "c".repeat(64)),
            generated_schema_digest: generated::SCHEMA_TREE_SHA256.to_owned(),
        }
    }

    #[test]
    fn initialize_request_disables_experimental_api() {
        let mut codec = protocol_codec(&identity()).unwrap();
        let request: Value =
            serde_json::from_slice(&encode_initialize(&mut codec).unwrap()).unwrap();
        assert_eq!(request["id"], INITIALIZE_REQUEST_ID);
        assert_eq!(request["method"], "initialize");
        assert_eq!(request["params"]["capabilities"]["experimentalApi"], false);
    }

    #[test]
    fn command_digest_is_length_framed() {
        let first = vec![OsString::from("ab"), OsString::from("c")];
        let second = vec![OsString::from("a"), OsString::from("bc")];
        assert_ne!(command_digest(&first), command_digest(&second));
        assert_eq!(command_digest(&first), command_digest(&first));
    }

    #[test]
    fn identity_rejects_primary_environment_self_assertion() {
        let mut primary_identity = identity();
        primary_identity.process_location = "primary-environment".to_owned();
        assert!(primary_identity.validate().is_err());
        let mut mismatched_identity = identity();
        mismatched_identity.generated_schema_digest = format!("sha256:{}", "d".repeat(64));
        assert!(mismatched_identity.validate().is_err());
    }

    #[test]
    fn strict_initialize_response_rejects_null_mixed_and_wrong_version() {
        for response in [
            serde_json::json!({"id": 1, "result": null}),
            serde_json::json!({"id": 1, "result": {}, "error": {"code": -1, "message": "x"}}),
            serde_json::json!({
                "id": 1,
                "result": {
                    "codexHome": "/fixture",
                    "platformFamily": "unix",
                    "platformOs": "linux",
                    "userAgent": "spacesuit-wp001-probe/9.9.9 (fixture)"
                }
            }),
        ] {
            let identity = identity();
            let mut codec = protocol_codec(&identity).unwrap();
            encode_initialize(&mut codec).unwrap();
            assert!(
                classify_until_initialize(
                    &serde_json::to_vec(&response).unwrap(),
                    &mut codec,
                    &identity,
                    None,
                    Deadline::new(Duration::from_secs(1)).unwrap(),
                    &mut HandshakeObservation {
                        lines: 1,
                        ..HandshakeObservation::default()
                    },
                )
                .is_err()
            );
        }
    }

    #[test]
    fn loopback_websocket_rejects_names_non_loopback_and_implicit_ports() {
        assert!(validate_loopback_websocket(&Url::parse("ws://127.0.0.1:4500").unwrap()).is_ok());
        assert!(validate_loopback_websocket(&Url::parse("ws://[::1]:4500").unwrap()).is_ok());
        assert!(validate_loopback_websocket(&Url::parse("ws://localhost:4500").unwrap()).is_err());
        assert!(validate_loopback_websocket(&Url::parse("ws://0.0.0.0:4500").unwrap()).is_err());
        assert!(validate_loopback_websocket(&Url::parse("wss://127.0.0.1:4500").unwrap()).is_err());
        assert!(validate_loopback_websocket(&Url::parse("ws://127.0.0.1").unwrap()).is_err());
    }

    #[test]
    fn token_environment_reservations_follow_platform_case_rules() {
        assert!(validate_token_environment_name("LANG").is_err());
        assert!(validate_token_environment_name("PATH").is_err());
        #[cfg(windows)]
        assert!(validate_token_environment_name("Path").is_err());
        #[cfg(unix)]
        assert!(validate_token_environment_name("Path").is_ok());
        assert!(validate_token_environment_name("SPACESUIT_TOKEN").is_ok());
    }

    #[test]
    fn evidence_secret_scan_is_conservative_and_recursive() {
        let mut evidence = ProbeEvidence {
            schema: PROBE_SCHEMA.to_owned(),
            probe_id: "contains-secret-value".to_owned(),
            cell_id: "cell".to_owned(),
            candidate_digest: format!("sha256:{}", "a".repeat(64)),
            collected_at: "2026-08-17T00:00:00Z".to_owned(),
            status: ProbeStatus::Failed,
            transport: TransportKind::Websocket,
            command_digest: format!("sha256:{}", "b".repeat(64)),
            executable: None,
            process_location: "fake-fixture".to_owned(),
            runtime_version: generated::CODEX_VERSION.to_owned(),
            runtime_asset_digest: format!("sha256:{}", "c".repeat(64)),
            runtime_binary_digest: format!("sha256:{}", "d".repeat(64)),
            generated_schema_digest: generated::SCHEMA_TREE_SHA256.to_owned(),
            handshake: None,
            stderr: None,
            raw_protocol_persisted: false,
            secret_value_persisted: true,
            failure_code: Some("FAILED".to_owned()),
        };
        assert!(prove_evidence_excludes_secret(&mut evidence, Some("secret-value")).is_err());
        assert!(evidence.secret_value_persisted);
    }

    #[test]
    fn protocol_reader_enforces_exact_queued_byte_cap() {
        let line_length = MAX_PROTOCOL_QUEUED_BYTES / 2 + 1;
        let mut input = Vec::with_capacity((line_length + 1) * 2);
        input.extend(std::iter::repeat_n(b'a', line_length));
        input.push(b'\n');
        input.extend(std::iter::repeat_n(b'b', line_length));
        input.push(b'\n');
        let queue = spawn_protocol_reader(std::io::Cursor::new(input));
        thread::sleep(Duration::from_millis(25));
        assert!(matches!(
            queue.recv_until(Deadline::new(Duration::from_secs(1)).unwrap()),
            Ok(ProtocolLine::Line(_))
        ));
        assert!(matches!(
            queue.recv_until(Deadline::new(Duration::from_secs(1)).unwrap()),
            Ok(ProtocolLine::Error(_))
        ));
    }

    #[test]
    fn schema_tree_digest_is_deterministic_and_rejects_empty_tree() {
        let empty = tempfile::tempdir().unwrap();
        assert!(schema_tree_digest(empty.path()).is_err());

        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("nested")).unwrap();
        fs::write(root.path().join("z.json"), b"{}\n").unwrap();
        fs::write(root.path().join("nested/a.json"), b"{\"a\":1}\n").unwrap();
        let first = schema_tree_digest(root.path()).unwrap();
        let second = schema_tree_digest(root.path()).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.file_count, 2);
        assert_eq!(first.files[0].path, "nested/a.json");
        assert_eq!(first.files[1].path, "z.json");
    }
}
