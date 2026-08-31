use std::{
    collections::HashMap,
    io::{Read, Write},
};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    APP_SERVER_FRAME_MAX, AgentSessionIdentity, AppServerPoll, AppServerPort, CONTRACT_VERSION,
    Digest, FrameReader, FrameWriter, Identifier, Operation, OwnedFileStore, REQUEST_BODY_MAX,
    RESPONSE_BODY_MAX, ResponseOutcome, SessionAccepted, SessionError, SessionErrorCode,
    SessionHello, SessionRequest, SessionResponse, decode_strict_json,
};

/// Maximum number of replayable responses retained by one connection.
pub const REPLAY_RESPONSE_COUNT_MAX: usize = 1_024;
/// Maximum aggregate response-body bytes retained by one connection.
pub const REPLAY_RESPONSE_BYTES_MAX: usize = RESPONSE_BODY_MAX;

#[derive(Clone)]
struct CachedResponse {
    request_digest: Digest,
    header: SessionResponse,
    body: Vec<u8>,
}

/// One authenticated connection to one immutable environment/app-server route.
pub struct SessionEngine<P> {
    identity: AgentSessionIdentity,
    connection_generation: u64,
    app_server: P,
    files: OwnedFileStore,
    responses: HashMap<Identifier, CachedResponse>,
    response_bytes: usize,
}

impl<P: AppServerPort> SessionEngine<P> {
    pub fn new(
        identity: AgentSessionIdentity,
        connection_generation: u64,
        app_server: P,
        files: OwnedFileStore,
    ) -> Result<Self, SessionError> {
        identity.validate()?;
        if connection_generation == 0 {
            return Err(SessionError::new(
                SessionErrorCode::Identity,
                false,
                "connection generation must be positive",
            ));
        }
        Ok(Self {
            identity,
            connection_generation,
            app_server,
            files,
            responses: HashMap::new(),
            response_bytes: 0,
        })
    }

    /// Serve exactly one stdin/stdout-style connection until clean EOF or a
    /// hard protocol conflict.
    pub fn serve<R: Read, W: Write>(&mut self, input: R, output: W) -> Result<(), SessionError> {
        let mut reader = FrameReader::new(input);
        let mut writer = FrameWriter::new(output);
        let hello: SessionHello = reader
            .read_header()?
            .ok_or_else(|| protocol_error(SessionErrorCode::Frame, "session hello is missing"))?;
        if hello.contract_version != CONTRACT_VERSION {
            return Err(protocol_error(
                SessionErrorCode::Version,
                "session contract version does not match",
            ));
        }
        hello.expected_identity.validate()?;
        if hello.expected_identity != self.identity {
            return Err(protocol_error(
                SessionErrorCode::Identity,
                "session route identity does not match",
            ));
        }
        let accepted = SessionAccepted {
            kind: crate::protocol::AcceptedKind::SessionAccepted,
            contract_version: CONTRACT_VERSION.to_owned(),
            identity: self.identity.clone(),
            connection_generation: self.connection_generation,
        };
        writer.write(&accepted, &[], 0, 0)?;

        loop {
            let Some(request): Option<SessionRequest> = reader.read_header()? else {
                return Ok(());
            };
            let body = reader.read_body(request.body_length, REQUEST_BODY_MAX)?;
            if let Err(error) = request.validate(&body) {
                let failure = SessionResponse::failure(request.request_id, &error);
                writer.write(&failure, &[], 0, RESPONSE_BODY_MAX)?;
                return Err(error);
            }
            if let Some(cached) = self.responses.get(&request.request_id) {
                if cached.request_digest != request.content_digest {
                    let error = protocol_error(
                        SessionErrorCode::Conflict,
                        "request identifier was reused with changed content",
                    );
                    let failure = SessionResponse::failure(request.request_id, &error);
                    writer.write(&failure, &[], 0, RESPONSE_BODY_MAX)?;
                    return Err(error);
                }
                writer.write(
                    &cached.header,
                    &cached.body,
                    cached.header.body_length,
                    RESPONSE_BODY_MAX,
                )?;
                continue;
            }
            if self.responses.len() >= REPLAY_RESPONSE_COUNT_MAX {
                let error = protocol_error(
                    SessionErrorCode::Limit,
                    "connection replay entry bound is exhausted",
                );
                let failure = SessionResponse::failure(request.request_id, &error);
                writer.write(&failure, &[], 0, RESPONSE_BODY_MAX)?;
                return Err(error);
            }

            let request_id = request.request_id.clone();
            let request_digest = request.content_digest;
            let (header, response_body) = match self.dispatch(request, body) {
                Ok(response) => response,
                Err(error) => (
                    SessionResponse::failure(request_id.clone(), &error),
                    Vec::new(),
                ),
            };
            writer.write(
                &header,
                &response_body,
                header.body_length,
                RESPONSE_BODY_MAX,
            )?;
            let next_response_bytes =
                reserve_replay_bytes(self.response_bytes, response_body.len())?;
            self.response_bytes = next_response_bytes;
            self.responses.insert(
                request_id,
                CachedResponse {
                    request_digest,
                    header,
                    body: response_body,
                },
            );
        }
    }

