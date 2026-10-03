use std::{
    collections::BTreeSet,
    fs::File,
    io::{Read, Write},
    path::Path,
};

use serde::Deserialize;
use serde_json::{Value, json};
use spacesuit_agent_session::{
    AgentSessionIdentity, Digest as SessionDigest, Identifier, Operation, ResponseOutcome,
    SessionClient, SessionError, SessionErrorCode, SessionReply, decode_strict_json,
};
use spacesuit_core::configuration::Digest;

use crate::{
    CollectedResultFile, MAX_AGGREGATE_RESULT_BYTES, MAX_ATTACHMENT_BYTES, MAX_RESULT_FILE_BYTES,
    MAX_RESULT_FILES, RadioError, RadioErrorCode,
};

const INBOX_ROOT: &str = "/run/spacesuit/radio/inbox";
const OUTBOX_ROOT: &str = "/run/spacesuit/radio/outbox";

pub enum EnvironmentAppServerPoll {
    Message(Value),
    Idle,
    Closed,
}

/// Provider-neutral Hub access to one authenticated environment session.
pub struct EnvironmentSession<R, W> {
    client: SessionClient<R, W>,
}

impl<R: Read, W: Write> EnvironmentSession<R, W> {
    pub fn connect(
        input: R,
        output: W,
        expected_identity: AgentSessionIdentity,
    ) -> Result<Self, RadioError> {
        SessionClient::connect(input, output, expected_identity)
            .map(|client| Self { client })
            .map_err(map_session_error)
    }

    #[must_use]
    pub const fn identity(&self) -> &AgentSessionIdentity {
        self.client.identity()
    }

    #[must_use]
    pub const fn connection_generation(&self) -> u64 {
        self.client.connection_generation()
    }

    fn request(
        &mut self,
        operation: Operation,
        metadata: Option<Value>,
        body: &[u8],
    ) -> Result<SessionReply, RadioError> {
        self.client
            .request(operation, metadata, body)
            .map_err(map_session_error)
    }

    pub fn send_app_server(&mut self, value: &Value) -> Result<(), RadioError> {
        let body = serde_json::to_vec(value).map_err(|_| {
            session_contract("app-server request could not be encoded as strict JSON")
        })?;
        let reply = self.request(Operation::AppServerSend, None, &body)?;
        require_empty_success(reply.outcome, &reply.body, reply.metadata.as_ref())
    }

    pub fn poll_app_server(&mut self) -> Result<EnvironmentAppServerPoll, RadioError> {
        let reply = self.request(Operation::AppServerPoll, None, &[])?;
        match reply.outcome {
            ResponseOutcome::Succeeded if reply.metadata.is_none() => {
                decode_strict_json(&reply.body)
                    .map(EnvironmentAppServerPoll::Message)
                    .map_err(map_session_error)
            }
            ResponseOutcome::Idle if reply.body.is_empty() && reply.metadata.is_none() => {
                Ok(EnvironmentAppServerPoll::Idle)
            }
            ResponseOutcome::Closed if reply.body.is_empty() && reply.metadata.is_none() => {
                Ok(EnvironmentAppServerPoll::Closed)
            }
            _ => Err(session_contract(
                "environment session returned an inconsistent app-server poll",
            )),
        }
    }

    pub fn stage_attachment(
        &mut self,
        owned_id: &str,
        source: &Path,
        expected_digest: &Digest,
        expected_length: u64,
    ) -> Result<String, RadioError> {
        if expected_length > MAX_ATTACHMENT_BYTES {
            return Err(session_contract(
                "attachment exceeds the Radio transfer bound",
            ));
        }
        let bytes = read_exact_file(source, expected_length)?;
        if Digest::of_bytes(&bytes) != *expected_digest {
            return Err(session_contract(
                "attachment source does not match its owned descriptor",
            ));
        }
        let attachment_id = derived_identifier("attachment", owned_id)?;
        let session_digest = expected_digest
            .as_str()
            .parse::<SessionDigest>()
            .map_err(map_session_error)?;
        let reply = self.request(
            Operation::StageAttachment,
            Some(json!({
                "attachmentId": attachment_id,
                "length": expected_length,
                "fileDigest": session_digest,
            })),
            &bytes,
        )?;
        let expected_path = derived_environment_path(INBOX_ROOT, "attachment", &attachment_id);
        require_path_success(reply.outcome, &reply.body, reply.metadata, &expected_path)?;
        Ok(expected_path)
    }

