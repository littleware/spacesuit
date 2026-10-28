use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    io::{Cursor, Write as _},
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        Arc, Barrier, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use serde_json::json;
use spacesuit_agent_session::{
    APP_SERVER_FRAME_MAX, AgentSessionIdentity, AppServerPoll, AppServerPort, CONTRACT_VERSION,
    Digest, FrameReader, FrameWriter, HEADER_MAX, Identifier, Operation, OwnedFileStore,
    REQUEST_BODY_MAX, ResponseOutcome, SessionAccepted, SessionEngine, SessionError,
    SessionErrorCode, SessionHello, SessionRequest, SessionResponse,
};

static TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct TestRoots {
    root: PathBuf,
    inbox: PathBuf,
    outbox: PathBuf,
}

impl TestRoots {
    fn new() -> Self {
        let serial = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "spacesuit-agent-session-test-{}-{serial}",
            std::process::id()
        ));
        let inbox = root.join("inbox");
        let outbox = root.join("outbox");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&inbox).unwrap();
        fs::create_dir(&outbox).unwrap();
        Self {
            root,
            inbox,
            outbox,
        }
    }

    fn store(&self) -> OwnedFileStore {
        OwnedFileStore::open(&self.inbox, &self.outbox).unwrap()
    }
}

impl Drop for TestRoots {
    fn drop(&mut self) {
        assert!(self.root.starts_with(std::env::temp_dir()));
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[derive(Default)]
struct FakeState {
    sent: Vec<Vec<u8>>,
    polls: VecDeque<AppServerPoll>,
}

#[derive(Clone, Default)]
struct FakePort(Rc<RefCell<FakeState>>);

impl AppServerPort for FakePort {
    fn send(&mut self, frame: &[u8]) -> Result<(), SessionError> {
        self.0.borrow_mut().sent.push(frame.to_vec());
        Ok(())
    }

    fn poll(&mut self) -> Result<AppServerPoll, SessionError> {
        Ok(self
            .0
            .borrow_mut()
            .polls
            .pop_front()
            .unwrap_or(AppServerPoll::Idle))
    }
}

#[derive(Clone)]
struct ConcurrentPort {
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
    send_barrier: Arc<Barrier>,
}

impl AppServerPort for ConcurrentPort {
    fn send(&mut self, frame: &[u8]) -> Result<(), SessionError> {
        self.send_barrier.wait();
        self.sent.lock().unwrap().push(frame.to_vec());
        Ok(())
    }

    fn poll(&mut self) -> Result<AppServerPoll, SessionError> {
        Ok(AppServerPoll::Idle)
    }
}

#[derive(Default)]
struct DisconnectAfterHandshake {
    bytes: Vec<u8>,
    writes: usize,
}

impl std::io::Write for DisconnectAfterHandshake {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.writes >= 2 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "test transport disconnected",
            ));
        }
        self.writes += 1;
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn identifier(value: &str) -> Identifier {
    Identifier::new(value).unwrap()
}

fn identity(generation: u64) -> AgentSessionIdentity {
    AgentSessionIdentity::new(
        identifier("project-1"),
        identifier("environment-1"),
        identifier("app-server-1"),
        generation,
    )
    .unwrap()
}

fn request(
    id: &str,
    operation: Operation,
    metadata: Option<serde_json::Value>,
    body: &[u8],
) -> SessionRequest {
    SessionRequest::new(identifier(id), operation, metadata, body).unwrap()
}

fn encode_session(hello: &SessionHello, requests: &[(SessionRequest, Vec<u8>)]) -> Vec<u8> {
    let mut writer = FrameWriter::new(Vec::new());
    writer.write(hello, &[], 0, 0).unwrap();
    for (header, body) in requests {
        writer
            .write(header, body, header.body_length, REQUEST_BODY_MAX)
            .unwrap();
    }
    writer.into_inner()
}

fn decode_session(output: Vec<u8>) -> (SessionAccepted, Vec<(SessionResponse, Vec<u8>)>) {
    let mut reader = FrameReader::new(Cursor::new(output));
    let accepted = reader.read_header::<SessionAccepted>().unwrap().unwrap();
    let mut responses = Vec::new();
    while let Some(response) = reader.read_header::<SessionResponse>().unwrap() {
        let body = reader
            .read_body(
                response.body_length,
                spacesuit_agent_session::RESPONSE_BODY_MAX,
            )
            .unwrap();
        responses.push((response, body));
    }
    (accepted, responses)
}

