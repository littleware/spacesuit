//! Exact owned sets persisted by the shared Controller, not another store.
use super::*;
use crate::{
    KubernetesProviderResponseExtension, KubernetesTarget, PhysicalObservation, PrivilegeMode,
    TerminationState,
};
use spacesuit_core::{
    backend::{
        ContainerImage, RuntimeRadioSshEndpoint, RuntimeResources, RuntimeSshEndpoint,
        RuntimeTarget,
    },
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::{AdmissionObservation, AdmissionSnapshot, HostControlError, OwnershipProof},
    network_control::{
        GovernedOrigin, NetworkId, NetworkProvider, OriginClass, PrivateControlIngress,
        QuiesceState,
    },
    operations::{
        DestructivePreview, DurabilityDecision, DurabilityDisposition, DurabilityScope,
        ResourceActivity, ResourceObservation,
    },
};

/// Physical handles and the last observation of an environment. The owned
/// StatefulSet identifies retained compute; exact Pod and boot receipts fence
/// every execution and network operation across ordinary Pod replacement.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct KubernetesResourceSet {
    #[serde(flatten)]
    record: Record,
    #[serde(skip)]
    primary_ownership: OwnershipProof,
    #[serde(skip)]
    compute_instance_id: Option<Id>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Record {
    target: KubernetesTarget,
    environment_instance_id: EnvironmentInstanceId,
    workspace_id: Id,
    creation_nonce: Id,
    image: ContainerImage,
    runtime_user: Id,
    mode: PrivilegeMode,
    resources: Vec<ResourceHandle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    retired_claims: Vec<ResourceHandle>,
    termination: TerminationState,
    application_ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    physical: Option<PhysicalObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    admission: Option<AdmissionSnapshot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runtime_artifact_digest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    policy_network: Option<spacesuit_core::network_control::KubernetesNetworkObservation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    network_targets: Vec<RetainedNetworkTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    private_control_ingress: Option<PrivateControlIngress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    workspace: Option<WorkspaceProgress>,
}

/// The existing Controller journal pins acquisition before Git can create a
/// checkout. Ready work bypasses acquisition even when configuration changes.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct WorkspaceProgress {
    pub plan: spacesuit_core::workspace::WorkspacePlan,
    pub phase: WorkspacePhase,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum WorkspacePhase {
    Acquiring,
    Publishing,
    Ready,
}

/// Retain the exact target before Apply, including when its reply is lost.
/// This is private Controller progress, never an installed-rule observation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RetainedNetworkTarget {
    pub target: spacesuit_core::network_control::KubernetesNetworkTarget,
    pub engine_pod: crate::ObjectName,
    pub engine_uid: crate::ObjectUid,
}

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ResourceConflict,
        "owned resources do not describe one exact environment",
    )
}

impl KubernetesResourceSet {
    #[allow(clippy::too_many_arguments)] // One captured environment and its physical observation.
    pub fn from_observation(
        target: KubernetesTarget,
        environment_instance_id: EnvironmentInstanceId,
        workspace_id: Id,
        creation_nonce: Id,
        image: ContainerImage,
        runtime_user: Id,
        mode: PrivilegeMode,
        response: KubernetesProviderResponseExtension,
        private_control_ingress: Option<PrivateControlIngress>,
    ) -> Result<Self, KubernetesError> {
        response.validate()?;
        if response.runtime_id != *target.runtime_id()
            || response.namespace != *target.workload_namespace()
        {
            return Err(invalid());
        }
        Self::from_record(Record {
            target,
            environment_instance_id,
            workspace_id,
            creation_nonce,
            image,
            runtime_user,
            mode,
            resources: response.resources,
            retired_claims: Vec::new(),
            termination: response
                .physical
                .as_ref()
                .map_or(TerminationState::Unknown, |value| value.termination),
            runtime_artifact_digest: response
                .physical
                .as_ref()
                .map(|physical| physical.runtime_artifact_digest.clone()),
            physical: response.physical,
            admission: None,
            policy_network: None,
            network_targets: Vec::new(),
            application_ready: response.application_ready,
            private_control_ingress,
            workspace: None,
        })
    }

