//! Native removal reuses the existing per-node workload for its final cleanup.
use super::{
    control::unavailable,
    node::{CONTROLLER_BINARY, ENGINE, mount},
    objects, resources, security,
    storage::SHARED_DIRECTORY,
    workloads::MAINTENANCE_COMMAND,
};
use crate::{
    Deployment, KubernetesClient, KubernetesError, KubernetesReason, ObjectName, ObjectUid,
};
use k8s_openapi::api::{
    apps::v1::{DaemonSet, StatefulSet},
    core::v1::{
        Container, EnvVar, HostPathVolumeSource, Node, PersistentVolume, PersistentVolumeClaim,
        Pod, Volume,
    },
};
use kube::{Api, api::ListParams};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

const CLEANUP: &str = "remove-node-files";

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NodeRemovalTargets {
    pub engine_uid: ObjectUid,
    pub nodes: BTreeMap<ObjectName, ObjectUid>,
}

fn pending() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::FencingRequired,
        "installation node cleanup is not confirmed on every bound node",
    )
}

pub(super) fn engine_stopped(workload: &DaemonSet) -> bool {
    workload.status.as_ref().is_some_and(|status| {
        status.desired_number_scheduled == 0
            && status.current_number_scheduled == 0
            && workload
                .metadata
                .generation
                .zip(status.observed_generation)
                .is_some_and(|(generation, observed)| observed >= generation)
    })
}

fn cleanup_workload(
    current: &DaemonSet,
    deployment: &Deployment,
) -> Result<DaemonSet, KubernetesError> {
    let mut desired = current.clone();
    let pod = desired
        .spec
        .as_mut()
        .and_then(|spec| spec.template.spec.as_mut())
        .ok_or_else(unavailable)?;
    let env = |name: &str, value: String| EnvVar {
        name: name.into(),
        value: Some(value),
        ..Default::default()
    };
    pod.node_selector = Some(deployment.node_selector());
    pod.containers = vec![Container {
        name: ENGINE.into(),
        image: Some(deployment.images.controller.as_str().into()),
        image_pull_policy: Some("IfNotPresent".into()),
        command: Some(MAINTENANCE_COMMAND.map(String::from).to_vec()),
        security_context: Some(security(1000, &[])),
        resources: Some(resources(deployment.network_engine.resources)),
        ..Default::default()
    }];
    pod.init_containers = Some(vec![Container {
        name: CLEANUP.into(),
        image: Some(deployment.images.controller.as_str().into()),
        image_pull_policy: Some("IfNotPresent".into()),
        command: Some(
            [CONTROLLER_BINARY, "network-engine", CLEANUP]
                .map(String::from)
                .to_vec(),
        ),
        security_context: Some(security(0, &["DAC_OVERRIDE"])),
        resources: Some(resources(deployment.network_engine.resources)),
        env: Some(vec![
            env("SPACESUIT_RUNTIME_ID", deployment.runtime_id.to_string()),
            env(
                "SPACESUIT_PROFILE_DIGEST",
                deployment
                    .default_runtime
                    .seccomp
                    .profile_digest
                    .to_string(),
            ),
        ]),
        volume_mounts: Some(vec![
            mount("node-profile", "/node-profile", false),
            mount("installation-storage", "/installation-storage", false),
        ]),
        ..Default::default()
    }]);
    pod.volumes = Some(
        [
            (
                "node-profile",
                deployment.network_engine.profile_directory.as_str(),
            ),
            ("installation-storage", SHARED_DIRECTORY),
        ]
        .into_iter()
        .map(|(name, path)| Volume {
            name: name.into(),
            host_path: Some(HostPathVolumeSource {
                path: path.into(),
                type_: Some("Directory".into()),
            }),
            ..Default::default()
        })
        .collect(),
    );
    desired.status = None;
    desired.metadata.managed_fields = None;
    Ok(desired)
}

impl KubernetesClient {
    fn engine_for_removal(&self, deployment: &Deployment) -> Result<DaemonSet, KubernetesError> {
        self.check_installation(deployment)?;
        let api: Api<DaemonSet> = Api::namespaced(
            self.api.clone(),
            deployment.network_engine.namespace.name.as_str(),
        );
        let current = self.call("read node workload for removal", false, api.get(ENGINE))?;
        objects::require_owned(
            &current.metadata,
            deployment,
            &deployment.network_engine.namespace,
        )?;
        Ok(current)
    }

