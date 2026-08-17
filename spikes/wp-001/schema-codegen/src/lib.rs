use anyhow::{Context, Result, anyhow, bail, ensure};
use schemars::schema::RootSchema;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use typify::{TypeSpace, TypeSpaceSettings};

const CODEX_VERSION: &str = "0.147.0";
const EXPECTED_PROTOCOL_MAJOR: u64 = 2;
const EXPECTED_PROTOCOL_TITLE: &str = "CodexAppServerProtocolV2";
const EXPECTED_TREE_FILES: u64 = 285;
const EXPECTED_TREE_BYTES: u64 = 2_925_973;
const EXPECTED_TREE_SHA256: &str =
    "sha256:2f93b991a488a6fd240d6543e51ffb88b80ebb64b751d2e3c5bf1520167e8e7d";
const EXPECTED_SCHEMA_GENERATOR_BINARY_SHA256: &str =
    "sha256:cb0a15567e9a60a5820d54b0f6ae86d504dc3805c1eab21a47f70e3eb7b73a40";
const SCHEMA_TREE_DOMAIN: &[u8] = b"spacesuit.wp001.schema-tree.v1\0";
const METHOD_INVENTORY_DOMAIN: &[u8] = b"spacesuit.wp001.method-inventory.v1\0";
const SOURCE_TREE_DOMAIN: &[u8] = b"spacesuit.wp001.schema-codegen-source.v1\0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Generate,
    Check,
}

#[derive(Debug)]
struct Args {
    mode: Mode,
    schema_dir: PathBuf,
    expected_tree_sha256: String,
    protocol_major: u64,
    schema_generator_binary_sha256: String,
    out_dir: PathBuf,
    manifest: PathBuf,
}

#[derive(Clone, Copy)]
enum Adapter {
    None,
    ServerRequest,
    ServerNotification,
}

#[derive(Clone, Copy)]
struct GenerationSpec {
    module: &'static str,
    path: &'static str,
    role: &'static str,
    adapter: Adapter,
}

