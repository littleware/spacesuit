use std::io::{Read, Write};

use serde_json::Value;

use crate::{
    AgentSessionIdentity, Digest, FrameReader, FrameWriter, Identifier, Operation,
    REPLAY_RESPONSE_BYTES_MAX, REPLAY_RESPONSE_COUNT_MAX, REQUEST_BODY_MAX, RESPONSE_BODY_MAX,
    ResponseOutcome, SessionAccepted, SessionError, SessionErrorCode, SessionHello, SessionRequest,
    SessionResponse,
};

/// One validated response from the exact authenticated environment session.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionReply {
    pub request_id: Identifier,
    pub outcome: ResponseOutcome,
    pub body: Vec<u8>,
    pub metadata: Option<Value>,
}

/// Minimal Hub-side client for one forced-command environment session.
///
/// The transport owns separate read and write halves so it can be backed by a
/// restricted SSH child process without adding an SSH implementation here.
pub struct SessionClient<R, W> {
    reader: FrameReader<R>,
    writer: FrameWriter<W>,
    identity: AgentSessionIdentity,
    connection_generation: u64,
    next_request: u64,
    response_bytes: usize,
    usable: bool,
}

impl<R: Read, W: Write> SessionClient<R, W> {
    pub fn connect(
        input: R,
        output: W,
        expected_identity: AgentSessionIdentity,
    ) -> Result<Self, SessionError> {
        let mut reader = FrameReader::new(input);
        let mut writer = FrameWriter::new(output);
        writer.write(&SessionHello::new(expected_identity.clone()), &[], 0, 0)?;
        let accepted: SessionAccepted = reader.read_header()?.ok_or_else(|| {
            SessionError::new(
                SessionErrorCode::Frame,
                true,
                "environment session closed before its handshake",
            )
        })?;
        if accepted.contract_version != crate::CONTRACT_VERSION {
            return Err(SessionError::new(
                SessionErrorCode::Version,
                false,
                "environment session contract version does not match",
            ));
        }
        if accepted.identity != expected_identity || accepted.connection_generation == 0 {
            return Err(SessionError::new(
                SessionErrorCode::Identity,
                false,
                "environment session route identity does not match",
            ));
        }
        Ok(Self {
            reader,
            writer,
            identity: expected_identity,
            connection_generation: accepted.connection_generation,
            next_request: 1,
            response_bytes: 0,
            usable: true,
        })
    }

    #[must_use]
    pub const fn identity(&self) -> &AgentSessionIdentity {
        &self.identity
    }

    #[must_use]
    pub const fn connection_generation(&self) -> u64 {
        self.connection_generation
    }

    /// Let consumers retire the transport before another request exceeds the
    /// endpoint's connection-local replay capacity. This does not change errors
    /// returned by the endpoint or retry any prior operation.
    #[must_use]
    pub const fn replay_capacity_exhausted(&self) -> bool {
        self.next_request > REPLAY_RESPONSE_COUNT_MAX as u64
            || self.response_bytes >= REPLAY_RESPONSE_BYTES_MAX
    }

    /// Execute one bounded operation. Any uncertain transport/protocol failure
    /// poisons this connection so a caller cannot accidentally continue after
    /// losing correlation; recovery must establish a fresh session and
    /// reconcile through the app-server.
    pub fn request(
        &mut self,
        operation: Operation,
        metadata: Option<Value>,
        body: &[u8],
    ) -> Result<SessionReply, SessionError> {
        if !self.usable {
            return Err(SessionError::new(
                SessionErrorCode::Conflict,
                false,
                "environment session is no longer usable",
            ));
        }
        let request_id = Identifier::new(format!("request-{}", self.next_request))?;
        self.next_request = self.next_request.checked_add(1).ok_or_else(|| {
            self.usable = false;
            SessionError::new(
                SessionErrorCode::Limit,
                false,
                "environment session request sequence is exhausted",
            )
        })?;
        let request = SessionRequest::new(request_id.clone(), operation, metadata, body)?;

        self.usable = false;
        self.writer
            .write(&request, body, request.body_length, REQUEST_BODY_MAX)?;
        let response: SessionResponse = self.reader.read_header()?.ok_or_else(|| {
            SessionError::new(
                SessionErrorCode::Frame,
                true,
                "environment session closed before its response",
            )
        })?;
        let response_body = self
            .reader
            .read_body(response.body_length, RESPONSE_BODY_MAX)?;
        validate_response(&request_id, &response, &response_body)?;
        self.response_bytes = self.response_bytes.saturating_add(response_body.len());
        self.usable = true;

        if response.outcome == ResponseOutcome::Failed {
            return match (response.error_code, response.retryable) {
                (Some(code), Some(retryable)) => Err(SessionError::new(
                    code,
                    retryable,
                    "environment session operation failed",
                )),
                _ => Err(invalid_response(
                    "environment session failure response is inconsistent",
                )),
            };
        }
        Ok(SessionReply {
            request_id,
            outcome: response.outcome,
            body: response_body,
            metadata: response.metadata,
        })
    }

