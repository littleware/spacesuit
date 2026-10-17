//! Native-owner cleanup after the shared Controller has removed environments.
//! Namespace deletion is allowed only after inspecting every stored resource;
//! a foreign object leaves removal incomplete instead of being swept up by GC.
use super::{objects, rbac::ControllerRoles};
use crate::{
    Deployment, KubernetesClient, KubernetesError, KubernetesReason, NamespaceBinding, ObjectName,
    ObjectUid, ResourceKind,
};
use k8s_openapi::{
    api::{
        apps::v1::{DaemonSet, StatefulSet},
        core::v1::{Namespace, PersistentVolume, Pod},
        rbac::v1::{ClusterRole, ClusterRoleBinding},
        storage::v1::StorageClass,
    },
    apimachinery::pkg::apis::meta::v1::ObjectMeta,
};
use kube::{
    Api,
    api::{DeleteParams, ListParams, Preconditions},
    core::{ApiResource, DynamicObject},
    discovery::{Discovery, Scope, verbs},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallationObject {
    pub resource: ApiResource,
    pub namespace: Option<NamespaceBinding>,
    pub name: ObjectName,
    pub uid: ObjectUid,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallationRemovalTargets {
    pub objects: Vec<InstallationObject>,
}

fn conflict() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ResourceConflict,
        "installation removal found a foreign, changed or unselected resource",
    )
}

fn pending() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StorageUnavailable,
        "installation resource deletion or volume reclamation is still pending",
    )
}

impl InstallationObject {
    fn bind(
        resource: &ApiResource,
        namespace: Option<&NamespaceBinding>,
        meta: &ObjectMeta,
    ) -> Result<Self, KubernetesError> {
        Ok(Self {
            resource: resource.clone(),
            namespace: namespace.cloned(),
            name: ObjectName::new(meta.name.clone().ok_or_else(conflict)?)?,
            uid: ObjectUid::new(meta.uid.clone().ok_or_else(conflict)?)?,
        })
    }

    fn api(&self, client: &KubernetesClient) -> Api<DynamicObject> {
        match &self.namespace {
            Some(namespace) => {
                Api::namespaced_with(client.api.clone(), namespace.name.as_str(), &self.resource)
            }
            None => Api::all_with(client.api.clone(), &self.resource),
        }
    }
}

fn system_owned(meta: &ObjectMeta, deployment: &Deployment, namespace: &NamespaceBinding) -> bool {
    objects::require_identity(meta, deployment, namespace).is_ok()
}

fn environment_owned(resource: &ApiResource, meta: &ObjectMeta, deployment: &Deployment) -> bool {
    let Ok(kind) = serde_json::from_value::<ResourceKind>(serde_json::json!(resource.kind)) else {
        return false;
    };
    let group = match kind.api_group() {
        crate::ResourceApiGroup::Core => "",
        crate::ResourceApiGroup::Apps => "apps",
    };
    resource.group == group && crate::runtime::resource_receipt(deployment, kind, meta).is_ok()
}

fn housekeeping(resource: &ApiResource, meta: &ObjectMeta) -> bool {
    // These are cluster-generated namespace infrastructure and event records.
    // They contain no installation state and disappear with their namespace.
    matches!(
        (
            resource.group.as_str(),
            resource.kind.as_str(),
            meta.name.as_deref(),
        ),
        ("", "ServiceAccount", Some("default"))
            | ("", "ConfigMap", Some("kube-root-ca.crt"))
            | ("" | "events.k8s.io", "Event", _)
    )
}

impl KubernetesClient {
    fn removal_discovery(&self) -> Result<Discovery, KubernetesError> {
        self.call(
            "discover stored resources before removal",
            false,
            Discovery::new(self.api.clone()).run_aggregated(),
        )
    }