    fn from_record(record: Record) -> Result<Self, KubernetesError> {
        Id::new(record.creation_nonce.as_str()).map_err(|_| invalid())?;
        Id::new(record.workspace_id.as_str()).map_err(|_| invalid())?;
        Id::new(record.runtime_user.as_str()).map_err(|_| invalid())?;
        ContainerImage::new(record.image.as_str()).map_err(|_| invalid())?;
        if let Some(workspace) = &record.workspace {
            if workspace.plan.workspace_id() != record.workspace_id.as_str() {
                return Err(invalid());
            }
            spacesuit_core::workspace::WorkspaceContract::from_json(
                serde_json::to_value(&workspace.plan).map_err(|_| invalid())?,
            )
            .map_err(|_| invalid())?;
        }
        if record.resources.len() + record.retired_claims.len() > 256
            || record.retired_claims.len() > 2
            || record.runtime_user.as_str().contains(['.', ':'])
            || record.retired_claims.iter().any(|claim| {
                claim.kind != ResourceKind::PersistentVolumeClaim
                    || !matches!(
                        claim.scope,
                        ResourceScope::Workspace | ResourceScope::CodexHome
                    )
            })
        {
            return Err(invalid());
        }
        let primary = record
            .resources
            .iter()
            .find(|handle| {
                handle.kind == ResourceKind::Pod && handle.scope == ResourceScope::Compute
            })
            .ok_or_else(invalid)?;
        if derive_environment_id(
            primary.owner.project_id.as_str(),
            &record.environment_instance_id,
        )
        .map_err(|_| invalid())?
            != primary.owner.environment_id.as_str()
        {
            return Err(invalid());
        }
        let owned: Vec<_> = record
            .resources
            .iter()
            .chain(&record.retired_claims)
            .collect();
        for (index, handle) in owned.iter().enumerate() {
            handle.validate()?;
            if handle.runtime_id != *record.target.runtime_id()
                || handle.namespace_uid != record.target.workload_namespace().uid
                || handle.owner.project_id != primary.owner.project_id
                || handle.owner.environment_id != primary.owner.environment_id
                || owned[..index].iter().any(|prior| {
                    prior.uid == handle.uid
                        || prior.kind == handle.kind && prior.name == handle.name
                        || prior.kind == handle.kind && prior.scope == handle.scope
                })
            {
                return Err(invalid());
            }
        }
        for (kind, scope) in [
            (ResourceKind::StatefulSet, ResourceScope::Compute),
            (
                ResourceKind::PersistentVolumeClaim,
                ResourceScope::Environment,
            ),
            (ResourceKind::Service, ResourceScope::SessionService),
        ] {
            if !record
                .resources
                .iter()
                .any(|handle| handle.kind == kind && handle.scope == scope)
            {
                return Err(invalid());
            }
        }
        let policy = [
            ResourceScope::PolicyPod,
            ResourceScope::PolicyService,
            ResourceScope::PolicyConfig,
        ];
        if policy.iter().any(|scope| {
            record.resources.iter().any(|handle| handle.scope == *scope)
                != (record.mode == PrivilegeMode::Strong)
        }) {
            return Err(invalid());
        }
        if let Some(physical) = &record.physical {
            physical.validate()?;
            let policy_matches = match &physical.network.binding.bindings.policy {
                Some(policy) => [
                    (ResourceScope::PolicyPod, policy.policy_pod_uid.as_str()),
                    (ResourceScope::PolicyService, policy.service_uid.as_str()),
                ]
                .into_iter()
                .all(|(scope, uid)| {
                    record
                        .resources
                        .iter()
                        .any(|handle| handle.scope == scope && handle.uid.as_str() == uid)
                }),
                None => record.mode == PrivilegeMode::Default,
            };
            if physical.pod_uid != primary.uid
                || !policy_matches
                || physical.session != record.environment_instance_id
                || physical.termination != record.termination
                || physical.security.mode != record.mode
                || physical.image_digest.as_str() != record.image.as_str()
                || physical.network.binding.target.environment_id.as_str()
                    != primary.owner.environment_id.as_str()
                || physical.network.binding.target.runtime_id.as_str()
                    != record.target.runtime_id().as_str()
                || physical
                    .network
                    .binding
                    .target
                    .workload_namespace_uid
                    .as_str()
                    != record.target.workload_namespace().uid.as_str()
                || physical.network.binding.engine.namespace_uid.as_str()
                    != record.target.engine_namespace().uid.as_str()
                || physical.storage.iter().any(|storage| {
                    !record.resources.iter().any(|handle| {
                        handle.scope == storage.scope && handle.uid == storage.claim_uid
                    })
                })
            {
                return Err(invalid());
            }
        } else if record.termination == TerminationState::Running {
            return Err(invalid());
        }
        if let Some(admission) = &record.admission {
            admission.validate().map_err(|_| invalid())?;
            if let Some(quiescence) = &admission.quiescence {
                quiescence
                    .proof
                    .validate_for(&quiescence.request)
                    .map_err(|_| invalid())?;
                if admission.observation != AdmissionObservation::Revoked
                    || quiescence.request.origins
                        != admission_origins(&primary.owner.environment_id)
                {
                    return Err(invalid());
                }
            }
            if admission.observation != AdmissionObservation::Revoked
                && record.physical.as_ref().is_some_and(|physical| {
                    admission.binding.admission_nonce_digest
                        != physical.primary.admission_nonce_digest
                        || admission.binding.supervisor_identity_digest
                            != physical.primary.supervisor_identity_digest
                        || admission.binding.network_namespace_identity_digest
                            != physical
                                .network
                                .binding
                                .target
                                .network_namespace_identity_digest
                })
                || record.physical.is_none()
                    && admission.observation != AdmissionObservation::Stopped
                    && !(admission.observation == AdmissionObservation::Revoked
                        && matches!(
                            record.termination,
                            TerminationState::Confirmed | TerminationState::Fenced
                        )
                        && admission.quiescence.as_ref().is_some_and(|quiescence| {
                            quiescence.proof.state == QuiesceState::Stopped
                        }))
            {
                return Err(invalid());
            }
        }
        if record.network_targets.len() > 2 {
            return Err(invalid());
        }
        for (index, retained) in record.network_targets.iter().enumerate() {
            let target = &retained.target;
            target.validate().map_err(|_| invalid())?;
            if target.runtime_id.as_str() != record.target.runtime_id().as_str()
                || target.workload_namespace_uid != record.target.workload_namespace().uid.as_str()
                || target.environment_id.as_str() != primary.owner.environment_id.as_str()
                || target.container_id.is_none()
                || target.admission_nonce_digest.is_none()
                || record.network_targets[..index]
                    .iter()
                    .any(|prior| prior.target.role == target.role)
                || !record.resources.iter().any(|handle| {
                    handle.kind == ResourceKind::Pod
                        && handle.uid.as_str() == target.pod_uid
                        && handle.scope == match target.role {
                            spacesuit_core::network_control::KubernetesNetworkRole::Environment => {
                                ResourceScope::Compute
                            }
                            spacesuit_core::network_control::KubernetesNetworkRole::Policy => {
                                ResourceScope::PolicyPod
                            }
                        }
                })
            {
                return Err(invalid());
            }
        }
        if let Some(network) = &record.policy_network {
            network.validate().map_err(|_| invalid())?;
            let target = &network.binding.target;
            if record.mode != PrivilegeMode::Strong
                || target.role != spacesuit_core::network_control::KubernetesNetworkRole::Policy
                || target.runtime_id.as_str() != record.target.runtime_id().as_str()
                || target.workload_namespace_uid != record.target.workload_namespace().uid.as_str()
                || target.environment_id.as_str() != primary.owner.environment_id.as_str()
                || !record.resources.iter().any(|handle| {
                    handle.scope == ResourceScope::PolicyPod
                        && handle.uid.as_str() == target.pod_uid
                })
                || record.physical.as_ref().is_some_and(|physical| {
                    physical.network.binding.bindings.policy != network.binding.bindings.policy
                })
            {
                return Err(invalid());
            }
        }
        if record.application_ready
            && !record.physical.as_ref().is_some_and(|physical| {
                physical.supports_readiness()
                    && record
                        .resources
                        .iter()
                        .filter(|handle| handle.kind == ResourceKind::PersistentVolumeClaim)
                        .all(|handle| {
                            physical.storage.iter().any(|storage| {
                                storage.claim_uid == handle.uid && storage.scope == handle.scope
                            })
                        })
            })
        {
            return Err(invalid());
        }
        let primary_ownership = record
            .resources
            .iter()
            .find(|handle| {
                handle.kind == ResourceKind::StatefulSet && handle.scope == ResourceScope::Compute
            })
            .ok_or_else(invalid)?
            .ownership_proof(&record.creation_nonce)?;
        let compute_instance_id = record
            .physical
            .as_ref()
            .map(|physical| {
                let digest = Digest::of_json(&serde_json::json!({
                    "podUid": physical.pod_uid,
                    "containerId": physical.container_id,
                    "restartCount": physical.restart_count,
                    "admissionNonceDigest": physical.primary.admission_nonce_digest,
                }))
                .map_err(|_| invalid())?;
                Id::new(format!("boot-{}", &digest.as_str()[7..])).map_err(|_| invalid())
            })
            .transpose()?;
        Ok(Self {
            record,
            primary_ownership,
            compute_instance_id,
        })
    }

