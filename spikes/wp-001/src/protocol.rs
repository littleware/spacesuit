//! Process-private, typed Codex app-server protocol boundary for WP-001.
//!
//! The transport owns framing. This module accepts one bounded JSON message at
//! a time, immediately converts it to generated types, and retains only typed
//! pending-request state. It never records, forwards, replays, or exposes a raw
//! protocol transcript.

use crate::generated;
use crate::generated::client_notification::{ClientNotification, InitializedNotificationMethod};
use crate::generated::client_request::{
    ClientRequest, InitializeParams, ThreadResumeParams, ThreadStartParams, TurnInterruptParams,
    TurnStartParams, TurnSteerParams,
};
use crate::generated::jsonrpc_error::{JsonrpcError, JsonrpcErrorError};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

#[allow(
    dead_code,
    reason = "the WP-001 diagnostic probe uses explicit bounds; contract tests cover the V1 defaults"
)]
pub(crate) const DEFAULT_MAX_PROTOCOL_MESSAGE_BYTES: usize = 256 * 1024;
#[allow(
    dead_code,
    reason = "the WP-001 diagnostic probe uses explicit bounds; contract tests cover the V1 defaults"
)]
pub(crate) const DEFAULT_MAX_PENDING_REQUESTS: usize = 256;
pub(crate) const MAX_REQUEST_ID_STRING_BYTES: usize = 128;
pub(crate) const MAX_PENDING_REQUEST_ID_BYTES: usize = 16 * 1024;

const EXACT_SCHEMA_SOURCES: &[(&str, &str)] = &[
    (
        "ClientRequest.json",
        include_str!("../schema/0.147.0/ClientRequest.json"),
    ),
    (
        "ClientNotification.json",
        include_str!("../schema/0.147.0/ClientNotification.json"),
    ),
    (
        "ServerRequest.json",
        include_str!("../schema/0.147.0/ServerRequest.json"),
    ),
    (
        "ServerNotification.json",
        include_str!("../schema/0.147.0/ServerNotification.json"),
    ),
    (
        "JSONRPCResponse.json",
        include_str!("../schema/0.147.0/JSONRPCResponse.json"),
    ),
    (
        "JSONRPCError.json",
        include_str!("../schema/0.147.0/JSONRPCError.json"),
    ),
    (
        "v1/InitializeResponse.json",
        include_str!("../schema/0.147.0/v1/InitializeResponse.json"),
    ),
    (
        "v2/ThreadStartResponse.json",
        include_str!("../schema/0.147.0/v2/ThreadStartResponse.json"),
    ),
    (
        "v2/ThreadResumeResponse.json",
        include_str!("../schema/0.147.0/v2/ThreadResumeResponse.json"),
    ),
    (
        "v2/TurnStartResponse.json",
        include_str!("../schema/0.147.0/v2/TurnStartResponse.json"),
    ),
    (
        "v2/TurnSteerResponse.json",
        include_str!("../schema/0.147.0/v2/TurnSteerResponse.json"),
    ),
    (
        "v2/TurnInterruptResponse.json",
        include_str!("../schema/0.147.0/v2/TurnInterruptResponse.json"),
    ),
    (
        "CommandExecutionRequestApprovalResponse.json",
        include_str!("../schema/0.147.0/CommandExecutionRequestApprovalResponse.json"),
    ),
    (
        "FileChangeRequestApprovalResponse.json",
        include_str!("../schema/0.147.0/FileChangeRequestApprovalResponse.json"),
    ),
    (
        "ToolRequestUserInputResponse.json",
        include_str!("../schema/0.147.0/ToolRequestUserInputResponse.json"),
    ),
    (
        "McpServerElicitationRequestResponse.json",
        include_str!("../schema/0.147.0/McpServerElicitationRequestResponse.json"),
    ),
    (
        "PermissionsRequestApprovalResponse.json",
        include_str!("../schema/0.147.0/PermissionsRequestApprovalResponse.json"),
    ),
    (
        "DynamicToolCallResponse.json",
        include_str!("../schema/0.147.0/DynamicToolCallResponse.json"),
    ),
    (
        "ChatgptAuthTokensRefreshResponse.json",
        include_str!("../schema/0.147.0/ChatgptAuthTokensRefreshResponse.json"),
    ),
    (
        "AttestationGenerateResponse.json",
        include_str!("../schema/0.147.0/AttestationGenerateResponse.json"),
    ),
    (
        "ApplyPatchApprovalResponse.json",
        include_str!("../schema/0.147.0/ApplyPatchApprovalResponse.json"),
    ),
    (
        "ExecCommandApprovalResponse.json",
        include_str!("../schema/0.147.0/ExecCommandApprovalResponse.json"),
    ),
];