    #[must_use]
    pub fn into_parts(self) -> (R, W) {
        (self.reader.into_inner(), self.writer.into_inner())
    }
}

fn validate_response(
    request_id: &Identifier,
    response: &SessionResponse,
    body: &[u8],
) -> Result<(), SessionError> {
    if &response.request_id != request_id {
        return Err(invalid_response(
            "environment session response correlation does not match",
        ));
    }
    if response.metadata.as_ref().is_some_and(|value| {
        !value.is_object() || value.as_object().is_some_and(|object| object.len() > 32)
    }) {
        return Err(invalid_response(
            "environment session response metadata is outside its bound",
        ));
    }

    match response.outcome {
        ResponseOutcome::Failed => {
            if !body.is_empty()
                || response.content_digest.is_some()
                || response.error_code.is_none()
                || response.retryable.is_none()
                || response.metadata.is_some()
            {
                return Err(invalid_response(
                    "environment session failure response is inconsistent",
                ));
            }
        }
        ResponseOutcome::Succeeded => {
            if response.error_code.is_some() || response.retryable.is_some() {
                return Err(invalid_response(
                    "environment session success response contains an error",
                ));
            }
            validate_body_digest(response.content_digest, body)?;
        }
        ResponseOutcome::Idle | ResponseOutcome::Closed => {
            if !body.is_empty()
                || response.content_digest.is_some()
                || response.error_code.is_some()
                || response.retryable.is_some()
                || response.metadata.is_some()
            {
                return Err(invalid_response(
                    "environment session poll response is inconsistent",
                ));
            }
        }
    }
    Ok(())
}

fn validate_body_digest(digest: Option<Digest>, body: &[u8]) -> Result<(), SessionError> {
    match (digest, body.is_empty()) {
        (None, true) => Ok(()),
        (Some(expected), false) if expected == Digest::of(body) => Ok(()),
        _ => Err(invalid_response(
            "environment session response body digest does not match",
        )),
    }
}