    fn namespace_removal_objects(
        &self,
        deployment: &Deployment,
        namespace: &NamespaceBinding,
        discovery: &Discovery,
        allow_environments: bool,
    ) -> Result<Vec<InstallationObject>, KubernetesError> {
        let mut all = Vec::new();
        for group in discovery.groups_alphabetical() {
            for (resource, capabilities) in group.recommended_resources() {
                if capabilities.scope != Scope::Namespaced
                    || !capabilities.supports_operation(verbs::LIST)
                    || !capabilities.supports_operation(verbs::DELETE)
                {
                    continue;
                }
                let api: Api<DynamicObject> =
                    Api::namespaced_with(self.api.clone(), namespace.name.as_str(), &resource);
                let mut params = ListParams::default().limit(500);
                loop {
                    let page = self.call(
                        "inspect namespace resource ownership",
                        false,
                        api.list_metadata(&params),
                    )?;
                    for object in page.items {
                        if !housekeeping(&resource, &object.metadata) {
                            all.push((resource.clone(), object.metadata));
                        }
                    }
                    match page.metadata.continue_.filter(|value| !value.is_empty()) {
                        Some(next) => params = params.continue_token(&next),
                        None => break,
                    }
                }
            }
        }
        let mut roots = Vec::new();
        let mut owned = BTreeSet::new();
        for (resource, meta) in &all {
            if system_owned(meta, deployment, namespace) {
                let object = InstallationObject::bind(resource, Some(namespace), meta)?;
                owned.insert(object.uid.as_str().to_owned());
                roots.push(object);
            } else if allow_environments && environment_owned(resource, meta, deployment) {
                owned.insert(meta.uid.clone().ok_or_else(conflict)?);
            }
        }
        let services = all
            .iter()
            .filter_map(|(resource, meta)| {
                (resource.group.is_empty()
                    && resource.kind == "Service"
                    && meta.uid.as_ref().is_some_and(|uid| owned.contains(uid)))
                .then_some(meta.name.as_deref())
                .flatten()
            })
            .collect::<BTreeSet<_>>();
        // Kubernetes-owned descendants retain their ordinary owner chain. The
        // built-in Endpoints controller instead marks its same-name Service
        // projection with managed-by; it does not supply an owner reference.
        loop {
            let previous = owned.len();
            for (resource, meta) in &all {
                let endpoint = resource.group.is_empty()
                    && resource.kind == "Endpoints"
                    && meta
                        .name
                        .as_deref()
                        .is_some_and(|name| services.contains(name))
                    && meta.owner_references.as_ref().is_none_or(Vec::is_empty)
                    && meta.labels.as_ref().is_some_and(|labels| {
                        labels
                            .get("endpoints.kubernetes.io/managed-by")
                            .map(String::as_str)
                            == Some("endpoint-controller")
                    });
                if endpoint
                    || meta
                        .owner_references
                        .as_ref()
                        .is_some_and(|owners| owners.iter().any(|owner| owned.contains(&owner.uid)))
                {
                    owned.insert(meta.uid.clone().ok_or_else(conflict)?);
                }
            }
            if owned.len() == previous {
                break;
            }
        }
        if let Some((resource, meta)) = all
            .iter()
            .find(|(_, meta)| meta.uid.as_ref().is_none_or(|uid| !owned.contains(uid)))
        {
            #[cfg(test)]
            eprintln!(
                "removal ownership refusal: {} {}/{}; parent kinds {:?}",
                resource.kind,
                namespace.name.as_str(),
                meta.name.as_deref().unwrap_or("absent"),
                meta.owner_references
                    .as_ref()
                    .map(|owners| owners.iter().map(|owner| &owner.kind).collect::<Vec<_>>())
            );
            #[cfg(not(test))]
            let _ = (resource, meta);
            return Err(conflict());
        }
        Ok(roots)
    }

    /// Read-only selection of installation resources. Environment ownership is
    /// separately previewed and removed through the shared Controller contract.
    pub fn installation_removal_targets(
        &self,
        deployment: &Deployment,
    ) -> Result<InstallationRemovalTargets, KubernetesError> {
        self.check_installation(deployment)?;
        let discovery = self.removal_discovery()?;
        let mut objects = Vec::new();
        for namespace in [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ] {
            objects
                .extend(self.namespace_removal_objects(deployment, namespace, &discovery, true)?);
        }
        let roles = ControllerRoles::new(deployment);
        let cluster_objects = [
            (
                ApiResource::erase::<ClusterRole>(&()),
                roles.namespaces.metadata.name.ok_or_else(conflict)?,
            ),
            (
                ApiResource::erase::<ClusterRoleBinding>(&()),
                roles
                    .namespaces_binding
                    .metadata
                    .name
                    .ok_or_else(conflict)?,
            ),
            (
                ApiResource::erase::<StorageClass>(&()),
                deployment.storage.class_name.as_str().to_owned(),
            ),
        ];
        for (resource, name) in cluster_objects {
            let api: Api<DynamicObject> = Api::all_with(self.api.clone(), &resource);
            if let Some(current) = self.call(
                "read installation cluster resource",
                false,
                api.get_metadata_opt(&name),
            )? {
                objects::require_owned(
                    &current.metadata,
                    deployment,
                    &deployment.system_namespace,
                )?;
                objects.push(InstallationObject::bind(
                    &resource,
                    None,
                    &current.metadata,
                )?);
            }
        }
        objects.sort_by(|a, b| {
            (
                &a.namespace.as_ref().map(|ns| ns.name.as_str()),
                &a.resource.group,
                &a.resource.kind,
                &a.name,
            )
                .cmp(&(
                    &b.namespace.as_ref().map(|ns| ns.name.as_str()),
                    &b.resource.group,
                    &b.resource.kind,
                    &b.name,
                ))
        });
        self.check_installation(deployment)?;
        Ok(InstallationRemovalTargets { objects })
    }