#[test]
fn framing_round_trips_and_rejects_unknown_fields() {
    let hello = SessionHello::new(identity(1));
    let mut writer = FrameWriter::new(Vec::new());
    writer.write(&hello, &[], 0, 0).unwrap();
    let bytes = writer.into_inner();
    assert_eq!(
        FrameReader::new(Cursor::new(bytes))
            .read_header::<SessionHello>()
            .unwrap(),
        Some(hello)
    );

    let malformed = format!(
        "{{\"kind\":\"session-hello\",\"contractVersion\":\"{CONTRACT_VERSION}\",\"expectedIdentity\":{{\"projectId\":\"p\",\"environmentId\":\"e\",\"appServerId\":\"a\",\"environmentGeneration\":1}},\"unexpected\":true}}"
    );
    let mut bytes = (malformed.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(malformed.as_bytes());
    let error = FrameReader::new(Cursor::new(bytes))
        .read_header::<SessionHello>()
        .unwrap_err();
    assert_eq!(error.code(), SessionErrorCode::Frame);

    let duplicate = format!(
        "{{\"kind\":\"session-hello\",\"kind\":\"session-hello\",\"contractVersion\":\"{CONTRACT_VERSION}\",\"expectedIdentity\":{{\"projectId\":\"p\",\"environmentId\":\"e\",\"appServerId\":\"a\",\"environmentGeneration\":1}}}}"
    );
    let mut bytes = (duplicate.len() as u32).to_be_bytes().to_vec();
    bytes.extend_from_slice(duplicate.as_bytes());
    assert_eq!(
        FrameReader::new(Cursor::new(bytes))
            .read_header::<SessionHello>()
            .unwrap_err()
            .code(),
        SessionErrorCode::Frame
    );
}

#[test]
fn framing_rejects_header_body_limits_and_truncation_before_allocation() {
    let mut oversized = ((HEADER_MAX + 1) as u32).to_be_bytes().to_vec();
    oversized.push(b'{');
    assert_eq!(
        FrameReader::new(Cursor::new(oversized))
            .read_header::<SessionHello>()
            .unwrap_err()
            .code(),
        SessionErrorCode::Limit
    );

    let mut truncated_header = 5_u32.to_be_bytes().to_vec();
    truncated_header.extend_from_slice(b"{}");
    assert_eq!(
        FrameReader::new(Cursor::new(truncated_header))
            .read_header::<SessionHello>()
            .unwrap_err()
            .code(),
        SessionErrorCode::Frame
    );

    let mut reader = FrameReader::new(Cursor::new(vec![1, 2]));
    assert_eq!(
        reader.read_body(3, REQUEST_BODY_MAX).unwrap_err().code(),
        SessionErrorCode::Frame
    );
    assert_eq!(
        FrameReader::new(Cursor::new(Vec::<u8>::new()))
            .read_body((REQUEST_BODY_MAX + 1) as u64, REQUEST_BODY_MAX)
            .unwrap_err()
            .code(),
        SessionErrorCode::Limit
    );
}

#[test]
fn handshake_requires_supported_version_and_well_formed_observations() {
    assert_eq!(
        AgentSessionIdentity::new(identifier("p"), identifier("e"), identifier("a"), 0)
            .unwrap_err()
            .code(),
        SessionErrorCode::Identity
    );

    let roots = TestRoots::new();
    let mut wrong_version = SessionHello::new(identity(1));
    wrong_version.contract_version = "1.0.0".to_owned();
    let attachment = identifier("pending-receipt");
    let body = b"receipt";
    let path = roots
        .store()
        .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
        .unwrap();
    let requests = [
        (
            request(
                "request-1",
                Operation::RemoveAttachment,
                Some(json!({"attachmentId": attachment})),
                &[],
            ),
            Vec::new(),
        ),
        (
            request("request-2", Operation::AppServerSend, None, b"{}"),
            b"{}".to_vec(),
        ),
    ];
    let port = FakePort::default();
    let mut engine = SessionEngine::new(identity(1), 10, port.clone(), roots.store()).unwrap();
    assert_eq!(
        engine
            .serve(
                Cursor::new(encode_session(&wrong_version, &requests)),
                Vec::new()
            )
            .unwrap_err()
            .code(),
        SessionErrorCode::Version
    );
    assert_eq!(fs::read(&path).unwrap(), body);
    assert!(port.0.borrow().sent.is_empty());
    roots.store().remove_attachment(&attachment).unwrap();

    let roots = TestRoots::new();
    assert_eq!(
        SessionEngine::new(identity(1), 0, FakePort::default(), roots.store())
            .err()
            .unwrap()
            .code(),
        SessionErrorCode::Identity
    );
}

#[test]
fn cached_identity_and_age_do_not_gate_commands_or_redirect_the_endpoint() {
    for generation in [1, 5] {
        let roots = TestRoots::new();
        let port = FakePort::default();
        let current = identity(3);
        let cached = AgentSessionIdentity::new(
            identifier("cached-project"),
            identifier("cached-environment"),
            identifier("cached-app-server"),
            generation,
        )
        .unwrap();
        let body = br#"{"method":"thread/list"}"#.to_vec();
        let attachment = identifier("cached-client-file");
        let file = b"client work".to_vec();
        let requests = [
            (
                request("request-1", Operation::AppServerSend, None, &body),
                body.clone(),
            ),
            (
                request(
                    "request-2",
                    Operation::StageAttachment,
                    Some(
                        json!({"attachmentId": attachment, "length": file.len(), "fileDigest": Digest::of(&file)}),
                    ),
                    &file,
                ),
                file.clone(),
            ),
        ];
        let mut engine =
            SessionEngine::new(current.clone(), 9, port.clone(), roots.store()).unwrap();
        let mut output = Vec::new();
        engine
            .serve(
                Cursor::new(encode_session(&SessionHello::new(cached), &requests)),
                &mut output,
            )
            .unwrap();
        let (accepted, responses) = decode_session(output);
        assert_eq!(accepted.identity, current);
        assert_eq!(port.0.borrow().sent, vec![body]);
        assert!(
            responses
                .iter()
                .all(|(response, _)| response.outcome == ResponseOutcome::Succeeded)
        );
        assert_eq!(
            fs::read(roots.store().attachment_path(&attachment)).unwrap(),
            file
        );
    }
}

#[test]
fn app_server_send_poll_and_duplicate_replay_are_exact() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    port.0
        .borrow_mut()
        .polls
        .push_back(AppServerPoll::Message(br#"{"event":"ready"}"#.to_vec()));
    let sent = br#"{"method":"thread/list"}"#.to_vec();
    let send = request("request-1", Operation::AppServerSend, None, &sent);
    let poll = request("request-2", Operation::AppServerPoll, None, &[]);
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[
            (send.clone(), sent.clone()),
            (send, sent.clone()),
            (poll, Vec::new()),
        ],
    );
    let mut output = Vec::new();
    let mut engine = SessionEngine::new(identity(1), 7, port.clone(), roots.store()).unwrap();
    engine.serve(Cursor::new(input), &mut output).unwrap();
    let (accepted, responses) = decode_session(output);
    assert_eq!(accepted.connection_generation, 7);
    assert_eq!(port.0.borrow().sent, vec![sent]);
    assert_eq!(responses.len(), 3);
    assert_eq!(responses[0], responses[1]);
    assert_eq!(responses[2].0.outcome, ResponseOutcome::Succeeded);
    assert_eq!(responses[2].1, br#"{"event":"ready"}"#);
}

#[test]
fn changed_duplicate_is_a_hard_conflict() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    let first_body = br#"{"method":"one"}"#.to_vec();
    let changed_body = br#"{"method":"two"}"#.to_vec();
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[
            (
                request("request-1", Operation::AppServerSend, None, &first_body),
                first_body,
            ),
            (
                request("request-1", Operation::AppServerSend, None, &changed_body),
                changed_body,
            ),
        ],
    );
    let mut output = Vec::new();
    let mut engine = SessionEngine::new(identity(1), 1, port.clone(), roots.store()).unwrap();
    assert_eq!(
        engine
            .serve(Cursor::new(input), &mut output)
            .unwrap_err()
            .code(),
        SessionErrorCode::Conflict
    );
    let (_, responses) = decode_session(output);
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[1].0.error_code, Some(SessionErrorCode::Conflict));
    assert_eq!(port.0.borrow().sent.len(), 1);
}