    pub fn target(&self) -> &KubernetesTarget {
        &self.record.target
    }

    pub fn workspace_id(&self) -> &Id {
        &self.record.workspace_id
    }

    pub(crate) fn workspace_progress(&self) -> Option<&WorkspaceProgress> {
        self.record.workspace.as_ref()
    }

    pub(crate) fn with_workspace_progress(
        mut self,
        progress: Option<WorkspaceProgress>,
    ) -> Result<Self, KubernetesError> {
        self.record.workspace = progress;
        Self::from_record(self.record)
    }

    pub fn handles(&self) -> &[ResourceHandle] {
        &self.record.resources
    }

    pub(crate) fn retired_claims(&self) -> &[ResourceHandle] {
        &self.record.retired_claims
    }

    pub(crate) fn owned_handles(&self) -> impl Iterator<Item = &ResourceHandle> {
        self.handles().iter().chain(self.retired_claims())
    }

    pub(crate) fn with_retired_claims(
        mut self,
        claims: Vec<ResourceHandle>,
    ) -> Result<Self, KubernetesError> {
        self.record.retired_claims = claims;
        Self::from_record(self.record)
    }
    pub fn physical(&self) -> Option<&PhysicalObservation> {
        self.record.physical.as_ref()
    }

    pub(crate) fn with_admission(
        mut self,
        admission: Option<AdmissionSnapshot>,
    ) -> Result<Self, KubernetesError> {
        self.record.admission = admission;
        Self::from_record(self.record)
    }

