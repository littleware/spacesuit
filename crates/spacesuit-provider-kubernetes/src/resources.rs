//! Closed environment resource identities. Names locate objects; namespace and
//! object UIDs, logical ownership and intent determine whether they are ours.
use crate::{Deployment, KubernetesError, KubernetesReason, ObjectName, ObjectUid};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::ObjectMeta;
use serde::{Deserialize, Serialize};
use spacesuit_core::{configuration::Digest, host_control::Id};

mod effects;
mod set;
#[cfg(test)]
mod tests;

pub use set::KubernetesResourceSet;
pub(crate) use set::{RetainedNetworkTarget, WorkspacePhase, WorkspaceProgress};

use crate::installation::{NAMESPACE_ANNOTATION, RUNTIME_ANNOTATION};

pub(crate) const OWNER_ANNOTATION: &str = "spacesuit.dev/resource-owner";
pub(crate) const SCOPE_ANNOTATION: &str = "spacesuit.dev/resource-scope";
pub(crate) const INTENT_ANNOTATION: &str = "spacesuit.dev/intent-digest";

pub(crate) fn compute_stopped(workload: &k8s_openapi::api::apps::v1::StatefulSet) -> bool {
    workload.spec.as_ref().and_then(|spec| spec.replicas) == Some(0)
        && workload.metadata.generation.is_some_and(|generation| {
            generation > 0
                && workload.status.as_ref().is_some_and(|status| {
                    status.replicas == 0
                        && status
                            .observed_generation
                            .is_some_and(|observed| observed >= generation)
                })
        })
}