#[test]
fn reconnect_starts_a_fresh_duplicate_domain_without_replay() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    for (cached, generation, body) in [
        (5, 1, br#"{"method":"one"}"#.as_slice()),
        (1, 2, br#"{"method":"two"}"#.as_slice()),
    ] {
        let input = encode_session(
            &SessionHello::new(identity(cached)),
            &[(
                request("request-1", Operation::AppServerSend, None, body),
                body.to_vec(),
            )],
        );
        SessionEngine::new(identity(3), generation, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), Vec::new())
            .unwrap();
    }
    assert_eq!(port.0.borrow().sent.len(), 2);
}

#[test]
fn simultaneous_clients_with_different_observations_send_independent_commands() {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let send_barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();

    for (cached, connection_generation, body) in [
        (1, 11, br#"{"method":"one"}"#.to_vec()),
        (5, 12, br#"{"method":"two"}"#.to_vec()),
    ] {
        let port = ConcurrentPort {
            sent: Arc::clone(&sent),
            send_barrier: Arc::clone(&send_barrier),
        };
        handles.push(thread::spawn(move || {
            let roots = TestRoots::new();
            let input = encode_session(
                &SessionHello::new(identity(cached)),
                &[(
                    request("request-1", Operation::AppServerSend, None, &body),
                    body,
                )],
            );
            let mut output = Vec::new();
            SessionEngine::new(identity(3), connection_generation, port, roots.store())
                .unwrap()
                .serve(Cursor::new(input), &mut output)
                .unwrap();
            let (accepted, responses) = decode_session(output);
            assert_eq!(responses.len(), 1);
            assert_eq!(responses[0].0.outcome, ResponseOutcome::Succeeded);
            accepted.connection_generation
        }));
    }

    let mut generations = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    generations.sort_unstable();
    assert_eq!(generations, vec![11, 12]);
    let mut sent = sent.lock().unwrap().clone();
    sent.sort();
    assert_eq!(
        sent,
        vec![
            br#"{"method":"one"}"#.to_vec(),
            br#"{"method":"two"}"#.to_vec()
        ]
    );
}

#[test]
fn reconnect_reads_accepted_app_server_state_without_replaying_lost_request() {
    let port = FakePort::default();
    port.0
        .borrow_mut()
        .polls
        .push_back(AppServerPoll::Message(br#"{"event":"accepted"}"#.to_vec()));
    let body = br#"{"method":"thread/start"}"#.to_vec();
    let first_input = encode_session(
        &SessionHello::new(identity(1)),
        &[(
            request("request-1", Operation::AppServerSend, None, &body),
            body.clone(),
        )],
    );
    let roots = TestRoots::new();
    let mut disconnected = DisconnectAfterHandshake::default();
    assert_eq!(
        SessionEngine::new(identity(1), 21, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(first_input), &mut disconnected)
            .unwrap_err()
            .code(),
        SessionErrorCode::Frame
    );
    let accepted = FrameReader::new(Cursor::new(disconnected.bytes))
        .read_header::<SessionAccepted>()
        .unwrap()
        .unwrap();
    assert_eq!(accepted.connection_generation, 21);

    let second_input = encode_session(
        &SessionHello::new(identity(1)),
        &[(
            request("request-1", Operation::AppServerPoll, None, &[]),
            Vec::new(),
        )],
    );
    let mut output = Vec::new();
    SessionEngine::new(identity(1), 22, port.clone(), roots.store())
        .unwrap()
        .serve(Cursor::new(second_input), &mut output)
        .unwrap();
    let (accepted, responses) = decode_session(output);
    assert_eq!(accepted.connection_generation, 22);
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0].1, br#"{"event":"accepted"}"#);
    assert_eq!(port.0.borrow().sent, vec![body]);
}

#[test]
fn long_polling_session_can_send_and_read_its_reply() {
    // TC-CON-ENVIRONMENT-002: idle traffic cannot strand a successful send.
    let roots = TestRoots::new();
    let port = FakePort::default();
    let polls = 4_096;
    port.0
        .borrow_mut()
        .polls
        .extend((0..polls).map(|_| AppServerPoll::Idle));
    port.0
        .borrow_mut()
        .polls
        .push_back(AppServerPoll::Message(br#"{"result":"done"}"#.to_vec()));
    let mut requests = (1..=polls)
        .map(|index| {
            (
                request(
                    &format!("request-{index}"),
                    Operation::AppServerPoll,
                    None,
                    &[],
                ),
                Vec::new(),
            )
        })
        .collect::<Vec<_>>();
    let body = br#"{"method":"thread/read"}"#.to_vec();
    requests.push((
        request(
            &format!("request-{}", polls + 1),
            Operation::AppServerSend,
            None,
            &body,
        ),
        body.clone(),
    ));
    requests.push((
        request(
            &format!("request-{}", polls + 2),
            Operation::AppServerPoll,
            None,
            &[],
        ),
        Vec::new(),
    ));
    let input = encode_session(&SessionHello::new(identity(1)), &requests);
    let mut output = Vec::new();
    SessionEngine::new(identity(1), 1, port.clone(), roots.store())
        .unwrap()
        .serve(Cursor::new(input), &mut output)
        .unwrap();
    let (_, responses) = decode_session(output);
    assert_eq!(responses.len(), polls + 2);
    assert_eq!(responses.last().unwrap().1, br#"{"result":"done"}"#);
    assert_eq!(port.0.borrow().sent, vec![body]);
}

#[test]
fn old_skipped_and_malformed_sequences_fail_before_effects() {
    for (prefix, attempted, expected) in [
        (2, "request-1", SessionErrorCode::Conflict),
        (1, "request-3", SessionErrorCode::Conflict),
        (0, "request-2", SessionErrorCode::Conflict),
        (0, "request-0", SessionErrorCode::Frame),
        (0, "request-01", SessionErrorCode::Frame),
        (0, "request-a", SessionErrorCode::Frame),
        (0, "request-18446744073709551616", SessionErrorCode::Frame),
    ] {
        let roots = TestRoots::new();
        let port = FakePort::default();
        let mut requests = (1..=prefix)
            .map(|index| {
                (
                    request(
                        &format!("request-{index}"),
                        Operation::AppServerPoll,
                        None,
                        &[],
                    ),
                    Vec::new(),
                )
            })
            .collect::<Vec<_>>();
        let body = br#"{"method":"turn/start"}"#.to_vec();
        requests.push((
            request(attempted, Operation::AppServerSend, None, &body),
            body,
        ));
        let mut output = Vec::new();
        let input = encode_session(&SessionHello::new(identity(1)), &requests);
        let error = SessionEngine::new(identity(1), 1, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), &mut output)
            .unwrap_err();
        assert_eq!(error.code(), expected, "{attempted}");
        assert!(port.0.borrow().sent.is_empty());
        let (_, responses) = decode_session(output);
        assert_eq!(responses.last().unwrap().0.error_code, Some(expected));
    }
}

#[test]
fn repeated_bounded_output_does_not_exhaust_the_session() {
    struct RepeatedOutput(Vec<u8>);
    impl AppServerPort for RepeatedOutput {
        fn send(&mut self, _: &[u8]) -> Result<(), SessionError> {
            Ok(())
        }
        fn poll(&mut self) -> Result<AppServerPoll, SessionError> {
            Ok(AppServerPoll::Message(self.0.clone()))
        }
    }
    let roots = TestRoots::new();
    let body = serde_json::to_vec(&json!({"text": "x".repeat(2 * 1024 * 1024)})).unwrap();
    let count = spacesuit_agent_session::RESPONSE_BODY_MAX / body.len() + 2;
    let requests = (1..=count)
        .map(|index| {
            (
                request(
                    &format!("request-{index}"),
                    Operation::AppServerPoll,
                    None,
                    &[],
                ),
                Vec::new(),
            )
        })
        .collect::<Vec<_>>();
    let input = encode_session(&SessionHello::new(identity(1)), &requests);
    // Stream output to a sink: the test itself must not retain a result corpus.
    SessionEngine::new(identity(1), 1, RepeatedOutput(body), roots.store())
        .unwrap()
        .serve(Cursor::new(input), std::io::sink())
        .unwrap();
}

#[test]
fn app_server_frame_limit_and_json_are_enforced_without_upstream_send() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    let oversized = vec![b' '; APP_SERVER_FRAME_MAX + 1];
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[(
            request("request-1", Operation::AppServerSend, None, &oversized),
            oversized,
        )],
    );
    let mut output = Vec::new();
    SessionEngine::new(identity(1), 1, port.clone(), roots.store())
        .unwrap()
        .serve(Cursor::new(input), &mut output)
        .unwrap();
    let (_, responses) = decode_session(output);
    assert_eq!(responses[0].0.error_code, Some(SessionErrorCode::Limit));
    assert!(port.0.borrow().sent.is_empty());

    let roots = TestRoots::new();
    let bad_json = b"not-json".to_vec();
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[(
            request("request-1", Operation::AppServerSend, None, &bad_json),
            bad_json,
        )],
    );
    let mut output = Vec::new();
    SessionEngine::new(identity(1), 2, port.clone(), roots.store())
        .unwrap()
        .serve(Cursor::new(input), &mut output)
        .unwrap();
    let (_, responses) = decode_session(output);
    assert_eq!(responses[0].0.error_code, Some(SessionErrorCode::Frame));
    assert!(port.0.borrow().sent.is_empty());
}

#[test]
fn attachment_paths_are_derived_and_existing_content_is_verified() {
    assert!(Identifier::new("../escape").is_err());
    assert!(Identifier::new("path/escape").is_err());
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("attachment:1");
    let body = b"hello";
    assert_eq!(
        store
            .stage_attachment(&attachment, body.len() as u64, Digest::of(b"wrong"), body)
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    let path = store
        .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
        .unwrap();
    let canonical_inbox = fs::canonicalize(&roots.inbox).unwrap();
    assert_eq!(path.parent(), Some(canonical_inbox.as_path()));
    assert_eq!(fs::read(&path).unwrap(), body);
    assert_eq!(
        store
            .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
            .unwrap(),
        path
    );
    assert!(fs::metadata(&path).unwrap().permissions().readonly());
    for changed in [b"other".as_slice(), b"different length".as_slice()] {
        assert_eq!(
            store
                .stage_attachment(
                    &attachment,
                    changed.len() as u64,
                    Digest::of(changed),
                    changed
                )
                .unwrap_err()
                .code(),
            SessionErrorCode::File
        );
        assert_eq!(fs::read(&path).unwrap(), body);
    }
    store.remove_attachment(&attachment).unwrap();
    assert!(!path.exists());
}

// TC-CON-ENVIRONMENT-002 / FR-ENVIRONMENT-005-RADIO-SESSION AC-5: a lost removal response
// must settle through a fresh authenticated request without upstream replay.
#[test]
fn attachment_removal_recovers_after_a_lost_response_and_new_connection() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    let attachment = identifier("removed-receipt");
    let body = b"receipt";
    let path = roots
        .store()
        .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
        .unwrap();
    let remove = |id| {
        request(
            id,
            Operation::RemoveAttachment,
            Some(json!({"attachmentId": attachment})),
            &[],
        )
    };
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[(remove("request-1"), Vec::new())],
    );
    let mut disconnected = DisconnectAfterHandshake::default();
    assert_eq!(
        SessionEngine::new(identity(1), 1, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), &mut disconnected)
            .unwrap_err()
            .code(),
        SessionErrorCode::Frame
    );
    assert!(!path.exists());
    for generation in [2, 3] {
        let input = encode_session(
            &SessionHello::new(identity(1)),
            &[
                (remove("request-1"), Vec::new()),
                (remove("request-2"), Vec::new()),
            ],
        );
        let mut output = Vec::new();
        SessionEngine::new(identity(1), generation, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), &mut output)
            .unwrap();
        let (accepted, responses) = decode_session(output);
        assert_eq!(accepted.connection_generation, generation);
        assert_eq!(responses.len(), 2);
        for (response, bytes) in responses {
            assert_eq!(response.outcome, ResponseOutcome::Succeeded);
            assert!(response.metadata.is_none());
            assert!(bytes.is_empty());
        }
    }
    assert_eq!(fs::read_dir(&roots.inbox).unwrap().count(), 0);
    assert!(port.0.borrow().sent.is_empty());
}