    pub(crate) fn with_network_observation(
        mut self,
        network: spacesuit_core::network_control::KubernetesNetworkObservation,
    ) -> Result<Self, KubernetesError> {
        match network.binding.target.role {
            spacesuit_core::network_control::KubernetesNetworkRole::Environment => {
                self.record.physical.as_mut().ok_or_else(invalid)?.network = network;
            }
            spacesuit_core::network_control::KubernetesNetworkRole::Policy => {
                self.record.policy_network = Some(network);
            }
        }
        self.record.application_ready = false;
        Self::from_record(self.record)
    }

    pub fn mode(&self) -> PrivilegeMode {
        self.record.mode
    }

    pub(crate) fn runtime_artifact_digest(&self) -> Option<&Digest> {
        self.record.runtime_artifact_digest.as_ref()
    }

    pub(crate) fn policy_network(
        &self,
    ) -> Option<&spacesuit_core::network_control::KubernetesNetworkObservation> {
        self.record.policy_network.as_ref()
    }

    pub(crate) fn with_policy_network(
        mut self,
        network: spacesuit_core::network_control::KubernetesNetworkObservation,
    ) -> Result<Self, KubernetesError> {
        self.record.policy_network = Some(network);
        Self::from_record(self.record)
    }

    pub fn application_ready(&self) -> bool {
        self.record.application_ready
    }

