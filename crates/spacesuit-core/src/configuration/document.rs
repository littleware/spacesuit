use std::{fmt, fs, path::Path};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{ConfigurationError, Digest, canonical_json_bytes, schema, semantics, strict_yaml};
use crate::{configuration::error::ErrorCode, environment::ResourceLimits};

const MAX_CONFIGURATION_BYTES: usize = 4 * 1024 * 1024;

/// A complete schema- and semantics-validated Spacesuit configuration.
///
/// The inner representation is intentionally private: consumers cannot create
/// this type without passing the frozen public contract.
#[derive(Clone)]
pub struct ConfigurationDocument {
    value: Value,
    resolved_value: Value,
    radio_slack_credentials: Option<RadioSlackCredentialConfiguration>,
    source_bytes_digest: Digest,
    configuration_digest: Digest,
}

/// One owner-authored secret value used only by the trusted host controller.
#[derive(Clone, Eq, PartialEq)]
pub enum ConfiguredSecretValue {
    Literal(String),
    Environment(String),
    OnePassword(String),
}

impl ConfiguredSecretValue {
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Literal(_) => "literal",
            Self::Environment(_) => "environment",
            Self::OnePassword(_) => "one-password",
        }
    }
}

impl fmt::Debug for ConfiguredSecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("ConfiguredSecretValue")
            .field(&self.kind())
            .finish()
    }
}

/// The two Slack credentials configured for the optional host-only Radio service.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadioSlackCredentialConfiguration {
    pub app_token: ConfiguredSecretValue,
    pub bot_token: ConfiguredSecretValue,
}