// TC-CON-ENVIRONMENT-002: only absence in the valid owned inbox is success.
#[test]
fn attachment_removal_rejects_unsafe_entries_and_invalid_roots() {
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("owned-receipt");
    let path = store.attachment_path(&attachment);
    fs::create_dir(&path).unwrap();
    assert_eq!(
        store.remove_attachment(&attachment).unwrap_err().code(),
        SessionErrorCode::File
    );
    assert!(path.is_dir());
    fs::remove_dir(&path).unwrap();
    let outside = roots.root.join("absent-outside");
    symlink_file(&outside, &path);
    assert_eq!(
        store.remove_attachment(&attachment).unwrap_err().code(),
        SessionErrorCode::File
    );
    assert!(
        fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!outside.exists());
    fs::remove_file(&path).unwrap();
    let retained = roots.root.join("retained-inbox");
    fs::rename(&roots.inbox, &retained).unwrap();
    assert_eq!(
        store.remove_attachment(&attachment).unwrap_err().code(),
        SessionErrorCode::File
    );
    #[cfg(target_os = "linux")]
    {
        fs::create_dir(&roots.inbox).unwrap();
        assert_eq!(
            store.remove_attachment(&attachment).unwrap_err().code(),
            SessionErrorCode::File
        );
        assert_eq!(fs::read_dir(&roots.inbox).unwrap().count(), 0);
    }
    assert_eq!(fs::read_dir(&retained).unwrap().count(), 0);
}

