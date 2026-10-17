//! Preparation of the supported k3d shared-filesystem cell. The existing
//! provisioner remains infrastructure owned by the cluster administrator.
use super::{metadata, objects};
use crate::{Deployment, KubernetesClient, KubernetesError, KubernetesReason};
use k8s_openapi::{
    api::{
        core::v1::{
            ConfigMap, Namespace, PersistentVolume, PersistentVolumeClaim,
            PersistentVolumeClaimSpec, VolumeResourceRequirements,
        },
        storage::v1::StorageClass,
    },
    apimachinery::pkg::api::resource::Quantity,
};
use kube::{
    Api,
    api::{ListParams, Patch, PatchParams},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PROVISIONER: &str = "rancher.io/local-path";
pub(crate) const SOURCES: &str = "sources";
pub(super) const SHARED_DIRECTORY: &str = "/var/lib/spacesuit-shared";

fn unavailable() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StorageUnavailable,
        "shared storage requires the supported bundled local-path provisioner and a shared node filesystem",
    )
}

/// Convert the provider's global path configuration into equivalent per-class
/// entries before adding ours. Preserve scripts, helpers and unrelated fields.
fn provisioner_config(
    mut config: Value,
    classes: &[StorageClass],
    name: &str,
    path: &str,
) -> Result<Value, KubernetesError> {
    let object = config.as_object_mut().ok_or_else(unavailable)?;
    let existing_classes = object.get("storageClassConfigs").cloned();
    let mut configured = match existing_classes {
        Some(Value::Object(configured)) if !configured.is_empty() => {
            if object
                .get("sharedFileSystemPath")
                .is_some_and(|value| value.as_str().is_some_and(|path| !path.is_empty()))
                || object
                    .get("nodePathMap")
                    .is_some_and(|value| value.as_array().is_none_or(|paths| !paths.is_empty()))
            {
                return Err(unavailable());
            }
            configured
        }
        Some(Value::Object(_)) | None => {
            let mut current = serde_json::Map::new();
            for key in ["nodePathMap", "sharedFileSystemPath"] {
                if let Some(value) = object.get(key) {
                    current.insert(key.into(), value.clone());
                }
            }
            if current.is_empty() {
                return Err(unavailable());
            }
            classes
                .iter()
                .filter(|class| class.provisioner == PROVISIONER)
                .map(|class| {
                    Ok((
                        class.metadata.name.clone().ok_or_else(unavailable)?,
                        Value::Object(current.clone()),
                    ))
                })
                .collect::<Result<_, KubernetesError>>()?
        }
        _ => return Err(unavailable()),
    };
    let desired = json!({"nodePathMap":[], "sharedFileSystemPath":path});
    if configured
        .get(name)
        .is_some_and(|existing| existing != &desired)
    {
        return Err(KubernetesError::new(
            KubernetesReason::ResourceConflict,
            "installation storage class has a different provisioner path",
        ));
    }
    configured.insert(name.into(), desired);
    object.insert("storageClassConfigs".into(), Value::Object(configured));
    object.insert("nodePathMap".into(), json!([]));
    object.remove("sharedFileSystemPath");
    Ok(config)
}

fn storage_path(deployment: &Deployment) -> String {
    format!(
        "{SHARED_DIRECTORY}/{}",
        storage_directory_name(&deployment.runtime_id)
    )
}

pub(crate) fn storage_directory_name(runtime_id: &spacesuit_core::host_control::Id) -> String {
    spacesuit_core::configuration::Digest::of_text(runtime_id.as_str()).as_str()[7..39].into()
}

fn retire_config(mut config: Value, name: &str, path: &str) -> Result<Value, KubernetesError> {
    let object = config.as_object_mut().ok_or_else(unavailable)?;
    let Some(classes) = object.get_mut("storageClassConfigs") else {
        return Ok(config);
    };
    let classes = classes.as_object_mut().ok_or_else(unavailable)?;
    if let Some(current) = classes.get(name) {
        if current != &json!({"nodePathMap":[], "sharedFileSystemPath":path}) {
            return Err(KubernetesError::new(
                KubernetesReason::ResourceConflict,
                "installation storage configuration changed before removal",
            ));
        }
        classes.remove(name);
    }
    Ok(config)
}