/// Effective runtime-security configuration after hierarchical suppression.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSecurityConfiguration {
    pub privileged: bool,
    pub no_new_privileges: bool,
    pub linux_capabilities: LinuxCapabilityConfiguration,
    pub seccomp: RuntimeSeccompConfiguration,
    pub user_namespace: RuntimeUserNamespaceConfiguration,
    pub host_namespaces: Vec<RuntimeHostNamespace>,
    pub debugging: RuntimeDebuggingConfiguration,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LinuxCapabilityConfiguration {
    pub add: Vec<String>,
    pub drop: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RuntimeSeccompConfiguration {
    RuntimeDefault,
    Unconfined { acknowledged: bool },
    Custom { profile_projection: String },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeUserNamespaceConfiguration {
    RuntimeDefault,
    Private,
    Host,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeHostNamespace {
    Network,
    Pid,
    Ipc,
    Uts,
    Cgroup,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeDebuggingConfiguration {
    pub sys_ptrace: bool,
}

impl ConfigurationDocument {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ConfigurationError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|_| {
            ConfigurationError::new(
                ErrorCode::DiscoveryUnavailable,
                "/configurationSource",
                "configuration could not be read",
                true,
            )
        })?;
        Self::from_yaml_bytes(&bytes)
    }

    pub fn from_yaml_bytes(bytes: &[u8]) -> Result<Self, ConfigurationError> {
        if bytes.is_empty() || bytes.len() > MAX_CONFIGURATION_BYTES {
            return Err(ConfigurationError::schema(
                "/",
                "configuration size is outside the supported range",
            ));
        }
        let source = std::str::from_utf8(bytes)
            .map_err(|_| ConfigurationError::schema("/", "configuration is not UTF-8"))?;
        if source.starts_with('\u{feff}') {
            return Err(ConfigurationError::schema(
                "/",
                "configuration must not contain a byte-order mark",
            ));
        }

        let mut value: Value = strict_yaml::parse(source).map_err(|error| {
            let path = error.location().map_or_else(
                || "/".to_owned(),
                |location| format!("line {}, column {}", location.line(), location.column()),
            );
            ConfigurationError::schema(path, "configuration is not valid YAML")
        })?;

        schema::validate_configuration(&value)?;
        semantics::validate_configuration(&value)?;
        normalize_declaration_order(&mut value);

        let radio_slack_credentials = parse_radio_slack_credentials(&value)?;
        redact_radio_slack_credentials(&mut value);

        let configuration_digest = Digest::of_bytes(&canonical_json_bytes(&value)?);
        let mut resolved_value = value.clone();
        apply_safe_defaults(&mut resolved_value);
        schema::validate_configuration(&resolved_value)?;
        Ok(Self {
            value,
            resolved_value,
            radio_slack_credentials,
            source_bytes_digest: Digest::of_bytes(bytes),
            configuration_digest,
        })
    }

    #[must_use]
    pub fn source_bytes_digest(&self) -> &Digest {
        &self.source_bytes_digest
    }

    #[must_use]
    pub fn configuration_digest(&self) -> &Digest {
        &self.configuration_digest
    }

    #[must_use]
    pub fn schema_version(&self) -> &str {
        self.value["schemaVersion"]
            .as_str()
            .expect("validated configuration has schemaVersion")
    }

    #[must_use]
    pub fn project_id(&self) -> &str {
        self.value["project"]["id"]
            .as_str()
            .expect("validated configuration has project.id")
    }

    /// Product selected for the validated primary Docker target.
    #[must_use]
    pub fn docker_product(&self) -> &str {
        self.resolved_value["backend"]["target"]["product"]
            .as_str()
            .expect("validated Docker configuration has backend.target.product")
    }

    /// Explicit native Docker context selected by the validated configuration.
    #[must_use]
    pub fn docker_context(&self) -> &str {
        self.resolved_value["backend"]["target"]["context"]
            .as_str()
            .expect("validated Docker configuration has backend.target.context")
    }

    /// Exact or latest official Codex release selector after safe defaults.
    #[must_use]
    pub fn codex_version(&self) -> &str {
        self.resolved_value["codex"]["version"]
            .as_str()
            .expect("validated configuration has resolved codex.version")
    }

    /// Exact upstream `config.toml`-shaped settings selected for Codex.
    #[must_use]
    pub fn codex_configuration(&self) -> Option<&serde_json::Map<String, Value>> {
        self.resolved_value
            .pointer("/codex/configuration")
            .and_then(Value::as_object)
    }

    /// Whether the sole authored Radio capability is explicitly enabled.
    #[must_use]
    pub fn radio_enabled(&self) -> bool {
        self.resolved_value["capabilities"]["enabled"].as_bool() == Some(true)
            && self.resolved_value["capabilities"]["radio"]["enabled"].as_bool() == Some(true)
    }

    /// Configured Slack token sources, retained only in the private parsed document.
    #[must_use]
    pub fn radio_slack_credentials(&self) -> Option<&RadioSlackCredentialConfiguration> {
        self.radio_slack_credentials.as_ref()
    }

    /// Whether the owner explicitly enabled verified network control.
    #[must_use]
    pub fn network_control_enabled(&self) -> bool {
        self.resolved_value["capabilities"]["enabled"].as_bool() == Some(true)
            && self.resolved_value["capabilities"]["network"]["enabled"].as_bool() == Some(true)
    }

    /// Immutable prebuilt environment image selected by this configuration.
    #[must_use]
    pub fn prebuilt_image(&self) -> Option<(&str, &str)> {
        (self.resolved_value["environment"]["image"]["kind"].as_str() == Some("image")).then(|| {
            let image = &self.resolved_value["environment"]["image"]["image"];
            (
                image["reference"]
                    .as_str()
                    .expect("validated prebuilt image has a reference"),
                image["digest"]
                    .as_str()
                    .expect("validated prebuilt image has a digest"),
            )
        })
    }

    /// Portable Linux account used for project commands in the environment.
    #[must_use]
    pub fn runtime_user(&self) -> &str {
        self.resolved_value["environment"]["runtime"]["user"]
            .as_str()
            .expect("validated environment has runtime.user")
    }

    /// Closed host-engine access decision after safe defaults and suppression.
    #[must_use]
    pub fn host_engine_access(&self) -> &str {
        if !self.capability_tree_enabled("engines") {
            return "deny";
        }
        self.resolved_value
            .pointer("/capabilities/engines/host/access")
            .and_then(Value::as_str)
            .unwrap_or("deny")
    }

    /// Closed private-engine access decision after safe defaults.
    #[must_use]
    pub fn private_engine_access(&self) -> &str {
        if !self.capability_tree_enabled("engines") {
            return "deny";
        }
        self.resolved_value
            .pointer("/capabilities/engines/private/access")
            .and_then(Value::as_str)
            .unwrap_or("deny")
    }

    /// Effective private-engine durability after hierarchical suppression.
    #[must_use]
    pub fn private_engine_durability(&self) -> &str {
        if self.private_engine_access() != "allow" {
            return "not-applicable";
        }
        self.resolved_value
            .pointer("/capabilities/engines/private/durability")
            .and_then(Value::as_str)
            .unwrap_or("not-applicable")
    }

    /// Effective private-engine resource limits after hierarchical suppression.
    #[must_use]
    pub fn private_engine_resources(&self) -> Option<ResourceLimits> {
        if self.private_engine_access() != "allow" {
            return None;
        }
        Some(
            serde_json::from_value(
                self.resolved_value
                    .pointer("/capabilities/engines/private/resources")
                    .cloned()
                    .expect("an allowed private engine has validated resources"),
            )
            .expect("schema validation guarantees the private-engine resource shape"),
        )
    }

    /// Effective runtime security with the restrictive baseline materialized.
    #[must_use]
    pub fn runtime_security(&self) -> RuntimeSecurityConfiguration {
        let value = if self.capability_tree_enabled("privilege") {
            self.resolved_value
                .pointer("/capabilities/privilege/runtime")
                .cloned()
                .unwrap_or_else(restrictive_runtime_security)
        } else {
            restrictive_runtime_security()
        };
        serde_json::from_value(value)
            .expect("schema validation guarantees the runtime-security shape")
    }

    /// Whether a deferred private-registry realization was effectively requested.
    #[must_use]
    pub fn private_registries_requested(&self) -> bool {
        self.private_engine_access() == "allow"
            && self
                .resolved_value
                .pointer("/capabilities/engines/private/registries/enabled")
                .and_then(Value::as_bool)
                == Some(true)
    }

    /// Whether a deferred GPU realization was effectively requested.
    #[must_use]
    pub fn gpus_requested(&self) -> bool {
        self.capability_tree_enabled("devices")
            && self
                .resolved_value
                .pointer("/capabilities/devices/gpus/enabled")
                .and_then(Value::as_bool)
                == Some(true)
    }

    fn capability_tree_enabled(&self, tree: &str) -> bool {
        self.resolved_value
            .pointer("/capabilities/enabled")
            .and_then(Value::as_bool)
            == Some(true)
            && self
                .resolved_value
                .pointer(&format!("/capabilities/{tree}/enabled"))
                .and_then(Value::as_bool)
                == Some(true)
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>, ConfigurationError> {
        canonical_json_bytes(&self.value)
    }

    pub(crate) fn value(&self) -> &Value {
        &self.value
    }

    pub(crate) fn resolved_value(&self) -> &Value {
        &self.resolved_value
    }
}

fn restrictive_runtime_security() -> Value {
    json!({
        "privileged": false,
        "noNewPrivileges": true,
        "linuxCapabilities": {"add": [], "drop": ["ALL"]},
        "seccomp": {"mode": "runtime-default"},
        "userNamespace": "runtime-default",
        "hostNamespaces": [],
        "debugging": {"sysPtrace": false},
    })
}

fn parse_radio_slack_credentials(
    value: &Value,
) -> Result<Option<RadioSlackCredentialConfiguration>, ConfigurationError> {
    let Some(slack) = value.pointer("/capabilities/radio/slack") else {
        return Ok(None);
    };
    let app_token = slack
        .get("appToken")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ConfigurationError::schema(
                "/capabilities/radio/slack/appToken",
                "Slack app token configuration is invalid",
            )
        })?;
    let bot_token = slack
        .get("botToken")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ConfigurationError::schema(
                "/capabilities/radio/slack/botToken",
                "Slack bot token configuration is invalid",
            )
        })?;
    Ok(Some(RadioSlackCredentialConfiguration {
        app_token: parse_secret_value(app_token, "xapp-", "/capabilities/radio/slack/appToken")?,
        bot_token: parse_secret_value(bot_token, "xoxb-", "/capabilities/radio/slack/botToken")?,
    }))
}