// TC-CON-ENVIRONMENT-002: an OS sharing denial is not file absence.
#[cfg(windows)]
#[test]
fn attachment_removal_preserves_a_file_with_a_sharing_denial() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("locked-receipt");
    let body = b"receipt";
    let path = store
        .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
        .unwrap();
    let locked = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)
        .unwrap();
    let outcome = store.remove_attachment(&attachment);
    drop(locked);
    assert_eq!(outcome.unwrap_err().code(), SessionErrorCode::File);
    assert_eq!(fs::read(&path).unwrap(), body);
    store.remove_attachment(&attachment).unwrap();
    assert!(!path.exists());
}

// TC-CON-ENVIRONMENT-002: permission errors must not settle pending cleanup.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires an unprivileged Linux user to enforce directory permissions"]
fn attachment_removal_preserves_a_file_after_permission_denial() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    assert_ne!(fs::metadata("/proc/self").unwrap().uid(), 0);
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("protected-receipt");
    let body = b"receipt";
    let path = store
        .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
        .unwrap();
    fs::set_permissions(&roots.inbox, fs::Permissions::from_mode(0o500)).unwrap();
    let outcome = store.remove_attachment(&attachment);
    fs::set_permissions(&roots.inbox, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(outcome.unwrap_err().code(), SessionErrorCode::File);
    assert_eq!(fs::read(&path).unwrap(), body);
    store.remove_attachment(&attachment).unwrap();
    assert!(!path.exists());
}

