use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    ConfigurationError, Digest, KubernetesBackendConfiguration, canonical_json_bytes, project,
    schema, semantics, strict_yaml,
};
use crate::{configuration::error::ErrorCode, environment::ResourceLimits};

const MAX_CONFIGURATION_BYTES: usize = 4 * 1024 * 1024;

/// A complete schema- and semantics-validated Spacesuit configuration.
///
/// The inner representation is intentionally private: consumers cannot create
/// this type without passing the frozen public contract.
#[derive(Clone)]
pub struct ConfigurationDocument {
    authored_value: Value,
    value: Value,
    resolved_value: Value,
    radio_slack_credentials: Option<RadioSlackCredentialConfiguration>,
    configured_secrets: BTreeMap<String, ConfiguredSecretValue>,
    source_bytes_digest: Digest,
    configuration_digest: Digest,
}

/// Ephemeral project-configuration overrides for one invocation.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProjectConfigurationOverrides {
    pub overlay_path: Option<PathBuf>,
    pub assignments: Vec<String>,
    pub repository: Option<String>,
    pub repository_ref: Option<String>,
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
    pub owner_user_id: Option<String>,
    pub channel_name: Option<String>,
}

/// Status fields selected for a Spacesuit-owned client surface.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatuslineConfiguration {
    pub enabled: bool,
    pub items: Option<Vec<String>>,
}

/// Physical storage for one complete environment directory.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StorageMode {
    Container,
    Volume,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StorageConfiguration {
    pub workspace: StorageMode,
    pub codex_home: StorageMode,
}