struct ExactSchemas {
    validators: BTreeMap<&'static str, jsonschema::Validator>,
}

static EXACT_SCHEMAS: OnceLock<std::result::Result<ExactSchemas, String>> = OnceLock::new();

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(untagged)]
pub(crate) enum RequestId {
    String(String),
    Integer(i64),
}

impl From<i64> for RequestId {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<String> for RequestId {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ClientResponseKind {
    Initialize,
    ThreadStart,
    ThreadResume,
    TurnStart,
    TurnSteer,
    TurnInterrupt,
}

impl ClientResponseKind {
    fn schema_path(self) -> &'static str {
        match self {
            Self::Initialize => "v1/InitializeResponse.json",
            Self::ThreadStart => "v2/ThreadStartResponse.json",
            Self::ThreadResume => "v2/ThreadResumeResponse.json",
            Self::TurnStart => "v2/TurnStartResponse.json",
            Self::TurnSteer => "v2/TurnSteerResponse.json",
            Self::TurnInterrupt => "v2/TurnInterruptResponse.json",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ServerResponseKind {
    CommandExecutionRequestApproval,
    FileChangeRequestApproval,
    ToolRequestUserInput,
    McpServerElicitationRequest,
    PermissionsRequestApproval,
    DynamicToolCall,
    ChatgptAuthTokensRefresh,
    AttestationGenerate,
    ApplyPatchApproval,
    ExecCommandApproval,
}

impl ServerResponseKind {
    #[allow(
        dead_code,
        reason = "the diagnostic probe does not answer server requests; all ten V1 mappings are contract-tested"
    )]
    fn schema_path(self) -> &'static str {
        match self {
            Self::CommandExecutionRequestApproval => "CommandExecutionRequestApprovalResponse.json",
            Self::FileChangeRequestApproval => "FileChangeRequestApprovalResponse.json",
            Self::ToolRequestUserInput => "ToolRequestUserInputResponse.json",
            Self::McpServerElicitationRequest => "McpServerElicitationRequestResponse.json",
            Self::PermissionsRequestApproval => "PermissionsRequestApprovalResponse.json",
            Self::DynamicToolCall => "DynamicToolCallResponse.json",
            Self::ChatgptAuthTokensRefresh => "ChatgptAuthTokensRefreshResponse.json",
            Self::AttestationGenerate => "AttestationGenerateResponse.json",
            Self::ApplyPatchApproval => "ApplyPatchApprovalResponse.json",
            Self::ExecCommandApproval => "ExecCommandApprovalResponse.json",
        }
    }
}

#[allow(
    dead_code,
    reason = "the diagnostic probe consumes only initialize; every V1 success payload is contract-tested"
)]
#[derive(Debug)]
pub(crate) enum ClientSuccessResponse {
    Initialize(generated::initialize_response::InitializeResponse),
    ThreadStart(generated::thread_start_response::ThreadStartResponse),
    ThreadResume(generated::thread_resume_response::ThreadResumeResponse),
    TurnStart(generated::turn_start_response::TurnStartResponse),
    TurnSteer(generated::turn_steer_response::TurnSteerResponse),
    TurnInterrupt(generated::turn_interrupt_response::TurnInterruptResponse),
}

impl ClientSuccessResponse {
    pub(crate) fn kind(&self) -> ClientResponseKind {
        match self {
            Self::Initialize(_) => ClientResponseKind::Initialize,
            Self::ThreadStart(_) => ClientResponseKind::ThreadStart,
            Self::ThreadResume(_) => ClientResponseKind::ThreadResume,
            Self::TurnStart(_) => ClientResponseKind::TurnStart,
            Self::TurnSteer(_) => ClientResponseKind::TurnSteer,
            Self::TurnInterrupt(_) => ClientResponseKind::TurnInterrupt,
        }
    }
}

