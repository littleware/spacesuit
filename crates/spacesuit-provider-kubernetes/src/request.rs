//! Closed physical inputs paired with the shared operation envelope.
use crate::{
    ClusterInputBinding, Deployment, ImagePin, KubernetesError, KubernetesReason, NamespaceBinding,
    ResourceHandle, resources::present,
};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{ProviderKind, ProviderOperation, ProviderRequestEnvelope},
    environment::{EnvironmentInstanceId, derive_environment_id},
    host_control::Id,
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentSelection {
    pub session: EnvironmentInstanceId,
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

impl EnvironmentSelection {
    pub fn validate(&self) -> Result<(), KubernetesError> {
        match (self.generation, &self.creation_idempotency_key) {
            (Some(1..=2_147_483_647), None) => Ok(()),
            (None, Some(key)) => Id::new(key.as_str()).map(|_| ()).map_err(|_| invalid()),
            _ => Err(invalid()),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum KubernetesRequestKind {
    #[serde(rename = "kubernetes-request")]
    KubernetesRequest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesProviderRequestExtension {
    pub kind: KubernetesRequestKind,
    pub runtime_id: Id,
    pub namespace: NamespaceBinding,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub environment: Option<EnvironmentSelection>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub image_digest: Option<ImagePin>,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    pub source_bindings: Option<Vec<ClusterInputBinding>>,
    pub resources: Vec<ResourceHandle>,
}

impl KubernetesProviderRequestExtension {
    /// Validate operation shape and exact installation/owner binding. The
    /// physical call additionally binds its typed payload and component plans.
    pub fn validate_for(
        &self,
        envelope: &ProviderRequestEnvelope,
        deployment: &Deployment,
    ) -> Result<(), KubernetesError> {
        envelope.validate(self).map_err(|_| invalid())?;
        if envelope.provider != ProviderKind::Kubernetes
            || envelope.target_fingerprint != deployment.target_fingerprint()?
            || self.runtime_id != deployment.runtime_id
            || self.namespace != deployment.workload_namespace
        {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "provider request belongs to another installation",
            ));
        }
        let creates = matches!(
            envelope.kind,
            ProviderOperation::Create | ProviderOperation::Reconcile
        );
        if creates != self.image_digest.is_some()
            || creates != self.source_bindings.is_some()
            || (envelope.kind != ProviderOperation::Discover && self.environment.is_none())
            || self.resources.len() > 256
        {
            return Err(invalid());
        }
        if let Some(environment) = &self.environment {
            environment.validate()?;
            if derive_environment_id(envelope.project_id.as_str(), &environment.session)
                .map_err(|_| invalid())?
                != envelope.environment_id.as_str()
            {
                return Err(invalid());
            }
        }
        if let Some(image) = &self.image_digest {
            image.validate()?;
        }
        if let Some(sources) = &self.source_bindings {
            if sources.len() > 64 {
                return Err(invalid());
            }
            for source in sources {
                source.validate()?;
                if source.namespace_uid != self.namespace.uid {
                    return Err(invalid());
                }
            }
        }
        for handle in &self.resources {
            handle.validate()?;
            if handle.runtime_id != self.runtime_id
                || handle.namespace_uid != self.namespace.uid
                || handle.owner.project_id != envelope.project_id
                || handle.owner.environment_id != envelope.environment_id
            {
                return Err(invalid());
            }
        }
        if matches!(
            envelope.kind,
            ProviderOperation::Pause | ProviderOperation::Resume
        ) {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "Kubernetes environments use retained stop/start; pause/resume is unavailable",
            ));
        }
        Ok(())
    }
}

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StateIncompatible,
        "provider request has invalid operation inputs, ownership or envelope binding",
    )
}