    fn removal_node_bindings(
        &self,
        deployment: &Deployment,
    ) -> Result<BTreeMap<ObjectName, ObjectUid>, KubernetesError> {
        let api: Api<Node> = Api::all(self.api.clone());
        let nodes = self.call(
            "read installation node identities",
            false,
            api.list(&ListParams::default().labels(&format!(
                "kubernetes.io/os=linux,kubernetes.io/arch={}",
                deployment.architecture().as_str()
            ))),
        )?;
        nodes
            .items
            .into_iter()
            .map(|node| {
                if node.metadata.deletion_timestamp.is_some() {
                    return Err(pending());
                }
                Ok((
                    ObjectName::new(node.metadata.name.ok_or_else(unavailable)?)?,
                    ObjectUid::new(node.metadata.uid.ok_or_else(unavailable)?)?,
                ))
            })
            .collect()
    }

    pub fn node_removal_targets(
        &self,
        deployment: &Deployment,
    ) -> Result<NodeRemovalTargets, KubernetesError> {
        let current = self.engine_for_removal(deployment)?;
        Ok(NodeRemovalTargets {
            engine_uid: ObjectUid::new(current.metadata.uid.ok_or_else(unavailable)?)?,
            nodes: self.removal_node_bindings(deployment)?,
        })
    }

    pub(super) fn require_writers_absent(
        &self,
        deployment: &Deployment,
    ) -> Result<(), KubernetesError> {
        self.check_installation(deployment)?;
        for namespace in [&deployment.system_namespace, &deployment.workload_namespace] {
            let workloads: Api<StatefulSet> =
                Api::namespaced(self.api.clone(), namespace.name.as_str());
            if self
                .call(
                    "confirm stopped installation workload generations",
                    false,
                    workloads.list(&ListParams::default()),
                )?
                .items
                .iter()
                .any(|workload| !crate::resources::compute_stopped(workload))
            {
                return Err(pending());
            }
            let api: Api<Pod> = Api::namespaced(self.api.clone(), namespace.name.as_str());
            if !self
                .call(
                    "confirm installation writers are absent",
                    false,
                    api.list(&ListParams::default()),
                )?
                .items
                .is_empty()
            {
                return Err(pending());
            }
        }
        Ok(())
    }