    pub(crate) fn network_targets(&self) -> &[RetainedNetworkTarget] {
        &self.record.network_targets
    }

    pub(crate) fn with_network_targets(
        mut self,
        targets: Vec<RetainedNetworkTarget>,
    ) -> Result<Self, KubernetesError> {
        self.record.network_targets = targets;
        Self::from_record(self.record)
    }

    pub(crate) fn observed(
        &self,
        response: KubernetesProviderResponseExtension,
    ) -> Result<Self, KubernetesError> {
        let mut next = Self::from_observation(
            self.target().clone(),
            self.record.environment_instance_id.clone(),
            self.record.workspace_id.clone(),
            self.record.creation_nonce.clone(),
            self.record.image.clone(),
            self.record.runtime_user.clone(),
            self.record.mode,
            response,
            self.record.private_control_ingress.clone(),
        )?;
        next.record.policy_network = self
            .record
            .policy_network
            .as_ref()
            .filter(|network| {
                next.record.resources.iter().any(|handle| {
                    handle.scope == ResourceScope::PolicyPod
                        && handle.uid.as_str() == network.binding.target.pod_uid
                })
            })
            .cloned();
        if next.record.runtime_artifact_digest.is_none() {
            next.record.runtime_artifact_digest = self.record.runtime_artifact_digest.clone();
        }
        next.record.network_targets = self
            .record
            .network_targets
            .iter()
            .filter(|retained| {
                next.record.resources.iter().any(|handle| {
                    handle.kind == ResourceKind::Pod
                        && handle.uid.as_str() == retained.target.pod_uid
                })
            })
            .cloned()
            .collect();
        next.record.retired_claims = self.record.retired_claims.clone();
        next.record.workspace = self.record.workspace.clone();
        if next.compute_instance_id.is_some()
            && next.compute_instance_id == self.compute_instance_id
        {
            next.record.admission = self.record.admission.clone();
        }
        Self::from_record(next.record)
    }

    fn handle(&self, kind: ResourceKind, scope: ResourceScope) -> &ResourceHandle {
        self.record
            .resources
            .iter()
            .find(|handle| handle.kind == kind && handle.scope == scope)
            .expect("validated owned set contains its required handle")
    }
}