#[allow(
    dead_code,
    reason = "the diagnostic probe does not answer server requests; every V1 response payload is contract-tested"
)]
#[derive(Debug)]
pub(crate) enum ServerResponseBody {
    CommandExecutionRequestApproval(
        generated::command_execution_request_approval_response::CommandExecutionRequestApprovalResponse,
    ),
    FileChangeRequestApproval(
        generated::file_change_request_approval_response::FileChangeRequestApprovalResponse,
    ),
    ToolRequestUserInput(
        generated::tool_request_user_input_response::ToolRequestUserInputResponse,
    ),
    McpServerElicitationRequest(
        generated::mcp_server_elicitation_request_response::McpServerElicitationRequestResponse,
    ),
    PermissionsRequestApproval(
        generated::permissions_request_approval_response::PermissionsRequestApprovalResponse,
    ),
    DynamicToolCall(generated::dynamic_tool_call_response::DynamicToolCallResponse),
    ChatgptAuthTokensRefresh(
        generated::chatgpt_auth_tokens_refresh_response::ChatgptAuthTokensRefreshResponse,
    ),
    AttestationGenerate(generated::attestation_generate_response::AttestationGenerateResponse),
    ApplyPatchApproval(
        generated::apply_patch_approval_response::ApplyPatchApprovalResponse,
    ),
    ExecCommandApproval(
        generated::exec_command_approval_response::ExecCommandApprovalResponse,
    ),
}

impl ServerResponseBody {
    #[allow(
        dead_code,
        reason = "the diagnostic probe does not answer server requests; all ten V1 mappings are contract-tested"
    )]
    fn kind(&self) -> ServerResponseKind {
        match self {
            Self::CommandExecutionRequestApproval(_) => {
                ServerResponseKind::CommandExecutionRequestApproval
            }
            Self::FileChangeRequestApproval(_) => ServerResponseKind::FileChangeRequestApproval,
            Self::ToolRequestUserInput(_) => ServerResponseKind::ToolRequestUserInput,
            Self::McpServerElicitationRequest(_) => ServerResponseKind::McpServerElicitationRequest,
            Self::PermissionsRequestApproval(_) => ServerResponseKind::PermissionsRequestApproval,
            Self::DynamicToolCall(_) => ServerResponseKind::DynamicToolCall,
            Self::ChatgptAuthTokensRefresh(_) => ServerResponseKind::ChatgptAuthTokensRefresh,
            Self::AttestationGenerate(_) => ServerResponseKind::AttestationGenerate,
            Self::ApplyPatchApproval(_) => ServerResponseKind::ApplyPatchApproval,
            Self::ExecCommandApproval(_) => ServerResponseKind::ExecCommandApproval,
        }
    }
}

#[allow(
    dead_code,
    reason = "the diagnostic probe consumes only initialize; every V1 inbound payload is contract-tested"
)]
#[derive(Debug)]
pub(crate) enum IncomingMessage {
    Success {
        id: RequestId,
        response: ClientSuccessResponse,
    },
    Error {
        id: RequestId,
        expected: ClientResponseKind,
        error: JsonrpcErrorError,
    },
    ServerRequest {
        id: RequestId,
        request: generated::server_request::ServerRequest,
    },
    ServerNotification(generated::server_notification::ServerNotification),
}

#[derive(Clone, Debug)]
pub(crate) struct ObservedMethodInventory<'a> {
    pub client_requests: &'a [&'a str],
    pub client_notifications: &'a [&'a str],
    pub server_requests: &'a [&'a str],
    pub server_notifications: &'a [&'a str],
}

