use serde::{Deserialize, Serialize};

use crate::configuration::Digest;

use super::{EnvironmentError, schema};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum EnvironmentContract {
    ImageBuildPlan(ImageBuildPlan),
    BuildCachePlan(BuildCachePlan),
    HookGraph(HookGraph),
    CachePlan(CachePlan),
    ServiceGraph(ServiceGraph),
}

impl EnvironmentContract {
    pub fn from_json(value: serde_json::Value) -> Result<Self, EnvironmentError> {
        schema::validate_root(&value)?;
        serde_json::from_value(value).map_err(|_| {
            EnvironmentError::resource(
                "/environment",
                "environment value could not be decoded into the frozen interface",
            )
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Platform {
    #[serde(rename = "linux/amd64")]
    LinuxAmd64,
    #[serde(rename = "linux/arm64")]
    LinuxArm64,
}

impl Platform {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LinuxAmd64 => "linux/amd64",
            Self::LinuxArm64 => "linux/arm64",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceLimits {
    pub cpu_milli: u64,
    pub memory_bytes: u64,
    pub process_limit: u64,
    pub storage_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrivateBuildCacheReference {
    pub cache_id: String,
    pub scope: PrivateScope,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PrivateScope {
    #[serde(rename = "environment-private")]
    EnvironmentPrivate,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SharedBuildCacheImportReference {
    pub cache_id: String,
    pub scope: SharedScope,
    pub capability_grant: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SharedScope {
    #[serde(rename = "shared-capability")]
    SharedCapability,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BuildCacheImportReference {
    Private(PrivateBuildCacheReference),
    Shared(SharedBuildCacheImportReference),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum BuildCachePlan {
    Disabled,
    Enabled {
        imports: Vec<BuildCacheImportReference>,
        exports: Vec<PrivateBuildCacheReference>,
        #[serde(rename = "maximumBytes")]
        maximum_bytes: u64,
        #[serde(rename = "credentialFree")]
        credential_free: bool,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BuildChannelBinding {
    pub binding_id: String,
    pub handle_id: String,
    pub mount_id: String,
    pub step_ids: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ImageBuildPlan {
    pub(crate) build_id: String,
    pub(crate) context_ref: String,
    pub(crate) dockerfile: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) target: Option<String>,
    pub(crate) platforms: [Platform; 2],
    pub(crate) cache: BuildCachePlan,
    pub(crate) secret_bindings: Vec<BuildChannelBinding>,
    pub(crate) ssh_bindings: Vec<BuildChannelBinding>,
    pub(crate) resources: ResourceLimits,
}

impl ImageBuildPlan {
    pub fn validate(&self) -> Result<(), EnvironmentError> {
        schema::validate("ImageBuildPlan", self)
    }

    #[must_use]
    pub fn build_id(&self) -> &str {
        &self.build_id
    }

    #[must_use]
    pub fn dockerfile(&self) -> &str {
        &self.dockerfile
    }

    #[must_use]
    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    #[must_use]
    pub const fn cache(&self) -> &BuildCachePlan {
        &self.cache
    }

    #[must_use]
    pub fn secret_bindings(&self) -> &[BuildChannelBinding] {
        &self.secret_bindings
    }

    #[must_use]
    pub fn ssh_bindings(&self) -> &[BuildChannelBinding] {
        &self.ssh_bindings
    }

    #[must_use]
    pub const fn resources(&self) -> &ResourceLimits {
        &self.resources
    }

    pub fn canonical_digest(&self) -> Result<Digest, EnvironmentError> {
        let value = serde_json::to_value(self).map_err(|_| {
            EnvironmentError::build(
                "/environment/image",
                "image build plan could not be serialized",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            EnvironmentError::build(
                "/environment/image",
                "image build plan could not be canonicalized",
            )
        })
    }

    #[must_use]
    pub fn platforms(&self) -> [Platform; 2] {
        self.platforms
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentBinding {
    pub name: String,
    pub projection_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookPhase {
    PreCreate,
    PostCreate,
    Start,
    Ready,
    Stop,
    Reset,
}

impl HookPhase {
    pub(crate) const fn order(&self) -> u8 {
        match self {
            Self::PreCreate => 0,
            Self::PostCreate => 1,
            Self::Start => 2,
            Self::Ready => 3,
            Self::Stop => 4,
            Self::Reset => 5,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum HookRetryPolicy {
    Never,
    BoundedIdempotent {
        #[serde(rename = "maximumAttempts")]
        maximum_attempts: u64,
        #[serde(rename = "backoffSeconds")]
        backoff_seconds: u64,
    },
    ExplicitOnly,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum HookLoggingPolicy {
    BoundedRedacted {
        #[serde(rename = "maximumBytes")]
        maximum_bytes: u64,
    },
    Discard,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CancellationSignal {
    #[serde(rename = "TERM")]
    Term,
    #[serde(rename = "INT")]
    Int,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookCancellationPolicy {
    pub signal: CancellationSignal,
    pub grace_seconds: u64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookFailureDisposition {
    Stop,
    Warn,
    Continue,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hook {
    pub hook_id: String,
    pub phase: HookPhase,
    pub argv: Vec<String>,
    pub working_directory: String,
    pub environment: Vec<EnvironmentBinding>,
    pub timeout_seconds: u64,
    pub failure: HookFailureDisposition,
    pub retry: HookRetryPolicy,
    pub logging: HookLoggingPolicy,
    pub cancellation: HookCancellationPolicy,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookEdge {
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HookGraph {
    pub hooks: Vec<Hook>,
    pub edges: Vec<HookEdge>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CacheScope {
    EnvironmentPrivate,
    SharedCapability,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CacheRetention {
    Replaceable,
    Ephemeral,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CachePlan {
    pub cache_id: String,
    pub target_path: String,
    pub scope: CacheScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_grant: Option<String>,
    pub retention: CacheRetention,
    pub credential_free: bool,
    pub maximum_bytes: u64,
    pub ownership_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthTiming {
    pub initial_delay_seconds: u64,
    pub interval_seconds: u64,
    pub timeout_seconds: u64,
    pub success_threshold: u64,
    pub failure_threshold: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ServiceHealth {
    Process {
        #[serde(flatten)]
        timing: HealthTiming,
    },
    Command {
        argv: Vec<String>,
        #[serde(flatten)]
        timing: HealthTiming,
    },
    Tcp {
        port: u16,
        #[serde(flatten)]
        timing: HealthTiming,
    },
    Http {
        port: u16,
        path: String,
        #[serde(rename = "expectedStatuses")]
        expected_statuses: Vec<u16>,
        #[serde(flatten)]
        timing: HealthTiming,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceRetryPolicy {
    pub maximum_attempts: u64,
    pub backoff_seconds: u64,
    pub idempotent: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceStateDisposition {
    Ephemeral,
    Replaceable,
    Durable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceRetention {
    pub scope: ServiceStateScope,
    pub scope_id: String,
    pub disposition: ServiceStateDisposition,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ServiceStateScope {
    #[serde(rename = "service-state")]
    ServiceState,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Service {
    pub service_id: String,
    pub image: String,
    pub argv: Vec<String>,
    pub environment: Vec<EnvironmentBinding>,
    pub dependencies: Vec<String>,
    pub required: bool,
    pub health: ServiceHealth,
    pub network_scope: CacheScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capability_grant: Option<String>,
    pub startup_timeout_seconds: u64,
    pub shutdown_timeout_seconds: u64,
    pub retry: ServiceRetryPolicy,
    pub resources: ResourceLimits,
    pub retention: ServiceRetention,
    pub ownership_id: String,
    pub origin_id: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub volume_refs: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub secret_handles: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceGraph {
    pub services: Vec<Service>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolKind {
    Runtime,
    Compiler,
    Debugger,
    Profiler,
    Browser,
    Infrastructure,
    Other,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ToolRequirement {
    pub tool_id: String,
    pub kind: ToolKind,
    pub version: String,
    pub check_argv: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ElevationMode {
    None,
    DirectRoot,
    Passwordless,
}
