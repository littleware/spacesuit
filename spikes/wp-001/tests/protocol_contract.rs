// specification tooling linkage: TC-CON-CODEX-001, TC-SEC-PLATFORM-009.

#[path = "../src/generated/mod.rs"]
pub mod generated;
#[path = "../src/protocol.rs"]
mod protocol;

use generated::attestation_generate_response::AttestationGenerateResponse;
use generated::client_request::{
    ClientInfo, InitializeCapabilities, InitializeParams, ThreadResumeParams, ThreadStartParams,
    TurnInterruptParams, TurnStartParams, TurnSteerParams,
};
use protocol::{
    ClientResponseKind, ClientSuccessResponse, IncomingMessage, ObservedMethodInventory,
    ProtocolCodec, RequestId, ServerResponseBody,
};

fn compatibility() -> protocol::VerifiedProtocolCompatibility {
    protocol::validate_preconnect(
        generated::CODEX_VERSION,
        generated::SCHEMA_TREE_SHA256,
        generated::PROTOCOL_MAJOR,
        ObservedMethodInventory {
            client_requests: generated::CLIENT_REQUEST_METHODS,
            client_notifications: generated::CLIENT_NOTIFICATION_METHODS,
            server_requests: generated::SERVER_REQUEST_METHODS,
            server_notifications: generated::SERVER_NOTIFICATION_METHODS,
        },
    )
    .unwrap()
}

fn initialize_params() -> InitializeParams {
    InitializeParams {
        capabilities: Some(InitializeCapabilities::default()),
        client_info: ClientInfo {
            name: "spacesuit-wp001-probe".to_owned(),
            title: Some("Spacesuit WP-001 probe".to_owned()),
            version: "0.1.0".to_owned(),
        },
    }
}

fn ready_codec() -> ProtocolCodec {
    let mut codec = ProtocolCodec::with_default_bounds(compatibility()).unwrap();
    codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    assert!(matches!(
        codec
            .decode_incoming(include_bytes!("fixtures/protocol/initialize-response.json"))
            .unwrap(),
        IncomingMessage::Success {
            id: RequestId::Integer(1),
            response: ClientSuccessResponse::Initialize(_),
        }
    ));
    codec.encode_initialized().unwrap();
    codec
}

fn decode_client_success(
    codec: &mut ProtocolCodec,
    id: i64,
    result: serde_json::Value,
) -> IncomingMessage {
    let response = serde_json::to_vec(&serde_json::json!({
        "id": id,
        "result": result
    }))
    .unwrap();
    codec.decode_incoming(&response).unwrap()
}

fn thread_response_result() -> serde_json::Value {
    serde_json::from_slice::<serde_json::Value>(include_bytes!(
        "fixtures/protocol/thread-resume-response.json"
    ))
    .unwrap()["result"]
        .clone()
}

fn server_response_body(method: &str, value: serde_json::Value) -> ServerResponseBody {
    match method {
        "item/commandExecution/requestApproval" => {
            ServerResponseBody::CommandExecutionRequestApproval(
                serde_json::from_value(value).unwrap(),
            )
        }
        "item/fileChange/requestApproval" => {
            ServerResponseBody::FileChangeRequestApproval(serde_json::from_value(value).unwrap())
        }
        "item/tool/requestUserInput" => {
            ServerResponseBody::ToolRequestUserInput(serde_json::from_value(value).unwrap())
        }
        "mcpServer/elicitation/request" => {
            ServerResponseBody::McpServerElicitationRequest(serde_json::from_value(value).unwrap())
        }
        "item/permissions/requestApproval" => {
            ServerResponseBody::PermissionsRequestApproval(serde_json::from_value(value).unwrap())
        }
        "item/tool/call" => {
            ServerResponseBody::DynamicToolCall(serde_json::from_value(value).unwrap())
        }
        "account/chatgptAuthTokens/refresh" => {
            ServerResponseBody::ChatgptAuthTokensRefresh(serde_json::from_value(value).unwrap())
        }
        "attestation/generate" => {
            ServerResponseBody::AttestationGenerate(serde_json::from_value(value).unwrap())
        }
        "applyPatchApproval" => {
            ServerResponseBody::ApplyPatchApproval(serde_json::from_value(value).unwrap())
        }
        "execCommandApproval" => {
            ServerResponseBody::ExecCommandApproval(serde_json::from_value(value).unwrap())
        }
        other => panic!("fixture method is not in the typed response map: {other}"),
    }
}

