//! Exact reads and UID-fenced deletion beneath the shared journal/preview.
use super::*;
use crate::KubernetesClient;
use k8s_openapi::api::{
    apps::v1::StatefulSet,
    core::v1::{ConfigMap, PersistentVolumeClaim, Pod, Service},
};
use kube::{
    Api, Resource,
    api::{DeleteParams, Patch, PatchParams, Preconditions},
};
use spacesuit_core::backend::DeletionOutcome;

impl KubernetesClient {
    /// Set only the retained compute intent under the shared operation journal.
    /// The reply is a resource receipt, never proof of admission or termination.
    pub fn set_compute_running(
        &self,
        deployment: &Deployment,
        recorded: &ResourceHandle,
        running: bool,
    ) -> Result<ResourceHandle, KubernetesError> {
        recorded.check_deployment(deployment)?;
        if recorded.kind != ResourceKind::StatefulSet || recorded.scope != ResourceScope::Compute {
            return Err(conflict());
        }
        self.check_installation(deployment)?;
        let api: Api<StatefulSet> = Api::namespaced(
            self.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let current = self
            .call(
                "read retained compute",
                false,
                api.get_opt(recorded.name.as_str()),
            )?
            .ok_or_else(conflict)?;
        let observed = recorded.observe(deployment, &current.metadata)?;
        validate_retained_compute(&current)?;
        let replicas = i32::from(running);
        self.check_installation(deployment)?;
        if current
            .spec
            .as_ref()
            .and_then(|spec| spec.replicas)
            .unwrap_or(1)
            == replicas
        {
            return Ok(observed);
        }
        // Do not patch the Pod template, retention settings, claims or other
        // fields. Both identity preconditions apply to this one API mutation.
        let patch = serde_json::json!({
            "metadata":{"uid":observed.uid, "resourceVersion":observed.resource_version},
            "spec":{"replicas":replicas}
        });
        let updated = self.call(
            "scale exact retained compute",
            true,
            api.patch(
                recorded.name.as_str(),
                &PatchParams::default(),
                &Patch::Merge(&patch),
            ),
        )?;
        (|| {
            self.check_installation(deployment)?;
            validate_retained_compute(&updated)?;
            if updated
                .spec
                .as_ref()
                .and_then(|spec| spec.replicas)
                .unwrap_or(1)
                != replicas
            {
                return Err(conflict());
            }
            recorded.observe(deployment, &updated.metadata)
        })()
        .map_err(|mut error| {
            error.may_have_mutated = true;
            error
        })
    }

    /// Read one recorded handle. Neither a list failure nor a same-name object
    /// with a different UID is evidence that an owned resource is absent.
    pub fn inspect_resource(
        &self,
        deployment: &Deployment,
        recorded: &ResourceHandle,
    ) -> Result<Option<ResourceHandle>, KubernetesError> {
        self.resource_metadata(deployment, recorded)
            .and_then(|metadata| {
                metadata
                    .map(|metadata| recorded.observe(deployment, &metadata))
                    .transpose()
            })
    }

    fn resource_metadata(
        &self,
        deployment: &Deployment,
        recorded: &ResourceHandle,
    ) -> Result<Option<ObjectMeta>, KubernetesError> {
        recorded.check_deployment(deployment)?;
        self.check_installation(deployment)?;
        let metadata = self.read_resource_metadata(deployment, recorded)?;
        self.check_installation(deployment)?;
        Ok(metadata)
    }

    pub(crate) fn read_resource_metadata(
        &self,
        deployment: &Deployment,
        recorded: &ResourceHandle,
    ) -> Result<Option<ObjectMeta>, KubernetesError> {
        recorded.check_deployment(deployment)?;
        macro_rules! read {
            ($kind:ty) => {{
                let api: Api<$kind> = Api::namespaced(
                    self.api.clone(),
                    deployment.workload_namespace.name.as_str(),
                );
                self.call(
                    "read exact environment object",
                    false,
                    api.get_opt(recorded.name.as_str()),
                )?
                .map(|object| object.meta().clone())
            }};
        }
        let metadata = match recorded.kind {
            ResourceKind::Pod => read!(Pod),
            ResourceKind::StatefulSet => read!(StatefulSet),
            ResourceKind::PersistentVolumeClaim => read!(PersistentVolumeClaim),
            ResourceKind::Service => read!(Service),
            ResourceKind::ConfigMap => read!(ConfigMap),
        };
        Ok(metadata)
    }

    /// Shared cleanup has already authorized this exact handle and quiesced
    /// its compute. No force deletion, retry or foreign-object adoption occurs.
    pub fn delete_resource(
        &self,
        deployment: &Deployment,
        recorded: &ResourceHandle,
    ) -> Result<DeletionOutcome, KubernetesError> {
        let Some(metadata) = self.resource_metadata(deployment, recorded)? else {
            return Ok(DeletionOutcome::Absent);
        };
        let observed = recorded.observe(deployment, &metadata)?;
        if metadata.deletion_timestamp.is_some() {
            return Ok(DeletionOutcome::Pending);
        }
        self.check_installation(deployment)?;
        let params = DeleteParams {
            preconditions: Some(Preconditions {
                uid: Some(observed.uid.as_str().into()),
                resource_version: Some(observed.resource_version),
            }),
            ..Default::default()
        };
        macro_rules! delete {
            ($kind:ty) => {{
                let api: Api<$kind> = Api::namespaced(
                    self.api.clone(),
                    deployment.workload_namespace.name.as_str(),
                );
                self.call(
                    "delete exact environment object",
                    true,
                    api.delete(recorded.name.as_str(), &params),
                )?;
            }};
        }
        match recorded.kind {
            ResourceKind::Pod => delete!(Pod),
            ResourceKind::StatefulSet => delete!(StatefulSet),
            ResourceKind::PersistentVolumeClaim => delete!(PersistentVolumeClaim),
            ResourceKind::Service => delete!(Service),
            ResourceKind::ConfigMap => delete!(ConfigMap),
        }
        // Accepted deletion can remain pending under ordinary Kubernetes GC.
        // A successful API response alone never releases retained ownership.
        self.inspect_resource(deployment, recorded)
            .map(|resource| {
                if resource.is_none() {
                    DeletionOutcome::Deleted
                } else {
                    DeletionOutcome::Pending
                }
            })
            .map_err(|mut error| {
                error.may_have_mutated = true;
                error
            })
    }
}

fn validate_retained_compute(workload: &StatefulSet) -> Result<(), KubernetesError> {
    let spec = workload.spec.as_ref().ok_or_else(conflict)?;
    let retention = spec
        .persistent_volume_claim_retention_policy
        .as_ref()
        .ok_or_else(conflict)?;
    if workload.metadata.deletion_timestamp.is_some()
        || !(0..=1).contains(&spec.replicas.unwrap_or(1))
        || retention.when_deleted.as_deref() != Some("Delete")
        || retention.when_scaled.as_deref() != Some("Retain")
        || spec
            .update_strategy
            .as_ref()
            .and_then(|strategy| strategy.type_.as_deref())
            != Some("OnDelete")
    {
        return Err(conflict());
    }
    Ok(())
}