    /// Retained removal stops the existing DaemonSet without deleting its
    /// identity or node profile. Normal setup restores its Linux selector.
    pub fn stop_node_engine(
        &self,
        deployment: &Deployment,
        expected: &ObjectUid,
    ) -> Result<(), KubernetesError> {
        self.require_writers_absent(deployment)?;
        let current = self.engine_for_removal(deployment)?;
        if current.metadata.uid.as_deref() != Some(expected.as_str()) {
            return Err(unavailable());
        }
        let mut desired = current.clone();
        desired
            .spec
            .as_mut()
            .and_then(|spec| spec.template.spec.as_mut())
            .ok_or_else(unavailable)?
            .node_selector
            .as_mut()
            .ok_or_else(unavailable)?
            .insert("kubernetes.io/os".into(), "spacesuit-stopped".into());
        if desired.spec != current.spec {
            desired.status = None;
            desired.metadata.managed_fields = None;
            desired = objects::patch_owned(
                self,
                deployment,
                &deployment.network_engine.namespace,
                &Api::namespaced(
                    self.api.clone(),
                    deployment.network_engine.namespace.name.as_str(),
                ),
                &desired,
                &current,
            )?;
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        let pods: Api<Pod> = Api::namespaced(
            self.api.clone(),
            deployment.network_engine.namespace.name.as_str(),
        );
        loop {
            let observed = self.engine_for_removal(deployment)?;
            if observed.metadata.uid != current.metadata.uid || observed.spec != desired.spec {
                return Err(unavailable());
            }
            if engine_stopped(&observed)
                && self
                    .call(
                        "confirm stopped engine Pod absence",
                        false,
                        pods.list(&ListParams::default()),
                    )?
                    .items
                    .is_empty()
            {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(pending());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    /// The shared removal journal saves these targets before the first patch.
    /// Missing or replaced nodes remain incomplete; no node is force-deleted.
    pub fn remove_node_files(
        &self,
        deployment: &Deployment,
        targets: &NodeRemovalTargets,
    ) -> Result<(), KubernetesError> {
        self.require_writers_absent(deployment)?;
        for namespace in [
            &deployment.system_namespace,
            &deployment.workload_namespace,
            &deployment.network_engine.namespace,
        ] {
            let claims: Api<PersistentVolumeClaim> =
                Api::namespaced(self.api.clone(), namespace.name.as_str());
            if !self
                .call(
                    "confirm claim-owned storage removal",
                    false,
                    claims.list(&ListParams::default()),
                )?
                .items
                .is_empty()
            {
                return Err(pending());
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
                volume
                    .spec
                    .as_ref()
                    .and_then(|spec| spec.storage_class_name.as_deref())
                    == Some(deployment.storage.class_name.as_str())
            })
        {
            return Err(pending());
        }
        if targets.nodes.is_empty() || self.removal_node_bindings(deployment)? != targets.nodes {
            return Err(pending());
        }
        let current = self.engine_for_removal(deployment)?;
        if current.metadata.uid.as_deref() != Some(targets.engine_uid.as_str()) {
            return Err(unavailable());
        }
        let mut desired = cleanup_workload(&current, deployment)?;
        if current.spec != desired.spec {
            desired = objects::patch_owned(
                self,
                deployment,
                &deployment.network_engine.namespace,
                &Api::namespaced(
                    self.api.clone(),
                    deployment.network_engine.namespace.name.as_str(),
                ),
                &desired,
                &current,
            )?;
        }
        let deadline = Instant::now() + Duration::from_secs(180);
        let pods: Api<Pod> = Api::namespaced(
            self.api.clone(),
            deployment.network_engine.namespace.name.as_str(),
        );
        loop {
            let observed = self.engine_for_removal(deployment)?;
            if observed.metadata.uid != current.metadata.uid || observed.spec != desired.spec {
                return Err(unavailable());
            }
            let observed_pods = self.call(
                "observe per-node file cleanup",
                false,
                pods.list(&ListParams::default()),
            )?;
            let pod_count = observed_pods.items.len();
            let mut completed = std::collections::BTreeSet::new();
            for pod in observed_pods.items {
                let owned = pod
                    .metadata
                    .owner_references
                    .as_ref()
                    .is_some_and(|owners| {
                        owners.iter().any(|owner| {
                            owner.kind == "DaemonSet"
                                && owner.api_version == "apps/v1"
                                && owner.uid == targets.engine_uid.as_str()
                        })
                    });
                if !owned {
                    return Err(unavailable());
                }
                let Some(spec) = pod.spec.as_ref() else {
                    return Err(unavailable());
                };
                if pod.metadata.deletion_timestamp.is_none()
                    && spec.containers
                        == desired
                            .spec
                            .as_ref()
                            .unwrap()
                            .template
                            .spec
                            .as_ref()
                            .unwrap()
                            .containers
                    && spec.init_containers.as_ref().is_some_and(|containers| {
                        containers.len() == 1 && containers[0].name == CLEANUP
                    })
                    && pod.status.as_ref().is_some_and(|status| {
                        status.phase.as_deref() == Some("Running")
                            && status
                                .init_container_statuses
                                .as_ref()
                                .is_some_and(|containers| {
                                    containers.len() == 1
                                        && containers[0].name == CLEANUP
                                        && containers[0]
                                            .state
                                            .as_ref()
                                            .and_then(|state| state.terminated.as_ref())
                                            .is_some_and(|exit| exit.exit_code == 0)
                                })
                    })
                {
                    completed.insert(ObjectName::new(
                        spec.node_name.clone().ok_or_else(unavailable)?,
                    )?);
                }
            }
            if pod_count == targets.nodes.len()
                && completed.len() == targets.nodes.len()
                && targets.nodes.keys().all(|node| completed.contains(node))
            {
                if self.removal_node_bindings(deployment)? != targets.nodes {
                    return Err(pending());
                }
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(pending());
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::operations::TargetArchitecture;

    // TC-CON-BACKEND-KUBERNETES-001 / K27: maintenance keeps the selected
    // native node pool while replacing the engine with owned cleanup work.
    #[test]
    fn cleanup_targets_the_frozen_native_nodes() {
        for architecture in [TargetArchitecture::Arm64, TargetArchitecture::Amd64] {
            let mut deployment: Deployment =
                serde_json::from_value(crate::test_support::deployment()).unwrap();
            deployment.architecture = Some(architecture);
            let (profile, digest) = super::super::node::node_profile(architecture, "6.18").unwrap();
            deployment.default_runtime.seccomp.profile_digest = digest;
            let current = super::super::node::NodeInstallation::new(&deployment, profile)
                .unwrap()
                .engine;
            let desired = cleanup_workload(&current, &deployment).unwrap();
            let pod = desired.spec.unwrap().template.spec.unwrap();
            assert_eq!(pod.node_selector, Some(deployment.node_selector()));
            assert_eq!(
                pod.containers[0].image.as_deref(),
                Some(deployment.images.controller.as_str())
            );
        }
    }
}