#[test]
fn typed_ordered_request_notification_error_and_reconnect_transcript() {
    let mut codec = ProtocolCodec::with_default_bounds(compatibility()).unwrap();

    let initialize = codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    let initialize: serde_json::Value = serde_json::from_slice(&initialize).unwrap();
    assert_eq!(initialize["method"], "initialize");
    assert_eq!(
        initialize["params"]["clientInfo"]["name"],
        "spacesuit-wp001-probe"
    );
    assert_eq!(codec.pending_client_request_count(), 1);

    let response = codec
        .decode_incoming(include_bytes!("fixtures/protocol/initialize-response.json"))
        .unwrap();
    match response {
        IncomingMessage::Success {
            id: RequestId::Integer(1),
            response: ClientSuccessResponse::Initialize(response),
        } => {
            assert_eq!(response.platform_family, "unix");
            assert_eq!(response.platform_os, "linux");
            assert_eq!(response.user_agent, "codex_cli_rs/0.147.0");
        }
        other => panic!("unexpected initialize response: {other:?}"),
    }
    assert_eq!(codec.pending_client_request_count(), 0);
    assert_eq!(
        codec.encode_initialized().unwrap(),
        br#"{"method":"initialized"}"#
    );

    match codec
        .decode_incoming(include_bytes!(
            "fixtures/protocol/account-updated-notification.json"
        ))
        .unwrap()
    {
        IncomingMessage::ServerNotification(notification) => assert_eq!(
            serde_json::to_value(notification).unwrap()["method"],
            "account/updated"
        ),
        other => panic!("unexpected server notification: {other:?}"),
    }

    let request = codec
        .decode_incoming(include_bytes!("fixtures/protocol/attestation-request.json"))
        .unwrap();
    match request {
        IncomingMessage::ServerRequest {
            id: RequestId::String(id),
            request,
        } => {
            assert_eq!(id, "server-1");
            assert_eq!(
                serde_json::to_value(request).unwrap()["method"],
                "attestation/generate"
            );
        }
        other => panic!("unexpected server request: {other:?}"),
    }
    assert_eq!(codec.pending_server_request_count(), 1);
    let response = codec
        .encode_server_response(
            RequestId::String("server-1".to_owned()),
            ServerResponseBody::AttestationGenerate(AttestationGenerateResponse {
                token: "opaque-fixture-token".to_owned(),
            }),
        )
        .unwrap();
    let response: serde_json::Value = serde_json::from_slice(&response).unwrap();
    assert_eq!(response["id"], "server-1");
    assert_eq!(response["result"]["token"], "opaque-fixture-token");
    assert_eq!(codec.pending_server_request_count(), 0);

    codec
        .encode_initialize(RequestId::Integer(2), initialize_params())
        .unwrap_err();
    assert_eq!(codec.transport_generation(), 0);

    assert_eq!(codec.begin_reconnect().unwrap(), 1);
    codec
        .encode_initialize(RequestId::Integer(2), initialize_params())
        .unwrap();
    match codec
        .decode_incoming(include_bytes!("fixtures/protocol/initialize-error.json"))
        .unwrap()
    {
        IncomingMessage::Error {
            id: RequestId::Integer(2),
            expected: ClientResponseKind::Initialize,
            error,
        } => {
            assert_eq!(error.code, -32602);
            assert_eq!(error.message, "fixture initialize failure");
        }
        other => panic!("unexpected error response: {other:?}"),
    }

    codec
        .encode_initialize(RequestId::Integer(3), initialize_params())
        .unwrap();
    assert!(matches!(
        codec
            .decode_incoming(include_bytes!(
                "fixtures/protocol/reconnect-initialize-response.json"
            ))
            .unwrap(),
        IncomingMessage::Success {
            response: ClientSuccessResponse::Initialize(_),
            ..
        }
    ));
    codec.encode_initialized().unwrap();

    let resume_params = serde_json::from_slice(include_bytes!(
        "fixtures/protocol/thread-resume-params.json"
    ))
    .unwrap();
    codec
        .encode_thread_resume(RequestId::Integer(4), resume_params)
        .unwrap();
    match codec
        .decode_incoming(include_bytes!(
            "fixtures/protocol/thread-resume-response.json"
        ))
        .unwrap()
    {
        IncomingMessage::Success {
            id: RequestId::Integer(4),
            response: ClientSuccessResponse::ThreadResume(response),
        } => assert_eq!(response.thread.id, "thread-fixture-1"),
        other => panic!("unexpected resume response: {other:?}"),
    }
    assert_eq!(codec.pending_client_request_count(), 0);
}

