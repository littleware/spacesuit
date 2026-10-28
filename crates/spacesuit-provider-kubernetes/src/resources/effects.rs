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
        let updated =
            self.patch_compute(deployment, current, patch, "scale exact retained compute")?;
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

    /// A rejected status race can refresh its precondition within this one
    /// journaled effect. Accepted/uncertain writes are never replayed here.
    pub(crate) fn patch_compute(
        &self,
        deployment: &Deployment,
        mut current: StatefulSet,
        mut patch: serde_json::Value,
        action: &'static str,
    ) -> Result<StatefulSet, KubernetesError> {
        let api: Api<StatefulSet> = Api::namespaced(
            self.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let name = current.metadata.name.clone().ok_or_else(conflict)?;
        for attempt in 0..3 {
            if current.metadata.uid.is_none()
                || current.metadata.resource_version.is_none()
                || current.metadata.deletion_timestamp.is_some()
            {
                return Err(conflict());
            }
            self.check_installation(deployment)?;
            patch["metadata"]["uid"] = serde_json::json!(current.metadata.uid);
            patch["metadata"]["resourceVersion"] =
                serde_json::json!(current.metadata.resource_version);
            let updated = self.call(action, true, async {
                match api
                    .patch(&name, &PatchParams::default(), &Patch::Merge(&patch))
                    .await
                {
                    Ok(updated) => Ok(Some(updated)),
                    Err(kube::Error::Api(error)) if error.code == 409 => Ok(None),
                    Err(error) => Err(error),
                }
            })?;
            if let Some(updated) = updated {
                return Ok(updated);
            }
            if attempt == 2 {
                break;
            }
            let next = self.call("reread status-conflicted compute", false, api.get(&name))?;
            let mut before = current.metadata.clone();
            let mut after = next.metadata.clone();
            if before.resource_version == after.resource_version {
                return Err(conflict());
            }
            before.resource_version = None;
            after.resource_version = None;
            before.managed_fields = None;
            after.managed_fields = None;
            if before != after || current.spec != next.spec {
                return Err(conflict());
            }
            current = next;
        }
        Err(KubernetesError::new(
            KubernetesReason::ResourceConflict,
            action,
        ))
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
                self.call("delete exact environment object", true, async {
                    match api.delete(recorded.name.as_str(), &params).await {
                        Ok(_) => Ok(true),
                        Err(kube::Error::Api(error)) if matches!(error.code, 404 | 409) => {
                            Ok(false)
                        }
                        Err(error) => Err(error),
                    }
                })?
            }};
        }
        let accepted = match recorded.kind {
            ResourceKind::Pod => delete!(Pod),
            ResourceKind::StatefulSet => delete!(StatefulSet),
            ResourceKind::PersistentVolumeClaim => delete!(PersistentVolumeClaim),
            ResourceKind::Service => delete!(Service),
            ResourceKind::ConfigMap => delete!(ConfigMap),
        };
        // Accepted deletion can remain pending under ordinary Kubernetes GC.
        // A successful API response alone never releases retained ownership.
        // GC may also win the read/delete race. A definite rejection permits
        // only this fresh exact absence check, never another DELETE.
        self.inspect_resource(deployment, recorded)
            .and_then(|resource| match (accepted, resource.is_none()) {
                (true, true) => Ok(DeletionOutcome::Deleted),
                (true, false) => Ok(DeletionOutcome::Pending),
                (false, true) => Ok(DeletionOutcome::Absent),
                (false, false) => Err(conflict()),
            })
            .map_err(|mut error| {
                error.may_have_mutated |= accepted;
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