const GENERATION_SPECS: &[GenerationSpec] = &[
    GenerationSpec {
        module: "client_request",
        path: "ClientRequest.json",
        role: "client-request-method-union",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "client_notification",
        path: "ClientNotification.json",
        role: "client-notification-method-union",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "server_request",
        path: "ServerRequest.json",
        role: "server-request-method-union",
        adapter: Adapter::ServerRequest,
    },
    GenerationSpec {
        module: "server_notification",
        path: "ServerNotification.json",
        role: "server-notification-method-union",
        adapter: Adapter::ServerNotification,
    },
    GenerationSpec {
        module: "jsonrpc_error",
        path: "JSONRPCError.json",
        role: "error-envelope",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "initialize_response",
        path: "v1/InitializeResponse.json",
        role: "initialize-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "thread_start_response",
        path: "v2/ThreadStartResponse.json",
        role: "thread-start-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "thread_resume_response",
        path: "v2/ThreadResumeResponse.json",
        role: "thread-resume-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "turn_start_response",
        path: "v2/TurnStartResponse.json",
        role: "turn-start-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "turn_steer_response",
        path: "v2/TurnSteerResponse.json",
        role: "turn-steer-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "turn_interrupt_response",
        path: "v2/TurnInterruptResponse.json",
        role: "turn-interrupt-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "command_execution_request_approval_response",
        path: "CommandExecutionRequestApprovalResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "file_change_request_approval_response",
        path: "FileChangeRequestApprovalResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "tool_request_user_input_response",
        path: "ToolRequestUserInputResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "mcp_server_elicitation_request_response",
        path: "McpServerElicitationRequestResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "permissions_request_approval_response",
        path: "PermissionsRequestApprovalResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "dynamic_tool_call_response",
        path: "DynamicToolCallResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "chatgpt_auth_tokens_refresh_response",
        path: "ChatgptAuthTokensRefreshResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "attestation_generate_response",
        path: "AttestationGenerateResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "apply_patch_approval_response",
        path: "ApplyPatchApprovalResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
    GenerationSpec {
        module: "exec_command_approval_response",
        path: "ExecCommandApprovalResponse.json",
        role: "server-request-response",
        adapter: Adapter::None,
    },
];

const IDENTITY_INPUTS: &[(&str, &str)] = &[
    (
        "codex_app_server_protocol.v2.schemas.json",
        "protocol-major-identity",
    ),
    ("JSONRPCResponse.json", "success-envelope-contract"),
];

const REQUIRED_CLIENT_REQUESTS: &[&str] = &[
    "initialize",
    "thread/resume",
    "thread/start",
    "turn/interrupt",
    "turn/start",
    "turn/steer",
];
const REQUIRED_CLIENT_NOTIFICATIONS: &[&str] = &["initialized"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileRecord {
    path: String,
    byte_count: u64,
    sha256: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SchemaTreeRecord {
    domain: String,
    algorithm: String,
    sha256: String,
    file_count: u64,
    byte_count: u64,
    files: Vec<FileRecord>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProtocolRecord {
    title: String,
    major: u64,
    json_schema_draft: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SchemaCommandRecord {
    argv: Vec<String>,
    binary_sha256: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GeneratorRecord {
    name: String,
    version: String,
    typify_version: String,
    schemars_version: String,
    serde_json_version: String,
    sha2_version: String,
    jsonschema_version: String,
    adapter_rules_version: String,
    source_sha256: String,
    cargo_lock_sha256: String,
    formatter: String,
    formatter_version: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InputRecord {
    path: String,
    role: String,
    byte_count: u64,
    sha256: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InventoryRecord {
    count: u64,
    sha256: String,
    methods: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MethodInventoryRecord {
    client_requests: InventoryRecord,
    client_notifications: InventoryRecord,
    server_requests: InventoryRecord,
    server_notifications: InventoryRecord,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RequiredMethodRecord {
    direction: String,
    kind: String,
    method: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenJsonFieldRecord {
    schema_pointer: String,
    rationale: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BindingsManifest {
    schema: String,
    codex_version: String,
    protocol: ProtocolRecord,
    schema_command: SchemaCommandRecord,
    schema_tree: SchemaTreeRecord,
    generator: GeneratorRecord,
    inputs: Vec<InputRecord>,
    method_inventory: MethodInventoryRecord,
    required_methods: Vec<RequiredMethodRecord>,
    open_json_fields: Vec<OpenJsonFieldRecord>,
    outputs: Vec<FileRecord>,
}

pub fn run<I>(arguments: I) -> Result<()>
where
    I: IntoIterator<Item = OsString>,
{
    let args = parse_args(arguments)?;
    execute(&args)
}

fn parse_args<I>(arguments: I) -> Result<Args>
where
    I: IntoIterator<Item = OsString>,
{
    let mut arguments = arguments.into_iter();
    let mode = match arguments.next().ok_or_else(|| anyhow!(usage()))?.to_str() {
        Some("generate") => Mode::Generate,
        Some("check") => Mode::Check,
        _ => bail!(usage()),
    };
    let mut values = BTreeMap::<String, OsString>::new();
    while let Some(flag) = arguments.next() {
        let flag = flag
            .into_string()
            .map_err(|_| anyhow!("option names must be valid UTF-8"))?;
        ensure!(
            flag.starts_with("--"),
            "unexpected argument {flag:?}\n{}",
            usage()
        );
        let value = arguments
            .next()
            .ok_or_else(|| anyhow!("missing value for {flag}"))?;
        ensure!(
            values.insert(flag.clone(), value).is_none(),
            "duplicate option {flag}"
        );
    }
    let take_path = |values: &mut BTreeMap<String, OsString>, flag: &str| -> Result<PathBuf> {
        values
            .remove(flag)
            .map(PathBuf::from)
            .ok_or_else(|| anyhow!("missing required option {flag}"))
    };
    let take_string = |values: &mut BTreeMap<String, OsString>, flag: &str| -> Result<String> {
        values
            .remove(flag)
            .ok_or_else(|| anyhow!("missing required option {flag}"))?
            .into_string()
            .map_err(|_| anyhow!("{flag} must be valid UTF-8"))
    };
    let schema_dir = take_path(&mut values, "--schema-dir")?;
    let expected_tree_sha256 = take_string(&mut values, "--expected-tree-sha256")?;
    let protocol_major = take_string(&mut values, "--protocol-major")?
        .parse::<u64>()
        .context("--protocol-major must be an unsigned integer")?;
    let schema_generator_binary_sha256 =
        take_string(&mut values, "--schema-generator-binary-sha256")?;
    let out_dir = take_path(&mut values, "--out")?;
    let manifest = take_path(&mut values, "--manifest")?;
    ensure!(
        values.is_empty(),
        "unknown options: {:?}",
        values.keys().collect::<Vec<_>>()
    );
    Ok(Args {
        mode,
        schema_dir,
        expected_tree_sha256,
        protocol_major,
        schema_generator_binary_sha256,
        out_dir,
        manifest,
    })
}

fn usage() -> &'static str {
    "usage: spacesuit-wp001-schema-codegen <generate|check> --schema-dir PATH --expected-tree-sha256 sha256:... --protocol-major 2 --schema-generator-binary-sha256 sha256:... --out PATH --manifest PATH"
}

fn execute(args: &Args) -> Result<()> {
    validate_digest("expected tree digest", &args.expected_tree_sha256)?;
    validate_digest(
        "schema generator binary digest",
        &args.schema_generator_binary_sha256,
    )?;
    ensure!(
        args.expected_tree_sha256 == EXPECTED_TREE_SHA256,
        "the compiled binding generator accepts only the reviewed Codex {CODEX_VERSION} schema tree {EXPECTED_TREE_SHA256}"
    );
    ensure!(
        args.schema_generator_binary_sha256 == EXPECTED_SCHEMA_GENERATOR_BINARY_SHA256,
        "schema generator binary digest does not identify the reviewed Codex {CODEX_VERSION} linux-amd64 runtime"
    );
    ensure!(
        args.protocol_major == EXPECTED_PROTOCOL_MAJOR,
        "unknown app-server protocol major {}; expected {EXPECTED_PROTOCOL_MAJOR}",
        args.protocol_major
    );

    let tree = digest_schema_tree(&args.schema_dir)?;
    ensure!(
        tree.file_count == EXPECTED_TREE_FILES,
        "schema tree file count mismatch"
    );
    ensure!(
        tree.byte_count == EXPECTED_TREE_BYTES,
        "schema tree byte count mismatch"
    );
    ensure!(
        tree.sha256 == args.expected_tree_sha256,
        "runtime/schema tree digest mismatch"
    );

    let protocol_identity = read_schema(
        &args.schema_dir,
        "codex_app_server_protocol.v2.schemas.json",
    )?;
    ensure!(
        protocol_identity.get("title").and_then(Value::as_str) == Some(EXPECTED_PROTOCOL_TITLE),
        "unknown or missing app-server v2 protocol title"
    );
    ensure!(
        protocol_identity.get("$schema").and_then(Value::as_str)
            == Some("http://json-schema.org/draft-07/schema#"),
        "unknown or missing JSON Schema draft"
    );

    let inventories = load_and_validate_inventories(&args.schema_dir)?;
    let mut generated = BTreeMap::<String, Vec<u8>>::new();
    for spec in GENERATION_SPECS {
        let mut schema = read_schema(&args.schema_dir, spec.path)?;
        adapt_schema(&mut schema, spec.adapter)
            .with_context(|| format!("adapt exact schema {}", spec.path))?;
        let source = generate_rust(spec, schema)?;
        generated.insert(format!("{}.rs", spec.module), source.into_bytes());
    }
    let mod_rs = generate_module_index(&inventories)?;
    generated.insert("mod.rs".to_owned(), mod_rs.into_bytes());

    let expected_names: BTreeSet<_> = generated.keys().cloned().collect();
    ensure_no_stale_outputs(&args.out_dir, &expected_names)?;
    let output_records = generated
        .iter()
        .map(|(name, bytes)| FileRecord {
            path: portable_join(&display_path(&args.out_dir), name),
            byte_count: bytes.len() as u64,
            sha256: sha256(bytes),
        })
        .collect::<Vec<_>>();
    let manifest = build_manifest(args, tree, inventories, output_records)?;
    let mut manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    manifest_bytes.push(b'\n');

    match args.mode {
        Mode::Generate => {
            fs::create_dir_all(&args.out_dir).with_context(|| {
                format!(
                    "create generated output directory {}",
                    args.out_dir.display()
                )
            })?;
            for (name, bytes) in generated {
                write_exact(&args.out_dir.join(name), &bytes)?;
            }
            write_exact(&args.manifest, &manifest_bytes)?;
        }
        Mode::Check => {
            for (name, expected) in generated {
                compare_exact(&args.out_dir.join(name), &expected)?;
            }
            compare_exact(&args.manifest, &manifest_bytes)?;
        }
    }
    Ok(())
}

fn load_and_validate_inventories(schema_dir: &Path) -> Result<MethodInventoryRecord> {
    let client_requests = inventory(schema_dir, "ClientRequest.json", 95)?;
    let client_notifications = inventory(schema_dir, "ClientNotification.json", 1)?;
    let server_requests = inventory(schema_dir, "ServerRequest.json", 10)?;
    let server_notifications = inventory(schema_dir, "ServerNotification.json", 70)?;
    require_methods(
        "client request",
        &client_requests.methods,
        REQUIRED_CLIENT_REQUESTS,
    )?;
    require_methods(
        "client notification",
        &client_notifications.methods,
        REQUIRED_CLIENT_NOTIFICATIONS,
    )?;
    let expected_server_requests = [
        "account/chatgptAuthTokens/refresh",
        "applyPatchApproval",
        "attestation/generate",
        "execCommandApproval",
        "item/commandExecution/requestApproval",
        "item/fileChange/requestApproval",
        "item/permissions/requestApproval",
        "item/tool/call",
        "item/tool/requestUserInput",
        "mcpServer/elicitation/request",
    ];
    require_methods(
        "server request",
        &server_requests.methods,
        &expected_server_requests,
    )?;
    Ok(MethodInventoryRecord {
        client_requests,
        client_notifications,
        server_requests,
        server_notifications,
    })
}

fn inventory(schema_dir: &Path, path: &str, expected_count: usize) -> Result<InventoryRecord> {
    let schema = read_schema(schema_dir, path)?;
    let branches = schema
        .get("oneOf")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("{path} has no top-level oneOf"))?;
    let mut methods = Vec::with_capacity(branches.len());
    for (index, branch) in branches.iter().enumerate() {
        let values = branch
            .pointer("/properties/method/enum")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("{path} oneOf branch {index} lacks a method enum"))?;
        ensure!(
            values.len() == 1,
            "{path} oneOf branch {index} method enum is not singleton"
        );
        let method = values[0]
            .as_str()
            .ok_or_else(|| anyhow!("{path} oneOf branch {index} method is not a string"))?;
        methods.push(method.to_owned());
    }
    methods.sort();
    let original_len = methods.len();
    methods.dedup();
    ensure!(
        methods.len() == original_len,
        "{path} contains duplicate method discriminants"
    );
    ensure!(
        methods.len() == expected_count,
        "{path} method count mismatch: got {}, expected {expected_count}",
        methods.len()
    );
    let digest = digest_strings(METHOD_INVENTORY_DOMAIN, &methods);
    Ok(InventoryRecord {
        count: methods.len() as u64,
        sha256: digest,
        methods,
    })
}

fn require_methods(kind: &str, actual: &[String], required: &[&str]) -> Result<()> {
    for method in required {
        ensure!(
            actual
                .binary_search_by(|candidate| candidate.as_str().cmp(method))
                .is_ok(),
            "required {kind} method {method:?} is missing"
        );
    }
    Ok(())
}

fn adapt_schema(schema: &mut Value, adapter: Adapter) -> Result<()> {
    match adapter {
        Adapter::None => Ok(()),
        Adapter::ServerRequest => {
            let elicitation = schema
                .pointer_mut("/definitions/McpServerElicitationRequestParams")
                .ok_or_else(|| {
                    anyhow!("ServerRequest is missing McpServerElicitationRequestParams")
                })?;
            merge_common_object_constraints_into_one_of(elicitation, "mode")?;
            Ok(())
        }
        Adapter::ServerNotification => {
            merge_common_object_constraints_into_one_of(schema, "method")?;
            Ok(())
        }
    }
}

fn merge_common_object_constraints_into_one_of(
    schema: &mut Value,
    discriminator: &str,
) -> Result<()> {
    let object = schema
        .as_object_mut()
        .ok_or_else(|| anyhow!("adapter target is not an object schema"))?;
    for unsupported in [
        "patternProperties",
        "dependencies",
        "propertyNames",
        "minProperties",
        "maxProperties",
    ] {
        ensure!(
            !object.contains_key(unsupported),
            "adapter does not recognize root object keyword {unsupported}"
        );
    }
    let common_properties = object
        .remove("properties")
        .unwrap_or_else(|| Value::Object(Map::new()));
    let common_properties = common_properties
        .as_object()
        .ok_or_else(|| anyhow!("root properties is not an object"))?
        .clone();
    let common_required = object
        .remove("required")
        .unwrap_or_else(|| Value::Array(Vec::new()));
    let common_required = common_required
        .as_array()
        .ok_or_else(|| anyhow!("root required is not an array"))?
        .clone();
    if let Some(root_type) = object.remove("type") {
        ensure!(
            root_type == Value::String("object".to_owned()),
            "adapter target root type is not object"
        );
    }
    let common_additional = object.remove("additionalProperties");
    let branches = object
        .get_mut("oneOf")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| anyhow!("adapter target has no oneOf array"))?;
    ensure!(!branches.is_empty(), "adapter target oneOf is empty");
    let mut discriminants = BTreeSet::new();
    for (index, branch) in branches.iter_mut().enumerate() {
        let branch = branch
            .as_object_mut()
            .ok_or_else(|| anyhow!("oneOf branch {index} is not an object"))?;
        if let Some(branch_type) = branch.get("type") {
            ensure!(
                branch_type == "object",
                "oneOf branch {index} is not an object schema"
            );
        } else {
            branch.insert("type".to_owned(), Value::String("object".to_owned()));
        }
        let properties = branch
            .entry("properties")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| anyhow!("oneOf branch {index} properties is not an object"))?;
        for (name, property) in &common_properties {
            if let Some(existing) = properties.get(name) {
                ensure!(
                    existing == property,
                    "oneOf branch {index} conflicts with common property {name}"
                );
            } else {
                properties.insert(name.clone(), property.clone());
            }
        }
        let discriminator_values = properties
            .get(discriminator)
            .and_then(|value| value.get("enum"))
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("oneOf branch {index} lacks {discriminator} enum"))?;
        ensure!(
            discriminator_values.len() == 1,
            "oneOf branch {index} {discriminator} enum is not singleton"
        );
        let discriminator_value = discriminator_values[0]
            .as_str()
            .ok_or_else(|| anyhow!("oneOf branch {index} {discriminator} is not a string"))?;
        ensure!(
            discriminants.insert(discriminator_value.to_owned()),
            "duplicate {discriminator} discriminant {discriminator_value:?}"
        );
        let required = branch
            .entry("required")
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or_else(|| anyhow!("oneOf branch {index} required is not an array"))?;
        for value in &common_required {
            ensure!(value.is_string(), "common required entry is not a string");
            if !required.contains(value) {
                required.push(value.clone());
            }
        }
        if let Some(common) = &common_additional {
            if let Some(existing) = branch.get("additionalProperties") {
                ensure!(
                    existing == common,
                    "oneOf branch {index} conflicts with common additionalProperties"
                );
            } else {
                branch.insert("additionalProperties".to_owned(), common.clone());
            }
        }
    }
    Ok(())
}

fn generate_rust(spec: &GenerationSpec, schema: Value) -> Result<String> {
    let root: RootSchema = serde_json::from_value(schema)
        .with_context(|| format!("parse adapted {} as Draft-07 RootSchema", spec.path))?;
    let mut settings = TypeSpaceSettings::default();
    settings.with_struct_builder(false);
    let mut type_space = TypeSpace::new(&settings);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        type_space.add_root_schema(root)
    }))
    .map_err(|_| anyhow!("Typify panicked while converting {}; adapter must reject or normalize this schema shape", spec.path))?;
    result.with_context(|| format!("Typify could not convert {}", spec.path))?;
    let source = format!(
        "// @generated by spacesuit-wp001-schema-codegen 0.1.0 from Codex {CODEX_VERSION} {}.\n// Do not edit by hand.\n#![allow(clippy::redundant_closure_call)]\n#![allow(clippy::needless_lifetimes)]\n#![allow(clippy::match_single_binding)]\n#![allow(clippy::clone_on_copy)]\n#![allow(clippy::derivable_impls)]\n#![allow(clippy::enum_variant_names)]\n\n{}",
        spec.path,
        type_space.to_stream()
    );
    rustfmt_wrapper::rustfmt(source).context("format generated Rust")
}

fn generate_module_index(inventories: &MethodInventoryRecord) -> Result<String> {
    let mut source = format!(
        "// @generated by spacesuit-wp001-schema-codegen 0.1.0 from Codex {CODEX_VERSION}.\n// Do not edit by hand.\n\npub const CODEX_VERSION: &str = {CODEX_VERSION:?};\npub const PROTOCOL_MAJOR: u64 = {EXPECTED_PROTOCOL_MAJOR};\npub const SCHEMA_TREE_SHA256: &str = {EXPECTED_TREE_SHA256:?};\npub const SCHEMA_FILE_COUNT: u64 = {EXPECTED_TREE_FILES};\npub const SCHEMA_BYTE_COUNT: u64 = {EXPECTED_TREE_BYTES};\n"
    );
    append_method_constant(
        &mut source,
        "CLIENT_REQUEST_METHODS",
        &inventories.client_requests.methods,
    );
    append_method_constant(
        &mut source,
        "CLIENT_NOTIFICATION_METHODS",
        &inventories.client_notifications.methods,
    );
    append_method_constant(
        &mut source,
        "SERVER_REQUEST_METHODS",
        &inventories.server_requests.methods,
    );
    append_method_constant(
        &mut source,
        "SERVER_NOTIFICATION_METHODS",
        &inventories.server_notifications.methods,
    );
    for spec in GENERATION_SPECS {
        source.push_str(&format!("pub mod {};\n", spec.module));
    }
    rustfmt_wrapper::rustfmt(source).context("format generated module index")
}

fn append_method_constant(source: &mut String, name: &str, methods: &[String]) {
    source.push_str(&format!("pub const {name}: &[&str] = &[\n"));
    for method in methods {
        source.push_str(&format!("    {method:?},\n"));
    }
    source.push_str("];\n");
}

fn build_manifest(
    args: &Args,
    tree: SchemaTreeRecord,
    inventories: MethodInventoryRecord,
    outputs: Vec<FileRecord>,
) -> Result<BindingsManifest> {
    let mut input_roles = BTreeMap::<&str, &str>::new();
    for spec in GENERATION_SPECS {
        ensure!(
            input_roles.insert(spec.path, spec.role).is_none(),
            "duplicate generation input {}",
            spec.path
        );
    }
    for (path, role) in IDENTITY_INPUTS {
        ensure!(
            input_roles.insert(path, role).is_none(),
            "duplicate identity input {path}"
        );
    }
    let file_index = tree
        .files
        .iter()
        .map(|file| (file.path.as_str(), file))
        .collect::<BTreeMap<_, _>>();
    let inputs = input_roles
        .iter()
        .map(|(path, role)| {
            let file = file_index
                .get(path)
                .ok_or_else(|| anyhow!("manifest input {path} is absent from schema tree"))?;
            Ok(InputRecord {
                path: (*path).to_owned(),
                role: (*role).to_owned(),
                byte_count: file.byte_count,
                sha256: file.sha256.clone(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let open_json_fields =
        collect_all_open_json_fields(&args.schema_dir, input_roles.keys().copied())?;
    let required_methods = REQUIRED_CLIENT_REQUESTS
        .iter()
        .map(|method| RequiredMethodRecord {
            direction: "client-to-server".to_owned(),
            kind: "request".to_owned(),
            method: (*method).to_owned(),
        })
        .chain(
            REQUIRED_CLIENT_NOTIFICATIONS
                .iter()
                .map(|method| RequiredMethodRecord {
                    direction: "client-to-server".to_owned(),
                    kind: "notification".to_owned(),
                    method: (*method).to_owned(),
                }),
        )
        .collect();
    let generator_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source_sha256 = digest_generator_sources(generator_root)?;
    let cargo_lock_sha256 = sha256(
        &fs::read(generator_root.join("Cargo.lock")).context("read schema-codegen/Cargo.lock")?,
    );
    let formatter_version = rustfmt_version()?;
    Ok(BindingsManifest {
        schema: "spacesuit.wp001.rust-bindings-manifest/v1".to_owned(),
        codex_version: CODEX_VERSION.to_owned(),
        protocol: ProtocolRecord {
            title: EXPECTED_PROTOCOL_TITLE.to_owned(),
            major: EXPECTED_PROTOCOL_MAJOR,
            json_schema_draft: "draft-07".to_owned(),
        },
        schema_command: SchemaCommandRecord {
            argv: vec![
                "codex".to_owned(),
                "app-server".to_owned(),
                "generate-json-schema".to_owned(),
                "--out".to_owned(),
                "spikes/wp-001/schema/0.147.0".to_owned(),
            ],
            binary_sha256: args.schema_generator_binary_sha256.clone(),
        },
        schema_tree: tree,
        generator: GeneratorRecord {
            name: env!("CARGO_PKG_NAME").to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            typify_version: "0.7.0".to_owned(),
            schemars_version: "0.8.22".to_owned(),
            serde_json_version: "1.0.151".to_owned(),
            sha2_version: "0.10.9".to_owned(),
            jsonschema_version: "0.49.9".to_owned(),
            adapter_rules_version: "spacesuit.wp001.codex-schema-adapter/v1".to_owned(),
            source_sha256,
            cargo_lock_sha256,
            formatter: "rustfmt".to_owned(),
            formatter_version,
        },
        inputs,
        method_inventory: inventories,
        required_methods,
        open_json_fields,
        outputs,
    })
}

fn collect_all_open_json_fields<'a>(
    schema_dir: &Path,
    paths: impl Iterator<Item = &'a str>,
) -> Result<Vec<OpenJsonFieldRecord>> {
    let mut pointers = BTreeSet::new();
    for path in paths {
        let schema = read_schema(schema_dir, path)?;
        collect_schema_true(&schema, "", &mut |pointer| {
            pointers.insert(format!("{path}#{pointer}"));
        });
    }
    Ok(pointers
        .into_iter()
        .map(|schema_pointer| OpenJsonFieldRecord {
            schema_pointer,
            rationale: "the exact upstream Draft-07 schema explicitly uses the boolean true schema at this location".to_owned(),
        })
        .collect())
}

fn collect_schema_true(schema: &Value, pointer: &str, found: &mut impl FnMut(String)) {
    if schema == &Value::Bool(true) {
        found(pointer.to_owned());
        return;
    }
    let Some(object) = schema.as_object() else {
        return;
    };
    for keyword in ["definitions", "$defs", "properties", "patternProperties"] {
        if let Some(children) = object.get(keyword).and_then(Value::as_object) {
            for (name, child) in children {
                collect_schema_true(
                    child,
                    &format!("{pointer}/{keyword}/{}", escape_pointer(name)),
                    found,
                );
            }
        }
    }
    for keyword in ["allOf", "anyOf", "oneOf"] {
        if let Some(children) = object.get(keyword).and_then(Value::as_array) {
            for (index, child) in children.iter().enumerate() {
                collect_schema_true(child, &format!("{pointer}/{keyword}/{index}"), found);
            }
        }
    }
    for keyword in [
        "additionalProperties",
        "additionalItems",
        "contains",
        "else",
        "if",
        "not",
        "propertyNames",
        "then",
    ] {
        if let Some(child) = object.get(keyword) {
            collect_schema_true(child, &format!("{pointer}/{keyword}"), found);
        }
    }
    if let Some(items) = object.get("items") {
        if let Some(children) = items.as_array() {
            for (index, child) in children.iter().enumerate() {
                collect_schema_true(child, &format!("{pointer}/items/{index}"), found);
            }
        } else {
            collect_schema_true(items, &format!("{pointer}/items"), found);
        }
    }
    if let Some(dependencies) = object.get("dependencies").and_then(Value::as_object) {
        for (name, child) in dependencies {
            if !child.is_array() {
                collect_schema_true(
                    child,
                    &format!("{pointer}/dependencies/{}", escape_pointer(name)),
                    found,
                );
            }
        }
    }
}

fn escape_pointer(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn read_schema(schema_dir: &Path, relative: &str) -> Result<Value> {
    let path = schema_dir.join(relative);
    let bytes = fs::read(&path).with_context(|| format!("read schema {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parse schema {}", path.display()))
}

fn digest_schema_tree(root: &Path) -> Result<SchemaTreeRecord> {
    let root = root
        .canonicalize()
        .with_context(|| format!("resolve schema directory {}", root.display()))?;
    ensure!(
        root.is_dir(),
        "schema path is not a directory: {}",
        root.display()
    );
    let mut pending = vec![root.clone()];
    let mut paths = Vec::<(String, PathBuf)>::new();
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(&directory)
            .with_context(|| format!("read schema directory {}", directory.display()))?
        {
            let entry = entry.context("read schema directory entry")?;
            let file_type = entry.file_type().context("read schema entry type")?;
            let path = entry.path();
            ensure!(
                !file_type.is_symlink(),
                "schema tree contains a symbolic link: {}",
                path.display()
            );
            if file_type.is_dir() {
                pending.push(path);
            } else {
                ensure!(
                    file_type.is_file(),
                    "schema tree contains a non-regular entry: {}",
                    path.display()
                );
                let relative = path
                    .strip_prefix(&root)
                    .expect("walked path remains under root");
                let portable = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                ensure!(!portable.is_empty(), "schema tree contains an empty path");
                paths.push((portable, path));
            }
        }
    }
    paths.sort_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
    ensure!(!paths.is_empty(), "schema tree is empty");
    let mut aggregate = Sha256::new();
    aggregate.update(SCHEMA_TREE_DOMAIN);
    put_u64(&mut aggregate, paths.len());
    let mut files = Vec::with_capacity(paths.len());
    let mut byte_count = 0_u64;
    for (relative, path) in paths {
        let content =
            fs::read(&path).with_context(|| format!("read schema file {}", path.display()))?;
        put_bytes(&mut aggregate, relative.as_bytes());
        put_bytes(&mut aggregate, &content);
        byte_count = byte_count.saturating_add(content.len() as u64);
        files.push(FileRecord {
            path: relative,
            byte_count: content.len() as u64,
            sha256: sha256(&content),
        });
    }
    Ok(SchemaTreeRecord {
        domain: "spacesuit.wp001.schema-tree.v1".to_owned(),
        algorithm: "sha256 over domain, big-endian u64 counts/lengths, sorted UTF-8 relative paths, and exact file bytes".to_owned(),
        sha256: format!("sha256:{}", hex::encode(aggregate.finalize())),
        file_count: files.len() as u64,
        byte_count,
        files,
    })
}

fn digest_generator_sources(root: &Path) -> Result<String> {
    let paths = ["Cargo.toml", "src/lib.rs", "src/main.rs"];
    let mut hasher = Sha256::new();
    hasher.update(SOURCE_TREE_DOMAIN);
    put_u64(&mut hasher, paths.len());
    for relative in paths {
        let bytes = fs::read(root.join(relative))
            .with_context(|| format!("read schema generator source {relative}"))?;
        put_bytes(&mut hasher, relative.as_bytes());
        put_bytes(&mut hasher, &bytes);
    }
    Ok(format!("sha256:{}", hex::encode(hasher.finalize())))
}

fn digest_strings(domain: &[u8], values: &[String]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    put_u64(&mut hasher, values.len());
    for value in values {
        put_bytes(&mut hasher, value.as_bytes());
    }
    format!("sha256:{}", hex::encode(hasher.finalize()))
}

fn put_u64(hasher: &mut Sha256, value: usize) {
    hasher.update((value as u64).to_be_bytes());
}

fn put_bytes(hasher: &mut Sha256, value: &[u8]) {
    put_u64(hasher, value.len());
    hasher.update(value);
}

fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(bytes)))
}

fn validate_digest(name: &str, value: &str) -> Result<()> {
    let Some(hex) = value.strip_prefix("sha256:") else {
        bail!("{name} must use sha256:<64-lowercase-hex>");
    };
    ensure!(
        hex.len() == 64
            && hex
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "{name} must use sha256:<64-lowercase-hex>"
    );
    Ok(())
}

fn rustfmt_version() -> Result<String> {
    let output = Command::new("rustfmt")
        .arg("--version")
        .output()
        .context("run rustfmt --version")?;
    ensure!(output.status.success(), "rustfmt --version failed");
    let value = String::from_utf8(output.stdout).context("rustfmt version is not UTF-8")?;
    Ok(value.trim().to_owned())
}

fn ensure_no_stale_outputs(out_dir: &Path, expected: &BTreeSet<String>) -> Result<()> {
    if !out_dir.exists() {
        return Ok(());
    }
    ensure!(out_dir.is_dir(), "generated output path is not a directory");
    for entry in fs::read_dir(out_dir).context("read generated output directory")? {
        let entry = entry.context("read generated output entry")?;
        let file_type = entry
            .file_type()
            .context("read generated output entry type")?;
        ensure!(
            file_type.is_file() && !file_type.is_symlink(),
            "unexpected non-file generated output {}",
            entry.path().display()
        );
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow!("generated output file name is not UTF-8"))?;
        ensure!(
            expected.contains(&name),
            "stale or unexpected generated output {name}"
        );
    }
    Ok(())
}

fn write_exact(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("output path has no parent"))?;
    fs::create_dir_all(parent)
        .with_context(|| format!("create output parent {}", parent.display()))?;
    fs::write(path, bytes).with_context(|| format!("write generated output {}", path.display()))
}

fn compare_exact(path: &Path, expected: &[u8]) -> Result<()> {
    let actual = fs::read(path)
        .with_context(|| format!("read committed generated output {}", path.display()))?;
    ensure!(
        actual == expected,
        "generated output drift: {}",
        path.display()
    );
    Ok(())
}

fn display_path(path: &Path) -> String {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|current| current.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let absolute = absolute.canonicalize().unwrap_or(absolute);
    let generator_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = generator_root
        .ancestors()
        .nth(3)
        .expect("schema-codegen must remain below spikes/wp-001")
        .canonicalize()
        .unwrap_or_else(|_| {
            generator_root
                .ancestors()
                .nth(3)
                .expect("schema-codegen must remain below spikes/wp-001")
                .to_path_buf()
        });
    let displayed = absolute.strip_prefix(&workspace_root).unwrap_or(&absolute);
    displayed
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn portable_join(left: &str, right: &str) -> String {
    if left.is_empty() {
        right.to_owned()
    } else {
        format!("{}/{}", left.trim_end_matches('/'), right)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_generation_surface_is_closed() {
        assert_eq!(GENERATION_SPECS.len(), 21);
        let names = GENERATION_SPECS
            .iter()
            .map(|spec| spec.module)
            .collect::<BTreeSet<_>>();
        assert_eq!(names.len(), GENERATION_SPECS.len());
    }

    #[test]
    fn schema_true_walker_does_not_confuse_boolean_defaults() {
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "open": true,
                "closed": {"type": "boolean", "default": true}
            }
        });
        let mut found = Vec::new();
        collect_schema_true(&schema, "", &mut |pointer| found.push(pointer));
        assert_eq!(found, ["/properties/open"]);
    }

    #[test]
    fn adapter_merges_common_required_fields_and_preserves_true_schema() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": {"threadId": {"type": "string"}},
            "required": ["threadId"],
            "oneOf": [
                {"type": "object", "properties": {"mode": {"type": "string", "enum": ["a"]}, "data": true}, "required": ["mode", "data"]},
                {"type": "object", "properties": {"mode": {"type": "string", "enum": ["b"]}}, "required": ["mode"]}
            ]
        });
        merge_common_object_constraints_into_one_of(&mut schema, "mode").unwrap();
        assert_eq!(
            schema.pointer("/oneOf/0/properties/data"),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            schema
                .pointer("/oneOf/0/properties/threadId/type")
                .and_then(Value::as_str),
            Some("string")
        );
        assert!(
            schema
                .pointer("/oneOf/0/required")
                .unwrap()
                .as_array()
                .unwrap()
                .contains(&Value::String("threadId".to_owned()))
        );
    }
}