fn conflict() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ResourceConflict,
        "environment object identity, ownership or intent does not match",
    )
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ResourceApiGroup {
    #[serde(rename = "")]
    Core,
    #[serde(rename = "apps")]
    Apps,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ResourceKind {
    Pod,
    StatefulSet,
    PersistentVolumeClaim,
    Service,
    ConfigMap,
}

impl ResourceKind {
    pub fn api_group(self) -> ResourceApiGroup {
        match self {
            Self::StatefulSet => ResourceApiGroup::Apps,
            _ => ResourceApiGroup::Core,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ResourceScope {
    Environment,
    Workspace,
    CodexHome,
    Compute,
    SessionService,
    Bootstrap,
    PolicyPod,
    PolicyService,
    PolicyConfig,
}

impl ResourceScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Workspace => "workspace",
            Self::CodexHome => "codex-home",
            Self::Compute => "compute",
            Self::SessionService => "session-service",
            Self::Bootstrap => "bootstrap",
            Self::PolicyPod => "policy-pod",
            Self::PolicyService => "policy-service",
            Self::PolicyConfig => "policy-config",
        }
    }

    fn permits(self, kind: ResourceKind) -> bool {
        match self {
            Self::Environment | Self::Workspace | Self::CodexHome => {
                kind == ResourceKind::PersistentVolumeClaim
            }
            Self::Compute => matches!(kind, ResourceKind::Pod | ResourceKind::StatefulSet),
            Self::SessionService | Self::PolicyService => kind == ResourceKind::Service,
            Self::Bootstrap | Self::PolicyConfig => kind == ResourceKind::ConfigMap,
            Self::PolicyPod => kind == ResourceKind::Pod,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceOwner {
    pub project_id: Id,
    pub environment_id: Id,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub generation: Option<u32>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub creation_idempotency_key: Option<Id>,
}

pub(crate) fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

impl ResourceOwner {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        for id in [&self.project_id, &self.environment_id]
            .into_iter()
            .chain(self.creation_idempotency_key.iter())
        {
            Id::new(id.as_str()).map_err(|_| conflict())?;
        }
        match (self.generation, &self.creation_idempotency_key) {
            (Some(1..=2_147_483_647), None) | (None, Some(_)) => Ok(()),
            _ => Err(conflict()),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ResourceHandle {
    pub runtime_id: Id,
    pub namespace_uid: ObjectUid,
    pub api_group: ResourceApiGroup,
    pub kind: ResourceKind,
    pub name: ObjectName,
    pub uid: ObjectUid,
    pub resource_version: String,
    pub scope: ResourceScope,
    pub intent_digest: Digest,
    pub owner: ResourceOwner,
}

impl ResourceHandle {
    /// Immutable identity for the shared journal. Kubernetes resourceVersion
    /// fences an individual API mutation; it is not resource ownership.
    pub fn ownership_proof(
        &self,
        creation_nonce: &Id,
    ) -> Result<spacesuit_core::host_control::OwnershipProof, KubernetesError> {
        self.validate()?;
        Ok(spacesuit_core::host_control::OwnershipProof {
            owner_id: self.owner.project_id.clone(),
            resource_id: Id::new(self.uid.as_str()).map_err(|_| conflict())?,
            provider_id: self.runtime_id.clone(),
            creation_nonce: creation_nonce.clone(),
            receipt_digest: Digest::of_json(&serde_json::json!({
                "runtimeId": self.runtime_id,
                "namespaceUid": self.namespace_uid,
                "apiGroup": self.api_group,
                "kind": self.kind,
                "name": self.name,
                "uid": self.uid,
                "scope": self.scope,
                "intentDigest": self.intent_digest,
                "owner": self.owner,
            }))
            .map_err(|_| conflict())?,
        })
    }

    pub fn validate(&self) -> Result<(), KubernetesError> {
        self.owner.validate()?;
        Id::new(self.runtime_id.as_str()).map_err(|_| conflict())?;
        if self.api_group != self.kind.api_group()
            || !self.scope.permits(self.kind)
            || !(1..=128).contains(&self.resource_version.chars().count())
        {
            return Err(conflict());
        }
        Ok(())
    }

    pub(crate) fn check_deployment(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        self.validate()?;
        if self.runtime_id != deployment.runtime_id
            || self.namespace_uid != deployment.workload_namespace.uid
        {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "environment resource is bound to another runtime or namespace",
            ));
        }
        Ok(())
    }

    /// Observe only a previously selected object. Resource versions may advance;
    /// the caller uses the returned version to fence any subsequent mutation.
    pub(crate) fn observe(
        &self,
        deployment: &Deployment,
        metadata: &ObjectMeta,
    ) -> Result<Self, KubernetesError> {
        self.check_deployment(deployment)?;
        if metadata.name.as_deref() != Some(self.name.as_str())
            || metadata.namespace.as_deref() != Some(deployment.workload_namespace.name.as_str())
            || metadata.uid.as_deref() != Some(self.uid.as_str())
        {
            return Err(conflict());
        }
        let annotations = metadata.annotations.as_ref().ok_or_else(conflict)?;
        let owner: ResourceOwner =
            serde_json::from_str(annotations.get(OWNER_ANNOTATION).ok_or_else(conflict)?)
                .map_err(|_| conflict())?;
        if owner != self.owner
            || annotations.get(RUNTIME_ANNOTATION).map(String::as_str)
                != Some(self.runtime_id.as_str())
            || annotations.get(NAMESPACE_ANNOTATION).map(String::as_str)
                != Some(self.namespace_uid.as_str())
            || annotations.get(INTENT_ANNOTATION).map(String::as_str)
                != Some(self.intent_digest.as_str())
            || annotations.get(SCOPE_ANNOTATION).map(String::as_str) != Some(self.scope.as_str())
        {
            return Err(conflict());
        }
        let mut observed = self.clone();
        observed.resource_version = metadata.resource_version.clone().ok_or_else(conflict)?;
        observed.validate()?;
        Ok(observed)
    }
}

/// The contract's name function does not narrow logical IDs to Kubernetes names.
pub fn resource_name(runtime: &Id, owner: &ResourceOwner, scope: ResourceScope) -> ObjectName {
    let digest = Digest::of_text(&format!(
        "{}\0{}\0{}\0{}",
        runtime,
        owner.project_id,
        owner.environment_id,
        scope.as_str()
    ));
    ObjectName::new(format!("ss-{}", &digest.as_str()[7..39]))
        .expect("a prefixed SHA-256 fragment is a valid object name")
}

/// Keep portable IDs literal; full logical identity is retained in annotations
/// and receipts when a hash is necessary for a label.
pub fn resource_label(id: &Id) -> String {
    let value = id.as_str();
    if value.len() <= 63
        && value
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    {
        value.into()
    } else {
        format!("h-{}", &Digest::of_text(value).as_str()[7..39])
    }
}
