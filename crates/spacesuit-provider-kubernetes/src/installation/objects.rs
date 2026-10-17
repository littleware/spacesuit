//! UID-fenced installation effects. Shared setup selects the order and journals
//! the operation; this module never retries an uncertain mutation.
use crate::{Deployment, KubernetesClient, KubernetesError, KubernetesReason, NamespaceBinding};
use k8s_openapi::{api::core::v1::Secret, apimachinery::pkg::apis::meta::v1::ObjectMeta};
use kube::{
    Api, Resource,
    api::{Patch, PatchParams, PostParams},
};
use serde::{Serialize, de::DeserializeOwned};

use super::{NAMESPACE_ANNOTATION, RUNTIME_ANNOTATION};

fn conflict() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::ResourceConflict,
        "installation object is foreign, changed or terminating",
    )
}

pub(crate) fn require_owned(
    metadata: &ObjectMeta,
    deployment: &Deployment,
    namespace: &NamespaceBinding,
) -> Result<(), KubernetesError> {
    require_identity(metadata, deployment, namespace)?;
    if metadata.deletion_timestamp.is_some() {
        return Err(conflict());
    }
    Ok(())
}

/// Removal can observe the original object while normal garbage collection is
/// pending. Its identity is still required; terminating objects cannot be patched.
pub(super) fn require_identity(
    metadata: &ObjectMeta,
    deployment: &Deployment,
    namespace: &NamespaceBinding,
) -> Result<(), KubernetesError> {
    let owned = metadata.annotations.as_ref().is_some_and(|annotations| {
        annotations.get(RUNTIME_ANNOTATION).map(String::as_str)
            == Some(deployment.runtime_id.as_str())
            && annotations.get(NAMESPACE_ANNOTATION).map(String::as_str)
                == Some(namespace.uid.as_str())
    }) && metadata.owner_references.as_ref().is_some_and(|owners| {
        owners.iter().any(|owner| {
            owner.api_version == "v1"
                && owner.kind == "Namespace"
                && owner.name == namespace.name.as_str()
                && owner.uid == namespace.uid.as_str()
        })
    });
    if !owned || metadata.uid.is_none() || metadata.resource_version.is_none() {
        return Err(conflict());
    }
    Ok(())
}

pub(crate) fn reconcile<K>(
    client: &KubernetesClient,
    deployment: &Deployment,
    namespace: &NamespaceBinding,
    api: &Api<K>,
    desired: &K,
) -> Result<K, KubernetesError>
where
    K: Resource + Clone + Serialize + DeserializeOwned + std::fmt::Debug,
    K::DynamicType: Default,
{
    client.check_installation(deployment)?;
    let name = desired.meta().name.as_deref().ok_or_else(conflict)?;
    let current = client.call("read installation object", false, api.get_opt(name))?;
    client.require_setup_available(&deployment.system_namespace)?;
    match current {
        Some(current) => patch_owned(client, deployment, namespace, api, desired, &current),
        None => {
            let created = client.call(
                "create installation object",
                true,
                api.create(&PostParams::default(), desired),
            )?;
            after_write(client, deployment, namespace, created)
        }
    }
}

pub(crate) fn patch_owned<K>(
    client: &KubernetesClient,
    deployment: &Deployment,
    namespace: &NamespaceBinding,
    api: &Api<K>,
    desired: &K,
    current: &K,
) -> Result<K, KubernetesError>
where
    K: Resource + Clone + Serialize + DeserializeOwned + std::fmt::Debug,
    K::DynamicType: Default,
{
    require_owned(current.meta(), deployment, namespace)?;
    if current.meta().name != desired.meta().name
        || current.meta().namespace != desired.meta().namespace
    {
        return Err(conflict());
    }
    client.check_installation(deployment)?;
    let mut desired = desired.clone();
    desired.meta_mut().uid = current.meta().uid.clone();
    desired.meta_mut().resource_version = current.meta().resource_version.clone();
    let name = desired.meta().name.as_deref().ok_or_else(conflict)?;
    let patched = client.call(
        "update exact installation object",
        true,
        api.patch(name, &PatchParams::default(), &Patch::Merge(&desired)),
    )?;
    if patched.meta().uid != current.meta().uid {
        let mut error = conflict();
        error.may_have_mutated = true;
        return Err(error);
    }
    after_write(client, deployment, namespace, patched)
}

fn after_write<K: Resource>(
    client: &KubernetesClient,
    deployment: &Deployment,
    namespace: &NamespaceBinding,
    written: K,
) -> Result<K, KubernetesError> {
    client
        .check_installation(deployment)
        .and_then(|()| require_owned(written.meta(), deployment, namespace))
        .map_err(|mut error| {
            error.may_have_mutated = true;
            error
        })?;
    Ok(written)
}

/// Setup creates credential-free identities. Renewal updates only an exact
/// existing Secret; the Controller has no create permission in this namespace.
pub(crate) fn publish_secret(
    client: &KubernetesClient,
    deployment: &Deployment,
    desired: &Secret,
) -> Result<Secret, KubernetesError> {
    let namespace = &deployment.system_namespace;
    let api = Api::namespaced(client.api.clone(), namespace.name.as_str());
    client.check_installation(deployment)?;
    let name = desired.metadata.name.as_deref().ok_or_else(conflict)?;
    let current: Secret = client
        .call("read exact control Secret", false, api.get_opt(name))?
        .ok_or_else(conflict)?;
    require_owned(&current.metadata, deployment, namespace)?;
    if current.data == desired.data && current.type_ == desired.type_ {
        client.check_installation(deployment)?;
        return Ok(current);
    }
    patch_owned(client, deployment, namespace, &api, desired, &current)
}

#[cfg(test)]
#[path = "objects_tests.rs"]
mod tests;