fn parse_secret_value(
    value: &str,
    literal_prefix: &str,
    path: &str,
) -> Result<ConfiguredSecretValue, ConfigurationError> {
    if let Some(name) = value.strip_prefix("env://") {
        if valid_environment_name(name) {
            return Ok(ConfiguredSecretValue::Environment(name.to_owned()));
        }
    } else if value.starts_with("op://") {
        if value.len() <= 4096 && !value.chars().any(char::is_whitespace) {
            return Ok(ConfiguredSecretValue::OnePassword(value.to_owned()));
        }
    } else if value.starts_with(literal_prefix)
        && (16..=4096).contains(&value.len())
        && !value.chars().any(char::is_whitespace)
    {
        return Ok(ConfiguredSecretValue::Literal(value.to_owned()));
    }
    Err(ConfigurationError::schema(
        path,
        "token must be a correctly typed literal, env://NAME, or op:// secret reference",
    ))
}

fn valid_environment_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_'))
}

fn redact_radio_slack_credentials(value: &mut Value) {
    for path in [
        "/capabilities/radio/slack/appToken",
        "/capabilities/radio/slack/botToken",
    ] {
        if let Some(token) = value.pointer_mut(path) {
            *token = Value::String("[redacted]".to_owned());
        }
    }
}

fn normalize_declaration_order(value: &mut Value) {
    match value {
        Value::Array(values) => {
            for value in values.iter_mut() {
                normalize_declaration_order(value);
            }
            if values
                .iter()
                .all(|value| value.get("id").and_then(Value::as_str).is_some())
            {
                values.sort_by(|left, right| left["id"].as_str().cmp(&right["id"].as_str()));
            }
        }
        Value::Object(fields) => {
            for (name, value) in fields.iter_mut() {
                normalize_declaration_order(value);
                if matches!(
                    name.as_str(),
                    "platforms"
                        | "includes"
                        | "excludes"
                        | "explicitOverrides"
                        | "add"
                        | "drop"
                        | "hostNamespaces"
                        | "protocols"
                        | "ports"
                        | "functions"
                        | "deviceIds"
                        | "allowedRootIds"
                        | "resetScopes"
                ) && let Some(values) = value.as_array_mut()
                {
                    values.sort_by_key(Value::to_string);
                }
            }
        }
        _ => {}
    }
}