    fn dispatch(
        &mut self,
        request: SessionRequest,
        body: Vec<u8>,
    ) -> Result<(SessionResponse, Vec<u8>), SessionError> {
        match request.operation {
            Operation::AppServerSend => {
                require_no_metadata(request.metadata)?;
                validate_app_server_frame(&body)?;
                self.app_server.send(&body)?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    Vec::new(),
                    None,
                )
            }
            Operation::AppServerPoll => {
                require_empty_body_and_metadata(&body, request.metadata)?;
                match self.app_server.poll()? {
                    AppServerPoll::Message(frame) => {
                        validate_app_server_frame(&frame)?;
                        success(request.request_id, ResponseOutcome::Succeeded, frame, None)
                    }
                    AppServerPoll::Idle => {
                        success(request.request_id, ResponseOutcome::Idle, Vec::new(), None)
                    }
                    AppServerPoll::Closed => success(
                        request.request_id,
                        ResponseOutcome::Closed,
                        Vec::new(),
                        None,
                    ),
                }
            }
            Operation::StageAttachment => {
                let metadata: StageAttachment = parse_metadata(request.metadata)?;
                let path = self.files.stage_attachment(
                    &metadata.attachment_id,
                    metadata.length,
                    metadata.file_digest,
                    &body,
                )?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    Vec::new(),
                    Some(json!({"path": path.to_string_lossy()})),
                )
            }
            Operation::RemoveAttachment => {
                require_empty_body(&body)?;
                let metadata: AttachmentIdentity = parse_metadata(request.metadata)?;
                self.files.remove_attachment(&metadata.attachment_id)?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    Vec::new(),
                    None,
                )
            }
            Operation::PrepareResultDrop => {
                require_empty_body(&body)?;
                let metadata: ResultDropIdentity = parse_metadata(request.metadata)?;
                let path = self.files.prepare_result_drop(&metadata.result_drop_id)?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    Vec::new(),
                    Some(json!({"path": path.to_string_lossy()})),
                )
            }
            Operation::CollectResultFiles => {
                require_empty_body(&body)?;
                let metadata: ResultDropIdentity = parse_metadata(request.metadata)?;
                let collected = self.files.collect_result_files(&metadata.result_drop_id)?;
                let response_metadata = serde_json::to_value(json!({"files": collected.files}))
                    .map_err(|_| {
                        protocol_error(
                            SessionErrorCode::Frame,
                            "result manifest could not be encoded",
                        )
                    })?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    collected.body,
                    Some(response_metadata),
                )
            }
            Operation::RemoveResultDrop => {
                require_empty_body(&body)?;
                let metadata: ResultDropIdentity = parse_metadata(request.metadata)?;
                self.files.remove_result_drop(&metadata.result_drop_id)?;
                success(
                    request.request_id,
                    ResponseOutcome::Succeeded,
                    Vec::new(),
                    None,
                )
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StageAttachment {
    attachment_id: Identifier,
    length: u64,
    file_digest: Digest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AttachmentIdentity {
    attachment_id: Identifier,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ResultDropIdentity {
    result_drop_id: Identifier,
}

fn parse_metadata<T: for<'de> Deserialize<'de>>(
    metadata: Option<Value>,
) -> Result<T, SessionError> {
    serde_json::from_value(
        metadata.ok_or_else(|| {
            protocol_error(SessionErrorCode::Frame, "operation metadata is missing")
        })?,
    )
    .map_err(|_| protocol_error(SessionErrorCode::Frame, "operation metadata is malformed"))
}

fn require_no_metadata(metadata: Option<Value>) -> Result<(), SessionError> {
    match metadata {
        None => Ok(()),
        Some(Value::Object(object)) if object.is_empty() => Ok(()),
        Some(_) => Err(protocol_error(
            SessionErrorCode::Frame,
            "operation does not accept metadata",
        )),
    }
}

fn require_empty_body_and_metadata(
    body: &[u8],
    metadata: Option<Value>,
) -> Result<(), SessionError> {
    require_empty_body(body)?;
    require_no_metadata(metadata)
}

fn require_empty_body(body: &[u8]) -> Result<(), SessionError> {
    if body.is_empty() {
        Ok(())
    } else {
        Err(protocol_error(
            SessionErrorCode::Frame,
            "operation requires an empty body",
        ))
    }
}

fn validate_app_server_frame(body: &[u8]) -> Result<(), SessionError> {
    if body.len() > APP_SERVER_FRAME_MAX {
        return Err(protocol_error(
            SessionErrorCode::Limit,
            "app-server frame exceeds its bound",
        ));
    }
    decode_strict_json::<Value>(body).map_err(|_| {
        protocol_error(
            SessionErrorCode::Frame,
            "app-server frame is not valid JSON",
        )
    })?;
    Ok(())
}

fn success(
    request_id: Identifier,
    outcome: ResponseOutcome,
    body: Vec<u8>,
    metadata: Option<Value>,
) -> Result<(SessionResponse, Vec<u8>), SessionError> {
    let header = SessionResponse::success(request_id, outcome, &body, metadata)?;
    Ok((header, body))
}

fn protocol_error(code: SessionErrorCode, message: &'static str) -> SessionError {
    SessionError::new(code, false, message)
}

fn reserve_replay_bytes(current: usize, additional: usize) -> Result<usize, SessionError> {
    let next = current.checked_add(additional).ok_or_else(|| {
        protocol_error(
            SessionErrorCode::Limit,
            "connection replay byte bound cannot be represented",
        )
    })?;
    if next > REPLAY_RESPONSE_BYTES_MAX {
        return Err(protocol_error(
            SessionErrorCode::Limit,
            "connection replay byte bound is exhausted",
        ));
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::{REPLAY_RESPONSE_BYTES_MAX, reserve_replay_bytes};
    use crate::SessionErrorCode;

    #[test]
    fn replay_body_accounting_rejects_aggregate_overflow() {
        assert_eq!(
            reserve_replay_bytes(REPLAY_RESPONSE_BYTES_MAX, 1)
                .unwrap_err()
                .code(),
            SessionErrorCode::Limit
        );
        assert_eq!(
            reserve_replay_bytes(1, usize::MAX).unwrap_err().code(),
            SessionErrorCode::Limit
        );
    }
}