#[test]
fn every_supported_outbound_encoder_uses_the_typed_pending_ledger() {
    let mut codec = ready_codec();

    let thread_start: ThreadStartParams = serde_json::from_value(serde_json::json!({})).unwrap();
    let encoded = codec
        .encode_thread_start(RequestId::Integer(10), thread_start)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()["method"],
        "thread/start"
    );
    match decode_client_success(&mut codec, 10, thread_response_result()) {
        IncomingMessage::Success {
            id: RequestId::Integer(10),
            response: ClientSuccessResponse::ThreadStart(response),
        } => assert_eq!(response.thread.id, "thread-fixture-1"),
        other => panic!("unexpected thread/start response: {other:?}"),
    }

    let thread_resume: ThreadResumeParams =
        serde_json::from_value(serde_json::json!({"threadId": "thread-fixture-1"})).unwrap();
    let encoded = codec
        .encode_thread_resume(RequestId::Integer(11), thread_resume)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()["method"],
        "thread/resume"
    );
    match decode_client_success(&mut codec, 11, thread_response_result()) {
        IncomingMessage::Success {
            id: RequestId::Integer(11),
            response: ClientSuccessResponse::ThreadResume(response),
        } => assert_eq!(response.thread.id, "thread-fixture-1"),
        other => panic!("unexpected thread/resume response: {other:?}"),
    }

    let turn_start: TurnStartParams = serde_json::from_value(serde_json::json!({
        "input": [],
        "threadId": "thread-fixture-1"
    }))
    .unwrap();
    let encoded = codec
        .encode_turn_start(RequestId::Integer(12), turn_start)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()["method"],
        "turn/start"
    );
    match decode_client_success(
        &mut codec,
        12,
        serde_json::json!({
            "turn": {
                "id": "turn-fixture-1",
                "items": [],
                "status": "inProgress"
            }
        }),
    ) {
        IncomingMessage::Success {
            id: RequestId::Integer(12),
            response: ClientSuccessResponse::TurnStart(response),
        } => assert_eq!(response.turn.id, "turn-fixture-1"),
        other => panic!("unexpected turn/start response: {other:?}"),
    }

    let turn_steer: TurnSteerParams = serde_json::from_value(serde_json::json!({
        "expectedTurnId": "turn-fixture-1",
        "input": [],
        "threadId": "thread-fixture-1"
    }))
    .unwrap();
    let encoded = codec
        .encode_turn_steer(RequestId::Integer(13), turn_steer)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()["method"],
        "turn/steer"
    );
    match decode_client_success(
        &mut codec,
        13,
        serde_json::json!({"turnId": "turn-fixture-1"}),
    ) {
        IncomingMessage::Success {
            id: RequestId::Integer(13),
            response: ClientSuccessResponse::TurnSteer(response),
        } => assert_eq!(response.turn_id, "turn-fixture-1"),
        other => panic!("unexpected turn/steer response: {other:?}"),
    }

    let turn_interrupt: TurnInterruptParams = serde_json::from_value(serde_json::json!({
        "threadId": "thread-fixture-1",
        "turnId": "turn-fixture-1"
    }))
    .unwrap();
    let encoded = codec
        .encode_turn_interrupt(RequestId::Integer(14), turn_interrupt)
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&encoded).unwrap()["method"],
        "turn/interrupt"
    );
    match decode_client_success(&mut codec, 14, serde_json::json!({})) {
        IncomingMessage::Success {
            id: RequestId::Integer(14),
            response: ClientSuccessResponse::TurnInterrupt(response),
        } => assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({})
        ),
        other => panic!("unexpected turn/interrupt response: {other:?}"),
    }

    assert_eq!(codec.pending_client_request_count(), 0);
}