    fn require_removal_selection(
        &self,
        deployment: &Deployment,
        targets: &InstallationRemovalTargets,
        discovery: &Discovery,
    ) -> Result<(), KubernetesError> {
        for namespace in [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ] {
            if self
                .removal_namespace_metadata(deployment, namespace)?
                .is_none()
            {
                continue;
            }
            for object in self.namespace_removal_objects(deployment, namespace, discovery, false)? {
                if !targets.objects.contains(&object) {
                    return Err(conflict());
                }
            }
        }
        for object in targets
            .objects
            .iter()
            .filter(|object| object.namespace.is_none())
        {
            self.selected_object_metadata(deployment, object)?;
        }
        Ok(())
    }

    fn selected_object_metadata(
        &self,
        deployment: &Deployment,
        target: &InstallationObject,
    ) -> Result<Option<ObjectMeta>, KubernetesError> {
        let current = self.call(
            "inspect selected removal object",
            false,
            target.api(self).get_metadata_opt(target.name.as_str()),
        )?;
        let Some(current) = current else {
            return Ok(None);
        };
        if current.metadata.uid.as_deref() != Some(target.uid.as_str()) {
            return Err(conflict());
        }
        objects::require_identity(
            &current.metadata,
            deployment,
            target
                .namespace
                .as_ref()
                .unwrap_or(&deployment.system_namespace),
        )?;
        Ok(Some(current.metadata))
    }

    fn removal_namespace_metadata(
        &self,
        deployment: &Deployment,
        binding: &NamespaceBinding,
    ) -> Result<Option<ObjectMeta>, KubernetesError> {
        deployment.validate()?;
        if self.runtime_id != deployment.runtime_id {
            return Err(conflict());
        }
        let api: Api<Namespace> = Api::all(self.api.clone());
        let current = self.call(
            "observe original removal Namespace",
            false,
            api.get_metadata_opt(binding.name.as_str()),
        )?;
        match current {
            None => Ok(None),
            Some(current) if current.metadata.uid.as_deref() == Some(binding.uid.as_str()) => {
                Ok(Some(current.metadata))
            }
            Some(_) => Err(conflict()),
        }
    }

    fn delete_installation_object(
        &self,
        deployment: &Deployment,
        target: &InstallationObject,
    ) -> Result<bool, KubernetesError> {
        let api = target.api(self);
        let Some(current) = self.selected_object_metadata(deployment, target)? else {
            return Ok(true);
        };
        if current.deletion_timestamp.is_none() {
            return self.call("delete exact installation object", true, async {
                match api
                    .delete(
                        target.name.as_str(),
                        &DeleteParams {
                            preconditions: Some(Preconditions {
                                uid: Some(target.uid.as_str().to_owned()),
                                resource_version: current.resource_version,
                            }),
                            ..Default::default()
                        },
                    )
                    .await
                {
                    Ok(_) => Ok(false),
                    Err(kube::Error::Api(error)) if error.code == 404 => Ok(true),
                    Err(error) => Err(error),
                }
            });
        }
        Ok(false)
    }

