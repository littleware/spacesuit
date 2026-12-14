pub use spacesuit_core::backend::{
    CapturedExecResult, ContainerImage, DevContainerAttachIdentity, RuntimeRadioSshEndpoint,
    RuntimeSshEndpoint, RuntimeSshReady,
};
use spacesuit_core::codex::{AppServerProcess, CodexRuntimeIdentity};
use spacesuit_core::operations::TargetArchitecture;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use spacesuit_core::{
    configuration::{Digest, StorageConfiguration, StorageMode},
    environment::{EnvironmentInstanceId, ResourceLimits},
    host_control::{HostControlError, Id, OwnershipProof},
    network_control::{
        CompiledNetworkControlPlans, HostPolicyServiceBinding, NetworkReceipt,
        PrivateControlIngress, Timestamp,
    },
    projections::{ProjectionEnvironment, ProjectionMount},
    workspace::PreparedWorkspace,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DockerProduct {
    #[serde(rename = "docker-desktop")]
    DockerDesktop,
    #[serde(rename = "orbstack")]
    OrbStack,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerEndpointKind {
    UnixSocket,
    WindowsNamedPipe,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerHostOperatingSystem {
    Macos,
    Windows,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerDaemonMode {
    Rootless,
    Rootful,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DockerSeccompIntent {
    RuntimeDefault,
    Unconfined { acknowledged: bool },
    Custom { profile_digest: Digest },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerUserNamespaceIntent {
    RuntimeDefault,
    Private,
    Host,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerHostNamespace {
    Network,
    Pid,
    Ipc,
    Uts,
    Cgroup,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerNetworkAccess {
    #[default]
    Isolated,
    Unrestricted,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeSecurityIntent {
    pub privileged: bool,
    pub no_new_privileges: bool,
    pub capability_add: BTreeSet<String>,
    pub capability_drop: BTreeSet<String>,
    pub seccomp: DockerSeccompIntent,
    pub user_namespace: DockerUserNamespaceIntent,
    pub host_namespaces: BTreeSet<DockerHostNamespace>,
    pub sys_ptrace: bool,
}

impl DockerRuntimeSecurityIntent {
    #[must_use]
    pub fn restrictive() -> Self {
        Self {
            privileged: false,
            no_new_privileges: true,
            capability_add: BTreeSet::new(),
            capability_drop: BTreeSet::from(["ALL".to_owned()]),
            seccomp: DockerSeccompIntent::RuntimeDefault,
            user_namespace: DockerUserNamespaceIntent::RuntimeDefault,
            host_namespaces: BTreeSet::new(),
            sys_ptrace: false,
        }
    }

    /// Qualified policy for newly created development containers. Deserialized
    /// older records retain `RuntimeDefault` through `Default` below.
    #[must_use]
    pub fn development() -> Self {
        Self {
            seccomp: DockerSeccompIntent::Custom {
                profile_digest: crate::seccomp::development_digest().clone(),
            },
            ..Self::restrictive()
        }
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        let capabilities_are_valid =
            self.capability_add.iter().all(|name| {
                linux_capability(name) && !matches!(name.as_str(), "ALL" | "SYS_PTRACE")
            }) && self
                .capability_drop
                .iter()
                .all(|name| linux_capability(name))
                && self.capability_add.is_disjoint(&self.capability_drop);
        let seccomp_is_valid = !matches!(
            self.seccomp,
            DockerSeccompIntent::Unconfined {
                acknowledged: false
            }
        );
        if capabilities_are_valid && seccomp_is_valid {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "runtime-security intent contains an invalid, conflicting, or unacknowledged value",
            ))
        }
    }

    #[must_use]
    pub fn is_restrictive(&self) -> bool {
        self == &Self::restrictive() || self == &Self::development()
    }
}

impl Default for DockerRuntimeSecurityIntent {
    fn default() -> Self {
        Self::restrictive()
    }
}

fn linux_capability(value: &str) -> bool {
    let mut characters = value.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
        && characters.all(|character| {
            character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
        })
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerGpuVendor {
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
pub enum DockerGpuSelection {
    All,
    Specific { device_handles: BTreeSet<String> },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerGpuFunction {
    Compute,
    Utility,
    Graphics,
    Video,
    Display,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerGpuIntent {
    pub grant_id: Id,
    pub vendor: DockerGpuVendor,
    pub selection: DockerGpuSelection,
    pub functions: BTreeSet<DockerGpuFunction>,
}

impl DockerGpuIntent {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.functions.is_empty()
            || matches!(
                &self.selection,
                DockerGpuSelection::Specific { device_handles } if device_handles.is_empty()
            )
            || matches!(
                &self.selection,
                DockerGpuSelection::Specific { device_handles }
                    if device_handles.iter().any(|handle| !valid_gpu_device_handle(handle))
            )
        {
            Err(HostControlError::invalid(
                "GPU intent requires functions and a nonempty specific selection",
            ))
        } else {
            Ok(())
        }
    }
}

fn valid_gpu_device_handle(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && value.len() <= 256
        && bytes.all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'/' | b'@' | b'-')
        })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerTarget {
    #[serde(rename = "targetId")]
    target_id: Id,
    product: DockerProduct,
    #[serde(rename = "contextId")]
    context: Id,
    endpoint_kind: DockerEndpointKind,
    endpoint_handle: Id,
    #[serde(rename = "targetFingerprint")]
    fingerprint: Digest,
}

impl DockerTarget {
    pub fn new(
        product: DockerProduct,
        context: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        let endpoint_kind = if cfg!(target_os = "windows") {
            DockerEndpointKind::WindowsNamedPipe
        } else {
            DockerEndpointKind::UnixSocket
        };
        Self::new_for_host_endpoint(product, context, endpoint_kind)
    }

    /// Reconstruct the logical host target inside a controller container. The
    /// controller reaches that target through a mounted Unix socket, but its
    /// ownership identity must remain the host endpoint selected at launch.
    pub fn new_for_host_endpoint(
        product: DockerProduct,
        context: impl Into<String>,
        endpoint_kind: DockerEndpointKind,
    ) -> Result<Self, HostControlError> {
        let context = Id::new(context)?;
        let endpoint_handle = Id::new("selected-backend")?;
        let fingerprint = Digest::of_json(&serde_json::json!({
            "product": product,
            "context": context,
            "endpointKind": endpoint_kind,
            "endpointHandle": endpoint_handle,
        }))
        .map_err(|_| HostControlError::invalid("Docker target could not be canonicalized"))?;
        let target_id = Id::new(format!("docker-target-{}", &fingerprint.as_str()[7..31]))?;
        Ok(Self {
            target_id,
            product,
            context,
            endpoint_kind,
            endpoint_handle,
            fingerprint,
        })
    }

    #[must_use]
    pub fn target_id(&self) -> &Id {
        &self.target_id
    }

    #[must_use]
    pub const fn product(&self) -> DockerProduct {
        self.product
    }

    #[must_use]
    pub fn context(&self) -> &str {
        self.context.as_str()
    }

    #[must_use]
    pub const fn endpoint_kind(&self) -> DockerEndpointKind {
        self.endpoint_kind
    }

    #[must_use]
    pub fn endpoint_handle(&self) -> &Id {
        &self.endpoint_handle
    }

    #[must_use]
    pub fn fingerprint(&self) -> &Digest {
        &self.fingerprint
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerHostEngineAccess {
    Deny,
    Raw,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerHostEngineEndpointKind {
    SelectedBackend,
    UnixSocket,
    WindowsNamedPipe,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerHostEngineEndpointIdentity {
    kind: DockerHostEngineEndpointKind,
    target_digest: Digest,
}

impl DockerHostEngineEndpointIdentity {
    #[must_use]
    pub const fn new(kind: DockerHostEngineEndpointKind, target_digest: Digest) -> Self {
        Self {
            kind,
            target_digest,
        }
    }

    #[must_use]
    pub fn selected_backend(target: &DockerTarget) -> Self {
        Self::new(
            DockerHostEngineEndpointKind::SelectedBackend,
            target.fingerprint().clone(),
        )
    }

    #[must_use]
    pub const fn kind(&self) -> DockerHostEngineEndpointKind {
        self.kind
    }

    #[must_use]
    pub fn target_digest(&self) -> &Digest {
        &self.target_digest
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerHostEngineRequest {
    access: DockerHostEngineAccess,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    endpoint_identity: Option<DockerHostEngineEndpointIdentity>,
}

impl DockerHostEngineRequest {
    #[must_use]
    pub const fn deny() -> Self {
        Self {
            access: DockerHostEngineAccess::Deny,
            endpoint_identity: None,
        }
    }

    #[must_use]
    pub fn raw(endpoint_identity: DockerHostEngineEndpointIdentity) -> Self {
        Self {
            access: DockerHostEngineAccess::Raw,
            endpoint_identity: Some(endpoint_identity),
        }
    }

    #[must_use]
    pub const fn access(&self) -> DockerHostEngineAccess {
        self.access
    }

    #[must_use]
    pub fn endpoint_identity(&self) -> Option<&DockerHostEngineEndpointIdentity> {
        self.endpoint_identity.as_ref()
    }

    pub fn validate_for(&self, target: &DockerTarget) -> Result<(), HostControlError> {
        let valid = match self.access {
            DockerHostEngineAccess::Deny => self.endpoint_identity.is_none(),
            DockerHostEngineAccess::Raw => {
                self.endpoint_identity.as_ref().is_some_and(|endpoint| {
                    endpoint.kind == DockerHostEngineEndpointKind::SelectedBackend
                        && endpoint.target_digest == *target.fingerprint()
                })
            }
        };
        if valid {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "host-engine access and endpoint identity do not agree",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerPrivateEngineAccess {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerEngineDurability {
    Durable,
    Replaceable,
    Ephemeral,
    NotApplicable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPrivateEngineRequest {
    access: DockerPrivateEngineAccess,
    durability: DockerEngineDurability,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPrivateEngineRuntimeRequirements {
    pub privileged: bool,
    pub no_new_privileges: bool,
    pub seccomp_unconfined: bool,
    pub shares_primary_network_namespace: bool,
}

impl DockerPrivateEngineRuntimeRequirements {
    #[must_use]
    pub const fn docker_desktop_rootless_dind() -> Self {
        Self {
            privileged: true,
            no_new_privileges: false,
            seccomp_unconfined: true,
            shares_primary_network_namespace: true,
        }
    }

    #[must_use]
    pub const fn is_supported_rootless_dind(&self) -> bool {
        self.privileged
            && !self.no_new_privileges
            && self.seccomp_unconfined
            && self.shares_primary_network_namespace
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPrivateEnginePlan {
    pub image: ContainerImage,
    pub daemon_mode: DockerDaemonMode,
    pub storage_driver: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub snapshotter: Option<String>,
    pub requirements: DockerPrivateEngineRuntimeRequirements,
    pub mechanism: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_resources: Option<ResourceLimits>,
}

impl DockerPrivateEnginePlan {
    pub fn docker_desktop_rootless_dind(
        image: ContainerImage,
        storage_driver: impl Into<String>,
        snapshotter: Option<String>,
    ) -> Result<Self, HostControlError> {
        let storage_driver = storage_driver.into();
        if !provider_token(&storage_driver)
            || snapshotter
                .as_deref()
                .is_some_and(|value| !provider_token(value))
        {
            return Err(HostControlError::invalid(
                "private-engine storage facts must be nonempty provider tokens",
            ));
        }
        Ok(Self {
            image,
            daemon_mode: DockerDaemonMode::Rootless,
            storage_driver,
            snapshotter,
            requirements: DockerPrivateEngineRuntimeRequirements::docker_desktop_rootless_dind(),
            mechanism: Id::new("rootless-dind-shared-primary-network-v1")?,
            runtime_resources: None,
        })
    }

    pub fn with_runtime_resources(
        mut self,
        runtime_resources: ResourceLimits,
    ) -> Result<Self, HostControlError> {
        if !docker_resource_limits_supported(&runtime_resources) {
            return Err(HostControlError::invalid(
                "private-engine resources are outside Docker's supported bounds",
            ));
        }
        self.runtime_resources = Some(runtime_resources);
        Ok(self)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.daemon_mode == DockerDaemonMode::Rootless
            && provider_token(&self.storage_driver)
            && self.snapshotter.as_deref().is_none_or(provider_token)
            && self.requirements.is_supported_rootless_dind()
            && self.mechanism.as_str() == "rootless-dind-shared-primary-network-v1"
            && self
                .runtime_resources
                .as_ref()
                .is_none_or(docker_resource_limits_supported)
        {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "private-engine plan is not the supported exact rootless mechanism",
            ))
        }
    }
}

fn provider_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || ".:_+-/".contains(character))
}

fn docker_resource_limits_supported(resources: &ResourceLimits) -> bool {
    resources.memory_bytes >= 6 * 1024 * 1024
        && resources.memory_bytes <= i64::MAX as u64
        && resources.process_limit <= i64::MAX as u64
        && resources.storage_bytes <= i64::MAX as u64
        && resources
            .cpu_milli
            .checked_mul(1_000_000)
            .is_some_and(|value| value <= i64::MAX as u64)
}

impl DockerPrivateEngineRequest {
    #[must_use]
    pub const fn deny() -> Self {
        Self {
            access: DockerPrivateEngineAccess::Deny,
            durability: DockerEngineDurability::NotApplicable,
        }
    }

    pub fn allow(durability: DockerEngineDurability) -> Result<Self, HostControlError> {
        if durability == DockerEngineDurability::NotApplicable {
            return Err(HostControlError::invalid(
                "an allowed private engine requires a persistence disposition",
            ));
        }
        Ok(Self {
            access: DockerPrivateEngineAccess::Allow,
            durability,
        })
    }

    #[must_use]
    pub const fn access(&self) -> DockerPrivateEngineAccess {
        self.access
    }

    #[must_use]
    pub const fn durability(&self) -> DockerEngineDurability {
        self.durability
    }

    fn is_valid(&self) -> bool {
        matches!(
            (self.access, self.durability),
            (
                DockerPrivateEngineAccess::Deny,
                DockerEngineDurability::NotApplicable
            ) | (
                DockerPrivateEngineAccess::Allow,
                DockerEngineDurability::Durable
                    | DockerEngineDurability::Replaceable
                    | DockerEngineDurability::Ephemeral
            )
        )
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerEngineAuthorityRequest {
    host: DockerHostEngineRequest,
    private: DockerPrivateEngineRequest,
}

impl DockerEngineAuthorityRequest {
    #[must_use]
    pub const fn strict() -> Self {
        Self {
            host: DockerHostEngineRequest::deny(),
            private: DockerPrivateEngineRequest::deny(),
        }
    }

    pub fn new(
        host: DockerHostEngineRequest,
        private: DockerPrivateEngineRequest,
        target: &DockerTarget,
    ) -> Result<Self, HostControlError> {
        host.validate_for(target)?;
        if !private.is_valid() {
            return Err(HostControlError::invalid(
                "private-engine access and durability do not agree",
            ));
        }
        Ok(Self { host, private })
    }

    #[must_use]
    pub fn host(&self) -> &DockerHostEngineRequest {
        &self.host
    }

    #[must_use]
    pub fn private(&self) -> &DockerPrivateEngineRequest {
        &self.private
    }

    pub fn validate_for(&self, target: &DockerTarget) -> Result<(), HostControlError> {
        self.host.validate_for(target)?;
        if self.private.is_valid() {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "private-engine access and durability do not agree",
            ))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnsureWorkspaceRequest {
    pub owner_id: Id,
    pub environment_id: Id,
    pub environment_instance_id: EnvironmentInstanceId,
    pub creation_nonce: Id,
    pub image: ContainerImage,
    pub runtime_user: Id,
    pub workspace: PreparedWorkspace,
    pub engine_authority: DockerEngineAuthorityRequest,
    pub private_engine: Option<DockerPrivateEnginePlan>,
    pub network_access: DockerNetworkAccess,
    /// The one compiled private product-control route for an unrestricted
    /// environment. Restricted environments take this authority exclusively
    /// from their bound network policy plan.
    pub private_control_ingress: Option<PrivateControlIngress>,
    pub runtime_security: DockerRuntimeSecurityIntent,
    pub runtime_resources: Option<ResourceLimits>,
    pub gpus: Vec<DockerGpuIntent>,
    pub dev_container_attach: Option<DevContainerAttachIdentity>,
    pub projection_mounts: Vec<ProjectionMount>,
    pub projection_environment: Vec<ProjectionEnvironment>,
    pub prior_replaceable_compute_ownership: Option<OwnershipProof>,
    pub storage: StorageConfiguration,
    /// Last recorded physical resources for recoverable reconfiguration.
    pub prior_resources: Option<Box<DockerResourceSet>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NetworkAdmissionEvidence {
    pub admission_nonce_digest: Digest,
    pub supervisor_identity_digest: Digest,
    pub tls_evidence_id: Id,
    pub observed_at: Timestamp,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnsureNetworkedWorkspaceRequest {
    pub workspace: EnsureWorkspaceRequest,
    pub plans: CompiledNetworkControlPlans,
    pub services: HostPolicyServiceBinding,
    pub admission: NetworkAdmissionEvidence,
    /// Prior operation resources, bound by the caller to the same target,
    /// configuration and environment generation after fresh plan validation.
    pub retained_resources: Option<DockerResourceSet>,
    /// Drift recovery must reuse the exact stopped compute; replacement is a
    /// separate admission and cannot silently change the recovered boundary.
    pub recovery: bool,
}

fn supported_private_control_ingress(route: &PrivateControlIngress) -> bool {
    PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
}

fn supported_private_control_ingress_set(routes: &[PrivateControlIngress]) -> bool {
    match routes {
        [] => true,
        [route] => supported_private_control_ingress(route),
        _ => false,
    }
}

impl EnsureNetworkedWorkspaceRequest {
    pub fn new(
        workspace: EnsureWorkspaceRequest,
        plans: CompiledNetworkControlPlans,
        services: HostPolicyServiceBinding,
        admission: NetworkAdmissionEvidence,
    ) -> Result<Self, HostControlError> {
        if plans.policy.policy_id != services.policy_id
            || plans.policy.policy_id != plans.gateway.policy_id
            || plans.policy.policy_id != plans.publications.policy_id
            || !plans
                .policy
                .topology
                .local()
                .is_ok_and(|topology| topology.installer.image_digest == workspace.image.digest())
            || admission.supervisor_identity_digest
                != workspace.image.admission_supervisor_identity()
            || workspace.network_access != DockerNetworkAccess::Isolated
            || workspace.private_control_ingress.is_some()
            || !supported_private_control_ingress_set(&plans.policy.private_control_ingress)
        {
            return Err(HostControlError::invalid(
                "network plans, host services, and the selected project image are not exactly bound",
            ));
        }
        Ok(Self {
            workspace,
            plans,
            services,
            admission,
            retained_resources: None,
            recovery: false,
        })
    }
}

impl EnsureWorkspaceRequest {
    pub fn new(
        owner_id: Id,
        environment_id: Id,
        creation_nonce: Id,
        image: ContainerImage,
        runtime_user: impl Into<String>,
        workspace: PreparedWorkspace,
    ) -> Result<Self, HostControlError> {
        let runtime_user = Id::new(runtime_user)?;
        if runtime_user.as_str().contains(['.', ':']) {
            return Err(HostControlError::invalid(
                "runtime user is not a portable Linux account name",
            ));
        }
        Ok(Self {
            owner_id,
            environment_id,
            environment_instance_id: EnvironmentInstanceId::default(),
            creation_nonce,
            image,
            runtime_user,
            workspace,
            engine_authority: DockerEngineAuthorityRequest::strict(),
            private_engine: None,
            network_access: DockerNetworkAccess::Isolated,
            private_control_ingress: None,
            runtime_security: DockerRuntimeSecurityIntent::development(),
            runtime_resources: None,
            gpus: Vec::new(),
            dev_container_attach: None,
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            prior_replaceable_compute_ownership: None,
            storage: StorageConfiguration {
                workspace: StorageMode::Volume,
                codex_home: StorageMode::Volume,
            },
            prior_resources: None,
        })
    }

    #[must_use]
    pub fn with_environment_instance(
        mut self,
        environment_instance_id: EnvironmentInstanceId,
    ) -> Self {
        self.environment_instance_id = environment_instance_id;
        self
    }

    #[must_use]
    pub fn with_dev_container_attach(mut self, identity: DevContainerAttachIdentity) -> Self {
        self.dev_container_attach = Some(identity);
        self
    }

    pub fn with_projections(
        mut self,
        mut mounts: Vec<ProjectionMount>,
        mut environment: Vec<ProjectionEnvironment>,
    ) -> Result<Self, HostControlError> {
        mounts.sort_by(|left, right| left.target_path().cmp(right.target_path()));
        environment.sort_by(|left, right| left.name().cmp(right.name()));
        let mount_targets = mounts
            .iter()
            .map(ProjectionMount::target_path)
            .collect::<BTreeSet<_>>();
        let environment_names = environment
            .iter()
            .map(ProjectionEnvironment::name)
            .collect::<BTreeSet<_>>();
        let valid = mount_targets.len() == mounts.len()
            && environment_names.len() == environment.len()
            && mounts.iter().all(|mount| {
                mount.has_valid_engine_source()
                    && mount.target_path().starts_with('/')
                    && mount.target_path() != "/"
            })
            && environment.iter().all(|binding| {
                !binding.name().is_empty()
                    && binding.name().bytes().enumerate().all(|(index, byte)| {
                        byte == b'_'
                            || byte.is_ascii_alphabetic()
                            || (index > 0 && byte.is_ascii_digit())
                    })
            });
        if !valid {
            return Err(HostControlError::invalid(
                "projection bindings are not unique or structurally valid",
            ));
        }
        self.projection_mounts = mounts;
        self.projection_environment = environment;
        Ok(self)
    }

    /// Authorize replacement of only the exact compute resource previously
    /// recorded by the controller. The provider still re-observes and compares
    /// every immutable ownership field before mutation.
    #[must_use]
    pub fn with_prior_replaceable_compute_ownership(mut self, ownership: OwnershipProof) -> Self {
        self.prior_replaceable_compute_ownership = Some(ownership);
        self
    }

    #[must_use]
    pub fn with_storage(mut self, storage: StorageConfiguration) -> Self {
        self.storage = storage;
        self
    }

    #[must_use]
    pub fn with_prior_resources(mut self, resources: DockerResourceSet) -> Self {
        self.prior_resources = Some(Box::new(resources));
        self
    }

    #[must_use]
    pub fn with_unrestricted_network(mut self) -> Self {
        self.network_access = DockerNetworkAccess::Unrestricted;
        self
    }

    /// Bind the one fixed private product-control route for an unrestricted
    /// environment. Restricted environments carry the route in their network
    /// policy instead.
    pub fn with_private_control_ingress(
        mut self,
        route: PrivateControlIngress,
    ) -> Result<Self, HostControlError> {
        if !supported_private_control_ingress(&route) {
            return Err(HostControlError::invalid(
                "the Docker provider accepts only the compiled installation Radio Hub ingress",
            ));
        }
        self.private_control_ingress = Some(route);
        Ok(self)
    }

    pub fn with_engine_authority(
        mut self,
        target: &DockerTarget,
        engine_authority: DockerEngineAuthorityRequest,
    ) -> Result<Self, HostControlError> {
        engine_authority.validate_for(target)?;
        if engine_authority.private().access() == DockerPrivateEngineAccess::Allow {
            return Err(HostControlError::invalid(
                "private-engine allow requires an exact private-engine plan",
            ));
        }
        self.engine_authority = engine_authority;
        Ok(self)
    }

    pub fn with_private_engine(
        mut self,
        target: &DockerTarget,
        host: DockerHostEngineRequest,
        durability: DockerEngineDurability,
        private_engine: DockerPrivateEnginePlan,
    ) -> Result<Self, HostControlError> {
        private_engine.validate()?;
        self.engine_authority = DockerEngineAuthorityRequest::new(
            host,
            DockerPrivateEngineRequest::allow(durability)?,
            target,
        )?;
        self.private_engine = Some(private_engine);
        Ok(self)
    }

    pub fn with_runtime_security(
        mut self,
        runtime_security: DockerRuntimeSecurityIntent,
    ) -> Result<Self, HostControlError> {
        runtime_security.validate()?;
        self.runtime_security = runtime_security;
        Ok(self)
    }

    pub fn with_runtime_resources(
        mut self,
        runtime_resources: ResourceLimits,
    ) -> Result<Self, HostControlError> {
        if !docker_resource_limits_supported(&runtime_resources) {
            return Err(HostControlError::invalid(
                "runtime resources are outside Docker's supported bounds",
            ));
        }
        self.runtime_resources = Some(runtime_resources);
        Ok(self)
    }

    pub fn with_gpus(mut self, gpus: Vec<DockerGpuIntent>) -> Result<Self, HostControlError> {
        let mut grant_ids = BTreeSet::new();
        for gpu in &gpus {
            gpu.validate()?;
            if !grant_ids.insert(gpu.grant_id.clone()) {
                return Err(HostControlError::invalid(
                    "GPU grant identities must be unique",
                ));
            }
        }
        self.gpus = gpus;
        Ok(self)
    }
}

pub type CapturedExecRequest = spacesuit_core::backend::CapturedExecRequest<DockerResourceSet>;
pub type AppServerRequest = spacesuit_core::backend::AppServerRequest<DockerResourceSet>;
pub type CodexUpdateRequest = spacesuit_core::backend::CodexUpdateRequest<DockerResourceSet>;

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockerCleanupScope {
    Compute,
    Workspace,
    CodexSession,
    Engine,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RemoveWorkspaceRequest {
    pub resources: DockerResourceSet,
    pub destructive_authorization_id: Id,
    pub authorized_scopes: BTreeSet<DockerCleanupScope>,
}

impl RemoveWorkspaceRequest {
    pub fn new(
        resources: DockerResourceSet,
        destructive_authorization_id: Id,
        authorized_scopes: impl IntoIterator<Item = DockerCleanupScope>,
    ) -> Result<Self, HostControlError> {
        let request = Self {
            resources,
            destructive_authorization_id,
            authorized_scopes: authorized_scopes.into_iter().collect(),
        };
        request.validate()?;
        Ok(request)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        let compute = self
            .authorized_scopes
            .contains(&DockerCleanupScope::Compute);
        let engine = self.authorized_scopes.contains(&DockerCleanupScope::Engine);
        let private_engine = self.resources.private_engine.is_some();
        let coupled_scopes_match = [
            (
                DockerCleanupScope::Workspace,
                self.resources.volume_name.is_none(),
            ),
            (
                DockerCleanupScope::CodexSession,
                self.resources.codex_session_volume_name.is_none(),
            ),
        ]
        .into_iter()
        .all(|(scope, in_container)| {
            !in_container || self.authorized_scopes.contains(&scope) == compute
        });
        let valid = !self.authorized_scopes.is_empty()
            && coupled_scopes_match
            && if compute {
                engine == private_engine
            } else {
                !engine
            };
        if !valid {
            return Err(HostControlError::invalid(
                "Docker cleanup must select every scope physically stored in selected compute, include engine with compute exactly when private-engine resources exist, and select at least one scope",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DockerFoundationRequest {
    Discover,
    EnsureWorkspace(EnsureWorkspaceRequest),
    EnsureNetworkedWorkspace(Box<EnsureNetworkedWorkspaceRequest>),
    Inspect(DockerResourceSet),
    Start(DockerResourceSet),
    Stop(DockerResourceSet),
    Remove(RemoveWorkspaceRequest),
    Exec(CapturedExecRequest),
    InspectCodex(DockerResourceSet),
    UpdateCodex(Box<CodexUpdateRequest>),
    StartAppServer(AppServerRequest),
    InspectAppServer(AppServerRequest),
    StopAppServer(AppServerRequest),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeIdentity {
    pub target_fingerprint: Digest,
    pub product: DockerProduct,
    pub version: String,
    pub host_os: DockerHostOperatingSystem,
    pub host_architecture: TargetArchitecture,
    pub context_id: Id,
    pub engine_api: String,
    pub endpoint_kind: DockerEndpointKind,
    pub daemon_mode: DockerDaemonMode,
    pub storage_driver: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub snapshotter: Option<String>,
}

impl DockerRuntimeIdentity {
    pub fn validate_for(&self, target: &DockerTarget) -> Result<(), HostControlError> {
        if self.target_fingerprint != *target.fingerprint()
            || self.product != target.product()
            || self.context_id.as_str() != target.context()
            || self.endpoint_kind != target.endpoint_kind()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        for value in [&self.version, &self.engine_api, &self.storage_driver]
            .into_iter()
            .chain(self.snapshotter.iter())
        {
            Id::new(value.clone()).map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerDiscovery {
    pub target: DockerTarget,
    pub runtime: DockerRuntimeIdentity,
    pub nvidia_gpu_support: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerProjectionMountRecord {
    pub projection_id: Id,
    pub target_claim_id_digest: Digest,
    pub source_path_digest: Digest,
    pub target_path: String,
    pub writable: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow_symlink: bool,
}

impl From<&ProjectionMount> for DockerProjectionMountRecord {
    fn from(value: &ProjectionMount) -> Self {
        Self {
            projection_id: value.projection_id().clone(),
            target_claim_id_digest: value.target_claim_id_digest().clone(),
            source_path_digest: value.source_path_digest().clone(),
            target_path: value.target_path().to_owned(),
            writable: value.writable(),
            follow_symlink: value.follows_auth_symlink(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerProjectionEnvironmentRecord {
    pub projection_id: Id,
    pub target_claim_id_digest: Digest,
    pub name: String,
    pub value_digest: Digest,
}

impl From<&ProjectionEnvironment> for DockerProjectionEnvironmentRecord {
    fn from(value: &ProjectionEnvironment) -> Self {
        Self {
            projection_id: value.projection_id().clone(),
            target_claim_id_digest: value.target_claim_id_digest().clone(),
            name: value.name().to_owned(),
            value_digest: value.value_digest().clone(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerResourceSet {
    pub target_fingerprint: Digest,
    pub owner_id: Id,
    pub environment_id: Id,
    pub environment_instance_id: EnvironmentInstanceId,
    pub workspace_id: Id,
    pub creation_nonce: Id,
    pub image: ContainerImage,
    pub runtime_user: Id,
    pub engine_authority: DockerEngineAuthorityRequest,
    #[serde(default)]
    pub network_access: DockerNetworkAccess,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_control_ingress: Option<PrivateControlIngress>,
    #[serde(default)]
    pub runtime_security: DockerRuntimeSecurityIntent,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_resources: Option<ResourceLimits>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gpus: Vec<DockerGpuIntent>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projection_mounts: Vec<DockerProjectionMountRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projection_environment: Vec<DockerProjectionEnvironmentRecord>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_session_volume_name: Option<String>,
    pub container_name: String,
    /// The provider-observed immutable compute object. This is an observation,
    /// not Spacesuit identity; local control uses changes here only to advance
    /// the stable environment generation after actual compute replacement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compute_instance_id: Option<Id>,
    /// One stopped predecessor, retained until the controller durably records
    /// successful transfer. Nested pending transfers are rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_storage_predecessor: Option<Box<DockerResourceSet>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_ownership: Option<OwnershipProof>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_session_volume_ownership: Option<OwnershipProof>,
    pub container_ownership: OwnershipProof,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_ownership: Option<OwnershipProof>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_engine: Option<DockerPrivateEngineResources>,
    pub running: bool,
}

impl DockerResourceSet {
    /// Physical owner of /workspace, including when it is in the primary.
    #[must_use]
    pub fn workspace_ownership(&self) -> &OwnershipProof {
        self.volume_ownership
            .as_ref()
            .unwrap_or(&self.container_ownership)
    }

    #[must_use]
    pub fn codex_home_ownership(&self) -> &OwnershipProof {
        self.codex_session_volume_ownership
            .as_ref()
            .unwrap_or(&self.container_ownership)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPrivateEngineResources {
    pub plan: DockerPrivateEnginePlan,
    pub durability: DockerEngineDurability,
    pub container_name: String,
    pub state_volume_name: String,
    pub socket_volume_name: String,
    pub container_ownership: OwnershipProof,
    pub state_volume_ownership: OwnershipProof,
    pub socket_volume_ownership: OwnershipProof,
    pub running: bool,
}

pub use spacesuit_core::projections::ProjectionFileRecord;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerCleanupReceipt {
    pub destructive_authorization_id: Id,
    pub authorized_scopes: BTreeSet<DockerCleanupScope>,
    pub target_fingerprint: Digest,
    pub owner_id: Id,
    pub environment_id: Id,
    pub workspace_id: Id,
    pub creation_nonce: Id,
    pub removed_resources: Vec<OwnershipProof>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerNetworkedWorkspace {
    pub resources: DockerResourceSet,
    pub receipt: NetworkReceipt,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FoundationRejectionCode {
    DkrCapabilityUnsupported,
    DkrOwnershipMismatch,
    DkrContractMismatch,
    DkrArtifactIntegrity,
    DkrProcessConflict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FoundationRejection {
    pub code: FoundationRejectionCode,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DockerFoundationResponse {
    Discovery(DockerDiscovery),
    Workspace(Box<DockerResourceSet>),
    NetworkedWorkspace(Box<DockerNetworkedWorkspace>),
    Exec(CapturedExecResult),
    CodexRuntime(CodexRuntimeIdentity),
    AppServer(AppServerProcess),
    Cleanup(DockerCleanupReceipt),
    Rejected(FoundationRejection),
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, path::PathBuf};

    use spacesuit_core::{configuration::Digest, host_control::Id};

    use super::{
        ContainerImage, DevContainerAttachIdentity, DockerEndpointKind,
        DockerEngineAuthorityRequest, DockerEngineDurability, DockerGpuFunction, DockerGpuIntent,
        DockerGpuSelection, DockerGpuVendor, DockerHostEngineEndpointIdentity,
        DockerHostEngineRequest, DockerPrivateEnginePlan, DockerPrivateEngineRequest,
        DockerProduct, DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget,
    };

    #[test]
    fn target_identity_is_explicit_stable_and_product_separated() {
        let docker = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let repeated = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let orbstack = DockerTarget::new(DockerProduct::OrbStack, "desktop-linux").unwrap();
        assert_eq!(docker, repeated);
        assert_ne!(docker.fingerprint(), orbstack.fingerprint());
        assert_eq!(
            serde_json::to_string(&DockerProduct::OrbStack).unwrap(),
            "\"orbstack\""
        );

        let host_endpoint = if cfg!(target_os = "windows") {
            DockerEndpointKind::WindowsNamedPipe
        } else {
            DockerEndpointKind::UnixSocket
        };
        let reconstructed = DockerTarget::new_for_host_endpoint(
            DockerProduct::DockerDesktop,
            "desktop-linux",
            host_endpoint,
        )
        .unwrap();
        assert_eq!(reconstructed, docker);
    }

    #[test]
    fn image_identity_must_be_one_immutable_digest() {
        let digest = format!("sha256:{}", "a".repeat(64));
        assert!(ContainerImage::new(&digest).is_ok());
        assert!(ContainerImage::new(format!("example.test/image@{digest}")).is_ok());
        assert!(ContainerImage::new("example.test/image:latest").is_err());
        assert!(ContainerImage::new(format!("first@second@{digest}")).is_err());
    }

    #[test]
    fn dev_container_attach_identity_is_exact_absolute_and_path_only() {
        #[cfg(target_os = "windows")]
        let (root, expected_root, expected_config) = (
            PathBuf::from(r"D:\Projects\Project One"),
            r"d:\Projects\Project One",
            r"d:\Projects\Project One\.devcontainer\devcontainer.json",
        );
        #[cfg(not(target_os = "windows"))]
        let (root, expected_root, expected_config) = (
            PathBuf::from("/Users/developer/Project One"),
            "/Users/developer/Project One",
            "/Users/developer/Project One/.devcontainer/devcontainer.json",
        );

        let identity = DevContainerAttachIdentity::for_project_root(&root).unwrap();
        assert_eq!(identity.local_folder(), expected_root);
        assert_eq!(identity.config_file(), expected_config);
        assert_eq!(
            serde_json::to_value(&identity).unwrap(),
            serde_json::json!({
                "localFolder": expected_root,
                "configFile": expected_config,
            })
        );
        assert!(
            DevContainerAttachIdentity::for_project_root(PathBuf::from("relative").as_path())
                .is_err()
        );
        assert!(
            DevContainerAttachIdentity::from_label_values(
                expected_root.to_owned(),
                format!("{expected_root}/other.json")
            )
            .is_err()
        );
    }

    #[test]
    fn recorded_dev_container_attach_identity_is_host_path_dialect_independent() {
        let windows = DevContainerAttachIdentity::from_label_values(
            r"d:\Projects\Project One".to_owned(),
            r"d:\Projects\Project One\.devcontainer\devcontainer.json".to_owned(),
        )
        .unwrap();
        assert_eq!(windows.local_folder(), r"d:\Projects\Project One");

        let unix = DevContainerAttachIdentity::from_label_values(
            "/Users/developer/Project One".to_owned(),
            "/Users/developer/Project One/.devcontainer/devcontainer.json".to_owned(),
        )
        .unwrap();
        assert_eq!(unix.local_folder(), "/Users/developer/Project One");

        let unc = DevContainerAttachIdentity::from_label_values(
            r"\\server\share\Project One".to_owned(),
            r"\\server\share\Project One\.devcontainer\devcontainer.json".to_owned(),
        )
        .unwrap();
        assert_eq!(unc.local_folder(), r"\\server\share\Project One");
    }

    #[test]
    fn recorded_dev_container_attach_identity_rejects_non_absolute_or_unnormalized_paths() {
        let invalid = [
            ("relative", "relative/.devcontainer/devcontainer.json"),
            (r"d:relative", r"d:relative\.devcontainer\devcontainer.json"),
            (
                r"D:\Projects\Project",
                r"D:\Projects\Project\.devcontainer\devcontainer.json",
            ),
            (
                "/Users/developer/./Project",
                "/Users/developer/./Project/.devcontainer/devcontainer.json",
            ),
            (
                "/Users/developer/../Project",
                "/Users/developer/../Project/.devcontainer/devcontainer.json",
            ),
            (
                "/Users//developer/Project",
                "/Users//developer/Project/.devcontainer/devcontainer.json",
            ),
            (
                r"/Users\developer\Project",
                r"/Users\developer\Project/.devcontainer/devcontainer.json",
            ),
            (
                r"d:\Projects\.\Project",
                r"d:\Projects\.\Project\.devcontainer\devcontainer.json",
            ),
            (
                r"d:\Projects\..\Project",
                r"d:\Projects\..\Project\.devcontainer\devcontainer.json",
            ),
            (
                r"d:\Projects\\Project",
                r"d:\Projects\\Project\.devcontainer\devcontainer.json",
            ),
            (
                r"\\?\d:\Projects\Project",
                r"\\?\d:\Projects\Project\.devcontainer\devcontainer.json",
            ),
            (
                r"d:\Projects\Project",
                "d:\\Projects\\Project/.devcontainer/devcontainer.json",
            ),
        ];
        for (local_folder, config_file) in invalid {
            assert!(
                DevContainerAttachIdentity::from_label_values(
                    local_folder.to_owned(),
                    config_file.to_owned(),
                )
                .is_err(),
                "unexpectedly accepted {local_folder:?} with {config_file:?}"
            );
        }
    }

    #[test]
    fn engine_authority_is_explicit_and_bound_to_one_target() {
        let selected = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let other = DockerTarget::new(DockerProduct::DockerDesktop, "another-context").unwrap();
        let authority = DockerEngineAuthorityRequest::new(
            DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(
                &selected,
            )),
            DockerPrivateEngineRequest::deny(),
            &selected,
        )
        .unwrap();
        assert!(authority.validate_for(&selected).is_ok());
        assert!(authority.validate_for(&other).is_err());
        assert!(DockerPrivateEngineRequest::allow(DockerEngineDurability::NotApplicable).is_err());
    }

    #[test]
    fn private_engine_plan_is_immutable_and_exact() {
        let image = ContainerImage::new(format!(
            "docker.io/library/docker@sha256:{}",
            "b".repeat(64)
        ))
        .unwrap();
        let plan = DockerPrivateEnginePlan::docker_desktop_rootless_dind(
            image,
            "overlayfs",
            Some("io.containerd.snapshotter.v1".to_owned()),
        )
        .unwrap();
        assert!(plan.validate().is_ok());
        let mut widened = plan.clone();
        widened.requirements.privileged = false;
        assert!(widened.validate().is_err());
        assert!(
            DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                ContainerImage::new(format!("sha256:{}", "c".repeat(64))).unwrap(),
                "contains spaces",
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn runtime_security_contract_defaults_restrictively_and_rejects_smuggled_authority() {
        let restrictive = DockerRuntimeSecurityIntent::default();
        assert!(restrictive.is_restrictive());
        assert!(restrictive.validate().is_ok());
        assert_eq!(
            serde_json::to_value(&restrictive).unwrap(),
            serde_json::json!({
                "privileged": false,
                "noNewPrivileges": true,
                "capabilityAdd": [],
                "capabilityDrop": ["ALL"],
                "seccomp": {"mode": "runtime-default"},
                "userNamespace": "runtime-default",
                "hostNamespaces": [],
                "sysPtrace": false
            })
        );

        for capability in ["ALL", "SYS_PTRACE", "net_admin", "1CAP", "_CAP", ""] {
            let mut invalid = restrictive.clone();
            invalid.capability_add.insert(capability.to_owned());
            assert!(invalid.validate().is_err(), "accepted {capability:?}");
        }
        let mut conflicting = restrictive.clone();
        conflicting.capability_add.insert("NET_ADMIN".to_owned());
        conflicting.capability_drop.insert("NET_ADMIN".to_owned());
        assert!(conflicting.validate().is_err());

        let mut unacknowledged = restrictive;
        unacknowledged.seccomp = DockerSeccompIntent::Unconfined {
            acknowledged: false,
        };
        assert!(unacknowledged.validate().is_err());

        let custom = DockerSeccompIntent::Custom {
            profile_digest: Digest::of_text("profile"),
        };
        let custom = serde_json::to_value(custom).unwrap();
        assert!(custom.get("profileDigest").is_some());
        assert!(custom.get("profile_digest").is_none());
    }

    #[test]
    fn gpu_contract_requires_unique_nonempty_grants_without_raw_device_ids() {
        let grant = DockerGpuIntent {
            grant_id: Id::new("gpu-grant-1").unwrap(),
            vendor: DockerGpuVendor::Nvidia,
            selection: DockerGpuSelection::Specific {
                device_handles: BTreeSet::from(["opaque-device-1".to_owned()]),
            },
            functions: BTreeSet::from([DockerGpuFunction::Compute, DockerGpuFunction::Utility]),
        };
        assert!(grant.validate().is_ok());
        let serialized = serde_json::to_value(&grant).unwrap();
        assert_eq!(
            serialized["selection"]["deviceHandles"][0],
            "opaque-device-1"
        );
        assert!(serialized.get("deviceIds").is_none());

        let mut empty_selection = grant.clone();
        empty_selection.selection = DockerGpuSelection::Specific {
            device_handles: BTreeSet::new(),
        };
        assert!(empty_selection.validate().is_err());
        let mut empty_functions = grant;
        empty_functions.functions.clear();
        assert!(empty_functions.validate().is_err());
    }
}