fn apply_safe_defaults(value: &mut Value) {
    if let Some(codex) = value.get_mut("codex").and_then(Value::as_object_mut) {
        codex
            .entry("version")
            .or_insert_with(|| Value::String("latest".to_owned()));
    }
    if let Some(workspace) = value.get_mut("workspace").and_then(Value::as_object_mut)
        && workspace.get("mode").and_then(Value::as_str) == Some("remote")
    {
        workspace.entry("submodules").or_insert(Value::Bool(false));
        workspace.entry("lfs").or_insert(Value::Bool(false));
    }
    if let Some(lifecycle) = value.get_mut("lifecycle").and_then(Value::as_object_mut) {
        for field in ["workspace", "codexSession", "controllerJournal"] {
            lifecycle
                .entry(field)
                .or_insert_with(|| Value::String("durable".to_owned()));
        }
    }
    if let Some(engines) = value
        .pointer_mut("/capabilities/engines")
        .and_then(Value::as_object_mut)
    {
        engines.entry("private").or_insert_with(
            || serde_json::json!({"access": "deny", "durability": "not-applicable"}),
        );
    }
    for pointer in [
        "/capabilities/hostInputs/copied/items",
        "/capabilities/hostInputs/liveReadOnly/items",
        "/capabilities/hostInputs/liveReadWrite/items",
        "/capabilities/hostInputs/environment/items",
    ] {
        for item in value
            .pointer_mut(pointer)
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(item) = item.as_object_mut() {
                item.entry("required").or_insert(Value::Bool(true));
            }
        }
    }
}

impl fmt::Debug for ConfigurationDocument {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConfigurationDocument")
            .field("schema_version", &self.schema_version())
            .field("configuration_digest", &self.configuration_digest)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{ConfigurationDocument, ConfiguredSecretValue};
    use crate::configuration::ErrorCode;

    const MINIMAL: &str =
        include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");

