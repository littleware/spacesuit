#[allow(dead_code)]
#[path = "../../src/generated/mod.rs"]
mod generated;

use generated::client_notification::{ClientNotification, InitializedNotificationMethod};
use generated::client_request::{
    ClientInfo, ClientRequest, InitializeCapabilities, InitializeParams, RequestId,
};
use generated::initialize_response::InitializeResponse;
use generated::server_request::ServerRequest;

#[test]
fn exact_initialize_types_compile_and_round_trip() {
    let request = ClientRequest::Initialize {
        id: RequestId::Int64(1),
        params: InitializeParams {
            capabilities: Some(InitializeCapabilities::default()),
            client_info: ClientInfo {
                name: "spacesuit-wp001-probe".to_owned(),
                title: Some("Spacesuit WP-001 probe".to_owned()),
                version: "0.1.0".to_owned(),
            },
        },
    };
    let request = serde_json::to_value(request).unwrap();
    assert_eq!(request["method"], "initialize");
    assert_eq!(request["params"]["capabilities"]["experimentalApi"], false);

    let notification = ClientNotification::Method(InitializedNotificationMethod::Initialized);
    assert_eq!(
        serde_json::to_value(notification).unwrap(),
        serde_json::json!({"method": "initialized"})
    );

    let response: InitializeResponse = serde_json::from_value(serde_json::json!({
        "codexHome": "/home/codex/.codex",
        "platformFamily": "unix",
        "platformOs": "linux",
        "userAgent": "codex_cli_rs/0.147.0"
    }))
    .unwrap();
    assert_eq!(response.platform_family, "unix");
    assert_eq!(response.platform_os, "linux");
    assert_eq!(response.user_agent, "codex_cli_rs/0.147.0");
}

#[test]
fn exact_initialize_response_rejects_missing_required_fields() {
    let error = serde_json::from_value::<InitializeResponse>(serde_json::json!({
        "codexHome": "/home/codex/.codex",
        "platformFamily": "unix",
        "platformOs": "linux"
    }))
    .unwrap_err();
    assert!(error.to_string().contains("userAgent"));
}

#[test]
fn aggregate_method_inventories_are_frozen() {
    assert_eq!(generated::CLIENT_REQUEST_METHODS.len(), 95);
    assert_eq!(generated::CLIENT_NOTIFICATION_METHODS, ["initialized"]);
    assert_eq!(generated::SERVER_REQUEST_METHODS.len(), 10);
    assert_eq!(generated::SERVER_NOTIFICATION_METHODS.len(), 70);
    assert!(generated::CLIENT_REQUEST_METHODS.contains(&"thread/resume"));
    assert!(generated::CLIENT_REQUEST_METHODS.contains(&"turn/steer"));
}

#[test]
fn normalized_mcp_elicitation_one_of_preserves_common_and_branch_constraints() {
    let variants = [
        serde_json::json!({
            "id": 7,
            "method": "mcpServer/elicitation/request",
            "params": {
                "serverName": "fixture",
                "threadId": "thread-1",
                "mode": "form",
                "message": "choose",
                "requestedSchema": {"type": "object", "properties": {}}
            }
        }),
        serde_json::json!({
            "id": 8,
            "method": "mcpServer/elicitation/request",
            "params": {
                "serverName": "fixture",
                "threadId": "thread-1",
                "mode": "openai/form",
                "message": "choose",
                "requestedSchema": {"extensionOwned": true}
            }
        }),
        serde_json::json!({
            "id": 9,
            "method": "mcpServer/elicitation/request",
            "params": {
                "serverName": "fixture",
                "threadId": "thread-1",
                "mode": "url",
                "elicitationId": "elicit-1",
                "message": "open",
                "url": "https://example.invalid/fixture"
            }
        }),
    ];
    for variant in variants {
        serde_json::from_value::<ServerRequest>(variant).unwrap();
    }
    let missing_common = serde_json::json!({
        "id": 10,
        "method": "mcpServer/elicitation/request",
        "params": {
            "mode": "url",
            "elicitationId": "elicit-2",
            "message": "open",
            "url": "https://example.invalid/fixture"
        }
    });
    assert!(serde_json::from_value::<ServerRequest>(missing_common).is_err());
    let unknown_mode = serde_json::json!({
        "id": 11,
        "method": "mcpServer/elicitation/request",
        "params": {
            "serverName": "fixture",
            "threadId": "thread-1",
            "mode": "future",
            "message": "unknown"
        }
    });
    assert!(serde_json::from_value::<ServerRequest>(unknown_mode).is_err());
}
