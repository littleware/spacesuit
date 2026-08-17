#![allow(dead_code)]

#[path = "../../src/generated/mod.rs"]
mod generated;
#[path = "../../src/protocol.rs"]
mod protocol;

use generated::client_request::{ClientInfo, InitializeCapabilities, InitializeParams};
use protocol::{ObservedMethodInventory, ProtocolCodec, RequestId};

fn codec() -> ProtocolCodec {
    let compatibility = protocol::validate_preconnect(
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
    .unwrap();
    ProtocolCodec::with_default_bounds(compatibility).unwrap()
}

fn initialize_params() -> InitializeParams {
    InitializeParams {
        capabilities: Some(InitializeCapabilities::default()),
        client_info: ClientInfo {
            name: "spacesuit-wp001-probe".to_owned(),
            title: None,
            version: "0.1.0".to_owned(),
        },
    }
}

#[test]
fn exact_roots_compile_before_connection_and_preinit_methods_fail() {
    let mut codec = codec();
    let notification =
        include_bytes!("../../tests/fixtures/protocol/account-updated-notification.json");
    let request = include_bytes!("../../tests/fixtures/protocol/attestation-request.json");
    assert!(codec.decode_incoming(notification).is_err());
    assert!(codec.decode_incoming(request).is_err());

    codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    codec
        .decode_incoming(include_bytes!(
            "../../tests/fixtures/protocol/initialize-response.json"
        ))
        .unwrap();
    codec.encode_initialized().unwrap();
    assert!(codec.decode_incoming(notification).is_ok());
    assert!(codec.decode_incoming(request).is_ok());
}

#[test]
fn exact_root_validation_precedes_generated_deserialization() {
    let mut codec = codec();
    codec
        .encode_initialize(RequestId::Integer(1), initialize_params())
        .unwrap();
    codec
        .decode_incoming(include_bytes!(
            "../../tests/fixtures/protocol/initialize-response.json"
        ))
        .unwrap();
    codec.encode_initialized().unwrap();
    let error = codec
        .decode_incoming(br#"{"id":9,"method":"attestation/generate"}"#)
        .unwrap_err();
    assert!(error.to_string().contains("exact pinned schema validation"));
}