    #[test]
    fn complete_minimal_document_is_valid() {
        let document = ConfigurationDocument::from_yaml_bytes(MINIMAL.as_bytes()).unwrap();
        assert_eq!(document.schema_version(), "1");
        assert_eq!(document.project_id(), "example-local");
        assert!(!document.network_control_enabled());
    }

    #[test]
    fn radio_tokens_accept_literal_environment_and_one_password_sources_without_leaking() {
        let mut value = minimal_json();
        value["capabilities"]["radio"] = json!({
            "enabled": true,
            "slack": {
                "appToken": "env://SPACESUIT_SLACK_APP_TOKEN",
                "botToken": "op://Private/Spacesuit%20Slack/bot-token"
            }
        });
        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let credentials = document.radio_slack_credentials().unwrap();
        assert_eq!(
            credentials.app_token,
            ConfiguredSecretValue::Environment("SPACESUIT_SLACK_APP_TOKEN".to_owned())
        );
        assert_eq!(
            credentials.bot_token,
            ConfiguredSecretValue::OnePassword(
                "op://Private/Spacesuit%20Slack/bot-token".to_owned()
            )
        );
        let canonical = String::from_utf8(document.canonical_bytes().unwrap()).unwrap();
        assert!(!canonical.contains("SPACESUIT_SLACK_APP_TOKEN"));
        assert!(!canonical.contains("op://"));
        assert_eq!(canonical.matches("[redacted]").count(), 2);
    }