#[test]
fn every_server_request_method_dispatches_only_its_typed_response() {
    let mut codec = ready_codec();
    let cases: serde_json::Value = serde_json::from_slice(include_bytes!(
        "fixtures/protocol/server-request-response-cases.json"
    ))
    .unwrap();
    let cases = cases.as_array().unwrap();
    assert_eq!(cases.len(), generated::SERVER_REQUEST_METHODS.len());

    for case in cases {
        let request = &case["request"];
        let method = request["method"].as_str().unwrap();
        let id = request["id"].as_str().unwrap();
        assert!(generated::SERVER_REQUEST_METHODS.contains(&method));

        let request = serde_json::to_vec(request).unwrap();
        match codec.decode_incoming(&request).unwrap() {
            IncomingMessage::ServerRequest {
                id: RequestId::String(actual_id),
                request,
            } => {
                assert_eq!(actual_id, id);
                assert_eq!(serde_json::to_value(request).unwrap()["method"], method);
            }
            other => panic!("unexpected server request: {other:?}"),
        }

        let encoded = codec
            .encode_server_response(
                RequestId::String(id.to_owned()),
                server_response_body(method, case["response"].clone()),
            )
            .unwrap();
        let encoded: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(encoded["id"], id);
        assert_eq!(encoded["result"], case["response"]);
    }

    assert_eq!(codec.pending_server_request_count(), 0);
}

#[test]
fn typed_server_error_clears_the_server_pending_ledger() {
    let mut codec = ready_codec();
    assert!(matches!(
        codec
            .decode_incoming(include_bytes!("fixtures/protocol/attestation-request.json"))
            .unwrap(),
        IncomingMessage::ServerRequest {
            id: RequestId::String(_),
            ..
        }
    ));

    let error = serde_json::from_value(serde_json::json!({
        "code": -32603,
        "message": "fixture client failure"
    }))
    .unwrap();
    let encoded = codec
        .encode_server_error(RequestId::String("server-1".to_owned()), error)
        .unwrap();
    let encoded: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(encoded["id"], "server-1");
    assert_eq!(encoded["error"]["code"], -32603);
    assert_eq!(codec.pending_server_request_count(), 0);
}