    /// All environment disks have already been removed by their lifecycle owner.
    /// Delete only previewed installation claims and wait for the provisioner.
    pub fn remove_installation_claims(
        &self,
        deployment: &Deployment,
        targets: &InstallationRemovalTargets,
    ) -> Result<(), KubernetesError> {
        self.require_writers_absent(deployment)?;
        self.require_removal_selection(deployment, targets, &self.removal_discovery()?)?;
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            self.require_writers_absent(deployment)?;
            let mut absent = true;
            for object in targets.objects.iter().filter(|object| {
                object.resource.group.is_empty() && object.resource.kind == "PersistentVolumeClaim"
            }) {
                absent &= self.delete_installation_object(deployment, object)?;
            }
            let volumes: Api<PersistentVolume> = Api::all(self.api.clone());
            let reclaimed = !self
                .call(
                    "observe installation volume reclamation",
                    false,
                    volumes.list(&ListParams::default()),
                )?
                .items
                .iter()
                .any(|volume| {
                    volume
                        .spec
                        .as_ref()
                        .and_then(|spec| spec.storage_class_name.as_deref())
                        == Some(deployment.storage.class_name.as_str())
                });
            if absent && reclaimed {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(pending());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// Called after node cleanup and confirmed engine stop. Missing original
    /// namespaces/objects are successful replay; replacements are always refused.
    pub fn remove_installation_namespaces(
        &self,
        deployment: &Deployment,
        targets: &InstallationRemovalTargets,
    ) -> Result<(), KubernetesError> {
        self.require_removal_selection(deployment, targets, &self.removal_discovery()?)?;
        let api: Api<Namespace> = Api::all(self.api.clone());
        for binding in [
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
            &deployment.system_namespace,
        ] {
            let deadline = Instant::now() + Duration::from_secs(180);
            loop {
                let Some(current) = self.removal_namespace_metadata(deployment, binding)? else {
                    break;
                };
                if current.deletion_timestamp.is_none() {
                    self.require_namespace_stopped(binding)?;
                    self.require_removal_selection(
                        deployment,
                        targets,
                        &self.removal_discovery()?,
                    )?;
                    self.namespace_removal_objects(
                        deployment,
                        binding,
                        &self.removal_discovery()?,
                        false,
                    )?;
                    self.call(
                        "delete exact installation Namespace",
                        true,
                        api.delete(
                            binding.name.as_str(),
                            &DeleteParams {
                                preconditions: Some(Preconditions {
                                    uid: Some(binding.uid.as_str().to_owned()),
                                    resource_version: Some(
                                        current.resource_version.ok_or_else(conflict)?,
                                    ),
                                }),
                                ..Default::default()
                            },
                        ),
                    )?;
                }
                if Instant::now() >= deadline {
                    return Err(pending());
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        loop {
            let mut absent = true;
            for object in targets
                .objects
                .iter()
                .filter(|object| object.namespace.is_none())
            {
                absent &= self.delete_installation_object(deployment, object)?;
            }
            if absent {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(pending());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn require_namespace_stopped(&self, binding: &NamespaceBinding) -> Result<(), KubernetesError> {
        let pods: Api<Pod> = Api::namespaced(self.api.clone(), binding.name.as_str());
        let stateful: Api<StatefulSet> = Api::namespaced(self.api.clone(), binding.name.as_str());
        let engines: Api<DaemonSet> = Api::namespaced(self.api.clone(), binding.name.as_str());
        if !self
            .call(
                "confirm Namespace has no running Pods",
                false,
                pods.list(&ListParams::default()),
            )?
            .items
            .is_empty()
            || self
                .call(
                    "confirm Namespace stateful writers stopped",
                    false,
                    stateful.list(&ListParams::default()),
                )?
                .items
                .iter()
                .any(|workload| !crate::resources::compute_stopped(workload))
            || self
                .call(
                    "confirm Namespace engine scheduling stopped",
                    false,
                    engines.list(&ListParams::default()),
                )?
                .items
                .iter()
                .any(|workload| !super::node_removal::engine_stopped(workload))
        {
            return Err(KubernetesError::new(
                KubernetesReason::FencingRequired,
                "installation compute is not confirmed stopped before Namespace removal",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kube::{Client, client::Body};
    use serde_json::json;
    use std::convert::Infallible;

    #[test]
    fn installation_delete_accepts_gc_race_without_retrying_conflicts_or_failed_requests() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K27: the Namespace's garbage collector
        // can remove an owned object after GET and before the conditional DELETE.
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let namespace = &deployment.system_namespace;
        let uid = "00000000-0000-0000-0000-000000000080";
        let target = InstallationObject {
            resource: ApiResource::erase::<k8s_openapi::api::core::v1::ConfigMap>(&()),
            namespace: Some(namespace.clone()),
            name: ObjectName::new("owned-settings").unwrap(),
            uid: ObjectUid::new(uid).unwrap(),
        };
        for (status, replaced, reason) in [
            (200, false, None),
            (404, false, None),
            (403, false, Some(KubernetesReason::PermissionDenied)),
            (409, false, Some(KubernetesReason::ResourceConflict)),
            (503, false, Some(KubernetesReason::ApiUnavailable)),
            (200, true, Some(KubernetesReason::ResourceConflict)),
        ] {
            let object = json!({"apiVersion":"meta.k8s.io/v1", "kind":"PartialObjectMetadata",
                "metadata":{"name":target.name, "namespace":namespace.name,
                    "uid":if replaced { "00000000-0000-0000-0000-000000000081" } else { uid },
                    "resourceVersion":"7", "annotations":{
                        "spacesuit.dev/runtime-id":deployment.runtime_id,
                        "spacesuit.dev/namespace-uid":namespace.uid},
                    "ownerReferences":[{"apiVersion":"v1", "kind":"Namespace",
                        "name":namespace.name, "uid":namespace.uid}]}});
            let path = format!(
                "/api/v1/namespaces/{}/configmaps/owned-settings",
                namespace.name.as_str()
            );
            let requests = Arc::new(AtomicUsize::new(0));
            let observed = Arc::clone(&requests);
            let service = tower::service_fn(move |request: http::Request<Body>| {
                let object = object.clone();
                assert_eq!(request.uri().path(), path);
                observed.fetch_add(1, Ordering::SeqCst);
                async move {
                    let (status, response) = if request.method() == http::Method::GET {
                        (200, object)
                    } else {
                        assert_eq!(request.method(), http::Method::DELETE);
                        let body = request.into_body().collect_bytes().await.unwrap();
                        let parameters: serde_json::Value = serde_json::from_slice(&body).unwrap();
                        assert_eq!(
                            parameters["preconditions"],
                            json!({"uid":uid,"resourceVersion":"7"})
                        );
                        (
                            status,
                            json!({"apiVersion":"v1", "kind":"Status",
                            "status":if status == 200 { "Success" } else { "Failure" },
                            "reason":if status == 404 { "NotFound" } else { "RequestResult" }, "code":status}),
                        )
                    };
                    Ok::<_, Infallible>(
                        http::Response::builder()
                            .status(status)
                            .body(Body::from(serde_json::to_vec(&response).unwrap()))
                            .unwrap(),
                    )
                }
            });
            let _entered = crate::client::executor().unwrap().enter();
            let client = KubernetesClient::with_test_api(
                deployment.runtime_id.clone(),
                Client::new(service, "unused"),
            );
            let result = client.delete_installation_object(&deployment, &target);
            if let Some(reason) = reason {
                let error = result.unwrap_err();
                assert_eq!(error.reason, reason);
                assert_eq!(error.may_have_mutated, status == 503);
            } else {
                assert_eq!(result.unwrap(), status == 404);
            }
            assert_eq!(
                requests.load(Ordering::SeqCst),
                if replaced { 1 } else { 2 }
            );
        }
    }

    #[test]
    fn namespace_removal_observation_accepts_gc_but_refuses_replacement_and_failed_reads() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K27: garbage collection can finish
        // between cleanup iterations; only an authenticated 404 means absent.
        let deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let binding = &deployment.system_namespace;
        for (status, uid, reason) in [
            (200, binding.uid.as_str(), None),
            (404, "", None),
            (
                200,
                "00000000-0000-0000-0000-000000000099",
                Some(KubernetesReason::ResourceConflict),
            ),
            (403, "", Some(KubernetesReason::PermissionDenied)),
            (503, "", Some(KubernetesReason::ApiUnavailable)),
        ] {
            let response = if status == 200 {
                json!({"apiVersion":"meta.k8s.io/v1", "kind":"PartialObjectMetadata",
                    "metadata":{"name":binding.name, "uid":uid, "resourceVersion":"7",
                    "deletionTimestamp":"2026-10-11T00:00:00Z"}})
            } else {
                json!({"apiVersion":"v1", "kind":"Status", "status":"Failure",
                    "reason":if status == 404 { "NotFound" } else { "Unavailable" },
                    "code":status})
            };
            let path = format!("/api/v1/namespaces/{}", binding.name.as_str());
            let service = tower::service_fn(move |request: http::Request<Body>| {
                assert_eq!(request.method(), http::Method::GET);
                assert_eq!(request.uri().path(), path);
                let response = http::Response::builder()
                    .status(status)
                    .body(Body::from(serde_json::to_vec(&response).unwrap()))
                    .unwrap();
                async move { Ok::<_, Infallible>(response) }
            });
            let _entered = crate::client::executor().unwrap().enter();
            let client = KubernetesClient::with_test_api(
                deployment.runtime_id.clone(),
                Client::new(service, "unused"),
            );
            let observed = client.removal_namespace_metadata(&deployment, binding);
            if let Some(reason) = reason {
                assert_eq!(observed.unwrap_err().reason, reason);
            } else if status == 404 {
                assert!(observed.unwrap().is_none());
            } else {
                let current = observed.unwrap().unwrap();
                assert_eq!(current.uid.as_deref(), Some(binding.uid.as_str()));
                assert_eq!(current.resource_version.as_deref(), Some("7"));
                assert!(current.deletion_timestamp.is_some());
            }
        }
    }
}
