//! Provider observations preserve unknown facts and bind evidence to one boot.
//! IFC-BACKEND-KUBERNETES-PROVIDER-001 / TC-CON-BACKEND-KUBERNETES-001.
use crate::{
    Deployment, ImagePin, KubernetesError, KubernetesReason, NamespaceBinding, ObjectUid,
    ResourceHandle, ResourceKind, ResourceScope, resources::present,
};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::DeletionOutcome,
    configuration::Digest,
    environment::EnvironmentInstanceId,
    host_control::Id,
    network_control::{
        KubernetesNetworkObservation, KubernetesNetworkRole, KubernetesPolicyServices,
        KubernetesProgramDisposition, KubernetesProgramState, Timestamp,
    },
};

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StateIncompatible,
        "provider observation is incomplete, inconsistent or outside its contract",
    )
}

fn bounded(value: &str, maximum: usize) -> bool {
    (1..=maximum).contains(&value.chars().count())
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PrimaryObservationVersion {
    #[serde(rename = "spacesuit.kubernetes-primary-observation/v1")]
    V1,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PrimaryObservationKind {
    #[serde(rename = "primary-process-observation")]
    PrimaryProcessObservation,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrimaryProcess {
    pub pid: u64,
    pub start_time_ticks: u64,
    pub runtime_artifact_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrimaryProcessObservation {
    pub schema_version: PrimaryObservationVersion,
    pub kind: PrimaryObservationKind,
    pub pod_uid: ObjectUid,
    pub container_id: String,
    pub admission_nonce_digest: Digest,
    pub supervisor_identity_digest: Digest,
    pub complete: bool,
    pub observed_at: Timestamp,
    pub app_server_processes: Vec<PrimaryProcess>,
}

impl PrimaryProcessObservation {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        if !bounded(&self.container_id, 256)
            || self.app_server_processes.len() > 1
            || self
                .app_server_processes
                .iter()
                .any(|process| process.pid == 0 || process.start_time_ticks == 0)
        {
            return Err(invalid());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StorageState {
    Bound,
    Pending,
    Unverifiable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StorageFilesystem {
    Ext4,
    Xfs,
    OtherQualified,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StorageWriterState {
    Exclusive,
    Quiesced,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StorageObservation {
    pub scope: ResourceScope,
    pub claim_uid: ObjectUid,
    pub volume_name: String,
    pub state: StorageState,
    pub filesystem: StorageFilesystem,
    pub qualification_digest: Digest,
    pub idmapped_mount: bool,
    pub writer_state: StorageWriterState,
}

impl StorageObservation {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        let valid_name = !self.volume_name.is_empty()
            && self.volume_name.len() <= 253
            && self.volume_name.split('.').all(|label| {
                !label.is_empty()
                    && label.as_bytes()[0].is_ascii_alphanumeric()
                    && label.as_bytes()[label.len() - 1].is_ascii_alphanumeric()
                    && label.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
                    })
            });
        if valid_name { Ok(()) } else { Err(invalid()) }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PrivilegeMode {
    Default,
    Strong,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrimarySecurityObservation {
    pub mode: PrivilegeMode,
    pub uid: u32,
    pub gid: u32,
    pub host_users: bool,
    pub agent_elevation: bool,
    pub no_new_privileges: bool,
    pub effective_capabilities: Vec<String>,
    pub permitted_capabilities: Vec<String>,
    pub bounding_capabilities: Vec<String>,
    pub qualification_digest: Digest,
    pub sandbox_profile_digest: Digest,
}

impl PrimarySecurityObservation {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        let sets = [
            &self.effective_capabilities,
            &self.permitted_capabilities,
            &self.bounding_capabilities,
        ];
        if self.uid != 1000
            || self.gid != 1000
            || self.host_users
            || sets.iter().any(|set| {
                set.len() > 8
                    || set.iter().enumerate().any(|(index, capability)| {
                        !crate::installation::DEFAULT_CAPABILITIES.contains(&capability.as_str())
                            || set[..index].contains(capability)
                    })
            })
            || self.agent_elevation
                && (self.mode != PrivilegeMode::Default || self.no_new_privileges)
            || !self.agent_elevation
                && (!self.no_new_privileges || sets.iter().any(|set| !set.is_empty()))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TerminationState {
    Running,
    Terminating,
    Confirmed,
    Fenced,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PhysicalObservation {
    pub pod_uid: ObjectUid,
    pub container_id: String,
    pub node_name: String,
    pub restart_count: u32,
    pub image_digest: ImagePin,
    pub runtime_artifact_digest: Digest,
    pub session: EnvironmentInstanceId,
    pub environment_generation: u32,
    pub app_server_process_generation: u32,
    pub primary: PrimaryProcessObservation,
    pub storage: Vec<StorageObservation>,
    pub network: KubernetesNetworkObservation,
    pub termination: TerminationState,
    pub observed_at: Timestamp,
    pub security: PrimarySecurityObservation,
}

impl PhysicalObservation {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        self.image_digest.validate()?;
        self.primary.validate()?;
        self.security.validate()?;
        self.network.validate().map_err(|_| invalid())?;
        let target = &self.network.binding.target;
        if !bounded(&self.container_id, 256)
            || !bounded(&self.node_name, 253)
            || self.restart_count > i32::MAX as u32
            || !(1..=i32::MAX as u32).contains(&self.environment_generation)
            || self.app_server_process_generation > i32::MAX as u32
            || self.app_server_process_generation == 0
                && !self.primary.app_server_processes.is_empty()
            || !(1..=3).contains(&self.storage.len())
            || self
                .storage
                .iter()
                .filter(|value| value.scope == ResourceScope::Environment)
                .count()
                != 1
            || self.storage.iter().enumerate().any(|(index, value)| {
                !matches!(
                    value.scope,
                    ResourceScope::Environment
                        | ResourceScope::Workspace
                        | ResourceScope::CodexHome
                ) || value.validate().is_err()
                    || self.storage[..index].contains(value)
            })
            || self.pod_uid != self.primary.pod_uid
            || self.container_id != self.primary.container_id
            || self.pod_uid.as_str() != target.pod_uid.as_str()
            || Some(self.container_id.as_str()) != target.container_id.as_deref()
            || self.node_name != target.node_name
            || Some(self.restart_count) != target.restart_count
            || Some(&self.primary.admission_nonce_digest) != target.admission_nonce_digest.as_ref()
            || Some(&self.primary.supervisor_identity_digest)
                != target.supervisor_identity_digest.as_ref()
            || target.role != KubernetesNetworkRole::Environment
            || self.security.mode == PrivilegeMode::Strong
                && self.network.binding.bindings.policy.is_none()
        {
            return Err(invalid());
        }
        Ok(())
    }

    /// Complete protection and storage evidence for this admitted boot, including
    /// the interval before its first managed child starts.
    pub(crate) fn supports_boot_admission(&self) -> bool {
        self.termination == TerminationState::Running
            && self.primary.complete
            && self.storage.iter().all(|value| {
                value.state == StorageState::Bound
                    && value.idmapped_mount
                    && value.writer_state == StorageWriterState::Exclusive
            })
            && self.network.program_state == KubernetesProgramState::Matched
            && self.network.program_disposition == KubernetesProgramDisposition::Installed
            && (self.security.mode != PrivilegeMode::Strong
                || self.network.policy_services == KubernetesPolicyServices::Healthy)
    }

    /// Necessary physical evidence; the lifecycle additionally verifies the
    /// actual session handshake before publishing application readiness.
    pub(crate) fn supports_readiness(&self) -> bool {
        self.supports_boot_admission()
            && self.app_server_process_generation > 0
            && self.primary.app_server_processes.len() == 1
            && self.primary.app_server_processes[0].runtime_artifact_digest
                == self.runtime_artifact_digest
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ProviderResponseKind {
    #[serde(rename = "kubernetes-response")]
    KubernetesResponse,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObservationState {
    Present,
    Absent,
    Pending,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesDeletionObservation {
    pub resource: ResourceHandle,
    pub outcome: DeletionOutcome,
    pub observed_at: Timestamp,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesProviderResponseExtension {
    pub kind: ProviderResponseKind,
    pub runtime_id: Id,
    pub namespace: NamespaceBinding,
    pub observation: ObservationState,
    pub resources: Vec<ResourceHandle>,
    pub application_ready: bool,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<KubernetesReason>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub physical: Option<PhysicalObservation>,
    pub deletions: Vec<KubernetesDeletionObservation>,
}

impl KubernetesProviderResponseExtension {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        Id::new(self.runtime_id.as_str()).map_err(|_| invalid())?;
        if self.resources.len() > 256 || self.deletions.len() > 256 {
            return Err(invalid());
        }
        for handle in self
            .resources
            .iter()
            .chain(self.deletions.iter().map(|value| &value.resource))
        {
            handle.validate()?;
            if handle.runtime_id != self.runtime_id || handle.namespace_uid != self.namespace.uid {
                return Err(invalid());
            }
        }
        if self
            .deletions
            .iter()
            .enumerate()
            .any(|(index, value)| self.deletions[..index].contains(value))
        {
            return Err(invalid());
        }
        if let Some(physical) = &self.physical {
            physical.validate()?;
            let target = &physical.network.binding.target;
            if target.runtime_id.as_str() != self.runtime_id.as_str()
                || target.workload_namespace_uid.as_str() != self.namespace.uid.as_str()
            {
                return Err(invalid());
            }
        }
        if self.application_ready
            && (self.observation != ObservationState::Present
                || !self
                    .physical
                    .as_ref()
                    .is_some_and(PhysicalObservation::supports_readiness))
        {
            return Err(invalid());
        }
        Ok(())
    }

    /// Bind API/engine evidence to the current installation and owned claims.
    /// This validates evidence already obtained; it performs no discovery.
    pub fn validate_for(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        self.validate()?;
        if self.runtime_id != deployment.runtime_id
            || self.namespace != deployment.workload_namespace
        {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "provider observation belongs to another installation",
            ));
        }
        if let Some(physical) = &self.physical
            && (physical.security.qualification_digest
                != deployment.default_runtime.qualification_digest
                || physical.security.sandbox_profile_digest
                    != deployment.default_runtime.seccomp.profile_digest
                || physical.network.binding.engine.namespace_uid.as_str()
                    != deployment.network_engine.namespace.uid.as_str()
                || physical.storage.iter().any(|storage| {
                    storage.qualification_digest != deployment.default_runtime.qualification_digest
                        || !self.resources.iter().any(|handle| {
                            handle.kind == ResourceKind::PersistentVolumeClaim
                                && handle.uid == storage.claim_uid
                                && handle.scope == storage.scope
                                && handle.owner.environment_id.as_str()
                                    == physical.network.binding.target.environment_id.as_str()
                        })
                }))
        {
            return Err(invalid());
        }
        Ok(())
    }
}
