//! Closed data and framing for the optional first-party payload. No room policy.
//! Implements SPEC-RADIO-004-AGENT-COLLABORATION / TC-CON-RADIO-004.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest as _, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{self, Read, Write},
};

pub mod payload;

pub const VERSION: u32 = 1;
pub const MAX_FRAME: usize = 2 * 1024 * 1024;
pub const MAX_STATE: usize = 1024 * 1024;
pub const MAX_REQUEST: usize = 16 * 1024;
pub const MAX_TEXT: usize = 4096;
pub const MAX_RECEIPT: usize = 16 * 1024;
pub const MAX_PROJECTS: usize = 64;
pub const MAX_PARTICIPANTS: usize = 64;
pub const MAX_ROOMS: usize = 8;
pub const MAX_MEMBERS: usize = 8;
pub const MAX_MESSAGES: usize = 64;
pub const MAX_REQUESTS: usize = 128;
pub const MAX_ALL_REQUESTS: usize = 1024;
pub const MAX_GUARDS: usize = 1024;
pub const MAX_TTL: u64 = 3600;
pub const MAX_ATTEMPTS: u8 = 3;
pub const OUTPUT_PREFIX: &str = "SPACESUIT_COLLABORATION_V1 ";
pub const AGENT_ROOT: &str = "/opt/spacesuit/collaboration";
pub const RECEIPT_ROOT: &str = "/run/spacesuit/radio/inbox";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Error {
    Unavailable,
    Disabled,
    Authority,
    Stale,
    Invalid,
    Limit,
    Expired,
    Conflict,
    Storage,
    MirrorUnknown,
    DeliveryUnknown,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "collaboration {self:?}")
    }
}
impl std::error::Error for Error {}