#[derive(Debug)]
pub(crate) struct VerifiedProtocolCompatibility {
    _private: (),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ConnectionState {
    NeedsInitialize,
    InitializePending,
    NeedsInitialized,
    Ready,
}

pub(crate) fn validate_preconnect(
    runtime_version: &str,
    runtime_schema_sha256: &str,
    protocol_major: u64,
    observed: ObservedMethodInventory<'_>,
) -> Result<VerifiedProtocolCompatibility> {
    exact_schemas().context("compile exact pinned Draft-07 app-server schemas")?;
    ensure!(
        runtime_version == generated::CODEX_VERSION,
        "Codex runtime version mismatch: got {runtime_version:?}, expected {:?}",
        generated::CODEX_VERSION
    );
    ensure!(
        runtime_schema_sha256 == generated::SCHEMA_TREE_SHA256,
        "Codex runtime/schema digest mismatch"
    );
    ensure!(
        protocol_major == generated::PROTOCOL_MAJOR,
        "unknown Codex app-server protocol major {protocol_major}"
    );
    compare_method_inventory(
        "client request",
        observed.client_requests,
        generated::CLIENT_REQUEST_METHODS,
    )?;
    compare_method_inventory(
        "client notification",
        observed.client_notifications,
        generated::CLIENT_NOTIFICATION_METHODS,
    )?;
    compare_method_inventory(
        "server request",
        observed.server_requests,
        generated::SERVER_REQUEST_METHODS,
    )?;
    compare_method_inventory(
        "server notification",
        observed.server_notifications,
        generated::SERVER_NOTIFICATION_METHODS,
    )?;
    Ok(VerifiedProtocolCompatibility { _private: () })
}

fn exact_schemas() -> Result<&'static ExactSchemas> {
    let result = EXACT_SCHEMAS.get_or_init(|| {
        let mut validators = BTreeMap::new();
        for (path, source) in EXACT_SCHEMA_SOURCES {
            let schema: Value = serde_json::from_str(source)
                .map_err(|error| format!("parse embedded exact schema {path}: {error}"))?;
            let validator = jsonschema::options()
                .with_draft(jsonschema::Draft::Draft7)
                .build(&schema)
                .map_err(|error| format!("compile embedded exact schema {path}: {error}"))?;
            if validators.insert(*path, validator).is_some() {
                return Err(format!("duplicate embedded exact schema {path}"));
            }
        }
        if validators.len() != EXACT_SCHEMA_SOURCES.len() {
            return Err("embedded exact schema inventory is not unique".to_owned());
        }
        Ok(ExactSchemas { validators })
    });
    match result {
        Ok(schemas) => Ok(schemas),
        Err(error) => bail!("{error}"),
    }
}

fn validate_exact_schema(path: &'static str, instance: &Value) -> Result<()> {
    let validator = exact_schemas()?
        .validators
        .get(path)
        .ok_or_else(|| anyhow!("exact schema {path} is not compiled into the protocol boundary"))?;
    ensure!(
        validator.is_valid(instance),
        "app-server message failed exact pinned schema validation for {path}"
    );
    Ok(())
}

fn compare_method_inventory(kind: &str, observed: &[&str], expected: &[&str]) -> Result<()> {
    ensure!(
        observed.len() == expected.len(),
        "Codex {kind} method inventory count mismatch"
    );
    let observed = observed.iter().copied().collect::<BTreeSet<_>>();
    let expected = expected.iter().copied().collect::<BTreeSet<_>>();
    ensure!(
        observed.len() == expected.len() && observed == expected,
        "Codex {kind} method inventory mismatch"
    );
    Ok(())
}

pub(crate) struct ProtocolCodec {
    max_message_bytes: usize,
    max_pending_requests: usize,
    pending_client_requests: HashMap<RequestId, ClientResponseKind>,
    pending_server_requests: HashMap<RequestId, ServerResponseKind>,
    #[allow(
        dead_code,
        reason = "the diagnostic probe uses one transport; reconnect generation is contract-tested"
    )]
    transport_generation: u64,
    connection_state: ConnectionState,
}

impl ProtocolCodec {
    fn pending_request_count(&self) -> usize {
        self.pending_client_requests.len() + self.pending_server_requests.len()
    }

    fn pending_request_id_bytes(&self) -> usize {
        self.pending_client_requests
            .keys()
            .chain(self.pending_server_requests.keys())
            .map(request_id_retained_bytes)
            .sum()
    }

