//! Generated installation records; never project-authored API objects.
use crate::{KubernetesError, KubernetesReason};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::Digest,
    host_control::Id,
    network_control::{CidrNetwork, IpAddress},
    operations::TargetArchitecture,
    runtime_control::RuntimeControllerQuota,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::Path,
};

fn invalid(detail: &'static str) -> KubernetesError {
    KubernetesError::new(KubernetesReason::TargetMismatch, detail)
}

/// Kubernetes physical names are independent of the wider logical ID grammar.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct ObjectName(String);

impl ObjectName {
    pub fn new(value: impl Into<String>) -> Result<Self, KubernetesError> {
        let value = value.into();
        let valid = !value.is_empty()
            && value.len() <= 63
            && value
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            && value
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            && value
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_alphanumeric);
        if !valid {
            return Err(invalid("invalid Kubernetes object name"));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ObjectName {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct ObjectUid(String);

impl ObjectUid {
    pub fn new(value: impl Into<String>) -> Result<Self, KubernetesError> {
        let value = value.into();
        if value.len() != 36
            || !value.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
                }
            })
        {
            return Err(invalid("invalid Kubernetes object UID"));
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for ObjectUid {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NamespaceBinding {
    pub name: ObjectName,
    pub uid: ObjectUid,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ConnectionVersion {
    #[serde(rename = "spacesuit.runtime-connection/v1")]
    V1,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum KubernetesKind {
    #[serde(rename = "kubernetes")]
    Kubernetes,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeConnection {
    pub schema_version: ConnectionVersion,
    pub kind: KubernetesKind,
    pub runtime_id: Id,
    pub kubeconfig_file: String,
    pub context: String,
}

impl RuntimeConnection {
    pub fn new(
        runtime_id: Id,
        kubeconfig_file: &Path,
        context: String,
    ) -> Result<Self, KubernetesError> {
        let connection = Self {
            schema_version: ConnectionVersion::V1,
            kind: KubernetesKind::Kubernetes,
            runtime_id,
            kubeconfig_file: kubeconfig_file
                .to_str()
                .ok_or_else(|| invalid("kubeconfig path is not Unicode"))?
                .to_owned(),
            context,
        };
        connection.validate()?;
        Ok(connection)
    }

    pub fn validate(&self) -> Result<(), KubernetesError> {
        let path = self.kubeconfig_file.as_bytes();
        let absolute = path.first() == Some(&b'/')
            || (path.len() >= 3
                && path[0].is_ascii_alphabetic()
                && path[1] == b':'
                && matches!(path[2], b'/' | b'\\'));
        if !absolute
            || path.len() < if path.first() == Some(&b'/') { 2 } else { 4 }
            || self.kubeconfig_file.len() > 4096
            || self.kubeconfig_file.chars().any(char::is_control)
            || self.context.is_empty()
            || self.context.len() > 253
            || self.context.chars().any(char::is_control)
        {
            return Err(invalid(
                "runtime connection requires an absolute kubeconfig path and an exact context",
            ));
        }
        Ok(())
    }
}

impl fmt::Debug for RuntimeConnection {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RuntimeConnection")
            .field("runtime_id", &self.runtime_id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DeploymentVersion {
    #[serde(rename = "spacesuit.kubernetes-deployment/v1")]
    V1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Deployment {
    pub schema_version: DeploymentVersion,
    pub runtime_id: Id,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_architecture"
    )]
    pub architecture: Option<TargetArchitecture>,
    pub system_namespace: NamespaceBinding,
    pub workload_namespace: NamespaceBinding,
    pub radio_enabled: bool,
    pub images: SystemImages,
    pub storage: DeploymentStorage,
    pub network: ClusterNetwork,
    pub resources: DeploymentResources,
    pub quotas: RuntimeControllerQuota,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_tls: Option<ControlTls>,
    pub network_engine: NetworkEngineDeployment,
    pub default_runtime: DefaultRuntimeQualification,
    pub workload_service_account_name: ObjectName,
}

fn present_architecture<'de, D>(deserializer: D) -> Result<Option<TargetArchitecture>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    TargetArchitecture::deserialize(deserializer).map(Some)
}

impl Deployment {
    /// Records created before architecture selection admitted only AMD64. Keep
    /// their absent field absent on serialization so their identity is stable.
    pub fn architecture(&self) -> TargetArchitecture {
        self.architecture.unwrap_or(TargetArchitecture::Amd64)
    }

    pub(crate) fn node_selector(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("kubernetes.io/os".into(), "linux".into()),
            (
                "kubernetes.io/arch".into(),
                self.architecture().as_str().into(),
            ),
        ])
    }

    pub fn backend_configuration(
        &self,
    ) -> Result<spacesuit_core::configuration::KubernetesBackendConfiguration, KubernetesError>
    {
        use spacesuit_core::configuration::{
            KubernetesBackendConfiguration, KubernetesNamespaceBinding,
        };
        let namespace = |binding: &NamespaceBinding| KubernetesNamespaceBinding {
            name: binding.name.as_str().to_owned(),
            uid: binding.uid.as_str().to_owned(),
        };
        Ok(KubernetesBackendConfiguration {
            runtime_id: self.runtime_id.clone(),
            system_namespace: namespace(&self.system_namespace),
            workload_namespace: namespace(&self.workload_namespace),
            deployment_digest: Digest::of_json(
                &serde_json::to_value(self).expect("typed deployment serializes"),
            )
            .map_err(|_| invalid("deployment could not be canonicalized"))?,
        })
    }

    pub fn validate(&self) -> Result<(), KubernetesError> {
        let namespaces = [
            &self.system_namespace,
            &self.workload_namespace,
            &self.network_engine.namespace,
        ];
        if namespaces
            .iter()
            .map(|ns| &ns.name)
            .collect::<BTreeSet<_>>()
            .len()
            != 3
            || namespaces
                .iter()
                .map(|ns| &ns.uid)
                .collect::<BTreeSet<_>>()
                .len()
                != 3
        {
            return Err(invalid(
                "installation namespaces must have distinct names and UIDs",
            ));
        }
        if [
            self.images.hub.is_some(),
            self.storage.hub_gib.is_some(),
            self.resources.hub.is_some(),
            self.control_tls.is_some(),
        ]
        .iter()
        .any(|present| *present != self.radio_enabled)
        {
            return Err(invalid(
                "Hub image, storage, resources and TLS must match Radio provisioning",
            ));
        }
        self.images.controller.validate()?;
        if let Some(image) = &self.images.hub {
            image.validate()?;
        }
        self.storage.validate()?;
        self.network.validate()?;
        self.resources.controller.validate()?;
        self.resources.environment.validate()?;
        if let Some(resources) = &self.resources.hub {
            resources.validate()?;
        }
        self.quotas
            .validate()
            .map_err(|_| invalid("installation environment quotas are invalid"))?;
        if self.quotas.max_environments > 1024 || self.quotas.max_running_environments > 1024 {
            return Err(invalid(
                "installation environment quota exceeds its contract",
            ));
        }
        self.network_engine.validate()?;
        if self.default_runtime.host_users {
            return Err(invalid("Pod user namespaces are required"));
        }
        if let Some(tls) = &self.control_tls
            && tls.controller_secret_name == tls.hub_secret_name
        {
            return Err(invalid(
                "Controller and Hub TLS identities require separate Secrets",
            ));
        }
        Ok(())
    }

    pub fn target_fingerprint(&self) -> Result<Digest, KubernetesError> {
        crate::target::installation_fingerprint(
            &self.runtime_id,
            &self.system_namespace,
            &self.workload_namespace,
            &self.network_engine.namespace,
        )
    }
}

/// A public, digest-qualified reference. Actual availability and signature
/// verification belong to the image effect, not this syntax check.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ImagePin(String);

impl ImagePin {
    pub fn new(value: impl Into<String>) -> Result<Self, KubernetesError> {
        let image = Self(value.into());
        image.validate()?;
        Ok(image)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn validate(&self) -> Result<(), KubernetesError> {
        let Some((name, digest)) = self.0.split_once('@') else {
            return Err(invalid(
                "image requires a public digest-qualified reference",
            ));
        };
        if self.0.len() > 512
            || name.is_empty()
            || !name.as_bytes()[0].is_ascii_alphanumeric()
            || !name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'/' | b'-')
            })
            || Digest::try_from(digest.to_owned()).is_err()
        {
            return Err(invalid(
                "image requires a public digest-qualified reference",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemImages {
    pub controller: ImagePin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub: Option<ImagePin>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ReclaimPolicy {
    Delete,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeploymentStorage {
    pub class_name: ObjectName,
    #[serde(rename = "controllerGiB")]
    pub controller_gib: u32,
    #[serde(rename = "environmentGiB")]
    pub environment_gib: u32,
    #[serde(rename = "hubGiB", default, skip_serializing_if = "Option::is_none")]
    pub hub_gib: Option<u32>,
    #[serde(
        rename = "sourcesGiB",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sources_gib: Option<u32>,
    pub reclaim_policy: ReclaimPolicy,
}

impl DeploymentStorage {
    fn validate(&self) -> Result<(), KubernetesError> {
        if [
            Some(self.controller_gib),
            Some(self.environment_gib),
            self.hub_gib,
            self.sources_gib,
        ]
        .into_iter()
        .flatten()
        .any(|size| size == 0 || size > i32::MAX as u32)
        {
            return Err(invalid("storage size is outside its supported range"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ClusterIpFamily {
    IPv4,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClusterNetwork {
    pub ip_family: ClusterIpFamily,
    pub pod_cidrs: Vec<CidrNetwork>,
    pub service_cidrs: Vec<CidrNetwork>,
    pub node_infrastructure_cidrs: Vec<CidrNetwork>,
    pub dns_service_ips: Vec<IpAddress>,
    pub api_endpoint_ips: Vec<IpAddress>,
    pub metadata_ips: Vec<IpAddress>,
}

impl ClusterNetwork {
    pub(crate) fn protected_addresses(&self) -> Vec<IpAddress> {
        self.api_endpoint_ips
            .iter()
            .chain(&self.metadata_ips)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub(crate) fn protected_cidrs(&self) -> Vec<CidrNetwork> {
        self.pod_cidrs
            .iter()
            .chain(&self.service_cidrs)
            .chain(&self.node_infrastructure_cidrs)
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub(crate) fn validate(&self) -> Result<(), KubernetesError> {
        for cidrs in [
            &self.pod_cidrs,
            &self.service_cidrs,
            &self.node_infrastructure_cidrs,
        ] {
            if cidrs.is_empty()
                || cidrs.len() > 32
                || cidrs.iter().collect::<BTreeSet<_>>().len() != cidrs.len()
                || cidrs.iter().any(|cidr| {
                    !matches!(cidr, CidrNetwork::Ipv4 { .. }) || cidr.validate().is_err()
                })
            {
                return Err(invalid(
                    "cluster address ranges are missing, repeated or invalid",
                ));
            }
        }
        for (addresses, min, max) in [
            (&self.dns_service_ips, 1, 8),
            (&self.api_endpoint_ips, 1, 16),
            (&self.metadata_ips, 0, 16),
        ] {
            if addresses.len() < min
                || addresses.len() > max
                || addresses.iter().collect::<BTreeSet<_>>().len() != addresses.len()
                || addresses
                    .iter()
                    .any(|address| !matches!(address, IpAddress::Ipv4 { .. }))
            {
                return Err(invalid(
                    "cluster endpoint addresses are missing, repeated or invalid",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Resources {
    pub cpu_request_milli: u32,
    pub cpu_limit_milli: u32,
    #[serde(rename = "memoryRequestMiB")]
    pub memory_request_mib: u32,
    #[serde(rename = "memoryLimitMiB")]
    pub memory_limit_mib: u32,
    #[serde(rename = "ephemeralLimitMiB")]
    pub ephemeral_limit_mib: u32,
}

impl Resources {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        if [
            self.cpu_request_milli,
            self.cpu_limit_milli,
            self.memory_request_mib,
            self.memory_limit_mib,
            self.ephemeral_limit_mib,
        ]
        .into_iter()
        .any(|value| value == 0 || value > i32::MAX as u32)
            || self.cpu_request_milli > self.cpu_limit_milli
            || self.memory_request_mib > self.memory_limit_mib
        {
            return Err(invalid(
                "resource requests and limits are inconsistent or outside their range",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeploymentResources {
    pub controller: Resources,
    pub environment: Resources,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub: Option<Resources>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControlTls {
    pub controller_secret_name: ObjectName,
    pub hub_secret_name: ObjectName,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NetworkEngineDeployment {
    pub namespace: NamespaceBinding,
    pub image: ImagePin,
    pub policy_image: ImagePin,
    pub namespace_directory: String,
    pub resources: Resources,
    pub policy_resources: Resources,
    pub service_account_name: ObjectName,
    pub profile_directory: String,
}

impl NetworkEngineDeployment {
    fn validate(&self) -> Result<(), KubernetesError> {
        self.image.validate()?;
        self.policy_image.validate()?;
        self.resources.validate()?;
        self.policy_resources.validate()?;
        for path in [&self.namespace_directory, &self.profile_directory] {
            if !path.starts_with('/')
                || path.len() < 2
                || path.len() > 4096
                || path.chars().any(char::is_control)
                || path[1..]
                    .split('/')
                    .any(|part| part.is_empty() || matches!(part, "." | ".."))
            {
                return Err(invalid(
                    "node directory must be an exact absolute Linux path",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefaultRuntimeQualification {
    pub qualification_digest: Digest,
    pub host_users: bool,
    pub seccomp: SandboxProfile,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SandboxProfileType {
    Localhost,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SandboxProfileName {
    #[serde(rename = "spacesuit/codex.json")]
    Codex,
}

impl SandboxProfileName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Codex => "spacesuit/codex.json",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SandboxProfile {
    #[serde(rename = "type")]
    pub kind: SandboxProfileType,
    pub profile_name: SandboxProfileName,
    pub profile_digest: Digest,
}