pub fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        && !value.contains(' ')
}
pub fn nonce(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
pub fn canonical<T: Serialize>(value: &T) -> Result<Vec<u8>, Error> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Configuration {
    pub enabled: bool,
    pub allow_direct: bool,
    pub allow_group: bool,
    pub allow_membership_changes: bool,
    pub allow_close: bool,
    pub allow_owner_messages: bool,
    pub instructions: String,
}
impl Default for Configuration {
    fn default() -> Self {
        Self {
            enabled: false,
            allow_direct: true,
            allow_group: true,
            allow_membership_changes: true,
            allow_close: true,
            allow_owner_messages: true,
            instructions: String::new(),
        }
    }
}
impl Configuration {
    pub fn validate(&self) -> Result<(), Error> {
        if self.instructions.len() > MAX_TEXT || self.instructions.contains('\0') {
            Err(Error::Limit)
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Participant {
    pub id: String,
    pub project: String,
    pub environment: String,
    pub environment_generation: u64,
    pub app_server: String,
    pub process_generation: u64,
    pub thread: String,
    pub description: String,
    pub ready: bool,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Peer {
    pub id: String,
    pub description: String,
    pub ready: bool,
}
impl From<&Participant> for Peer {
    fn from(participant: &Participant) -> Self {
        let mut description = participant.description.clone();
        if description.len() > 96 {
            let mut end = 96;
            while !description.is_char_boundary(end) {
                end -= 1;
            }
            description.truncate(end);
        }
        Self {
            id: participant.id.clone(),
            description,
            ready: participant.ready,
        }
    }
}
impl Participant {
    pub fn validate(&self) -> Result<(), Error> {
        if [
            &self.id,
            &self.project,
            &self.environment,
            &self.app_server,
            &self.thread,
        ]
        .into_iter()
        .all(|v| identifier(v))
            && self.id.len() <= 64
            && self.environment_generation > 0
            && self.process_generation > 0
            && self.description.len() <= 256
            && !self.description.contains('\0')
        {
            Ok(())
        } else {
            Err(Error::Invalid)
        }
    }
    /// Incarnation, not a display name or a volatile turn/writer generation.
    pub fn same_incarnation(&self, other: &Self) -> bool {
        self.id == other.id
            && self.project == other.project
            && self.environment == other.environment
            && self.environment_generation == other.environment_generation
            && self.app_server == other.app_server
            && self.process_generation == other.process_generation
            && self.thread == other.thread
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoomKind {
    Direct,
    Group,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoomScope {
    Consultation,
    Sustained,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    pub request_id: String,
    pub expires_at: u64,
    pub configuration_generation: u64,
    pub operation: Operation,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Operation {
    Discover,
    Open {
        room_kind: RoomKind,
        scope: RoomScope,
        members: Vec<String>,
    },
    Members {
        room: String,
        generation: u64,
        members: Vec<String>,
    },
    Close {
        room: String,
        generation: u64,
    },
    Send {
        room: String,
        generation: u64,
        text: String,
    },
    Status {
        request_id: String,
    },
}
impl Request {
    pub fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION
            || !identifier(&self.request_id)
            || self.request_id.len() > 64
            || self.expires_at == 0
            || self.configuration_generation == 0
        {
            return Err(Error::Invalid);
        }
        match &self.operation {
            Operation::Discover => {}
            Operation::Open { members, .. } => validate_members(members)?,
            Operation::Members {
                room,
                generation,
                members,
            } => {
                validate_room(room, *generation)?;
                validate_members(members)?;
            }
            Operation::Close { room, generation } => validate_room(room, *generation)?,
            Operation::Send {
                room,
                generation,
                text,
            } => {
                validate_room(room, *generation)?;
                validate_text(text)?;
            }
            Operation::Status { request_id } => {
                if !identifier(request_id) || request_id.len() > 64 {
                    return Err(Error::Invalid);
                }
            }
        }
        if canonical(self)?.len() > MAX_REQUEST {
            return Err(Error::Limit);
        }
        Ok(())
    }
    pub fn encoded(&self) -> Result<String, Error> {
        self.validate()?;
        Ok(URL_SAFE_NO_PAD.encode(canonical(self)?))
    }
    pub fn decode(encoded: &str) -> Result<Self, Error> {
        if encoded.len() > MAX_REQUEST * 4 / 3 + 4 {
            return Err(Error::Limit);
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| Error::Invalid)?;
        let request: Self = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
        request.validate()?;
        // One canonical invocation representation, including JSON field order.
        if request.encoded()? != encoded {
            return Err(Error::Invalid);
        }
        Ok(request)
    }
    pub fn content_digest(&self) -> Result<String, Error> {
        Ok(digest(&canonical(self)?))
    }
}
fn validate_room(room: &str, generation: u64) -> Result<(), Error> {
    if identifier(room) && generation > 0 {
        Ok(())
    } else {
        Err(Error::Invalid)
    }
}
fn validate_members(members: &[String]) -> Result<(), Error> {
    if !(2..=MAX_MEMBERS).contains(&members.len()) {
        return Err(Error::Limit);
    }
    if members.iter().any(|v| !identifier(v))
        || members
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != members.len()
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
pub fn validate_text(text: &str) -> Result<(), Error> {
    if text.trim().is_empty() || text.contains('\0') {
        Err(Error::Invalid)
    } else if text.len() > MAX_TEXT {
        Err(Error::Limit)
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CommandFrame {
    pub version: u32,
    pub attempt: String,
    pub request: Request,
}
impl CommandFrame {
    pub fn decode(encoded: &str) -> Result<Self, Error> {
        if encoded.len() > MAX_REQUEST * 2 {
            return Err(Error::Limit);
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| Error::Invalid)?;
        let frame: Self = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
        if frame.output()? != format!("{OUTPUT_PREFIX}{encoded}\n") {
            return Err(Error::Invalid);
        }
        Ok(frame)
    }
    pub fn output(&self) -> Result<String, Error> {
        self.request.validate()?;
        if self.version != VERSION || !nonce(&self.attempt) {
            return Err(Error::Invalid);
        }
        Ok(format!(
            "{OUTPUT_PREFIX}{}\n",
            URL_SAFE_NO_PAD.encode(canonical(self)?)
        ))
    }
    pub fn from_completed(executable: &str, command: &str, output: &str) -> Result<Self, Error> {
        if executable.is_empty()
            || !executable.starts_with(&format!("{AGENT_ROOT}/"))
            || executable
                .bytes()
                .any(|b| !b.is_ascii_alphanumeric() && !b"/-_".contains(&b))
            || !executable.ends_with("/spacesuit-collaborate")
            || output.len() > MAX_REQUEST * 2
        {
            return Err(Error::Invalid);
        }
        // Qualified stock Linux 0.160.0 unified-exec presentation. The request
        // alphabet needs no shell escaping, so accept only this exact wrapper.
        let invocation = command
            .strip_prefix("/bin/bash -lc '")
            .and_then(|v| v.strip_suffix('\''))
            .ok_or(Error::Authority)?;
        let encoded = invocation
            .strip_prefix(&format!("{executable} request "))
            .ok_or(Error::Authority)?;
        let request = Request::decode(encoded)?;
        let frame_bytes = URL_SAFE_NO_PAD
            .decode(
                output
                    .strip_prefix(OUTPUT_PREFIX)
                    .and_then(|v| v.strip_suffix('\n'))
                    .ok_or(Error::Invalid)?,
            )
            .map_err(|_| Error::Invalid)?;
        let frame: Self = serde_json::from_slice(&frame_bytes).map_err(|_| Error::Invalid)?;
        if frame.request != request || frame.output()? != output {
            return Err(Error::Conflict);
        }
        Ok(frame)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub version: u32,
    pub attempt: String,
    pub request_id: String,
    pub digest: String,
    pub outcome: Outcome,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Outcome {
    Participants {
        you: String,
        participants: Vec<Peer>,
    },
    Room {
        room: String,
        generation: u64,
    },
    Closed {
        room: String,
    },
    Admitted {
        message: String,
    },
    Status {
        message: String,
        mirror: Publication,
        recipients: BTreeMap<String, Delivery>,
    },
    Rejected {
        error: Error,
    },
}
impl Receipt {
    pub fn bytes(&self) -> Result<Vec<u8>, Error> {
        if self.version != VERSION
            || !nonce(&self.attempt)
            || !identifier(&self.request_id)
            || self.digest.len() != 64
            || !self.digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::Invalid);
        }
        let bytes = canonical(self)?;
        if bytes.len() > MAX_RECEIPT {
            Err(Error::Limit)
        } else {
            Ok(bytes)
        }
    }
    pub fn owned_id(&self) -> String {
        format!("collaboration-{}", self.attempt)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Publication {
    Pending,
    Attempting,
    Confirmed,
    Unknown,
    Expired,
}
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Delivery {
    Queued,
    Attempting,
    Accepted,
    DefinitelyUnsubmitted,
    Expired,
    Revoked,
    Unknown,
}
impl Delivery {
    pub fn terminal(self) -> bool {
        matches!(
            self,
            Self::Accepted | Self::Expired | Self::Revoked | Self::Unknown
        )
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub id: String,
    pub kind: RoomKind,
    pub scope: RoomScope,
    pub members: Vec<Participant>,
    pub generation: u64,
    pub created_at: u64,
    pub touched_at: u64,
    pub expires_at: u64,
    pub mirror: Publication,
    pub closed: bool,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recipient {
    pub participant: Participant,
    pub disposition: Delivery,
    pub attempts: u8,
    pub last_attempt_at: u64,
    pub attempt: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub id: String,
    pub request_id: String,
    pub room: String,
    pub room_generation: u64,
    pub source: Source,
    pub body_ref: String,
    pub body_digest: String,
    pub created_at: u64,
    pub expires_at: u64,
    pub position: u64,
    pub mirror: Publication,
    pub recipients: Vec<Recipient>,
    pub body_removed: bool,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Source {
    Agent { participant: Participant },
    Owner,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RequestRecord {
    pub source: String,
    pub request_id: String,
    pub digest: String,
    pub expires_at: u64,
    pub outcome: Outcome,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReceiptRecord {
    pub source: Participant,
    pub receipt: Receipt,
    pub expires_at: u64,
    pub published: bool,
    pub stage_attempts: u8,
    pub retry_at: u64,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Traffic {
    pub source: String,
    pub at: u64,
}
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectState {
    pub configuration_generation: u64,
    pub rooms: Vec<Room>,
    pub messages: Vec<Message>,
    pub requests: Vec<RequestRecord>,
    pub receipts: Vec<ReceiptRecord>,
    pub traffic: Vec<Traffic>,
    pub next_position: u64,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    pub participant: Participant,
    pub message: String,
    pub attempt: String,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub version: u32,
    pub revision: u64,
    pub projects: BTreeMap<String, ProjectState>,
    pub guards: Vec<Guard>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            version: VERSION,
            revision: 0,
            projects: BTreeMap::new(),
            guards: Vec::new(),
        }
    }
}
impl State {
    pub fn validate_bounds(&self) -> Result<(), Error> {
        if self.version != VERSION {
            return Err(Error::Unavailable);
        }
        if self.projects.len() > MAX_PROJECTS
            || self.guards.len() > MAX_GUARDS
            || self
                .projects
                .values()
                .map(|p| p.requests.len())
                .sum::<usize>()
                > MAX_ALL_REQUESTS
            || self.projects.values().any(|p| {
                p.rooms.len() > MAX_ROOMS
                    || p.messages.len() > MAX_MESSAGES
                    || p.requests.len() > MAX_REQUESTS
                    || p.receipts.len() > MAX_REQUESTS
                    || p.traffic.len() > 60
                    || p.rooms.iter().any(|r| r.members.len() > MAX_MEMBERS)
                    || p.messages.iter().any(|m| m.recipients.len() > MAX_MEMBERS)
            })
            || canonical(self)?.len() > MAX_STATE
        {
            Err(Error::Limit)
        } else {
            self.validate_records()
        }
    }

    fn validate_records(&self) -> Result<(), Error> {
        let mut attempts = BTreeSet::new();
        for (id, project) in &self.projects {
            let valid_participant = |p: &Participant| p.project == *id && p.validate().is_ok();
            let mut rooms = BTreeSet::new();
            let mut messages = BTreeSet::new();
            let mut positions = BTreeSet::new();
            let mut requests = BTreeSet::new();
            if !identifier(id) || project.configuration_generation == 0 {
                return Err(Error::Invalid);
            }
            for room in &project.rooms {
                let mut members = BTreeSet::new();
                if !payload::is_digest(&room.id)
                    || !rooms.insert(&room.id)
                    || room.generation == 0
                    || room.created_at > room.touched_at
                    || room.expires_at <= room.created_at
                    || room.members.len() < 2
                    || (room.kind == RoomKind::Direct && room.members.len() != 2)
                    || room
                        .members
                        .iter()
                        .any(|p| !valid_participant(p) || !members.insert(&p.id))
                {
                    return Err(Error::Invalid);
                }
            }
            for message in &project.messages {
                let mut recipients = BTreeSet::new();
                if !payload::is_digest(&message.id)
                    || !messages.insert(&message.id)
                    || !identifier(&message.request_id)
                    || !rooms.contains(&message.room)
                    || message.room_generation == 0
                    || message.created_at >= message.expires_at
                    || message.position == 0
                    || message.position > project.next_position
                    || !positions.insert(message.position)
                    || !payload::is_digest(&message.body_ref)
                    || !payload::is_digest(&message.body_digest)
                    || message.recipients.is_empty()
                    || matches!(&message.source, Source::Agent { participant } if !valid_participant(participant))
                    || message.recipients.iter().any(|r| {
                        !valid_participant(&r.participant)
                            || !recipients.insert(&r.participant.id)
                            || r.attempts > MAX_ATTEMPTS
                            || (r.attempts == 0) != r.attempt.is_none()
                            || r.attempt.as_ref().is_some_and(|a| !payload::is_digest(a))
                            || (matches!(
                                r.disposition,
                                Delivery::Attempting
                                    | Delivery::Accepted
                                    | Delivery::Unknown
                                    | Delivery::DefinitelyUnsubmitted
                            ) && r.attempt.is_none())
                    })
                {
                    return Err(Error::Invalid);
                }
            }
            for request in &project.requests {
                if !identifier(&request.source)
                    || !identifier(&request.request_id)
                    || !payload::is_digest(&request.digest)
                    || !requests.insert((&request.source, &request.request_id))
                {
                    return Err(Error::Invalid);
                }
            }
            for receipt in &project.receipts {
                if !valid_participant(&receipt.source)
                    || receipt.receipt.bytes().is_err()
                    || receipt.stage_attempts > MAX_ATTEMPTS
                    || !attempts.insert(&receipt.receipt.attempt)
                {
                    return Err(Error::Invalid);
                }
            }
            if project.traffic.iter().any(|t| !identifier(&t.source)) {
                return Err(Error::Invalid);
            }
        }
        let mut guarded = BTreeSet::new();
        for guard in &self.guards {
            let p = &guard.participant;
            if p.validate().is_err()
                || !payload::is_digest(&guard.message)
                || !payload::is_digest(&guard.attempt)
                || !guarded.insert((
                    &p.project,
                    &p.environment,
                    &p.app_server,
                    p.process_generation,
                    &p.thread,
                    &p.id,
                ))
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    pub project: String,
    pub configuration: Configuration,
    pub configuration_generation: u64,
    pub participants: Vec<Participant>,
    pub mirror_ready: bool,
    pub now: u64,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Event {
    Request {
        source: String,
        frame: CommandFrame,
        body_ref: Option<String>,
    },
    OwnerMessage {
        room: String,
        event_id: String,
        body_ref: String,
        body_digest: String,
        expires_at: u64,
    },
    MirrorResult {
        room: String,
        message: Option<String>,
        result: Publication,
    },
    ReattachMirror {
        room: String,
        generation: u64,
    },
    InputResult {
        message: String,
        recipient: String,
        attempt: String,
        result: Delivery,
    },
    ReceiptResult {
        attempt: String,
    },
    ReceiptRemoved {
        attempt: String,
    },
    ReceiptUnavailable {
        attempt: String,
    },
    BodyRemoved {
        message: String,
    },
    RetireProcess {
        environment: String,
        app_server: String,
        process_generation: u64,
    },
    Recover,
    Drive,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Action {
    StageReceipt {
        source: Participant,
        receipt: Receipt,
    },
    RemoveReceipt {
        source: Participant,
        receipt: Receipt,
    },
    CreateMirror {
        room: String,
    },
    Publish {
        room: String,
        message: String,
        body_ref: String,
        source: Source,
    },
    Deliver {
        message: String,
        recipient: Participant,
        attempt: String,
        body_ref: String,
        source: Source,
    },
    RemoveBody {
        message: String,
        body_ref: String,
    },
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Correlation {
    pub version: u32,
    pub release: String,
    pub worker_generation: u64,
    pub request_sequence: u64,
    pub configuration_generation: u64,
    pub state_revision: u64,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Evaluate {
    pub correlation: Correlation,
    pub state: State,
    pub facts: Facts,
    pub event: Event,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub correlation: Correlation,
    pub state: State,
    pub actions: Vec<Action>,
    pub deadline: Option<u64>,
    pub failure: Option<Error>,
}

pub fn read_frame<T: DeserializeOwned>(input: &mut impl Read) -> io::Result<Option<T>> {
    let mut header = [0; 4];
    if input.read(&mut header[..1])? == 0 {
        return Ok(None);
    }
    input.read_exact(&mut header[1..])?;
    let size = u32::from_be_bytes(header) as usize;
    if size == 0 || size > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "collaboration frame bound",
        ));
    }
    let mut body = vec![0; size];
    input.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "collaboration frame invalid"))
}
pub fn write_frame<T: Serialize>(output: &mut impl Write, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "collaboration frame invalid"))?;
    if bytes.is_empty() || bytes.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "collaboration frame bound",
        ));
    }
    output.write_all(&(bytes.len() as u32).to_be_bytes())?;
    output.write_all(&bytes)?;
    output.flush()
}
