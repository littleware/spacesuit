use std::{fmt, path::Path};

use serde::{Deserialize, Serialize};

use crate::{configuration::Digest, host_control::Id, network_control::CidrNetwork};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesTargetKind {
    ExternalK3d,
    Aks,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesToolKind {
    Kubectl,
    Helm,
    Kustomize,
    ExecAuthHelper,
    ProjectSelected,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesToolOperation {
    Api,
    Apply,
    Template,
    ExecAuth,
    Exec,
    PortForward,
    Logs,
    ProjectOperation,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct KubernetesVersion(String);

impl KubernetesVersion {
    pub fn new(value: impl Into<String>) -> Result<Self, KubernetesTargetError> {
        let value = value.into();
        if version_triplet(&value).is_none() {
            return Err(KubernetesTargetError::contract(
                "Kubernetes version must be one exact semantic version",
            ));
        }
        Ok(Self(value.strip_prefix('v').unwrap_or(&value).to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn triplet(&self) -> (u64, u64, u64) {
        version_triplet(&self.0).expect("KubernetesVersion validates at construction")
    }
}

impl<'de> Deserialize<'de> for KubernetesVersion {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

fn version_triplet(value: &str) -> Option<(u64, u64, u64)> {
    let value = value.strip_prefix('v').unwrap_or(value);
    let (without_build, build) = value
        .split_once('+')
        .map_or((value, None), |(core, suffix)| (core, Some(suffix)));
    if build.is_some_and(|suffix| !version_suffix_is_valid(suffix)) {
        return None;
    }
    let (core, prerelease) = without_build
        .split_once('-')
        .map_or((without_build, None), |(core, suffix)| (core, Some(suffix)));
    if prerelease.is_some_and(|suffix| !version_suffix_is_valid(suffix)) {
        return None;
    }
    let mut parts = core.split('.');
    let result = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(result)
}

fn version_suffix_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.split('.').all(|identifier| {
            !identifier.is_empty()
                && identifier
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesVersionRange {
    pub minimum: KubernetesVersion,
    pub maximum: KubernetesVersion,
}

impl KubernetesVersionRange {
    pub fn new(
        minimum: KubernetesVersion,
        maximum: KubernetesVersion,
    ) -> Result<Self, KubernetesTargetError> {
        if minimum.triplet() > maximum.triplet() {
            return Err(KubernetesTargetError::contract(
                "Kubernetes minimum version exceeds maximum version",
            ));
        }
        Ok(Self { minimum, maximum })
    }

    #[must_use]
    pub fn contains(&self, version: &KubernetesVersion) -> bool {
        let version = version.triplet();
        self.minimum.triplet() <= version && version <= self.maximum.triplet()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostPathBase {
    Project,
    HostHome,
    Absolute,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HostPathSelection {
    pub base: HostPathBase,
    pub path: String,
}

impl HostPathSelection {
    pub fn resolve(
        &self,
        project_root: &Path,
        host_home: &Path,
    ) -> Result<std::path::PathBuf, KubernetesTargetError> {
        let selected = match self.base {
            HostPathBase::Project => project_root.join(&self.path),
            HostPathBase::HostHome => host_home.join(&self.path),
            HostPathBase::Absolute => std::path::PathBuf::from(&self.path),
        };
        if !selected.is_absolute() {
            return Err(KubernetesTargetError::unresolved(
                "configured kubeconfig source does not resolve to an absolute host path",
            ));
        }
        Ok(selected)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CredentialProvider {
    HostSecretStore,
    CloudIdentity,
    CertificateStore,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OpaqueCredentialHandle {
    pub handle_id: Id,
    pub provider: CredentialProvider,
    pub identity_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum KubernetesCredentialMechanism {
    Token,
    ClientCertificate,
    Cloud,
    Exec { argv: Vec<String> },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesCredentialBinding {
    pub mechanism: KubernetesCredentialMechanism,
    pub handle: OpaqueCredentialHandle,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AksAuthenticationPath {
    AzureCli,
    Kubelogin,
    WorkloadIdentity,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AksRegistryPath {
    AzureCli,
    WorkloadIdentity,
    OpaqueRegistryCredential,
    NotRequested,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AksEndpointMode {
    Public,
    Private,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AksAccessPlan {
    pub authentication_path: AksAuthenticationPath,
    pub credential_handle: OpaqueCredentialHandle,
    pub registry_path: AksRegistryPath,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registry_credential_handle: Option<OpaqueCredentialHandle>,
    pub endpoint_mode: AksEndpointMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_endpoint_route_id: Option<Id>,
    pub token_refresh: AksAuthenticationPath,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesServerIdentity {
    pub endpoint: String,
    pub tls_server_name: String,
    pub ca_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesToolSelection {
    pub tool_id: Id,
    pub kind: KubernetesToolKind,
    pub expected_version: KubernetesVersion,
    pub check_argv: Vec<String>,
    pub operations: Vec<KubernetesToolOperation>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesTool {
    pub tool_id: Id,
    pub kind: KubernetesToolKind,
    pub path: String,
    pub version: KubernetesVersion,
    pub executable_digest: Digest,
    pub operations: Vec<KubernetesToolOperation>,
}

impl KubernetesTool {
    pub fn validate(&self) -> Result<(), KubernetesTargetError> {
        if !self.path.starts_with('/')
            || self.path.split('/').any(|component| component == "..")
            || self.operations.is_empty()
        {
            return Err(KubernetesTargetError::tool(
                "observed Kubernetes tool identity is incomplete",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesToolPlan {
    pub tools: Vec<KubernetesTool>,
    pub port_forward_publication: String,
    pub plan_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KubernetesBoundaryVerb {
    Get,
    List,
    Watch,
    Create,
    Update,
    Patch,
    Delete,
    Deletecollection,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryRule {
    pub api_group: String,
    pub resources: Vec<String>,
    pub verbs: Vec<KubernetesBoundaryVerb>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryQuota {
    pub pods: u64,
    pub requests_cpu_milli: u64,
    pub limits_cpu_milli: u64,
    pub requests_memory_bytes: u64,
    pub limits_memory_bytes: u64,
    pub persistent_volume_claims: u64,
    pub requests_storage_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryLimits {
    pub default_request_cpu_milli: u64,
    pub default_limit_cpu_milli: u64,
    pub maximum_cpu_milli: u64,
    pub default_request_memory_bytes: u64,
    pub default_limit_memory_bytes: u64,
    pub maximum_memory_bytes: u64,
    pub default_ephemeral_storage_bytes: u64,
    pub maximum_ephemeral_storage_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryNetwork {
    pub default: String,
    pub allow_same_namespace_ingress: bool,
    pub allow_same_namespace_egress: bool,
    pub allow_cluster_dns: bool,
    pub egress_cidrs: Vec<CidrNetwork>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesProbeImage {
    pub reference: String,
    pub digest: Digest,
}

impl KubernetesProbeImage {
    #[must_use]
    pub fn immutable_reference(&self) -> String {
        format!("{}@{}", self.reference, self.digest)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryPlan {
    pub probe_image: KubernetesProbeImage,
    pub service_account_token_ttl_seconds: u64,
    pub rules: Vec<KubernetesBoundaryRule>,
    pub quota: KubernetesBoundaryQuota,
    pub limits: KubernetesBoundaryLimits,
    pub network: KubernetesBoundaryNetwork,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesTargetDeclaration {
    pub target_id: Id,
    pub kind: KubernetesTargetKind,
    pub source: HostPathSelection,
    pub allowed_referenced_roots: Vec<HostPathSelection>,
    pub context: String,
    pub namespace: String,
    pub target_path: String,
    pub server: KubernetesServerIdentity,
    pub cluster_identity_digest: Digest,
    pub credential: KubernetesCredentialBinding,
    pub version: KubernetesVersionRange,
    pub tools: Vec<KubernetesToolSelection>,
    pub boundary: KubernetesBoundaryPlan,
    pub aks_access: Option<AksAccessPlan>,
    pub refresh: String,
    pub plan_fingerprint: Digest,
    pub target_claim_id_digest: Digest,
}

impl fmt::Debug for KubernetesTargetDeclaration {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("KubernetesTargetDeclaration")
            .field("target_id", &self.target_id)
            .field("kind", &self.kind)
            .field("source", &"[REDACTED]")
            .field("context", &self.context)
            .field("namespace", &self.namespace)
            .field("target_path", &self.target_path)
            .field("server", &self.server)
            .field("cluster_identity_digest", &self.cluster_identity_digest)
            .field("version", &self.version)
            .field("tools", &self.tools)
            .field("boundary", &self.boundary)
            .field("aks_access", &self.aks_access)
            .field("refresh", &self.refresh)
            .field("plan_fingerprint", &self.plan_fingerprint)
            .finish()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalKubernetesTarget {
    pub target_id: Id,
    pub kind: KubernetesTargetKind,
    pub server: KubernetesServerIdentity,
    pub cluster_identity_digest: Digest,
    pub namespace: String,
    pub context_digest: Digest,
    pub credential_handle: OpaqueCredentialHandle,
    pub version: KubernetesVersionRange,
    pub tool_plan: KubernetesToolPlan,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aks_access: Option<AksAccessPlan>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KubernetesBoundaryKind {
    Namespace,
    ServiceAccount,
    Role,
    RoleBinding,
    ResourceQuota,
    LimitRange,
    NetworkPolicy,
    ProbeWorkload,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryIntent {
    pub intent_id: Id,
    pub kind: KubernetesBoundaryKind,
    pub spec_digest: Digest,
    pub lifetime: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesResourceSelector {
    pub kind: KubernetesBoundaryKind,
    pub name_digest: Digest,
    pub uid_digest: Digest,
    pub owner_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesBoundaryResourceHandle {
    pub resource_id: Id,
    pub target_id: Id,
    pub namespace_digest: Digest,
    pub api_version: String,
    pub kind: KubernetesBoundaryKind,
    pub name_digest: Digest,
    pub uid_digest: Digest,
    pub owner_digest: Digest,
    pub plan_fingerprint: Digest,
    pub receipt_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeKind {
    Rbac,
    Network,
    Dns,
    RegistryRoute,
    Identity,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeExpectation {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeObservation {
    Allowed,
    Denied,
    Unverifiable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesTargetProbeResult {
    pub probe_id: Id,
    pub origin_digest: Digest,
    pub kind: ProbeKind,
    pub expected: ProbeExpectation,
    pub observed: ProbeObservation,
    pub observed_at: String,
    pub evidence_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesTargetInspectionFacts {
    pub inspection_id: Id,
    pub target_id: Id,
    pub plan_fingerprint: Digest,
    pub resources: Vec<KubernetesBoundaryResourceHandle>,
    pub unowned_object_digests: Vec<Digest>,
    pub probes: Vec<KubernetesTargetProbeResult>,
    pub observed_at: String,
    pub facts_digest: Digest,
    pub redacted: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KubernetesTargetErrorCode {
    K8sTargetUnresolved,
    K8sRbacInsufficient,
    K8sCniUnverified,
    K8sBoundaryUnsupported,
    K8sRealizationPartial,
    K8sOwnershipMismatch,
    K8sContractMismatch,
    K8sToolUnavailable,
    K8sAuthPathUnsupported,
}

impl KubernetesTargetErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::K8sTargetUnresolved => "K8S_TARGET_UNRESOLVED",
            Self::K8sRbacInsufficient => "K8S_RBAC_INSUFFICIENT",
            Self::K8sCniUnverified => "K8S_CNI_UNVERIFIED",
            Self::K8sBoundaryUnsupported => "K8S_BOUNDARY_UNSUPPORTED",
            Self::K8sRealizationPartial => "K8S_REALIZATION_PARTIAL",
            Self::K8sOwnershipMismatch => "K8S_OWNERSHIP_MISMATCH",
            Self::K8sContractMismatch => "K8S_CONTRACT_MISMATCH",
            Self::K8sToolUnavailable => "K8S_TOOL_UNAVAILABLE",
            Self::K8sAuthPathUnsupported => "K8S_AUTH_PATH_UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KubernetesTargetError {
    pub code: KubernetesTargetErrorCode,
    pub message: &'static str,
    pub retryable: bool,
    pub details_digest: Digest,
    pub redacted: bool,
}

impl KubernetesTargetError {
    fn new(code: KubernetesTargetErrorCode, message: &'static str, retryable: bool) -> Self {
        Self {
            code,
            message,
            retryable,
            details_digest: Digest::of_text(message),
            redacted: true,
        }
    }

    pub fn contract(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sContractMismatch,
            message,
            false,
        )
    }

    pub fn unresolved(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sTargetUnresolved,
            message,
            false,
        )
    }

    pub fn tool(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sToolUnavailable,
            message,
            false,
        )
    }

    pub fn auth(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sAuthPathUnsupported,
            message,
            false,
        )
    }

    pub fn ownership(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sOwnershipMismatch,
            message,
            false,
        )
    }

    pub fn rbac(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sRbacInsufficient,
            message,
            false,
        )
    }

    pub fn boundary(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sBoundaryUnsupported,
            message,
            false,
        )
    }

    pub fn partial(message: &'static str) -> Self {
        Self::new(
            KubernetesTargetErrorCode::K8sRealizationPartial,
            message,
            true,
        )
    }

    pub fn cni(message: &'static str) -> Self {
        Self::new(KubernetesTargetErrorCode::K8sCniUnverified, message, true)
    }
}

impl fmt::Display for KubernetesTargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for KubernetesTargetError {}

#[cfg(test)]
mod tests {
    use super::{KubernetesVersion, KubernetesVersionRange};

    #[test]
    fn distribution_metadata_is_preserved_and_compared_by_release_triplet() {
        let observed = KubernetesVersion::new("v1.31.5+k3s1").unwrap();
        let supported = KubernetesVersionRange::new(
            KubernetesVersion::new("1.30.0").unwrap(),
            KubernetesVersion::new("1.33.0").unwrap(),
        )
        .unwrap();
        assert_eq!(observed.as_str(), "1.31.5+k3s1");
        assert!(supported.contains(&observed));
    }

    #[test]
    fn malformed_distribution_metadata_is_rejected() {
        for value in ["1.31.5+", "1.31.5+bad value", "1.31.5-", "1.31"] {
            assert!(KubernetesVersion::new(value).is_err(), "{value}");
        }
    }
}