#[test]
fn compatibility_and_protocol_shapes_fail_closed() {
    assert!(
        protocol::validate_preconnect(
            "0.148.0",
            generated::SCHEMA_TREE_SHA256,
            generated::PROTOCOL_MAJOR,
            ObservedMethodInventory {
                client_requests: generated::CLIENT_REQUEST_METHODS,
                client_notifications: generated::CLIENT_NOTIFICATION_METHODS,
                server_requests: generated::SERVER_REQUEST_METHODS,
                server_notifications: generated::SERVER_NOTIFICATION_METHODS,
            },
        )
        .is_err()
    );
    assert!(
        protocol::validate_preconnect(
            generated::CODEX_VERSION,
            "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            generated::PROTOCOL_MAJOR,
            ObservedMethodInventory {
                client_requests: generated::CLIENT_REQUEST_METHODS,
                client_notifications: generated::CLIENT_NOTIFICATION_METHODS,
                server_requests: generated::SERVER_REQUEST_METHODS,
                server_notifications: generated::SERVER_NOTIFICATION_METHODS,
            },
        )
        .is_err()
    );
    assert!(
        protocol::validate_preconnect(
            generated::CODEX_VERSION,
            generated::SCHEMA_TREE_SHA256,
            3,
            ObservedMethodInventory {
                client_requests: generated::CLIENT_REQUEST_METHODS,
                client_notifications: generated::CLIENT_NOTIFICATION_METHODS,
                server_requests: generated::SERVER_REQUEST_METHODS,
                server_notifications: generated::SERVER_NOTIFICATION_METHODS,
            },
        )
        .is_err()
    );

    let mut codec = ProtocolCodec::with_default_bounds(compatibility()).unwrap();
    assert!(
        codec
            .decode_incoming(include_bytes!(
                "fixtures/protocol/account-updated-notification.json"
            ))
            .is_err()
    );
    assert!(
        codec
            .decode_incoming(include_bytes!("fixtures/protocol/attestation-request.json"))
            .is_err()
    );
    assert!(
        codec
            .decode_incoming(include_bytes!(
                "fixtures/protocol/invalid-unknown-notification.json"
            ))
            .is_err()
    );
    assert!(
        codec
            .decode_incoming(include_bytes!(
                "fixtures/protocol/invalid-ambiguous-envelope.json"
            ))
            .is_err()
    );
    codec
        .encode_initialize(RequestId::Integer(5), initialize_params())
        .unwrap();
    let error = codec
        .decode_incoming(include_bytes!(
            "fixtures/protocol/invalid-missing-initialize-field.json"
        ))
        .unwrap_err();
    assert!(error.to_string().contains("InitializeResponse"));
    assert_eq!(codec.pending_client_request_count(), 1);
}

#[test]
fn duplicate_ids_bounds_and_non_quiescent_reconnect_are_rejected() {
    let mut codec = ProtocolCodec::new(compatibility(), 128 * 1024, 1).unwrap();
    codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    assert!(
        codec
            .encode_initialize(RequestId::Integer(1), initialize_params())
            .is_err()
    );
    assert!(codec.begin_reconnect().is_err());
    assert!(codec.decode_incoming(&vec![b' '; 128 * 1024 + 1]).is_err());
}

#[test]
fn request_id_strings_and_aggregate_pending_id_bytes_are_bounded() {
    let mut codec = ProtocolCodec::with_default_bounds(compatibility()).unwrap();
    assert!(
        codec
            .encode_initialize(
                RequestId::String("x".repeat(protocol::MAX_REQUEST_ID_STRING_BYTES + 1)),
                initialize_params(),
            )
            .is_err()
    );

    let mut codec = ready_codec();
    let fixture: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/protocol/attestation-request.json"))
            .unwrap();
    let retained = protocol::MAX_PENDING_REQUEST_ID_BYTES / protocol::MAX_REQUEST_ID_STRING_BYTES;
    for index in 0..retained {
        let mut request = fixture.clone();
        request["id"] = serde_json::Value::String(format!(
            "{index:04}{}",
            "x".repeat(protocol::MAX_REQUEST_ID_STRING_BYTES - 4)
        ));
        codec
            .decode_incoming(&serde_json::to_vec(&request).unwrap())
            .unwrap();
    }
    let mut overflow = fixture;
    overflow["id"] = serde_json::Value::String("y".repeat(protocol::MAX_REQUEST_ID_STRING_BYTES));
    assert!(
        codec
            .decode_incoming(&serde_json::to_vec(&overflow).unwrap())
            .is_err()
    );
}

#[test]
fn untouched_draft7_root_validation_precedes_generated_deserialization() {
    let mut codec = ProtocolCodec::with_default_bounds(compatibility()).unwrap();
    codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    codec
        .decode_incoming(include_bytes!("fixtures/protocol/initialize-response.json"))
        .unwrap();
    codec.encode_initialized().unwrap();

    let error = codec
        .decode_incoming(br#"{"id":9,"method":"attestation/generate"}"#)
        .unwrap_err();
    assert!(error.to_string().contains("exact pinned schema validation"));
}