fn parse_statusline(value: &Value) -> Option<StatuslineConfiguration> {
    let object = value.as_object()?;
    let enabled = object.get("enabled").and_then(Value::as_bool)?;
    let items = match object.get("items") {
        None => None,
        Some(Value::Array(items)) => Some(
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?,
        ),
        Some(_) => return None,
    };
    Some(StatuslineConfiguration { enabled, items })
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

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuVendorConfiguration {
    Nvidia,
    Amd,
    Intel,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum GpuSelectionConfiguration {
    All,
    Specific { device_ids: BTreeSet<String> },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuFunctionConfiguration {
    Compute,
    Utility,
    Graphics,
    Video,
    Display,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GpuGrantConfiguration {
    pub id: String,
    pub vendor: GpuVendorConfiguration,
    pub selection: GpuSelectionConfiguration,
    pub functions: BTreeSet<GpuFunctionConfiguration>,
}

impl ConfigurationDocument {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ConfigurationError> {
        Self::from_path_with_overrides(path, &ProjectConfigurationOverrides::default())
    }

    pub fn from_path_with_overrides(
        path: impl AsRef<Path>,
        overrides: &ProjectConfigurationOverrides,
    ) -> Result<Self, ConfigurationError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|_| {
            ConfigurationError::new(
                ErrorCode::DiscoveryUnavailable,
                "/configurationSource",
                "configuration could not be read",
                true,
            )
        })?;
        let mut value = parse_yaml_value(&bytes)?;
        if overrides != &ProjectConfigurationOverrides::default() {
            if value.get("schema_version").is_none() {
                return Err(ConfigurationError::schema(
                    "/",
                    "invocation overrides require a project configuration document",
                ));
            }
            if let Some(overlay_path) = &overrides.overlay_path {
                let overlay_bytes = fs::read(overlay_path).map_err(|_| {
                    ConfigurationError::new(
                        ErrorCode::DiscoveryUnavailable,
                        "/configurationOverlay",
                        "configuration overlay could not be read",
                        true,
                    )
                })?;
                let overlay = parse_yaml_value(&overlay_bytes)?;
                if !overlay.is_object() {
                    return Err(ConfigurationError::schema(
                        "/configurationOverlay",
                        "configuration overlay must be an object",
                    ));
                }
                merge_value(&mut value, overlay);
            }
            for assignment in &overrides.assignments {
                apply_assignment(&mut value, assignment)?;
            }
            apply_direct_overrides(
                &mut value,
                overrides.repository.as_deref(),
                overrides.repository_ref.as_deref(),
            )?;
        }
        let source_digest = Digest::of_bytes(&canonical_json_bytes(&value)?);
        let project_root = project_root_from_configuration_path(path);
        Self::from_value(value, source_digest, Some(&project_root))
    }

    pub fn from_yaml_bytes(bytes: &[u8]) -> Result<Self, ConfigurationError> {
        let value = parse_yaml_value(bytes)?;
        Self::from_value(value, Digest::of_bytes(bytes), None)
    }

    fn from_value(
        value: Value,
        source_bytes_digest: Digest,
        project_root: Option<&Path>,
    ) -> Result<Self, ConfigurationError> {
        // Keep project YAML compact, then expand it once into the existing
        // typed compiler contract. Runtime-plan machinery is not user config.
        let mut configured_secrets = collect_configuration_secrets(&value)?;
        let (mut authored_value, mut value, radio_slack_credentials) =
            if value.get("schema_version").is_some() {
                schema::validate_configuration(&value)?;
                let credentials = parse_radio_slack_credentials(&value)?;
                let mut expanded = project::expand_project_configuration(&value)?;
                apply_dotenv_inputs(&value, project_root, &mut expanded, &mut configured_secrets)?;
                (value, expanded, credentials)
            } else {
                #[cfg(not(test))]
                return Err(ConfigurationError::schema(
                    "/schema_version",
                    "configuration must use the public project document contract",
                ));

                // Core unit tests still exercise the expanded compiler contract
                // directly. That internal fixture shape is not accepted by a
                // production build.
                #[cfg(test)]
                {
                    schema::validate_internal_configuration(&value)?;
                    let credentials = parse_radio_slack_credentials(&value)?;
                    (value.clone(), value, credentials)
                }
            };

        redact_configured_secrets(&mut authored_value);
        redact_configured_secrets(&mut value);
        normalize_declaration_order(&mut authored_value);
        normalize_declaration_order(&mut value);
        schema::validate_internal_configuration(&value)?;
        semantics::validate_configuration(&value)?;
        if let Some(value) = value.pointer("/capabilities/radio/collaboration") {
            let collaboration: spacesuit_collaboration_protocol::Configuration =
                serde_json::from_value(value.clone()).map_err(|_| {
                    ConfigurationError::schema(
                        "/radio/collaboration",
                        "collaboration configuration is invalid",
                    )
                })?;
            collaboration.validate().map_err(|_| {
                ConfigurationError::schema(
                    "/radio/collaboration",
                    "collaboration configuration exceeds its bound",
                )
            })?;
        }

        let configuration_digest = Digest::of_bytes(&canonical_json_bytes(&authored_value)?);
        let mut resolved_value = value.clone();
        apply_safe_defaults(&mut resolved_value);
        schema::validate_internal_configuration(&resolved_value)?;
        Ok(Self {
            authored_value,
            value,
            resolved_value,
            radio_slack_credentials,
            configured_secrets,
            source_bytes_digest,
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
        self.authored_value
            .get("schema_version")
            .or_else(|| self.authored_value.get("schemaVersion"))
            .and_then(Value::as_str)
            .expect("validated configuration has a schema version")
    }

    #[must_use]
    pub fn project_id(&self) -> &str {
        self.authored_value["project"]
            .get("name")
            .or_else(|| self.authored_value["project"].get("id"))
            .and_then(Value::as_str)
            .expect("validated configuration has a project name")
    }

    /// Installation name selected by the project, before private binding.
    #[must_use]
    pub fn runtime_name(&self) -> &str {
        self.authored_value
            .get("runtime")
            .and_then(Value::as_str)
            .unwrap_or("docker")
    }

    /// Launch refreshes the saved remote definition unless explicitly disabled.
    #[must_use]
    pub fn project_registration_auto_update(&self) -> bool {
        self.authored_value
            .pointer("/project/registration/autoUpdate")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// Exact upstream `config.toml`-shaped settings selected for Codex.
    #[must_use]
    pub fn codex_configuration(&self) -> Option<&serde_json::Map<String, Value>> {
        self.resolved_value
            .pointer("/codex/configuration")
            .and_then(Value::as_object)
    }

    /// A saved expansion can predate the default. Absence must remain distinct
    /// from an explicit choice when comparing it with current inputs.
    pub(crate) fn github_connector_enabled(&self) -> Option<bool> {
        self.codex_configuration()?
            .get("apps")?
            .get(project::GITHUB_APP_ID)?
            .get("enabled")?
            .as_bool()
    }

    /// Public project files expand both defaults explicitly. An older internal
    /// plan without these fields retains its original volume storage.
    #[must_use]
    pub fn storage(&self) -> StorageConfiguration {
        let mode = |path| match self.resolved_value.pointer(path).and_then(Value::as_str) {
            Some("container") => StorageMode::Container,
            _ => StorageMode::Volume,
        };
        StorageConfiguration {
            workspace: mode("/lifecycle/workspaceStorage"),
            codex_home: mode("/lifecycle/codexHomeStorage"),
        }
    }

    /// Whether the Controller may prepare and activate verified Codex updates.
    #[must_use]
    pub fn codex_auto_update_enabled(&self) -> bool {
        self.resolved_value
            .pointer("/codex/autoUpdate")
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    #[must_use]
    pub fn codex_update_interval_hours(&self) -> u64 {
        self.resolved_value
            .pointer("/codex/updateIntervalHours")
            .and_then(Value::as_u64)
            .unwrap_or(24)
    }

    /// Required duration of continuously observed idle activity before a swap.
    #[must_use]
    pub fn codex_update_idle_seconds(&self) -> u64 {
        self.resolved_value
            .pointer("/codex/updateIdleSeconds")
            .and_then(Value::as_u64)
            .unwrap_or(60)
    }

    /// Explicitly wait for an independently requested lifecycle start.
    #[must_use]
    pub fn codex_update_on_start(&self) -> bool {
        self.resolved_value
            .pointer("/codex/updateActivation")
            .and_then(Value::as_str)
            == Some("on-start")
    }

    /// Optional Spacesuit-owned Git identity for managed Codex commit attribution.
    /// This value is deliberately separate from upstream `config.toml`.
    #[must_use]
    pub fn codex_commit_attribution(&self) -> Option<&str> {
        self.resolved_value
            .pointer("/codex/commitAttribution")
            .and_then(Value::as_str)
    }

    /// Whether the owner permits a missing project image to be built from the
    /// Compose service. This public launch preference is intentionally not
    /// projected into the backend-neutral environment plan.
    #[must_use]
    pub fn compose_build_enabled(&self) -> bool {
        self.authored_value
            .pointer("/container/compose_build")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// Status presentation selected for Spacesuit-owned native CLI and Radio clients.
    #[must_use]
    pub fn codex_statusline(&self) -> Option<StatuslineConfiguration> {
        parse_statusline(self.resolved_value.pointer("/codex/statusline")?)
    }

    /// Slack-specific status presentation override, when configured.
    #[must_use]
    pub fn radio_slack_statusline(&self) -> Option<StatuslineConfiguration> {
        parse_statusline(
            self.resolved_value
                .pointer("/capabilities/radio/slack/statusline")?,
        )
    }

    /// Ordered project-relative context sources retained for later collision-safe projection.
    #[must_use]
    pub fn spacesuit_context_sources(&self) -> &[Value] {
        self.resolved_value
            .pointer("/spacesuitContext/injection/sources")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Whether the sole authored Radio capability is explicitly enabled.
    #[must_use]
    pub fn radio_enabled(&self) -> bool {
        self.resolved_value["capabilities"]["enabled"].as_bool() == Some(true)
            && self.resolved_value["capabilities"]["radio"]["enabled"].as_bool() == Some(true)
    }

    /// Effective project opt-in. Parent disablement always suppresses it.
    #[must_use]
    pub fn collaboration(&self) -> spacesuit_collaboration_protocol::Configuration {
        if !self.radio_enabled() {
            return spacesuit_collaboration_protocol::Configuration::default();
        }
        self.resolved_value
            .pointer("/capabilities/radio/collaboration")
            .map(|value| {
                serde_json::from_value(value.clone())
                    .expect("validated collaboration configuration")
            })
            .unwrap_or_default()
    }

    /// Configured Slack token sources, retained only in the private parsed document.
    #[must_use]
    pub fn radio_slack_credentials(&self) -> Option<&RadioSlackCredentialConfiguration> {
        self.radio_slack_credentials.as_ref()
    }

    /// Resolve one literal kept only in the trusted parsed configuration.
    #[must_use]
    pub fn configured_secret(&self, entry_id: &str) -> Option<&ConfiguredSecretValue> {
        self.configured_secrets.get(entry_id)
    }

    /// Whether the owner explicitly enabled verified network control.
    #[must_use]
    pub fn network_control_enabled(&self) -> bool {
        if self.resolved_value["capabilities"]["enabled"].as_bool() != Some(true)
            || self.resolved_value["capabilities"]["network"]["enabled"].as_bool() != Some(true)
        {
            return false;
        }
        match self.resolved_value["capabilities"]["network"]["mode"].as_str() {
            Some("default-allow") => false,
            Some("default-deny") | None => true,
            Some(_) => false,
        }
    }

    /// Whether the primary workspace must be acquired from a remote repository.
    #[must_use]
    pub fn workspace_is_remote(&self) -> bool {
        self.resolved_value["workspace"]["mode"].as_str() == Some("remote")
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

    /// Whether enabled live input declarations need the selected access mode.
    pub fn live_inputs_requested(&self, writable: bool) -> bool {
        let mode = if writable {
            "liveReadWrite"
        } else {
            "liveReadOnly"
        };
        let value = &self.resolved_value["capabilities"]["hostInputs"][mode];
        self.capability_tree_enabled("hostInputs")
            && value["enabled"].as_bool() == Some(true)
            && value["items"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
    }

    /// Effective GPU grants after hierarchical suppression.
    #[must_use]
    pub fn gpu_grants(&self) -> Vec<GpuGrantConfiguration> {
        if !self.gpus_requested() {
            return Vec::new();
        }
        serde_json::from_value(
            self.resolved_value
                .pointer("/capabilities/devices/gpus/grants")
                .cloned()
                .expect("enabled validated GPU configuration has grants"),
        )
        .expect("schema validation guarantees the GPU grant shape")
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
        canonical_json_bytes(&self.authored_value)
    }

    /// Private registration transports the already expanded document so dotenv
    /// and other host inputs are not read again on the runtime host. Credential
    /// values and Hub credentials travel through their own selected consumers.
    pub fn serialize_prepared<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        (&self.authored_value, &self.value).serialize(serializer)
    }

    pub fn deserialize_prepared<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Self, D::Error> {
        let (authored_value, value): (Value, Value) = Deserialize::deserialize(deserializer)?;
        let validate = || -> Result<Self, ConfigurationError> {
            schema::validate_configuration(&authored_value)?;
            schema::validate_internal_configuration(&value)?;
            semantics::validate_configuration(&value)?;
            if authored_value.pointer("/project/name") != value.pointer("/project/id")
                || authored_value
                    .get("runtime")
                    .and_then(Value::as_str)
                    .unwrap_or("docker")
                    != value
                        .get("runtime")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
            {
                return Err(ConfigurationError::schema(
                    "/project",
                    "prepared project or runtime identity differs",
                ));
            }
            let configuration_digest = Digest::of_bytes(&canonical_json_bytes(&authored_value)?);
            let mut resolved_value = value.clone();
            apply_safe_defaults(&mut resolved_value);
            schema::validate_internal_configuration(&resolved_value)?;
            Ok(Self {
                authored_value,
                value,
                resolved_value,
                radio_slack_credentials: None,
                configured_secrets: BTreeMap::new(),
                source_bytes_digest: configuration_digest.clone(),
                configuration_digest,
            })
        };
        validate().map_err(|_| serde::de::Error::custom("prepared configuration is invalid"))
    }

    pub(crate) fn value(&self) -> &Value {
        &self.value
    }

    /// Host bound to an SSH context expanded from public authentication settings.
    /// Generic contexts do not acquire an implicit host or ambient SSH authority.
    pub(crate) fn ssh_authentication_host(&self, projection_id: &str) -> Option<&str> {
        self.authored_value
            .pointer("/authentication/hosts")?
            .as_object()?
            .iter()
            .find(|(host, settings)| {
                settings.get("private_key_file").is_some()
                    && settings.get("known_hosts_file").is_some()
                    && projection_id == format!("workspace-{}", super::project::identifier(host))
            })
            .map(|(host, _)| host.as_str())
    }

    /// Bind a resolved installation without changing public configuration identity.
    /// The private prepared document retains this binding.
    pub fn with_kubernetes_backend(
        &self,
        backend: &KubernetesBackendConfiguration,
    ) -> Result<Self, ConfigurationError> {
        let mut bound = self.clone();
        let value = serde_json::to_value(backend).expect("typed backend binding serializes");
        bound.value["backend"] = value.clone();
        schema::validate_internal_configuration(&bound.value)?;
        bound.resolved_value["backend"] = value;
        Ok(bound)
    }

    pub(crate) fn resolved_value(&self) -> &Value {
        &self.resolved_value
    }
}

fn project_root_from_configuration_path(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    if parent.file_name().and_then(|name| name.to_str()) == Some(".devcontainer") {
        parent.parent().unwrap_or(parent).to_path_buf()
    } else {
        parent.to_path_buf()
    }
}

fn apply_dotenv_inputs(
    authored: &Value,
    project_root: Option<&Path>,
    expanded: &mut Value,
    configured_secrets: &mut BTreeMap<String, ConfiguredSecretValue>,
) -> Result<(), ConfigurationError> {
    let Some(includes) = authored
        .pointer("/environment/include")
        .and_then(Value::as_array)
    else {
        return Ok(());
    };
    if includes.is_empty() {
        return Ok(());
    }
    let project_root = project_root.ok_or_else(|| {
        ConfigurationError::schema(
            "/environment/include",
            "dotenv includes require a project configuration file path",
        )
    })?;
    let mut values = BTreeMap::<String, String>::new();
    for (index, include) in includes.iter().enumerate() {
        let include = include.as_str().ok_or_else(|| {
            ConfigurationError::schema(
                format!("/environment/include/{index}"),
                "dotenv include path must be text",
            )
        })?;
        let path = resolve_project_host_path(project_root, include)?;
        let bytes = fs::read(&path).map_err(|_| {
            ConfigurationError::new(
                ErrorCode::DiscoveryUnavailable,
                format!("/environment/include/{index}"),
                "dotenv include could not be read",
                true,
            )
        })?;
        if bytes.len() > 1024 * 1024 {
            return Err(ConfigurationError::schema(
                format!("/environment/include/{index}"),
                "dotenv include exceeds one MiB",
            ));
        }
        let text = std::str::from_utf8(&bytes).map_err(|_| {
            ConfigurationError::schema(
                format!("/environment/include/{index}"),
                "dotenv include must be UTF-8",
            )
        })?;
        for (name, value) in parse_dotenv(text, index)? {
            values.insert(name, value);
        }
    }

    let explicit = explicit_environment_names(authored);
    values.retain(|name, _| !explicit.contains_key(&name.to_ascii_uppercase()));
    suppress_inherited_environment(expanded, values.keys());
    for (name, value) in values {
        let entry_id = Digest::of_bytes(value.as_bytes()).as_str().to_owned();
        configured_secrets
            .entry(entry_id.clone())
            .or_insert_with(|| ConfiguredSecretValue::Literal(value));
        let id = format!(
            "dotenv-{}-{}",
            configuration_identifier(&name),
            &entry_id[7..15]
        );
        push_internal_secret(
            expanded,
            json!({
                "id": id,
                "source": {"kind": "configured-manager", "managerId": "spacesuit-configuration", "entryId": entry_id},
                "target": {"channel": "runtime-secret-environment", "name": name},
                "lifetime": "environment",
                "refresh": "recreate"
            }),
        );
    }
    Ok(())
}

fn resolve_project_host_path(
    project_root: &Path,
    configured: &str,
) -> Result<PathBuf, ConfigurationError> {
    if let Some(relative) = configured
        .strip_prefix("~/")
        .or_else(|| configured.strip_prefix("~\\"))
    {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .ok_or_else(|| {
                ConfigurationError::new(
                    ErrorCode::DiscoveryUnavailable,
                    "/environment/include",
                    "host home directory is unavailable",
                    true,
                )
            })?;
        return Ok(home.join(relative));
    }
    let path = PathBuf::from(configured);
    Ok(if path.is_absolute() {
        path
    } else {
        project_root.join(path)
    })
}

fn parse_dotenv(
    text: &str,
    include_index: usize,
) -> Result<Vec<(String, String)>, ConfigurationError> {
    let mut result = Vec::new();
    for (line_index, raw) in text.lines().enumerate() {
        let mut line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export ") {
            line = rest.trim_start();
        }
        let (name, raw_value) = line.split_once('=').ok_or_else(|| {
            ConfigurationError::schema(
                format!(
                    "/environment/include/{include_index}/line/{}",
                    line_index + 1
                ),
                "dotenv entry must be NAME=VALUE",
            )
        })?;
        let name = name.trim();
        if !valid_environment_name(name) {
            return Err(ConfigurationError::schema(
                format!(
                    "/environment/include/{include_index}/line/{}",
                    line_index + 1
                ),
                "dotenv name is invalid",
            ));
        }
        let value = parse_dotenv_value(raw_value.trim()).ok_or_else(|| {
            ConfigurationError::schema(
                format!(
                    "/environment/include/{include_index}/line/{}",
                    line_index + 1
                ),
                "dotenv value has invalid quoting",
            )
        })?;
        if value.len() > 64 * 1024 || value.contains('\0') {
            return Err(ConfigurationError::schema(
                format!(
                    "/environment/include/{include_index}/line/{}",
                    line_index + 1
                ),
                "dotenv value exceeds its bounded contract",
            ));
        }
        result.push((name.to_owned(), value));
    }
    Ok(result)
}

fn parse_dotenv_value(value: &str) -> Option<String> {
    if let Some(value) = value.strip_prefix('\'') {
        return value.strip_suffix('\'').map(str::to_owned);
    }
    if let Some(value) = value.strip_prefix('"') {
        let value = value.strip_suffix('"')?;
        let mut result = String::new();
        let mut escaped = false;
        for character in value.chars() {
            if escaped {
                result.push(match character {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                });
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else {
                result.push(character);
            }
        }
        return (!escaped).then_some(result);
    }
    let value = value
        .find(" #")
        .map_or(value, |index| &value[..index])
        .trim_end();
    Some(value.to_owned())
}

fn explicit_environment_names(value: &Value) -> BTreeMap<String, ()> {
    let mut names = BTreeMap::new();
    for pointer in ["/environment/values", "/environment/json"] {
        if let Some(values) = value.pointer(pointer).and_then(Value::as_object) {
            names.extend(values.keys().map(|name| (name.to_ascii_uppercase(), ())));
        }
    }
    for item in value
        .pointer("/environment/contents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(name) = item.get("variable").and_then(Value::as_str) {
            names.insert(name.to_ascii_uppercase(), ());
        }
    }
    names
}

fn suppress_inherited_environment<'a>(
    expanded: &mut Value,
    names: impl Iterator<Item = &'a String>,
) {
    let names = names
        .map(|name| name.to_ascii_uppercase())
        .collect::<BTreeSet<_>>();
    let Some(items) = expanded
        .pointer_mut("/capabilities/hostInputs/contexts/items")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    if let Some(context) = items
        .iter_mut()
        .find(|item| item.get("id").and_then(Value::as_str) == Some("inherited-environment"))
        && let Some(variables) = context.get_mut("variables").and_then(Value::as_array_mut)
    {
        variables.retain(|variable| {
            variable
                .get("target")
                .and_then(Value::as_str)
                .is_none_or(|name| !names.contains(&name.to_ascii_uppercase()))
        });
    }
    items.retain(|item| {
        item.get("id").and_then(Value::as_str) != Some("inherited-environment")
            || item
                .get("variables")
                .and_then(Value::as_array)
                .is_some_and(|variables| !variables.is_empty())
    });
}

fn push_internal_secret(expanded: &mut Value, secret: Value) {
    let credentials = &mut expanded["capabilities"]["credentials"];
    if credentials.is_null() {
        *credentials = json!({"enabled": true});
    }
    let secrets = &mut credentials["secrets"];
    if secrets.is_null() {
        *secrets = json!({"enabled": true, "items": []});
    }
    secrets["items"]
        .as_array_mut()
        .expect("the private credential tree has a typed items array")
        .push(secret);
}

fn configuration_identifier(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn parse_yaml_value(bytes: &[u8]) -> Result<Value, ConfigurationError> {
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
    strict_yaml::parse(source).map_err(|error| {
        let path = error.location().map_or_else(
            || "/".to_owned(),
            |location| format!("line {}, column {}", location.line(), location.column()),
        );
        ConfigurationError::schema(path, "configuration is not valid YAML")
    })
}

fn merge_value(base: &mut Value, overlay: Value) {
    match (base, overlay) {
        (Value::Object(base), Value::Object(overlay)) => {
            for (name, value) in overlay {
                if value.is_null() {
                    base.remove(&name);
                } else if let Some(current) = base.get_mut(&name) {
                    merge_value(current, value);
                } else {
                    base.insert(name, value);
                }
            }
        }
        (base, overlay) => *base = overlay,
    }
}

fn apply_assignment(value: &mut Value, assignment: &str) -> Result<(), ConfigurationError> {
    let (path, configured) = assignment.split_once('=').ok_or_else(|| {
        ConfigurationError::schema(
            "/configurationOverride",
            "override assignment must be PATH=VALUE",
        )
    })?;
    let segments = path.split('.').collect::<Vec<_>>();
    if segments.is_empty()
        || segments.iter().any(|segment| {
            segment.is_empty()
                || !segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
    {
        return Err(ConfigurationError::schema(
            "/configurationOverride",
            "override path must contain dot-separated field names",
        ));
    }
    let configured = if configured.is_empty() {
        Value::String(String::new())
    } else {
        strict_yaml::parse(configured).map_err(|_| {
            ConfigurationError::schema(
                "/configurationOverride",
                "override value is not valid YAML or JSON",
            )
        })?
    };
    set_field_path(value, &segments, configured)
}

fn set_field_path(
    value: &mut Value,
    segments: &[&str],
    configured: Value,
) -> Result<(), ConfigurationError> {
    let mut current = value.as_object_mut().ok_or_else(|| {
        ConfigurationError::schema(
            "/configurationOverride",
            "project configuration is not an object",
        )
    })?;
    for segment in &segments[..segments.len() - 1] {
        let child = current
            .entry((*segment).to_owned())
            .or_insert_with(|| json!({}));
        current = child.as_object_mut().ok_or_else(|| {
            ConfigurationError::schema(
                format!("/configurationOverride/{segment}"),
                "override path crosses a non-object setting",
            )
        })?;
    }
    let field = segments[segments.len() - 1];
    if configured.is_null() {
        current.remove(field);
    } else {
        current.insert(field.to_owned(), configured);
    }
    Ok(())
}

fn apply_direct_overrides(
    value: &mut Value,
    repository: Option<&str>,
    repository_ref: Option<&str>,
) -> Result<(), ConfigurationError> {
    if repository.is_none() && repository_ref.is_none() {
        return Ok(());
    }
    let root = value
        .as_object_mut()
        .ok_or_else(|| ConfigurationError::schema("/", "project configuration is not an object"))?;
    let workspace = root
        .entry("workspace")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| ConfigurationError::schema("/workspace", "workspace must be an object"))?;
    if let Some(repository) = repository {
        workspace.insert("mode".to_owned(), json!("remote"));
        let repository_settings = workspace
            .entry("repository")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or_else(|| {
                ConfigurationError::schema("/workspace/repository", "repository must be an object")
            })?;
        repository_settings.insert("url".to_owned(), json!(repository));
    }
    if let Some(repository_ref) = repository_ref {
        if workspace.get("mode").and_then(Value::as_str) != Some("remote") {
            return Err(ConfigurationError::schema(
                "/workspace/repository/ref",
                "--ref requires a remote workspace or --repo",
            ));
        }
        let repository_settings = workspace
            .get_mut("repository")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| {
                ConfigurationError::schema(
                    "/workspace/repository/ref",
                    "--ref requires a configured repository or --repo",
                )
            })?;
        repository_settings.insert("ref".to_owned(), json!(repository_ref));
    }
    Ok(())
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
    let (slack, app_field, bot_field, base_path) =
        if let Some(slack) = value.pointer("/radio/slack") {
            (slack, "app_token", "bot_token", "/radio/slack")
        } else if let Some(slack) = value.pointer("/capabilities/radio/slack") {
            (slack, "appToken", "botToken", "/capabilities/radio/slack")
        } else {
            return Ok(None);
        };
    let app_token = slack
        .get(app_field)
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ConfigurationError::schema(
                format!("{base_path}/{app_field}"),
                "Slack app token configuration is invalid",
            )
        })?;
    let bot_token = slack
        .get(bot_field)
        .and_then(Value::as_str)
        .ok_or_else(|| {
            ConfigurationError::schema(
                format!("{base_path}/{bot_field}"),
                "Slack bot token configuration is invalid",
            )
        })?;
    Ok(Some(RadioSlackCredentialConfiguration {
        app_token: parse_secret_value(app_token, "xapp-", &format!("{base_path}/{app_field}"))?,
        bot_token: parse_secret_value(bot_token, "xoxb-", &format!("{base_path}/{bot_field}"))?,
        channel_name: slack
            .get(if app_field == "app_token" {
                "channel_name"
            } else {
                "channelName"
            })
            .and_then(Value::as_str)
            .map(str::to_owned),
        owner_user_id: slack
            .get(if app_field == "app_token" {
                "owner_user_id"
            } else {
                "ownerUserId"
            })
            .map(|owner| {
                owner
                    .as_str()
                    .filter(|id| {
                        (1..=256).contains(&id.len())
                            && id.as_bytes()[0].is_ascii_alphanumeric()
                            && id
                                .bytes()
                                .all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(&byte))
                    })
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        ConfigurationError::schema(base_path, "Slack owner identity is invalid")
                    })
            })
            .transpose()?,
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

fn collect_configuration_secrets(
    value: &Value,
) -> Result<BTreeMap<String, ConfiguredSecretValue>, ConfigurationError> {
    let mut result = BTreeMap::new();
    let Some(hosts) = value
        .pointer("/authentication/hosts")
        .and_then(Value::as_object)
    else {
        return Ok(result);
    };
    for (host, settings) in hosts {
        for field in ["token", "github_token"] {
            let Some(secret) = settings.get(field).and_then(Value::as_str) else {
                continue;
            };
            if secret.starts_with("env://")
                || secret.starts_with("op://")
                || interpolation_name(secret).is_some()
            {
                continue;
            }
            if secret.is_empty() || secret.len() > 4096 || secret.contains('\0') {
                return Err(ConfigurationError::schema(
                    format!("/authentication/hosts/{host}/{field}"),
                    "literal token is outside the supported bounds",
                ));
            }
            result.insert(
                Digest::of_bytes(secret.as_bytes()).as_str().to_owned(),
                ConfiguredSecretValue::Literal(secret.to_owned()),
            );
        }
    }
    Ok(result)
}

fn interpolation_name(value: &str) -> Option<&str> {
    value
        .strip_prefix("${")
        .and_then(|value| value.strip_suffix('}'))
        .filter(|value| valid_environment_name(value))
}

fn redact_configured_secrets(value: &mut Value) {
    for path in [
        "/radio/slack/app_token",
        "/radio/slack/bot_token",
        "/capabilities/radio/slack/appToken",
        "/capabilities/radio/slack/botToken",
    ] {
        if let Some(token) = value.pointer_mut(path) {
            *token = Value::String("[redacted]".to_owned());
        }
    }
    if let Some(hosts) = value
        .pointer_mut("/authentication/hosts")
        .and_then(Value::as_object_mut)
    {
        for settings in hosts.values_mut().filter_map(Value::as_object_mut) {
            for field in ["token", "github_token"] {
                if let Some(secret) = settings.get_mut(field) {
                    *secret = Value::String("[redacted]".to_owned());
                }
            }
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
                    "includes"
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
        assert!(!document.workspace_is_remote());
    }

    #[test]
    fn radio_tokens_accept_literal_environment_and_one_password_sources_without_leaking() {
        let mut value = minimal_json();
        value["capabilities"]["radio"] = json!({
            "enabled": true,
            "slack": {
                "appToken": "env://SPACESUIT_SLACK_APP_TOKEN",
                "botToken": "op://Private/Spacesuit%20Slack/bot-token",
                "ownerUserId": "UOWNER"
            }
        });
        let document =
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&value).unwrap()).unwrap();
        let credentials = document.radio_slack_credentials().unwrap();
        assert_eq!(credentials.owner_user_id.as_deref(), Some("UOWNER"));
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
    fn declaration_sets_are_canonical_but_commands_preserve_order() {
        let mut value = json!({
            "functions": ["video", "compute"],
            "argv": ["second", "first"]
        });
        super::normalize_declaration_order(&mut value);
        assert_eq!(value["functions"], json!(["compute", "video"]));
        assert_eq!(value["argv"], json!(["second", "first"]));
    }

    fn minimal_json() -> serde_json::Value {
        let schema: serde_json::Value = serde_json::from_str(super::super::PLAN_SCHEMA).unwrap();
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
        let schema: serde_json::Value = serde_json::from_str(super::super::PLAN_SCHEMA).unwrap();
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

    /// TC-ACC-HOST-CONTROL-001: public defaults delete with the container;
    /// each complete directory can independently retain volume storage.
    #[test]
    fn project_storage_defaults_and_independent_scopes_are_closed() {
        use super::StorageMode::{Container, Volume};
        let mut value = json!({
            "schema_version": "1", "project": {"name": "storage-fixture"},
            "workspace": {"mode": "local-only"}
        });
        let parse = |value: &serde_json::Value| {
            ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(value).unwrap())
        };
        assert_eq!(
            parse(&value).unwrap().storage(),
            super::StorageConfiguration {
                workspace: Container,
                codex_home: Container,
            }
        );
        for (workspace, codex_home, expected_workspace, expected_codex) in [
            ("container", "container", Container, Container),
            ("volume", "container", Volume, Container),
            ("container", "volume", Container, Volume),
            ("volume", "volume", Volume, Volume),
        ] {
            value["storage"] = json!({"workspace": workspace, "codex_home": codex_home});
            assert_eq!(
                parse(&value).unwrap().storage(),
                super::StorageConfiguration {
                    workspace: expected_workspace,
                    codex_home: expected_codex,
                }
            );
        }
        value["storage"] = json!({"workspace": "unexpected"});
        assert!(parse(&value).is_err());
        value["storage"] = json!({"unrecognized_scope": "volume"});
        assert!(parse(&value).is_err());
        assert_eq!(
            parse(&minimal_json()).unwrap().storage(),
            super::StorageConfiguration {
                workspace: Volume,
                codex_home: Volume,
            }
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
    fn unsupported_schema_version_is_rejected() {
        let unsupported = MINIMAL.replacen("schemaVersion: \"1\"", "schemaVersion: \"2\"", 1);
        let error = ConfigurationDocument::from_yaml_bytes(unsupported.as_bytes())
            .expect_err("unknown schema versions must be rejected");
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