    #[test]
    fn radio_literal_rotation_does_not_put_secret_material_in_plan_identity() {
        let mut first = minimal_json();
        first["capabilities"]["radio"] = json!({
            "enabled": true,
            "slack": {
                "appToken": "xapp-first-credential-value",
                "botToken": "xoxb-first-credential-value"
            }
        });
        let mut second = first.clone();
        second["capabilities"]["radio"]["slack"]["appToken"] =
            json!("xapp-second-credential-value");
        second["capabilities"]["radio"]["slack"]["botToken"] =
            json!("xoxb-second-credential-value");
        let first =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&first).unwrap()).unwrap();
        let second =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&second).unwrap()).unwrap();
        assert_eq!(first.configuration_digest(), second.configuration_digest());
        assert_ne!(first.source_bytes_digest(), second.source_bytes_digest());
    }

    #[test]
    fn malformed_or_disabled_radio_token_configuration_fails_closed() {
        let mut malformed = minimal_json();
        malformed["capabilities"]["radio"] = json!({
            "enabled": true,
            "slack": {"appToken": "env://9BAD", "botToken": "xoxb-valid-credential-value"}
        });
        assert!(
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&malformed).unwrap())
                .is_err()
        );

        malformed["capabilities"]["radio"]["enabled"] = json!(false);
        let error =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&malformed).unwrap())
                .unwrap_err();
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn line_endings_change_source_bytes_but_not_configuration_identity() {
        let lf = MINIMAL.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        let left = ConfigurationDocument::from_yaml_bytes(lf.as_bytes()).unwrap();
        let right = ConfigurationDocument::from_yaml_bytes(crlf.as_bytes()).unwrap();
        assert_ne!(left.source_bytes_digest(), right.source_bytes_digest());
        assert_eq!(left.configuration_digest(), right.configuration_digest());
    }

    #[test]
    fn set_order_is_canonical_but_command_order_is_not() {
        let left = minimal_json();
        let mut reordered = left.clone();
        reordered["environment"]["image"]["platforms"]
            .as_array_mut()
            .unwrap()
            .reverse();
        reordered["environment"]["runtime"]["init"]
            .as_array_mut()
            .unwrap()
            .reverse();

        let original =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&left).unwrap()).unwrap();
        let both_changed =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&reordered).unwrap())
                .unwrap();
        assert_ne!(
            original.configuration_digest(),
            both_changed.configuration_digest()
        );

        reordered["environment"]["runtime"]["init"]
            .as_array_mut()
            .unwrap()
            .reverse();
        let set_only =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&reordered).unwrap())
                .unwrap();
        assert_eq!(
            original.configuration_digest(),
            set_only.configuration_digest()
        );
    }

    fn minimal_json() -> serde_json::Value {
        let schema: serde_json::Value = serde_json::from_str(super::super::PUBLIC_SCHEMA).unwrap();
        schema["$defs"]["ConfigurationDocument"]["examples"][0].clone()
    }

    #[test]
    fn safe_omission_defaults_are_materialized_only_in_the_resolved_view() {
        let mut value = minimal_json();
        value["lifecycle"]
            .as_object_mut()
            .unwrap()
            .remove("workspace");
        let bytes = serde_json::to_vec(&value).unwrap();
        let document = ConfigurationDocument::from_yaml_bytes(&bytes).unwrap();
        assert!(document.value().pointer("/codex/version").is_none());
        assert_eq!(
            document
                .resolved_value()
                .pointer("/codex/version")
                .and_then(serde_json::Value::as_str),
            Some("latest")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/lifecycle/workspace")
                .and_then(serde_json::Value::as_str),
            Some("durable")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/engines/private/access")
                .and_then(serde_json::Value::as_str),
            Some("deny")
        );
        assert_eq!(document.runtime_security().linux_capabilities.drop, ["ALL"]);
    }

    #[test]
    fn effective_engine_and_runtime_views_apply_hierarchical_suppression() {
        let source = MINIMAL.replace("\r\n", "\n").replace(
            "engines:\n    enabled: true",
            "engines:\n    enabled: false",
        );
        let document = ConfigurationDocument::from_yaml_bytes(source.as_bytes()).unwrap();
        assert_eq!(document.host_engine_access(), "deny");
        assert_eq!(document.private_engine_access(), "deny");
        assert!(document.private_engine_resources().is_none());
        assert!(document.runtime_security().no_new_privileges);
    }

    #[test]
    fn effective_private_engine_resources_are_typed() {
        let schema: serde_json::Value = serde_json::from_str(super::super::PUBLIC_SCHEMA).unwrap();
        let value = schema["$defs"]["ConfigurationDocument"]["examples"][1].clone();
        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let resources = document.private_engine_resources().unwrap();
        assert_eq!(resources.cpu_milli, 2_000);
        assert_eq!(resources.memory_bytes, 2_147_483_648);
        assert_eq!(resources.process_limit, 512);
        assert_eq!(resources.storage_bytes, 21_474_836_480);
    }

    #[test]
    fn effective_runtime_security_preserves_the_closed_authored_shape() {
        let mut value = minimal_json();
        value["capabilities"]["privilege"] = json!({
            "enabled": true,
            "mode": "direct-root",
            "runtime": {
                "privileged": false,
                "noNewPrivileges": true,
                "linuxCapabilities": {"add": ["NET_ADMIN"], "drop": ["ALL"]},
                "seccomp": {"mode": "runtime-default"},
                "userNamespace": "host",
                "hostNamespaces": ["pid"],
                "debugging": {"sysPtrace": true}
            }
        });
        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let runtime = document.runtime_security();
        assert_eq!(runtime.linux_capabilities.add, ["NET_ADMIN"]);
        assert_eq!(
            runtime.user_namespace,
            super::RuntimeUserNamespaceConfiguration::Host
        );
        assert_eq!(runtime.host_namespaces, [super::RuntimeHostNamespace::Pid]);
        assert!(runtime.debugging.sys_ptrace);
    }

    #[test]
    fn codex_configuration_and_live_read_write_inputs_survive_validation() {
        let mut value = minimal_json();
        value["codex"]["configuration"] = json!({
            "approval_policy": "never",
            "sandbox_mode": "danger-full-access",
            "model_reasoning_effort": "high"
        });
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "liveReadWrite": {
                "enabled": true,
                "items": [{
                    "id": "project-source",
                    "source": {"base": "project", "path": "src"},
                    "target": {"base": "workspace", "path": "src"},
                    "access": "read-write"
                }]
            }
        });

        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(
            document
                .codex_configuration()
                .and_then(|configuration| configuration["approval_policy"].as_str()),
            Some("never")
        );
        assert_eq!(
            document
                .resolved_value()
                .pointer("/capabilities/hostInputs/liveReadWrite/items/0/required")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
    }

    #[test]
    fn kubeconfig_configuration_accepts_the_narrow_shape_and_rejects_unsafe_values() {
        let mut value = minimal_json();
        value["kubeconfig"] = json!({
            "context": "local-development",
            "seed": {"enabled": true, "mode": "dir"},
            "rewriteLoopback": {
                "enabled": true,
                "host": "host.docker.internal",
                "tlsServerName": "127.0.0.1"
            }
        });
        ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();

        value["kubeconfig"]["rewriteLoopback"]["host"] = json!("host.docker.internal/unsafe");
        let error = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .expect_err("a rewrite host must be only a host literal or name");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);

        value["kubeconfig"]["rewriteLoopback"]["host"] = json!("host.docker.internal");
        value["kubeconfig"]["seed"]["mode"] = json!("tree");
        let error = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .expect_err("an unknown kubeconfig seed mode must fail");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn live_read_write_inputs_reject_weaker_access_labels() {
        let mut value = minimal_json();
        value["capabilities"]["hostInputs"] = json!({
            "enabled": true,
            "liveReadWrite": {
                "enabled": true,
                "items": [{
                    "id": "project-source",
                    "source": {"base": "project", "path": "src"},
                    "target": {"base": "workspace", "path": "src"},
                    "access": "read-only"
                }]
            }
        });

        let error = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .expect_err("a read-write declaration must not silently become read-only");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn cidr_host_bits_are_rejected_semantically() {
        let mut value = minimal_json();
        value["capabilities"]["network"] = json!({
            "enabled": true,
            "dns": {"enabled": false, "servers": []},
            "egress": {
                "enabled": true,
                "default": "deny",
                "routes": [{
                    "id": "bad-cidr",
                    "destination": {
                        "kind": "cidr",
                        "network": {"family": "ipv4", "address": "10.0.0.1", "prefixLength": 24}
                    },
                    "protocols": ["tcp"],
                    "ports": [443]
                }]
            },
            "ingress": {"enabled": false, "publications": []}
        });
        let error = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .expect_err("CIDR host bits must fail");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn overlapping_linux_capability_sets_are_rejected() {
        let mut value = minimal_json();
        value["capabilities"]["privilege"] = json!({
            "enabled": true,
            "mode": "direct-root",
            "runtime": {
                "privileged": false,
                "noNewPrivileges": true,
                "linuxCapabilities": {"add": ["NET_ADMIN"], "drop": ["NET_ADMIN"]},
                "seccomp": {"mode": "runtime-default"},
                "userNamespace": "runtime-default",
                "hostNamespaces": [],
                "debugging": {"sysPtrace": false}
            }
        });
        let error = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap())
            .expect_err("overlapping add/drop must fail");
        assert_eq!(error.code, ErrorCode::CapabilityConflict);
    }

    #[test]
    fn duplicate_mapping_is_rejected() {
        let duplicate = MINIMAL.replace("\r\n", "\n").replace(
            "project:\n  id: example-local",
            "project:\n  id: example-local\n  id: duplicate",
        );
        let error = ConfigurationDocument::from_yaml_bytes(duplicate.as_bytes())
            .expect_err("duplicate key must fail");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn unknown_field_is_rejected_even_in_disabled_tree() {
        let unknown = MINIMAL.replace("\r\n", "\n").replace(
            "engines:\n    enabled: true",
            "engines:\n    enabled: false\n    children: {}",
        );
        let error = ConfigurationDocument::from_yaml_bytes(unknown.as_bytes())
            .expect_err("closed object must reject unknown fields");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn deferred_worker_pools_are_not_a_configuration_interface() {
        let with_pool = MINIMAL.replace("  maximumRuns: 1", "  maximumRuns: 1\n  pools: []");
        let error = ConfigurationDocument::from_yaml_bytes(with_pool.as_bytes())
            .expect_err("deferred worker pools must remain absent from schema 1");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn unsupported_schema_version_is_rejected() {
        let unsupported = MINIMAL.replacen("schemaVersion: \"1\"", "schemaVersion: \"2\"", 1);
        let error = ConfigurationDocument::from_yaml_bytes(unsupported.as_bytes())
            .expect_err("unknown schema versions must not be migrated silently");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }

    #[test]
    fn byte_order_mark_is_rejected() {
        let with_bom = format!("\u{feff}{MINIMAL}");
        let error = ConfigurationDocument::from_yaml_bytes(with_bom.as_bytes())
            .expect_err("a byte-order mark must fail");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
    }
}