    pub(crate) fn new(
        _compatibility: VerifiedProtocolCompatibility,
        max_message_bytes: usize,
        max_pending_requests: usize,
    ) -> Result<Self> {
        ensure!(
            max_message_bytes > 0,
            "protocol message byte bound must be positive"
        );
        ensure!(
            max_pending_requests > 0,
            "pending protocol request bound must be positive"
        );
        Ok(Self {
            max_message_bytes,
            max_pending_requests,
            pending_client_requests: HashMap::new(),
            pending_server_requests: HashMap::new(),
            transport_generation: 0,
            connection_state: ConnectionState::NeedsInitialize,
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe uses explicit bounds; contract tests cover the V1 defaults"
    )]
    pub(crate) fn with_default_bounds(
        compatibility: VerifiedProtocolCompatibility,
    ) -> Result<Self> {
        Self::new(
            compatibility,
            DEFAULT_MAX_PROTOCOL_MESSAGE_BYTES,
            DEFAULT_MAX_PENDING_REQUESTS,
        )
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe uses one transport; reconnect generation is contract-tested"
    )]
    pub(crate) fn transport_generation(&self) -> u64 {
        self.transport_generation
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe uses one transport; reconnect state is contract-tested"
    )]
    pub(crate) fn begin_reconnect(&mut self) -> Result<u64> {
        ensure!(
            self.connection_state == ConnectionState::Ready,
            "cannot reconnect before the typed initialize handshake is complete"
        );
        ensure!(
            self.pending_client_requests.is_empty() && self.pending_server_requests.is_empty(),
            "cannot reconnect with pending app-server requests"
        );
        self.transport_generation = self
            .transport_generation
            .checked_add(1)
            .ok_or_else(|| anyhow!("transport generation overflow"))?;
        self.connection_state = ConnectionState::NeedsInitialize;
        Ok(self.transport_generation)
    }

    #[allow(
        dead_code,
        reason = "the count is a process-private contract-test observation"
    )]
    pub(crate) fn pending_client_request_count(&self) -> usize {
        self.pending_client_requests.len()
    }

    #[allow(
        dead_code,
        reason = "the count is a process-private contract-test observation"
    )]
    pub(crate) fn pending_server_request_count(&self) -> usize {
        self.pending_server_requests.len()
    }

    pub(crate) fn encode_initialize(
        &mut self,
        id: RequestId,
        params: InitializeParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::Initialize, |generated_id| {
            ClientRequest::Initialize {
                id: generated_id,
                params,
            }
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe performs initialize only; the V1 method is contract-tested"
    )]
    pub(crate) fn encode_thread_start(
        &mut self,
        id: RequestId,
        params: ThreadStartParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::ThreadStart, |generated_id| {
            ClientRequest::ThreadStart {
                id: generated_id,
                params,
            }
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe performs initialize only; the V1 method is contract-tested"
    )]
    pub(crate) fn encode_thread_resume(
        &mut self,
        id: RequestId,
        params: ThreadResumeParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::ThreadResume, |generated_id| {
            ClientRequest::ThreadResume {
                id: generated_id,
                params,
            }
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe performs initialize only; the V1 method is contract-tested"
    )]
    pub(crate) fn encode_turn_start(
        &mut self,
        id: RequestId,
        params: TurnStartParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::TurnStart, |generated_id| {
            ClientRequest::TurnStart {
                id: generated_id,
                params,
            }
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe performs initialize only; the V1 method is contract-tested"
    )]
    pub(crate) fn encode_turn_steer(
        &mut self,
        id: RequestId,
        params: TurnSteerParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::TurnSteer, |generated_id| {
            ClientRequest::TurnSteer {
                id: generated_id,
                params,
            }
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe performs initialize only; the V1 method is contract-tested"
    )]
    pub(crate) fn encode_turn_interrupt(
        &mut self,
        id: RequestId,
        params: TurnInterruptParams,
    ) -> Result<Vec<u8>> {
        self.encode_client_request(id, ClientResponseKind::TurnInterrupt, |generated_id| {
            ClientRequest::TurnInterrupt {
                id: generated_id,
                params,
            }
        })
    }

    pub(crate) fn encode_initialized(&mut self) -> Result<Vec<u8>> {
        ensure!(
            self.connection_state == ConnectionState::NeedsInitialized,
            "initialized notification is out of order"
        );
        let message = self.serialize_with_exact_schema(
            &ClientNotification::Method(InitializedNotificationMethod::Initialized),
            "ClientNotification.json",
        )?;
        self.connection_state = ConnectionState::Ready;
        Ok(message)
    }

    fn encode_client_request(
        &mut self,
        id: RequestId,
        expected: ClientResponseKind,
        build: impl FnOnce(generated::client_request::RequestId) -> ClientRequest,
    ) -> Result<Vec<u8>> {
        match expected {
            ClientResponseKind::Initialize => ensure!(
                self.connection_state == ConnectionState::NeedsInitialize,
                "initialize request is out of order"
            ),
            _ => ensure!(
                self.connection_state == ConnectionState::Ready,
                "app-server request requires a completed initialize handshake"
            ),
        }
        self.reserve_client_request(&id, expected)?;
        let request = build(to_client_request_id(&id));
        match self.serialize_with_exact_schema(&request, "ClientRequest.json") {
            Ok(message) => {
                if expected == ClientResponseKind::Initialize {
                    self.connection_state = ConnectionState::InitializePending;
                }
                Ok(message)
            }
            Err(error) => {
                self.pending_client_requests.remove(&id);
                Err(error)
            }
        }
    }

    fn reserve_client_request(
        &mut self,
        id: &RequestId,
        expected: ClientResponseKind,
    ) -> Result<()> {
        validate_request_id(id)?;
        ensure!(
            self.pending_request_count() < self.max_pending_requests,
            "pending client request bound exceeded"
        );
        ensure!(
            self.pending_request_id_bytes()
                .checked_add(request_id_retained_bytes(id))
                .is_some_and(|bytes| bytes <= MAX_PENDING_REQUEST_ID_BYTES),
            "pending request-id byte bound exceeded"
        );
        ensure!(
            !self.pending_client_requests.contains_key(id)
                && !self.pending_server_requests.contains_key(id),
            "duplicate or cross-direction app-server request id"
        );
        self.pending_client_requests.insert(id.clone(), expected);
        Ok(())
    }

    pub(crate) fn decode_incoming(&mut self, message: &[u8]) -> Result<IncomingMessage> {
        ensure!(!message.is_empty(), "empty app-server protocol message");
        ensure!(
            message.len() <= self.max_message_bytes,
            "app-server protocol message exceeds the configured byte bound"
        );
        let value: Value =
            serde_json::from_slice(message).context("app-server message is not JSON")?;
        let object = value
            .as_object()
            .ok_or_else(|| anyhow!("app-server message is not an object"))?;
        let has_method = object.contains_key("method");
        let has_id = object.contains_key("id");
        let has_result = object.contains_key("result");
        let has_error = object.contains_key("error");
        match (has_method, has_id, has_result, has_error) {
            (true, true, false, false) => self.decode_server_request(value),
            (true, false, false, false) => {
                ensure!(
                    self.connection_state == ConnectionState::Ready,
                    "server notification received before initialize/initialized completed"
                );
                validate_exact_schema("ServerNotification.json", &value)?;
                let notification = serde_json::from_value(value)
                    .context("unknown or malformed generated server notification")?;
                Ok(IncomingMessage::ServerNotification(notification))
            }
            (false, true, true, false) => self.decode_success(value),
            (false, true, false, true) => self.decode_error(value),
            _ => bail!("unknown or ambiguous app-server message envelope"),
        }
    }

    fn decode_server_request(&mut self, value: Value) -> Result<IncomingMessage> {
        ensure!(
            self.connection_state == ConnectionState::Ready,
            "server request received before initialize/initialized completed"
        );
        validate_exact_schema("ServerRequest.json", &value)?;
        let id = parse_request_id(value.get("id"))?;
        ensure!(
            self.pending_request_count() < self.max_pending_requests,
            "pending server request bound exceeded"
        );
        ensure!(
            self.pending_request_id_bytes()
                .checked_add(request_id_retained_bytes(&id))
                .is_some_and(|bytes| bytes <= MAX_PENDING_REQUEST_ID_BYTES),
            "pending request-id byte bound exceeded"
        );
        ensure!(
            !self.pending_client_requests.contains_key(&id)
                && !self.pending_server_requests.contains_key(&id),
            "duplicate or cross-direction app-server request id"
        );
        let method = value
            .get("method")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("server request method is not a string"))?;
        let expected = server_response_kind(method)?;
        let request = serde_json::from_value(value)
            .context("unknown or malformed generated server request")?;
        self.pending_server_requests.insert(id.clone(), expected);
        Ok(IncomingMessage::ServerRequest { id, request })
    }

    fn decode_success(&mut self, value: Value) -> Result<IncomingMessage> {
        validate_exact_schema("JSONRPCResponse.json", &value)?;
        let id = parse_request_id(value.get("id"))?;
        let expected = *self
            .pending_client_requests
            .get(&id)
            .ok_or_else(|| anyhow!("response id has no pending typed client request"))?;
        let result = value
            .get("result")
            .cloned()
            .ok_or_else(|| anyhow!("successful response is missing result"))?;
        validate_exact_schema(expected.schema_path(), &result)?;
        let response = match expected {
            ClientResponseKind::Initialize => ClientSuccessResponse::Initialize(
                serde_json::from_value(result).context("malformed InitializeResponse")?,
            ),
            ClientResponseKind::ThreadStart => ClientSuccessResponse::ThreadStart(
                serde_json::from_value(result).context("malformed ThreadStartResponse")?,
            ),
            ClientResponseKind::ThreadResume => ClientSuccessResponse::ThreadResume(
                serde_json::from_value(result).context("malformed ThreadResumeResponse")?,
            ),
            ClientResponseKind::TurnStart => ClientSuccessResponse::TurnStart(
                serde_json::from_value(result).context("malformed TurnStartResponse")?,
            ),
            ClientResponseKind::TurnSteer => ClientSuccessResponse::TurnSteer(
                serde_json::from_value(result).context("malformed TurnSteerResponse")?,
            ),
            ClientResponseKind::TurnInterrupt => ClientSuccessResponse::TurnInterrupt(
                serde_json::from_value(result).context("malformed TurnInterruptResponse")?,
            ),
        };
        ensure!(
            response.kind() == expected,
            "typed response dispatch mismatch"
        );
        self.pending_client_requests.remove(&id);
        if expected == ClientResponseKind::Initialize {
            ensure!(
                self.connection_state == ConnectionState::InitializePending,
                "initialize response is out of order"
            );
            self.connection_state = ConnectionState::NeedsInitialized;
        }
        Ok(IncomingMessage::Success { id, response })
    }

    fn decode_error(&mut self, value: Value) -> Result<IncomingMessage> {
        validate_exact_schema("JSONRPCError.json", &value)?;
        let error: JsonrpcError =
            serde_json::from_value(value).context("malformed generated JSONRPCError")?;
        let id = from_error_request_id(error.id)?;
        let expected = self
            .pending_client_requests
            .remove(&id)
            .ok_or_else(|| anyhow!("error response id has no pending typed client request"))?;
        if expected == ClientResponseKind::Initialize {
            ensure!(
                self.connection_state == ConnectionState::InitializePending,
                "initialize error is out of order"
            );
            self.connection_state = ConnectionState::NeedsInitialize;
        }
        Ok(IncomingMessage::Error {
            id,
            expected,
            error: error.error,
        })
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe does not answer server requests; all ten V1 mappings are contract-tested"
    )]
    pub(crate) fn encode_server_response(
        &mut self,
        id: RequestId,
        response: ServerResponseBody,
    ) -> Result<Vec<u8>> {
        let expected = *self
            .pending_server_requests
            .get(&id)
            .ok_or_else(|| anyhow!("server response id has no pending typed server request"))?;
        ensure!(
            response.kind() == expected,
            "typed server response does not match pending request method"
        );
        let response_schema = expected.schema_path();
        let encoded = match &response {
            ServerResponseBody::CommandExecutionRequestApproval(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::FileChangeRequestApproval(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::ToolRequestUserInput(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::McpServerElicitationRequest(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::PermissionsRequestApproval(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::DynamicToolCall(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::ChatgptAuthTokensRefresh(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::AttestationGenerate(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::ApplyPatchApproval(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
            ServerResponseBody::ExecCommandApproval(value) => {
                self.serialize_success_envelope(&id, value, response_schema)
            }
        }?;
        self.pending_server_requests.remove(&id);
        Ok(encoded)
    }

    #[allow(
        dead_code,
        reason = "the diagnostic probe does not answer server requests; the typed error path is contract-tested"
    )]
    pub(crate) fn encode_server_error(
        &mut self,
        id: RequestId,
        error: JsonrpcErrorError,
    ) -> Result<Vec<u8>> {
        ensure!(
            self.pending_server_requests.contains_key(&id),
            "server error id has no pending typed server request"
        );
        let envelope = JsonrpcError {
            error,
            id: to_error_request_id(&id),
        };
        let encoded = self.serialize_with_exact_schema(&envelope, "JSONRPCError.json")?;
        self.pending_server_requests.remove(&id);
        Ok(encoded)
    }

    #[allow(
        dead_code,
        reason = "the helper is reachable through the contract-tested V1 server response surface"
    )]
    fn serialize_success_envelope<T: Serialize>(
        &self,
        id: &RequestId,
        result: &T,
        result_schema: &'static str,
    ) -> Result<Vec<u8>> {
        #[derive(Serialize)]
        struct SuccessEnvelope<'a, T> {
            id: &'a RequestId,
            result: &'a T,
        }
        let result_value =
            serde_json::to_value(result).context("serialize typed app-server response result")?;
        validate_exact_schema(result_schema, &result_value)?;
        self.serialize_with_exact_schema(&SuccessEnvelope { id, result }, "JSONRPCResponse.json")
    }

    fn serialize_with_exact_schema<T: Serialize>(
        &self,
        value: &T,
        schema_path: &'static str,
    ) -> Result<Vec<u8>> {
        let value =
            serde_json::to_value(value).context("serialize typed app-server message to JSON")?;
        validate_exact_schema(schema_path, &value)?;
        let encoded = serde_json::to_vec(&value).context("serialize typed app-server message")?;
        ensure!(
            encoded.len() <= self.max_message_bytes,
            "serialized app-server message exceeds the configured byte bound"
        );
        Ok(encoded)
    }
}

fn parse_request_id(value: Option<&Value>) -> Result<RequestId> {
    let id = match value {
        Some(Value::String(value)) => RequestId::String(value.clone()),
        Some(Value::Number(value)) => value
            .as_i64()
            .map(RequestId::Integer)
            .ok_or_else(|| anyhow!("app-server request id is not an int64"))?,
        Some(_) => bail!("app-server request id is neither string nor int64"),
        None => bail!("app-server message is missing request id"),
    };
    validate_request_id(&id)?;
    Ok(id)
}

fn request_id_retained_bytes(value: &RequestId) -> usize {
    match value {
        RequestId::String(value) => value.len(),
        RequestId::Integer(_) => std::mem::size_of::<i64>(),
    }
}

fn validate_request_id(value: &RequestId) -> Result<()> {
    if let RequestId::String(value) = value {
        ensure!(
            !value.is_empty() && value.len() <= MAX_REQUEST_ID_STRING_BYTES,
            "request-id string is outside the configured byte bound"
        );
    }
    Ok(())
}

fn to_client_request_id(value: &RequestId) -> generated::client_request::RequestId {
    match value {
        RequestId::String(value) => generated::client_request::RequestId::String(value.clone()),
        RequestId::Integer(value) => generated::client_request::RequestId::Int64(*value),
    }
}

fn from_error_request_id(value: generated::jsonrpc_error::RequestId) -> Result<RequestId> {
    let id = match value {
        generated::jsonrpc_error::RequestId::String(value) => RequestId::String(value),
        generated::jsonrpc_error::RequestId::Int64(value) => RequestId::Integer(value),
    };
    validate_request_id(&id)?;
    Ok(id)
}

#[allow(
    dead_code,
    reason = "the helper is reachable through the contract-tested V1 server error surface"
)]
fn to_error_request_id(value: &RequestId) -> generated::jsonrpc_error::RequestId {
    match value {
        RequestId::String(value) => generated::jsonrpc_error::RequestId::String(value.clone()),
        RequestId::Integer(value) => generated::jsonrpc_error::RequestId::Int64(*value),
    }
}

fn server_response_kind(method: &str) -> Result<ServerResponseKind> {
    match method {
        "item/commandExecution/requestApproval" => {
            Ok(ServerResponseKind::CommandExecutionRequestApproval)
        }
        "item/fileChange/requestApproval" => Ok(ServerResponseKind::FileChangeRequestApproval),
        "item/tool/requestUserInput" => Ok(ServerResponseKind::ToolRequestUserInput),
        "mcpServer/elicitation/request" => Ok(ServerResponseKind::McpServerElicitationRequest),
        "item/permissions/requestApproval" => Ok(ServerResponseKind::PermissionsRequestApproval),
        "item/tool/call" => Ok(ServerResponseKind::DynamicToolCall),
        "account/chatgptAuthTokens/refresh" => Ok(ServerResponseKind::ChatgptAuthTokensRefresh),
        "attestation/generate" => Ok(ServerResponseKind::AttestationGenerate),
        "applyPatchApproval" => Ok(ServerResponseKind::ApplyPatchApproval),
        "execCommandApproval" => Ok(ServerResponseKind::ExecCommandApproval),
        _ => bail!("server request method is not in the generated response map"),
    }
}