fn invalid_response(message: &'static str) -> SessionError {
    SessionError::new(SessionErrorCode::Frame, false, message)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use serde_json::json;

    use super::SessionClient;
    use crate::{
        AgentSessionIdentity, Digest, FrameReader, FrameWriter, Identifier, Operation,
        RESPONSE_BODY_MAX, ResponseOutcome, SessionAccepted, SessionErrorCode, SessionRequest,
        SessionResponse, protocol,
    };

    fn id(value: &str) -> Identifier {
        Identifier::new(value).unwrap()
    }

    fn identity() -> AgentSessionIdentity {
        AgentSessionIdentity::new(id("project-1"), id("environment-1"), id("app-server-1"), 3)
            .unwrap()
    }

    fn accepted(identity: AgentSessionIdentity) -> SessionAccepted {
        SessionAccepted {
            kind: protocol::AcceptedKind::SessionAccepted,
            contract_version: crate::CONTRACT_VERSION.to_owned(),
            identity,
            connection_generation: 7,
        }
    }

    fn encode<T: serde::Serialize>(header: &T, body: &[u8], maximum: usize) -> Vec<u8> {
        let mut bytes = Vec::new();
        FrameWriter::new(&mut bytes)
            .write(header, body, body.len() as u64, maximum)
            .unwrap();
        bytes
    }

    #[test]
    fn handshake_and_requests_are_exact_and_monotonic() {
        let identity = identity();
        let mut inbound = encode(&accepted(identity.clone()), &[], 0);
        let first = SessionResponse::success(
            id("request-1"),
            ResponseOutcome::Succeeded,
            b"one",
            Some(json!({"source": "app-server"})),
        )
        .unwrap();
        inbound.extend(encode(&first, b"one", RESPONSE_BODY_MAX));
        let second =
            SessionResponse::success(id("request-2"), ResponseOutcome::Idle, &[], None).unwrap();
        inbound.extend(encode(&second, &[], RESPONSE_BODY_MAX));

        let mut client =
            SessionClient::connect(Cursor::new(inbound), Vec::new(), identity.clone()).unwrap();
        assert_eq!(client.identity(), &identity);
        assert_eq!(client.connection_generation(), 7);
        let first = client.request(Operation::AppServerPoll, None, &[]).unwrap();
        assert_eq!(first.body, b"one");
        assert_eq!(first.metadata, Some(json!({"source": "app-server"})));
        assert_eq!(
            client
                .request(Operation::AppServerPoll, None, &[])
                .unwrap()
                .outcome,
            ResponseOutcome::Idle
        );

        let (_, outbound) = client.into_parts();
        let mut reader = FrameReader::new(Cursor::new(outbound));
        let hello: crate::SessionHello = reader.read_header().unwrap().unwrap();
        assert_eq!(hello.expected_identity, identity);
        let first: SessionRequest = reader.read_header().unwrap().unwrap();
        assert_eq!(first.request_id, id("request-1"));
        let second: SessionRequest = reader.read_header().unwrap().unwrap();
        assert_eq!(second.request_id, id("request-2"));
        assert!(reader.read_header::<serde_json::Value>().unwrap().is_none());
    }

    #[test]
    fn replay_capacity_tracks_count_and_observed_bytes_without_changing_errors() {
        let mut inbound = encode(&accepted(identity()), &[], 0);
        let response =
            SessionResponse::success(id("request-1"), ResponseOutcome::Succeeded, b"one", None)
                .unwrap();
        inbound.extend(encode(&response, b"one", RESPONSE_BODY_MAX));
        let mut client =
            SessionClient::connect(Cursor::new(inbound), Vec::new(), identity()).unwrap();
        assert!(!client.replay_capacity_exhausted());
        client.request(Operation::AppServerPoll, None, &[]).unwrap();
        assert_eq!(client.response_bytes, 3);
        assert!(!client.replay_capacity_exhausted());
        client.next_request = crate::REPLAY_RESPONSE_COUNT_MAX as u64;
        assert!(!client.replay_capacity_exhausted());
        client.next_request += 1;
        assert!(client.replay_capacity_exhausted());
        client.next_request = 2;
        client.response_bytes = crate::REPLAY_RESPONSE_BYTES_MAX - 1;
        assert!(!client.replay_capacity_exhausted());
        client.response_bytes += 1;
        assert!(client.replay_capacity_exhausted());

        let error = crate::SessionError::new(SessionErrorCode::Limit, false, "bound exceeded");
        let failure = SessionResponse::failure(id("request-1"), &error);
        let mut inbound = encode(&accepted(identity()), &[], 0);
        inbound.extend(encode(&failure, &[], RESPONSE_BODY_MAX));
        let mut client =
            SessionClient::connect(Cursor::new(inbound), Vec::new(), identity()).unwrap();
        let error = client
            .request(Operation::AppServerPoll, None, &[])
            .unwrap_err();
        assert_eq!(error.code(), SessionErrorCode::Limit);
        assert!(!error.retryable());
    }

    #[test]
    fn wrong_handshake_identity_fails_before_a_request() {
        let expected = identity();
        let wrong =
            AgentSessionIdentity::new(id("project-1"), id("environment-2"), id("app-server-1"), 3)
                .unwrap();
        let inbound = encode(&accepted(wrong), &[], 0);
        let error = SessionClient::connect(Cursor::new(inbound), Vec::new(), expected)
            .err()
            .unwrap();
        assert_eq!(error.code(), SessionErrorCode::Identity);
    }

    #[test]
    fn unsupported_peer_version_fails_before_a_request() {
        let mut peer = accepted(identity());
        peer.contract_version = "1.0.0".to_owned();
        let inbound = encode(&peer, &[], 0);
        let mut output = Vec::new();
        let error = SessionClient::connect(Cursor::new(inbound), &mut output, identity())
            .err()
            .unwrap();
        assert_eq!(error.code(), SessionErrorCode::Version);
        let mut sent = FrameReader::new(Cursor::new(output));
        assert!(sent.read_header::<crate::SessionHello>().unwrap().is_some());
        assert!(
            sent.read_header::<crate::SessionRequest>()
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn connection_closed_before_handshake_can_be_retried() {
        let error = SessionClient::connect(Cursor::new(Vec::<u8>::new()), Vec::new(), identity())
            .err()
            .unwrap();
        assert_eq!(error.code(), SessionErrorCode::Frame);
        assert!(error.retryable());
    }

    #[test]
    fn crossed_response_poisons_the_connection() {
        let identity = identity();
        let mut inbound = encode(&accepted(identity.clone()), &[], 0);
        let crossed = SessionResponse::success(
            id("request-elsewhere"),
            ResponseOutcome::Succeeded,
            &[],
            None,
        )
        .unwrap();
        inbound.extend(encode(&crossed, &[], RESPONSE_BODY_MAX));
        let mut client =
            SessionClient::connect(Cursor::new(inbound), Vec::new(), identity).unwrap();
        assert_eq!(
            client
                .request(Operation::AppServerPoll, None, &[])
                .unwrap_err()
                .code(),
            SessionErrorCode::Frame
        );
        assert_eq!(
            client
                .request(Operation::AppServerPoll, None, &[])
                .unwrap_err()
                .code(),
            SessionErrorCode::Conflict
        );
    }

    #[test]
    fn response_body_digest_is_verified() {
        let identity = identity();
        let mut inbound = encode(&accepted(identity.clone()), &[], 0);
        let response = SessionResponse {
            kind: protocol::ResponseKind::SessionResponse,
            request_id: id("request-1"),
            outcome: ResponseOutcome::Succeeded,
            body_length: 3,
            content_digest: Some(Digest::of(b"not-the-body")),
            error_code: None,
            retryable: None,
            metadata: None,
        };
        inbound.extend(encode(&response, b"yes", RESPONSE_BODY_MAX));
        let mut client =
            SessionClient::connect(Cursor::new(inbound), Vec::new(), identity).unwrap();
        assert_eq!(
            client
                .request(Operation::AppServerPoll, None, &[])
                .unwrap_err()
                .code(),
            SessionErrorCode::Frame
        );
    }
}