impl<'de> Deserialize<'de> for KubernetesResourceSet {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_record(Record::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl RuntimeResources for KubernetesResourceSet {
    type Target = KubernetesTarget;
    type ResponseExtension = KubernetesProviderResponseExtension;
    type Discovery = crate::KubernetesDiscovery;
    type InventoryObservation = PhysicalObservation;

    fn inventory_observation(&self) -> Option<PhysicalObservation> {
        self.physical().cloned()
    }
    fn with_observation(
        &self,
        response: &Self::ResponseExtension,
    ) -> Result<Self, HostControlError> {
        self.observed(response.clone()).map_err(Into::into)
    }
    fn admission_snapshot(&self) -> Option<&AdmissionSnapshot> {
        self.record.admission.as_ref()
    }
    fn protection_requires_stop(&self) -> bool {
        self.admission_snapshot()
            .is_some_and(|snapshot| snapshot.observation == AdmissionObservation::Revoked)
            || self
                .physical()
                .map(|physical| &physical.network)
                .into_iter()
                .chain(self.policy_network())
                .any(|network| {
                    network.program_state
                        == spacesuit_core::network_control::KubernetesProgramState::Mismatched
                })
    }
    fn admission_origins(&self) -> Vec<spacesuit_core::network_control::GovernedOrigin> {
        admission_origins(self.environment_id())
    }
    fn target_fingerprint(&self) -> &Digest {
        self.target().fingerprint()
    }
    fn defers_runtime_activation(&self) -> bool {
        self.record.mode == PrivilegeMode::Strong
    }
    fn requires_native_lifecycle(&self) -> bool {
        false
    }
    fn has_pending_storage_transfer(&self) -> bool {
        !self.record.retired_claims.is_empty()
    }

    fn validate_removal(&self, preview: &DestructivePreview) -> Result<(), HostControlError> {
        use spacesuit_core::operations::DestructiveOperation;
        let plan = preview
            .plan_fingerprint
            .as_ref()
            .ok_or_else(HostControlError::destructive_refused)?;
        if &spacesuit_core::backend::removal_preview(
            preview.operation,
            self,
            plan,
            preview.selected_scopes.clone(),
        )? != preview
        {
            return Err(HostControlError::destructive_refused());
        }
        let removes_environment = self
            .handles()
            .iter()
            .filter(|handle| {
                handle.kind == ResourceKind::StatefulSet
                    || handle.scope == ResourceScope::Environment
            })
            .any(|handle| {
                preview.selected_candidates().any(|candidate| {
                    candidate.ownership.resource_id.as_str() == handle.uid.as_str()
                })
            });
        if removes_environment
            && !matches!(
                preview.operation,
                DestructiveOperation::Remove | DestructiveOperation::Recreate
            )
        {
            return Err(HostControlError::destructive_refused());
        }
        Ok(())
    }

    fn project_id(&self) -> &Id {
        &self.primary_ownership.owner_id
    }
    fn environment_id(&self) -> &Id {
        &self
            .handle(ResourceKind::Pod, ResourceScope::Compute)
            .owner
            .environment_id
    }
    fn environment_instance_id(&self) -> &EnvironmentInstanceId {
        &self.record.environment_instance_id
    }
    fn creation_nonce(&self) -> &Id {
        &self.record.creation_nonce
    }
    fn image(&self) -> &ContainerImage {
        &self.record.image
    }
    fn runtime_user(&self) -> &Id {
        &self.record.runtime_user
    }
    fn primary_ownership(&self) -> &OwnershipProof {
        &self.primary_ownership
    }
    fn compute_instance_id(&self) -> Option<&Id> {
        self.compute_instance_id.as_ref()
    }
    fn running(&self) -> bool {
        self.record.termination == TerminationState::Running
    }
    fn compute_stopped(&self) -> bool {
        matches!(
            self.record.termination,
            TerminationState::Confirmed | TerminationState::Fenced
        )
    }

    /// Called only after the provider proves ordinary termination or fencing.
    fn record_stopped(&mut self) {
        if let Some(admission) = &mut self.record.admission
            && admission.observation != AdmissionObservation::Revoked
        {
            admission.observation = AdmissionObservation::Stopped;
            admission.observed_at = spacesuit_core::operations::current_timestamp();
        }
        self.record.termination = TerminationState::Confirmed;
        self.record.physical = None;
        self.record.policy_network = None;
        self.record.network_targets.clear();
        self.compute_instance_id = None;
        self.record.application_ready = false;
    }

    fn private_control_ingress(&self) -> Option<&PrivateControlIngress> {
        self.record.private_control_ingress.as_ref()
    }

    fn with_private_control_ingress(&self, ingress: Option<PrivateControlIngress>) -> Self {
        let mut next = self.clone();
        next.record.private_control_ingress = ingress;
        next
    }

    fn radio_ssh_endpoint(&self) -> Result<RuntimeRadioSshEndpoint, HostControlError> {
        Ok(RuntimeRadioSshEndpoint {
            host: format!(
                "{}.{}.svc",
                self.handle(ResourceKind::Service, ResourceScope::SessionService)
                    .name
                    .as_str(),
                self.target().workload_namespace().name.as_str()
            ),
            port: 2222,
            runtime_user: self.runtime_user().clone(),
        })
    }

    fn accepts_ssh_endpoint(&self, endpoint: &RuntimeSshEndpoint) -> bool {
        self.radio_ssh_endpoint().is_ok_and(|expected| {
            endpoint.runtime_user == expected.runtime_user
                && endpoint.host_address == expected.host
                && endpoint.host_port == expected.port
        })
    }

    fn identity_fingerprint(&self) -> Result<Digest, HostControlError> {
        let mut receipts = self
            .handles()
            .iter()
            // Pod lifetimes are pinned in physical observations. The owning
            // workload, claims, Services and immutable configuration survive
            // Pod replacement. Explicit reconfiguration may replace owned
            // configuration and advances this realization's fingerprint.
            .filter(|handle| handle.kind != ResourceKind::Pod)
            .map(|handle| handle.ownership_proof(self.creation_nonce()))
            .collect::<Result<Vec<_>, _>>()?;
        receipts.sort_by(|left, right| left.resource_id.cmp(&right.resource_id));
        Digest::of_json(&serde_json::json!({
            "target": self.target().fingerprint(),
            "session": self.environment_instance_id(),
            "image": self.image(),
            "runtimeUser": self.runtime_user(),
            "workspaceId": self.workspace_id(),
            "mode": self.record.mode,
            "resources": receipts,
            "privateControlIngress": self.private_control_ingress(),
        }))
        .map_err(|_| HostControlError::provider_contract_mismatch())
    }

    fn lineage_matches(&self, next: &Self, cleanup: Option<&DestructivePreview>) -> bool {
        let removed = |handle: &ResourceHandle| {
            handle
                .ownership_proof(self.creation_nonce())
                .is_ok_and(|ownership| {
                    cleanup.is_some_and(|preview| {
                        preview
                            .selected_candidates()
                            .any(|candidate| candidate.ownership == ownership)
                    })
                })
        };
        let workload = self.handle(ResourceKind::StatefulSet, ResourceScope::Compute);
        let next_workload = next.handle(ResourceKind::StatefulSet, ResourceScope::Compute);
        let recreated = removed(workload);
        let reconfigured = workload.uid == next_workload.uid
            && workload.name == next_workload.name
            && workload.intent_digest != next_workload.intent_digest;
        if self.target().fingerprint() != next.target().fingerprint()
            || self.project_id() != next.project_id()
            || self.environment_id() != next.environment_id()
            || self.environment_instance_id() != next.environment_instance_id()
            || self.workspace_id() != next.workspace_id()
            || self.creation_nonce() != next.creation_nonce()
            || self.runtime_user() != next.runtime_user()
            || self.private_control_ingress() != next.private_control_ingress() && !reconfigured
            || self.image() != next.image() && !(recreated || reconfigured)
            || self.record.mode != next.record.mode && !(recreated || reconfigured)
        {
            return false;
        }
        // A selected scope alone is insufficient: the preview may retain the
        // StatefulSet and disk because an embedded data scope was not selected.
        self.handles().iter().all(|handle| {
            let successor = next
                .handles()
                .iter()
                .find(|candidate| candidate.kind == handle.kind && candidate.scope == handle.scope);
            if removed(handle) {
                return true;
            }
            let policy = matches!(
                handle.scope,
                ResourceScope::PolicyPod
                    | ResourceScope::PolicyService
                    | ResourceScope::PolicyConfig
            );
            let Some(successor) = successor else {
                return reconfigured
                    && (policy && next.mode() == PrivilegeMode::Default
                        || next.retired_claims().iter().any(|retired| {
                            retired.scope == handle.scope
                                && handle.ownership_proof(self.creation_nonce()).is_ok_and(
                                    |ownership| {
                                        retired.ownership_proof(next.creation_nonce()).as_ref()
                                            == Ok(&ownership)
                                    },
                                )
                        }));
            };
            if reconfigured
                && (matches!(
                    handle.scope,
                    ResourceScope::Compute | ResourceScope::Bootstrap
                ) || policy)
            {
                // Reconfiguration advances the receipt on the same StatefulSet.
                // Its closed replacement Pod and immutable configuration change;
                // every unselected data claim remains exact below.
                return handle.name == successor.name
                    && successor.owner == next_workload.owner
                    && successor.intent_digest == next_workload.intent_digest;
            }
            if handle.kind == ResourceKind::Pod {
                return handle.name == successor.name
                    && handle.owner == successor.owner
                    && handle.intent_digest == successor.intent_digest;
            }
            match (
                handle.ownership_proof(self.creation_nonce()),
                successor.ownership_proof(next.creation_nonce()),
            ) {
                (Ok(recorded), Ok(observed)) => recorded == observed,
                _ => false,
            }
        }) && next.handles().iter().all(|handle| {
            self.handles()
                .iter()
                .any(|prior| prior.kind == handle.kind && prior.scope == handle.scope)
                || recreated
                || reconfigured
                    && matches!(
                        handle.scope,
                        ResourceScope::PolicyPod
                            | ResourceScope::PolicyService
                            | ResourceScope::PolicyConfig
                            | ResourceScope::Workspace
                            | ResourceScope::CodexHome
                    )
                    && handle.owner == next_workload.owner
                    && handle.intent_digest == next_workload.intent_digest
        })
    }

    fn resource_observations(&self) -> Result<Vec<ResourceObservation>, HostControlError> {
        let contained = [
            (ResourceScope::Workspace, DurabilityScope::Workspace),
            (ResourceScope::CodexHome, DurabilityScope::CodexSession),
        ]
        .into_iter()
        .filter_map(|(physical, logical)| {
            (!self.handles().iter().any(|handle| handle.scope == physical)).then_some(logical)
        })
        .collect::<Vec<_>>();
        self.owned_handles()
            .map(|handle| {
                let (scope, disposition) = match handle.scope {
                    ResourceScope::Workspace => {
                        (DurabilityScope::Workspace, DurabilityDisposition::Durable)
                    }
                    ResourceScope::CodexHome => (
                        DurabilityScope::CodexSession,
                        DurabilityDisposition::Durable,
                    ),
                    _ => (DurabilityScope::Compute, DurabilityDisposition::Replaceable),
                };
                let ownership = handle.ownership_proof(self.creation_nonce())?;
                let activity = if self
                    .retired_claims()
                    .iter()
                    .any(|claim| claim.uid == handle.uid)
                {
                    ResourceActivity::Inactive
                } else {
                    match self.record.termination {
                        TerminationState::Running | TerminationState::Terminating => {
                            ResourceActivity::Active
                        }
                        TerminationState::Confirmed | TerminationState::Fenced => {
                            ResourceActivity::Inactive
                        }
                        TerminationState::Unknown => ResourceActivity::Unknown,
                    }
                };
                Ok(ResourceObservation {
                    resource_kind: Id::new(format!(
                        "kubernetes-{}-{}",
                        match handle.kind {
                            ResourceKind::Pod => "pod",
                            ResourceKind::StatefulSet => "statefulset",
                            ResourceKind::PersistentVolumeClaim => "claim",
                            ResourceKind::Service => "service",
                            ResourceKind::ConfigMap => "config",
                        },
                        handle.scope.as_str()
                    ))?,
                    recorded_ownership: ownership.clone(),
                    observed_ownership: (activity != ResourceActivity::Unknown)
                        .then_some(ownership),
                    durability: DurabilityDecision::new(scope, disposition, true)?,
                    // Deleting the StatefulSet also deletes its owned disk. Both
                    // must respect data scopes stored in that disk.
                    contained_scopes: if handle.kind == ResourceKind::StatefulSet
                        || handle.scope == ResourceScope::Environment
                    {
                        contained.clone()
                    } else {
                        Vec::new()
                    },
                    activity,
                    retained_dependency: false,
                    estimated_bytes: None,
                })
            })
            .collect()
    }
}

fn admission_origins(environment: &Id) -> Vec<GovernedOrigin> {
    let origin = NetworkId::new(environment.as_str())
        .expect("validated environment identity is a network identity");
    vec![GovernedOrigin {
        origin_id: origin.clone(),
        class: OriginClass::PrimaryRuntime,
        provider: NetworkProvider::KubernetesHosting,
        ownership_id: origin.clone(),
        control_handle: origin,
    }]
}