pub(crate) fn claim(
    deployment: &Deployment,
    namespace: &crate::NamespaceBinding,
    name: &str,
    gib: u32,
    shared: bool,
) -> PersistentVolumeClaim {
    PersistentVolumeClaim {
        metadata: metadata(deployment, namespace, name, name),
        spec: Some(PersistentVolumeClaimSpec {
            access_modes: Some(vec![
                if shared {
                    "ReadWriteMany"
                } else {
                    "ReadWriteOnce"
                }
                .into(),
            ]),
            storage_class_name: Some(deployment.storage.class_name.as_str().into()),
            volume_mode: Some("Filesystem".into()),
            resources: Some(VolumeResourceRequirements {
                requests: Some(BTreeMap::from([(
                    "storage".into(),
                    Quantity(format!("{gib}Gi")),
                )])),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

impl KubernetesClient {
    pub fn prepare_storage(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        let classes: Api<StorageClass> = Api::all(self.api.clone());
        let existing = self.call(
            "read storage classes",
            false,
            classes.list(&ListParams::default()),
        )?;
        let name = deployment.storage.class_name.as_str();
        // Reject collisions before altering shared infrastructure.
        if let Some(current) = existing
            .items
            .iter()
            .find(|class| class.metadata.name.as_deref() == Some(name))
        {
            objects::require_owned(&current.metadata, deployment, &deployment.system_namespace)?;
            if current.provisioner != PROVISIONER
                || current.reclaim_policy.as_deref() != Some("Delete")
                || current.volume_binding_mode.as_deref() != Some("Immediate")
            {
                return Err(unavailable());
            }
        }
        if !existing
            .items
            .iter()
            .any(|class| class.provisioner == PROVISIONER)
        {
            return Err(unavailable());
        }
        let maps: Api<ConfigMap> = Api::namespaced(self.api.clone(), "kube-system");
        let current = self.call(
            "read bundled storage configuration",
            false,
            maps.get("local-path-config"),
        )?;
        if current.metadata.deletion_timestamp.is_some() {
            return Err(unavailable());
        }
        let uid = current.metadata.uid.as_ref().ok_or_else(unavailable)?;
        let revision = current
            .metadata
            .resource_version
            .as_ref()
            .ok_or_else(unavailable)?;
        let raw = current
            .data
            .as_ref()
            .and_then(|data| data.get("config.json"))
            .ok_or_else(unavailable)?;
        let original: Value = serde_json::from_str(raw).map_err(|_| unavailable())?;
        let path = storage_path(deployment);
        let configured = provisioner_config(original.clone(), &existing.items, name, &path)?;
        let mut changed = false;
        let result = (|| {
            if configured != original {
                self.check_installation(deployment)?;
                let patch = json!({"metadata":{"uid":uid,"resourceVersion":revision},
                    "data":{"config.json":serde_json::to_string(&configured).map_err(|_| unavailable())?}});
                let updated = self.call(
                    "prepare exact storage configuration",
                    true,
                    maps.patch(
                        "local-path-config",
                        &PatchParams::default(),
                        &Patch::Merge(&patch),
                    ),
                )?;
                changed = true;
                if updated.metadata.uid.as_ref() != Some(uid) {
                    return Err(unavailable());
                }
            }
            let mut owned = metadata(deployment, &deployment.system_namespace, name, "storage");
            owned.namespace = None;
            owned
                .annotations
                .as_mut()
                .expect("owned metadata")
                .insert("defaultVolumeType".into(), "hostPath".into());
            let desired = StorageClass {
                metadata: owned,
                provisioner: PROVISIONER.into(),
                reclaim_policy: Some("Delete".into()),
                volume_binding_mode: Some("Immediate".into()),
                ..Default::default()
            };
            objects::reconcile(
                self,
                deployment,
                &deployment.system_namespace,
                &classes,
                &desired,
            )?;
            changed = true;
            if let Some(gib) = deployment.storage.sources_gib {
                let claims = Api::namespaced(
                    self.api.clone(),
                    deployment.workload_namespace.name.as_str(),
                );
                objects::reconcile(
                    self,
                    deployment,
                    &deployment.workload_namespace,
                    &claims,
                    &claim(
                        deployment,
                        &deployment.workload_namespace,
                        SOURCES,
                        gib,
                        true,
                    ),
                )?;
            }
            Ok(())
        })();
        result.map_err(|mut error: KubernetesError| {
            error.may_have_mutated |= changed;
            error
        })
    }

    /// Native installation removal retires only this generated configuration
    /// entry, after namespace garbage collection has removed every claimant
    /// and the provisioner has finished reclaiming their volumes. No path or
    /// underlying volume is removed directly by Spacesuit.
    pub fn retire_storage_configuration(
        &self,
        deployment: &Deployment,
    ) -> Result<(), KubernetesError> {
        deployment.validate()?;
        if self.runtime_id != deployment.runtime_id {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "storage removal selected a different installation",
            ));
        }
        let namespaces: Api<Namespace> = Api::all(self.api.clone());
        for namespace in [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ] {
            if let Some(current) = self.call(
                "confirm removed installation Namespace",
                false,
                namespaces.get_opt(namespace.name.as_str()),
            )? {
                return Err(KubernetesError::new(
                    if current.metadata.uid.as_deref() == Some(namespace.uid.as_str()) {
                        KubernetesReason::StorageUnavailable
                    } else {
                        KubernetesReason::ResourceConflict
                    },
                    "installation Namespace removal is incomplete or its identity changed",
                ));
            }
        }
        let volumes: Api<PersistentVolume> = Api::all(self.api.clone());
        if self
            .call(
                "confirm installation volume reclamation",
                false,
                volumes.list(&ListParams::default()),
            )?
            .items
            .iter()
            .any(|volume| {
                volume.spec.as_ref().is_some_and(|spec| {
                    spec.storage_class_name.as_deref()
                        == Some(deployment.storage.class_name.as_str())
                })
            })
        {
            return Err(KubernetesError::new(
                KubernetesReason::StorageUnavailable,
                "installation volume reclamation is still pending",
            ));
        }
        let maps: Api<ConfigMap> = Api::namespaced(self.api.clone(), "kube-system");
        let current = self.call(
            "read storage configuration for removal",
            false,
            maps.get("local-path-config"),
        )?;
        if current.metadata.deletion_timestamp.is_some() {
            return Err(unavailable());
        }
        let uid = current.metadata.uid.as_ref().ok_or_else(unavailable)?;
        let revision = current
            .metadata
            .resource_version
            .as_ref()
            .ok_or_else(unavailable)?;
        let raw = current
            .data
            .as_ref()
            .and_then(|data| data.get("config.json"))
            .ok_or_else(unavailable)?;
        let original: Value = serde_json::from_str(raw).map_err(|_| unavailable())?;
        let next = retire_config(
            original.clone(),
            deployment.storage.class_name.as_str(),
            &storage_path(deployment),
        )?;
        if original != next {
            let patch = json!({"metadata":{"uid":uid,"resourceVersion":revision},
                "data":{"config.json":serde_json::to_string(&next).map_err(|_| unavailable())?}});
            let written = self.call(
                "retire exact installation storage configuration",
                true,
                maps.patch(
                    "local-path-config",
                    &PatchParams::default(),
                    &Patch::Merge(&patch),
                ),
            )?;
            let observed = written
                .data
                .as_ref()
                .and_then(|data| data.get("config.json"))
                .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
            if written.metadata.uid.as_ref() != Some(uid) || observed.as_ref() != Some(&next) {
                let mut error = unavailable();
                error.may_have_mutated = true;
                return Err(error);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_retirement_removes_only_the_exact_generated_class_entry() {
        // TC-CON-BACKEND-KUBERNETES-001: installation removal preserves
        // unrelated provisioner configuration and refuses a changed binding.
        let original = json!({"nodePathMap":[], "storageClassConfigs":{
            "ours":{"nodePathMap":[], "sharedFileSystemPath":"/shared/ours"},
            "other":{"nodePathMap":[{"node":"n", "paths":["/other"]}]}},
            "setupCommand":"/owner/setup"});
        let expected = json!({"nodePathMap":[], "storageClassConfigs":{
            "other":{"nodePathMap":[{"node":"n", "paths":["/other"]}]}},
            "setupCommand":"/owner/setup"});
        assert_eq!(
            retire_config(original.clone(), "ours", "/shared/ours").unwrap(),
            expected
        );
        assert_eq!(
            retire_config(expected.clone(), "ours", "/shared/ours").unwrap(),
            expected
        );
        assert_eq!(
            retire_config(original, "ours", "/changed")
                .unwrap_err()
                .reason,
            KubernetesReason::ResourceConflict
        );
    }

    #[test]
    fn storage_preparation_preserves_existing_class_configuration() {
        // TC-CON-BACKEND-KUBERNETES-001 / K01-K03: one installation does
        // not repoint the owner's existing storage or replace its helper.
        let classes: Vec<StorageClass> = ["local-path", "owner-data"]
            .iter()
            .map(|name| StorageClass {
                metadata: kube::api::ObjectMeta {
                    name: Some((*name).into()),
                    ..Default::default()
                },
                provisioner: PROVISIONER.into(),
                ..Default::default()
            })
            .collect();
        let paths = json!([{"node":"DEFAULT_PATH_FOR_NON_LISTED_NODES","paths":["/old/path"]}]);
        let original = json!({"nodePathMap":paths,"setupCommand":"/owner/setup"});
        let configured =
            provisioner_config(original, &classes, "installation", "/shared/installation").unwrap();
        for name in ["local-path", "owner-data"] {
            assert_eq!(
                configured["storageClassConfigs"][name]["nodePathMap"],
                paths
            );
        }
        assert_eq!(configured["setupCommand"], "/owner/setup");
        assert_eq!(
            provisioner_config(
                configured.clone(),
                &classes,
                "installation",
                "/shared/installation"
            )
            .unwrap(),
            configured
        );
        assert!(provisioner_config(configured, &classes, "installation", "/other/path").is_err());
    }

    #[test]
    fn per_class_storage_and_shared_global_storage_are_preserved() {
        let classes = vec![StorageClass {
            metadata: kube::api::ObjectMeta {
                name: Some("old".into()),
                ..Default::default()
            },
            provisioner: PROVISIONER.into(),
            ..Default::default()
        }];
        for config in [
            json!({"nodePathMap":[],"sharedFileSystemPath":"/shared/old"}),
            json!({"nodePathMap":[],"storageClassConfigs":{"old":{"nodePathMap":[],"sharedFileSystemPath":"/shared/old"}}}),
        ] {
            let configured = provisioner_config(config, &classes, "new", "/shared/new").unwrap();
            assert_eq!(
                configured["storageClassConfigs"]["old"]["sharedFileSystemPath"],
                "/shared/old"
            );
            assert_eq!(
                configured["storageClassConfigs"]["new"]["sharedFileSystemPath"],
                "/shared/new"
            );
        }
    }
}