    pub fn remove_attachment(&mut self, owned_id: &str) -> Result<(), RadioError> {
        let attachment_id = derived_identifier("attachment", owned_id)?;
        let reply = self.request(
            Operation::RemoveAttachment,
            Some(json!({"attachmentId": attachment_id})),
            &[],
        )?;
        require_empty_success(reply.outcome, &reply.body, reply.metadata.as_ref())
    }

    pub fn prepare_result_drop(&mut self, owned_id: &str) -> Result<String, RadioError> {
        let result_drop_id = derived_identifier("result", owned_id)?;
        let reply = self.request(
            Operation::PrepareResultDrop,
            Some(json!({"resultDropId": result_drop_id})),
            &[],
        )?;
        let expected_path = result_drop_path(owned_id)?;
        require_path_success(reply.outcome, &reply.body, reply.metadata, &expected_path)?;
        Ok(expected_path)
    }

    pub fn collect_result_files(
        &mut self,
        owned_id: &str,
    ) -> Result<Vec<CollectedResultFile>, RadioError> {
        let result_drop_id = derived_identifier("result", owned_id)?;
        let reply = self.request(
            Operation::CollectResultFiles,
            Some(json!({"resultDropId": result_drop_id})),
            &[],
        )?;
        if reply.outcome != ResponseOutcome::Succeeded {
            return Err(session_contract(
                "environment session returned an inconsistent result collection",
            ));
        }
        let metadata: ResultMetadata =
            serde_json::from_value(reply.metadata.ok_or_else(|| {
                session_contract("environment session omitted the result manifest")
            })?)
            .map_err(|_| session_contract("environment session result manifest is malformed"))?;
        validate_result_files(metadata.files, reply.body)
    }