// TC-CON-ENVIRONMENT-002: a lost stage response must not strand verified bytes.
#[test]
fn attachment_restaging_recovers_after_a_lost_response_and_new_connection() {
    let roots = TestRoots::new();
    let port = FakePort::default();
    let attachment = identifier("recovered-attachment");
    let body = b"retained attachment".to_vec();
    let metadata = json!({
        "attachmentId": attachment,
        "length": body.len(),
        "fileDigest": Digest::of(&body),
    });
    let stage = |id| {
        request(
            id,
            Operation::StageAttachment,
            Some(metadata.clone()),
            &body,
        )
    };
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[(stage("request-1"), body.clone())],
    );
    let mut disconnected = DisconnectAfterHandshake::default();
    assert_eq!(
        SessionEngine::new(identity(1), 1, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), &mut disconnected)
            .unwrap_err()
            .code(),
        SessionErrorCode::Frame
    );
    let expected_path = roots.store().attachment_path(&attachment);
    assert_eq!(fs::read(&expected_path).unwrap(), body);
    for generation in [2, 3] {
        let input = encode_session(
            &SessionHello::new(identity(1)),
            &[
                (stage("request-1"), body.clone()),
                (stage("request-2"), body.clone()),
            ],
        );
        let mut output = Vec::new();
        SessionEngine::new(identity(1), generation, port.clone(), roots.store())
            .unwrap()
            .serve(Cursor::new(input), &mut output)
            .unwrap();
        let (accepted, responses) = decode_session(output);
        assert_eq!(accepted.connection_generation, generation);
        assert_eq!(responses.len(), 2);
        for (response, bytes) in responses {
            assert_eq!(response.outcome, ResponseOutcome::Succeeded);
            assert_eq!(
                response.metadata,
                Some(json!({"path": expected_path.to_string_lossy()}))
            );
            assert!(bytes.is_empty());
        }
    }
    assert_eq!(fs::read_dir(&roots.inbox).unwrap().count(), 1);
    assert!(port.0.borrow().sent.is_empty());
    roots.store().remove_attachment(&attachment).unwrap();
}