    pub fn remove_result_drop(&mut self, owned_id: &str) -> Result<(), RadioError> {
        let result_drop_id = derived_identifier("result", owned_id)?;
        let reply = self.request(
            Operation::RemoveResultDrop,
            Some(json!({"resultDropId": result_drop_id})),
            &[],
        )?;
        require_empty_success(reply.outcome, &reply.body, reply.metadata.as_ref())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResultMetadata {
    files: Vec<SessionResultFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SessionResultFile {
    display_name: String,
    media_class: SessionMediaClass,
    length: u64,
    content_digest: SessionDigest,
    offset: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
enum SessionMediaClass {
    Text,
    Image,
    Audio,
    Binary,
}

fn validate_result_files(
    files: Vec<SessionResultFile>,
    body: Vec<u8>,
) -> Result<Vec<CollectedResultFile>, RadioError> {
    if files.len() > MAX_RESULT_FILES || body.len() as u64 > MAX_AGGREGATE_RESULT_BYTES {
        return Err(session_contract(
            "environment session result set exceeds its bound",
        ));
    }
    let mut expected_offset = 0_u64;
    let mut folded_names = BTreeSet::new();
    let mut collected = Vec::with_capacity(files.len());
    for file in files {
        let _media_class = file.media_class;
        if file.offset != expected_offset
            || file.length > MAX_RESULT_FILE_BYTES
            || !(1..=255).contains(&file.display_name.chars().count())
            || !folded_names.insert(file.display_name.to_lowercase())
        {
            return Err(session_contract(
                "environment session result descriptor is outside its bound",
            ));
        }
        let end = expected_offset
            .checked_add(file.length)
            .ok_or_else(|| session_contract("environment session result offset overflowed"))?;
        let start = usize::try_from(expected_offset)
            .map_err(|_| session_contract("environment session result offset is invalid"))?;
        let end_index = usize::try_from(end)
            .map_err(|_| session_contract("environment session result length is invalid"))?;
        let bytes = body
            .get(start..end_index)
            .ok_or_else(|| session_contract("environment session result body is truncated"))?;
        if SessionDigest::of(bytes) != file.content_digest {
            return Err(session_contract(
                "environment session result digest does not match",
            ));
        }
        let content_digest = Digest::try_from(file.content_digest.to_string())
            .map_err(|_| session_contract("environment session result digest is invalid"))?;
        collected.push(CollectedResultFile {
            display_name: file.display_name,
            bytes: bytes.to_vec(),
            content_digest,
        });
        expected_offset = end;
    }
    if expected_offset != body.len() as u64 {
        return Err(session_contract(
            "environment session result body has unclaimed bytes",
        ));
    }
    Ok(collected)
}

fn read_exact_file(path: &Path, expected_length: u64) -> Result<Vec<u8>, RadioError> {
    if !path.is_absolute() {
        return Err(session_contract("attachment source is not absolute"));
    }
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|_| session_storage("attachment source metadata is unavailable"))?;
    if metadata.file_type().is_symlink()
        || !metadata.file_type().is_file()
        || metadata.len() != expected_length
    {
        return Err(session_contract(
            "attachment source is not the expected direct file",
        ));
    }
    let file =
        File::open(path).map_err(|_| session_storage("attachment source could not be opened"))?;
    let mut bytes = Vec::with_capacity(
        usize::try_from(expected_length)
            .map_err(|_| session_contract("attachment length cannot be represented"))?,
    );
    file.take(expected_length.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| session_storage("attachment source could not be read"))?;
    if bytes.len() as u64 != expected_length {
        return Err(session_contract(
            "attachment source changed while it was read",
        ));
    }
    Ok(bytes)
}

fn derived_identifier(kind: &str, value: &str) -> Result<Identifier, RadioError> {
    let digest = Digest::of_text(value);
    Identifier::new(format!(
        "{kind}-{}",
        digest.as_str().trim_start_matches("sha256:")
    ))
    .map_err(map_session_error)
}

fn derived_environment_path(root: &str, kind: &str, id: &Identifier) -> String {
    let digest = SessionDigest::of(id.as_str().as_bytes()).to_string();
    format!("{root}/{kind}-{}", digest.trim_start_matches("sha256:"))
}

pub(crate) fn result_drop_path(owned_id: &str) -> Result<String, RadioError> {
    Ok(derived_environment_path(
        OUTBOX_ROOT,
        "result",
        &derived_identifier("result", owned_id)?,
    ))
}

fn require_empty_success(
    outcome: ResponseOutcome,
    body: &[u8],
    metadata: Option<&Value>,
) -> Result<(), RadioError> {
    if outcome == ResponseOutcome::Succeeded && body.is_empty() && metadata.is_none() {
        Ok(())
    } else {
        Err(session_contract(
            "environment session returned an inconsistent empty success",
        ))
    }
}

fn require_path_success(
    outcome: ResponseOutcome,
    body: &[u8],
    metadata: Option<Value>,
    expected_path: &str,
) -> Result<(), RadioError> {
    if outcome != ResponseOutcome::Succeeded || !body.is_empty() {
        return Err(session_contract(
            "environment session returned an inconsistent path success",
        ));
    }
    let object = metadata
        .and_then(|value| value.as_object().cloned())
        .filter(|object| object.len() == 1)
        .ok_or_else(|| session_contract("environment session returned an invalid owned path"))?;
    if object.get("path").and_then(Value::as_str) != Some(expected_path) {
        return Err(session_contract(
            "environment session returned an unexpected owned path",
        ));
    }
    Ok(())
}

fn map_session_error(error: SessionError) -> RadioError {
    let code = match error.code() {
        SessionErrorCode::Auth | SessionErrorCode::Identity | SessionErrorCode::Version => {
            RadioErrorCode::DriverIncompatible
        }
        SessionErrorCode::Conflict => RadioErrorCode::DriverConflict,
        SessionErrorCode::AppServer | SessionErrorCode::Frame | SessionErrorCode::Limit => {
            RadioErrorCode::DriverSession
        }
        SessionErrorCode::File => RadioErrorCode::DriverEnforcement,
    };
    RadioError::new(
        code,
        error.retryable(),
        "authenticated environment session failed",
    )
}

fn session_contract(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::DriverSession, false, message)
}

fn session_storage(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Storage, true, message)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use serde_json::{Value, json};
    use spacesuit_agent_session::{
        AgentSessionIdentity, Digest as SessionDigest, FrameReader, FrameWriter, Identifier,
        Operation, SessionHello, SessionRequest,
    };

    use super::{EnvironmentAppServerPoll, EnvironmentSession};

    fn id(value: &str) -> Identifier {
        Identifier::new(value).unwrap()
    }

    fn identity() -> AgentSessionIdentity {
        AgentSessionIdentity::new(id("project-1"), id("environment-1"), id("app-server-1"), 2)
            .unwrap()
    }

    fn frame(header: Value, body: &[u8], maximum: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        FrameWriter::new(&mut bytes)
            .write(&header, body, body.len() as u64, maximum)
            .unwrap();
        bytes
    }

    /// TC-CON-RADIO-004: the native reader locates the receipt staged by the
    /// existing Radio adapter and environment file store, without a second path.
    #[test]
    fn collaboration_receipt_reader_locates_session_attachment() {
        use spacesuit_agent_session::OwnedFileStore;
        use spacesuit_collaboration_protocol as wire;
        use std::{fs, time::SystemTime};

        let frame = wire::CommandFrame {
            version: wire::VERSION,
            attempt: "abcdef0123456789abcdef0123456789".into(),
            request: wire::Request {
                version: wire::VERSION,
                request_id: "receipt-path".into(),
                expires_at: 1500,
                configuration_generation: 1,
                operation: wire::Operation::Discover,
            },
        };
        let receipt = wire::Receipt {
            version: wire::VERSION,
            attempt: frame.attempt.clone(),
            request_id: frame.request.request_id.clone(),
            digest: frame.request.content_digest().unwrap(),
            outcome: wire::Outcome::Rejected {
                error: wire::Error::Limit,
            },
        };
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ss-radio-receipt-{}-{unique}", std::process::id()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("inbox")).unwrap();
        fs::create_dir(root.join("outbox")).unwrap();
        let store = OwnedFileStore::open(root.join("inbox"), root.join("outbox")).unwrap();
        let attachment = super::derived_identifier("attachment", &receipt.owned_id()).unwrap();
        let bytes = receipt.bytes().unwrap();
        let staged = store
            .stage_attachment(
                &attachment,
                bytes.len() as u64,
                SessionDigest::of(&bytes),
                &bytes,
            )
            .unwrap();
        let reader_path = frame.receipt_path();
        let matches = reader_path.file_name() == staged.file_name()
            && reader_path
                == std::path::Path::new(&super::derived_environment_path(
                    super::INBOX_ROOT,
                    "attachment",
                    &attachment,
                ));
        let read_back = fs::read(&staged).unwrap();
        store.remove_attachment(&attachment).unwrap();
        drop(store);
        fs::remove_dir_all(root).unwrap();
        assert!(
            matches,
            "the reader must use the staged session attachment path"
        );
        assert_eq!(read_back, bytes);
    }

    #[test]
    fn app_server_frames_cross_only_the_session_contract() {
        let identity = identity();
        let mut inbound = frame(
            json!({
                "kind": "session-accepted",
                "contractVersion": spacesuit_agent_session::CONTRACT_VERSION,
                "identity": identity,
                "connectionGeneration": 9
            }),
            &[],
            0,
        );
        inbound.extend(frame(
            json!({
                "kind": "session-response",
                "requestId": "request-1",
                "outcome": "succeeded",
                "bodyLength": 0
            }),
            &[],
            spacesuit_agent_session::RESPONSE_BODY_MAX,
        ));
        let app_server_frame = br#"{"method":"thread/list","params":{}}"#;
        inbound.extend(frame(
            json!({
                "kind": "session-response",
                "requestId": "request-2",
                "outcome": "succeeded",
                "bodyLength": app_server_frame.len(),
                "contentDigest": SessionDigest::of(app_server_frame)
            }),
            app_server_frame,
            spacesuit_agent_session::RESPONSE_BODY_MAX,
        ));

        let mut session =
            EnvironmentSession::connect(Cursor::new(inbound), Vec::new(), identity).unwrap();
        session
            .send_app_server(&json!({"id": 1, "method": "initialize", "params": {}}))
            .unwrap();
        match session.poll_app_server().unwrap() {
            EnvironmentAppServerPoll::Message(value) => {
                assert_eq!(value["method"], "thread/list");
            }
            _ => panic!("expected one app-server message"),
        }

        let (_, outbound) = session.client.into_parts();
        let mut reader = FrameReader::new(Cursor::new(outbound));
        let _: SessionHello = reader.read_header().unwrap().unwrap();
        let send: SessionRequest = reader.read_header().unwrap().unwrap();
        assert_eq!(send.operation, Operation::AppServerSend);
        let sent = reader
            .read_body(send.body_length, spacesuit_agent_session::REQUEST_BODY_MAX)
            .unwrap();
        let sent: Value = serde_json::from_slice(&sent).unwrap();
        assert_eq!(sent["method"], "initialize");
        let poll: SessionRequest = reader.read_header().unwrap().unwrap();
        assert_eq!(poll.operation, Operation::AppServerPoll);
    }

    #[test]
    fn long_polling_session_keeps_send_and_reply_connected() {
        // TC-CON-ENVIRONMENT-002: the Hub reads a reply after prolonged idle traffic.
        let polls = 4_096;
        let mut inbound = frame(
            json!({
                "kind":"session-accepted", "contractVersion":spacesuit_agent_session::CONTRACT_VERSION,
                "identity":identity(), "connectionGeneration":9,
            }),
            &[],
            0,
        );
        for index in 1..=polls {
            inbound.extend(frame(
                json!({
                    "kind":"session-response", "requestId":format!("request-{index}"),
                    "outcome":"idle", "bodyLength":0,
                }),
                &[],
                spacesuit_agent_session::RESPONSE_BODY_MAX,
            ));
        }
        inbound.extend(frame(
            json!({
                "kind":"session-response", "requestId":format!("request-{}", polls + 1),
                "outcome":"succeeded", "bodyLength":0,
            }),
            &[],
            spacesuit_agent_session::RESPONSE_BODY_MAX,
        ));
        let reply = br#"{"id":1,"result":{"done":true}}"#;
        inbound.extend(frame(
            json!({
                "kind":"session-response", "requestId":format!("request-{}", polls + 2),
                "outcome":"succeeded", "bodyLength":reply.len(),
                "contentDigest":SessionDigest::of(reply),
            }),
            reply,
            spacesuit_agent_session::RESPONSE_BODY_MAX,
        ));
        let mut session =
            EnvironmentSession::connect(Cursor::new(inbound), Vec::new(), identity()).unwrap();
        for _ in 0..polls {
            assert!(matches!(
                session.poll_app_server().unwrap(),
                EnvironmentAppServerPoll::Idle
            ));
        }
        session
            .send_app_server(&json!({"id":1,"method":"thread/read"}))
            .unwrap();
        assert!(matches!(session.poll_app_server().unwrap(),
            EnvironmentAppServerPoll::Message(value) if value["result"]["done"] == true));
        assert_eq!(session.connection_generation(), 9);
    }

    #[test]
    fn endpoint_limit_failures_remain_nonretryable() {
        let error = super::map_session_error(spacesuit_agent_session::SessionError::new(
            spacesuit_agent_session::SessionErrorCode::Limit,
            false,
            "bound exceeded",
        ));
        assert_eq!(error.code, crate::RadioErrorCode::DriverSession);
        assert!(!error.retryable);
    }

    #[test]
    fn strict_app_server_json_rejects_duplicate_keys() {
        let identity = identity();
        let duplicate = br#"{"id":1,"id":2}"#;
        let mut inbound = frame(
            json!({
                "kind": "session-accepted",
                "contractVersion": spacesuit_agent_session::CONTRACT_VERSION,
                "identity": identity,
                "connectionGeneration": 9
            }),
            &[],
            0,
        );
        inbound.extend(frame(
            json!({
                "kind": "session-response",
                "requestId": "request-1",
                "outcome": "succeeded",
                "bodyLength": duplicate.len(),
                "contentDigest": SessionDigest::of(duplicate)
            }),
            duplicate,
            spacesuit_agent_session::RESPONSE_BODY_MAX,
        ));
        let mut session =
            EnvironmentSession::connect(Cursor::new(inbound), Vec::new(), identity).unwrap();
        assert!(session.poll_app_server().is_err());
    }
}