#[test]
fn attachment_reuse_seals_verified_bytes_and_preserves_unsafe_entries() {
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("retained-file");
    let path = store.attachment_path(&attachment);
    let body = b"owned bytes";
    fs::write(&path, body).unwrap();
    assert!(!fs::metadata(&path).unwrap().permissions().readonly());
    assert_eq!(
        store
            .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
            .unwrap(),
        path
    );
    assert!(fs::metadata(&path).unwrap().permissions().readonly());
    store.remove_attachment(&attachment).unwrap();

    let outside = roots.root.join("outside");
    fs::write(&outside, body).unwrap();
    symlink_file(&outside, &path);
    assert_eq!(
        store
            .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    assert!(
        fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!fs::metadata(&outside).unwrap().permissions().readonly());
    assert_eq!(fs::read(&outside).unwrap(), body);
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(
        store
            .stage_attachment(&attachment, body.len() as u64, Digest::of(body), body)
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    assert!(path.is_dir());
}

#[cfg(unix)]
#[test]
fn attachment_reuse_rejects_hard_links_and_special_files() {
    let roots = TestRoots::new();
    let store = roots.store();
    let attachment = identifier("linked-file");
    let path = store.attachment_path(&attachment);
    let outside = roots.root.join("outside");
    fs::write(&outside, b"owned bytes").unwrap();
    fs::hard_link(&outside, &path).unwrap();
    assert_eq!(
        store
            .stage_attachment(&attachment, 11, Digest::of(b"owned bytes"), b"owned bytes")
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    assert!(!fs::metadata(&outside).unwrap().permissions().readonly());
    fs::remove_file(&path).unwrap();
    let socket_path = roots.root.join("socket");
    let _socket = std::os::unix::net::UnixListener::bind(&socket_path).unwrap();
    fs::rename(&socket_path, &path).unwrap();
    assert_eq!(
        store
            .stage_attachment(&attachment, 0, Digest::of(b""), b"")
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    assert!(path.exists());
    assert_eq!(
        store.remove_attachment(&attachment).unwrap_err().code(),
        SessionErrorCode::File
    );
    assert!(path.exists());
}

#[cfg(target_os = "linux")]
#[test]
fn attachment_staging_rejects_a_replaced_inbox_directory() {
    let roots = TestRoots::new();
    let store = roots.store();
    let retained = roots.root.join("retained-inbox");
    fs::rename(&roots.inbox, &retained).unwrap();
    fs::create_dir(&roots.inbox).unwrap();
    assert_eq!(
        store
            .stage_attachment(&identifier("owned"), 5, Digest::of(b"bytes"), b"bytes")
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
    assert_eq!(fs::read_dir(&roots.inbox).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&retained).unwrap().count(), 0);
}

#[test]
fn result_collection_checks_manifest_digest_count_size_and_collisions() {
    let roots = TestRoots::new();
    let store = roots.store();
    let drop_id = identifier("drop-1");
    let drop = store.prepare_result_drop(&drop_id).unwrap();
    fs::write(drop.join("a.txt"), b"alpha").unwrap();
    fs::write(drop.join("b.bin"), b"beta").unwrap();
    let collected = store.collect_result_files(&drop_id).unwrap();
    assert_eq!(collected.files.len(), 2);
    assert_eq!(collected.body, b"alphabeta");
    assert_eq!(collected.files[0].content_digest, Digest::of(b"alpha"));
    assert_eq!(collected.files[1].offset, 5);

    let many_id = identifier("drop-many");
    let many = store.prepare_result_drop(&many_id).unwrap();
    for index in 0..11 {
        fs::write(many.join(format!("{index}.txt")), []).unwrap();
    }
    assert_eq!(
        store.collect_result_files(&many_id).unwrap_err().code(),
        SessionErrorCode::Limit
    );

    let large_id = identifier("drop-large");
    let large = store.prepare_result_drop(&large_id).unwrap();
    fs::File::create(large.join("large.bin"))
        .unwrap()
        .set_len((100 * 1024 * 1024) + 1)
        .unwrap();
    assert_eq!(
        store.collect_result_files(&large_id).unwrap_err().code(),
        SessionErrorCode::Limit
    );
}

#[test]
fn symlink_entries_and_roots_are_rejected() {
    let roots = TestRoots::new();
    let linked_root = roots.root.join("linked-inbox");
    symlink_directory(&roots.inbox, &linked_root);
    assert_eq!(
        OwnedFileStore::open(&linked_root, &roots.outbox)
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );

    let store = roots.store();
    let drop_id = identifier("drop-links");
    let drop = store.prepare_result_drop(&drop_id).unwrap();
    let outside = roots.root.join("outside.txt");
    fs::write(&outside, b"outside").unwrap();
    symlink_file(&outside, &drop.join("linked.txt"));
    assert_eq!(
        store.collect_result_files(&drop_id).unwrap_err().code(),
        SessionErrorCode::File
    );
}

#[test]
fn result_collection_checks_case_folded_names_on_each_filesystem() {
    let roots = TestRoots::new();
    let store = roots.store();
    let collision_id = identifier("drop-collision");
    let collision = store.prepare_result_drop(&collision_id).unwrap();
    fs::write(collision.join("A.txt"), b"one").unwrap();
    // On a case-insensitive filesystem, writing this path would overwrite the
    // first fixture file. Create exclusively so distinct entries are required
    // before exercising the collector's collision rejection.
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(collision.join("a.txt"))
    {
        Ok(mut second) => {
            second.write_all(b"two").unwrap();
            drop(second);
            assert_eq!(
                store
                    .collect_result_files(&collision_id)
                    .unwrap_err()
                    .code(),
                SessionErrorCode::File
            );
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let collected = store.collect_result_files(&collision_id).unwrap();
            assert_eq!(collected.files.len(), 1);
            assert_eq!(collected.files[0].display_name, "A.txt");
            assert_eq!(collected.body, b"one");
        }
        Err(error) => panic!("case-collision fixture creation failed: {error}"),
    }
}

#[cfg(unix)]
fn symlink_directory(source: &Path, destination: &Path) {
    std::os::unix::fs::symlink(source, destination).unwrap();
}

#[cfg(unix)]
fn symlink_file(source: &Path, destination: &Path) {
    std::os::unix::fs::symlink(source, destination).unwrap();
}

#[cfg(windows)]
fn symlink_directory(source: &Path, destination: &Path) {
    std::os::windows::fs::symlink_dir(source, destination).unwrap();
}

#[cfg(windows)]
fn symlink_file(source: &Path, destination: &Path) {
    std::os::windows::fs::symlink_file(source, destination).unwrap();
}

#[test]
fn operation_metadata_is_strict() {
    let roots = TestRoots::new();
    let body = b"payload".to_vec();
    let metadata = json!({
        "attachmentId": "attachment-1",
        "length": body.len(),
        "fileDigest": Digest::of(&body),
        "unexpected": true
    });
    let input = encode_session(
        &SessionHello::new(identity(1)),
        &[(
            request(
                "request-1",
                Operation::StageAttachment,
                Some(metadata),
                &body,
            ),
            body,
        )],
    );
    let mut output = Vec::new();
    SessionEngine::new(identity(1), 1, FakePort::default(), roots.store())
        .unwrap()
        .serve(Cursor::new(input), &mut output)
        .unwrap();
    let (_, responses) = decode_session(output);
    assert_eq!(responses[0].0.error_code, Some(SessionErrorCode::Frame));
}

#[test]
fn owned_roots_must_be_absolute_directories() {
    let roots = TestRoots::new();
    assert_eq!(
        OwnedFileStore::open(Path::new("relative"), &roots.outbox)
            .unwrap_err()
            .code(),
        SessionErrorCode::File
    );
}

#[test]
fn forced_command_surface_never_echoes_args_paths_or_requested_command() {
    let roots = TestRoots::new();
    let output = Command::new(env!("CARGO_BIN_EXE_spacesuit-agent-session"))
        .args([
            "--project-id",
            "project-1",
            "--environment-id",
            "environment-1",
            "--app-server-id",
            "app-server-1",
            "--environment-generation",
            "1",
            "--app-server-socket",
            roots.root.join("private.sock").to_str().unwrap(),
            "--inbox-root",
            roots.inbox.to_str().unwrap(),
            "--outbox-root",
            roots.outbox.to_str().unwrap(),
        ])
        .env("SSH_ORIGINAL_COMMAND", "echo DO-NOT-RUN-OR-ECHO")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"SES_FRAME\n");
}
