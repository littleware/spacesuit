//! Typed installation objects and effects. Shared setup owns their sequencing.
mod control;
mod discovery;
mod k3d;
mod maintenance;
mod namespaces;
mod node;
mod node_removal;
pub(crate) mod objects;
mod qualification;
mod rbac;
mod removal;
mod storage;
pub(crate) mod tls;
mod workloads;

pub use discovery::ClusterFacts;
pub use namespaces::{InstallationNamespaceRole, InstallationNamespaces};
pub(crate) use node::DEFAULT_CAPABILITIES;
pub use node_removal::NodeRemovalTargets;
pub use removal::{InstallationObject, InstallationRemovalTargets};
pub(crate) use storage::SOURCES;
#[cfg(target_os = "linux")]
pub(crate) use storage::storage_directory_name;
pub use workloads::{CONTROL_PORT, CONTROL_TLS_DIRECTORY, DEPLOYMENT_FILE};

use crate::{Deployment, NamespaceBinding, Resources};
use k8s_openapi::{
    api::core::v1::{Capabilities, ResourceRequirements, SeccompProfile, SecurityContext},
    apimachinery::pkg::{
        api::resource::Quantity,
        apis::meta::v1::{ObjectMeta, OwnerReference},
    },
};
use spacesuit_core::configuration::Digest;
use std::collections::BTreeMap;

impl crate::KubernetesClient {
    /// Physical role/account reconciliation under the shared setup operation.
    pub fn install_authority(&self, deployment: &Deployment) -> Result<(), crate::KubernetesError> {
        use k8s_openapi::api::core::v1::ServiceAccount;
        use kube::Api;
        self.check_installation(deployment)?;
        let roles = rbac::ControllerRoles::new(deployment);
        let system = &deployment.system_namespace;
        let workload = &deployment.workload_namespace;
        let engine = &deployment.network_engine.namespace;
        macro_rules! apply {
            ($namespace:expr, $value:expr) => {
                objects::reconcile(
                    self,
                    deployment,
                    $namespace,
                    &Api::namespaced(self.api.clone(), $namespace.name.as_str()),
                    &$value,
                )?
            };
        }
        apply!(system, roles.account);
        apply!(workload, roles.workload);
        apply!(workload, roles.workload_binding);
        apply!(engine, roles.engine);
        apply!(engine, roles.engine_binding);
        objects::reconcile(
            self,
            deployment,
            system,
            &Api::all(self.api.clone()),
            &roles.namespaces,
        )?;
        objects::reconcile(
            self,
            deployment,
            system,
            &Api::all(self.api.clone()),
            &roles.namespaces_binding,
        )?;
        if let Some((role, binding)) = roles.renewal {
            apply!(system, role);
            apply!(system, binding);
        }
        apply!(
            workload,
            ServiceAccount {
                metadata: metadata(
                    deployment,
                    workload,
                    deployment.workload_service_account_name.as_str(),
                    "workload"
                ),
                automount_service_account_token: Some(false),
                ..Default::default()
            }
        );
        Ok(())
    }

    /// Install the namespace engine and automatic per-node profile preparation.
    pub fn install_node_engine(
        &self,
        deployment: &Deployment,
        profile: String,
    ) -> Result<(), crate::KubernetesError> {
        use kube::Api;
        self.check_installation(deployment)?;
        let node = node::NodeInstallation::new(deployment, profile)?;
        let namespace = &deployment.network_engine.namespace;
        objects::reconcile(
            self,
            deployment,
            namespace,
            &Api::namespaced(self.api.clone(), namespace.name.as_str()),
            &node.account,
        )?;
        objects::reconcile(
            self,
            deployment,
            namespace,
            &Api::namespaced(self.api.clone(), namespace.name.as_str()),
            &node.profile,
        )?;
        objects::reconcile(
            self,
            deployment,
            namespace,
            &Api::namespaced(self.api.clone(), namespace.name.as_str()),
            &node.engine,
        )?;
        Ok(())
    }
}

pub(crate) const CONTROLLER: &str = "controller";
pub(crate) const RUNTIME_LABEL: &str = "spacesuit.dev/runtime";
pub(crate) const COMPONENT_LABEL: &str = "spacesuit.dev/component";
pub(crate) const RUNTIME_ANNOTATION: &str = "spacesuit.dev/runtime-id";
pub(crate) const NAMESPACE_ANNOTATION: &str = "spacesuit.dev/namespace-uid";

fn labels(deployment: &Deployment, component: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("app.kubernetes.io/part-of".into(), "spacesuit".into()),
        (
            RUNTIME_LABEL.into(),
            Digest::of_text(deployment.runtime_id.as_str()).as_str()[7..39].into(),
        ),
        (COMPONENT_LABEL.into(), component.into()),
    ])
}

pub(crate) fn metadata(
    deployment: &Deployment,
    namespace: &NamespaceBinding,
    name: &str,
    component: &str,
) -> ObjectMeta {
    ObjectMeta {
        name: Some(name.into()),
        namespace: Some(namespace.name.as_str().into()),
        labels: Some(labels(deployment, component)),
        annotations: Some(BTreeMap::from([
            (RUNTIME_ANNOTATION.into(), deployment.runtime_id.to_string()),
            (NAMESPACE_ANNOTATION.into(), namespace.uid.as_str().into()),
        ])),
        owner_references: Some(vec![OwnerReference {
            api_version: "v1".into(),
            kind: "Namespace".into(),
            name: namespace.name.as_str().into(),
            uid: namespace.uid.as_str().into(),
            block_owner_deletion: Some(false),
            controller: Some(false),
        }]),
        ..Default::default()
    }
}

pub(crate) fn resources(bounds: Resources) -> ResourceRequirements {
    // Emit the API's canonical integral quantity representation. Otherwise a
    // read-back of 1000m as 1 or 1024Mi as 1Gi falsely changes the intent.
    fn quantity(mut value: u32, base: u32, units: &[&str]) -> Quantity {
        let mut unit = 0;
        while value > 0 && value.is_multiple_of(base) && unit + 1 < units.len() {
            value /= base;
            unit += 1;
        }
        Quantity(format!("{value}{}", units[unit]))
    }
    let cpu = |value| quantity(value, 1000, &["m", "", "k", "M"]);
    let memory = |value| quantity(value, 1024, &["Mi", "Gi", "Ti", "Pi"]);
    ResourceRequirements {
        requests: Some(BTreeMap::from([
            ("cpu".into(), cpu(bounds.cpu_request_milli)),
            ("memory".into(), memory(bounds.memory_request_mib)),
            // Pod defaulting copies an omitted request from its limit, but
            // workload templates do not. Keep intent and Pod read-back equal.
            (
                "ephemeral-storage".into(),
                memory(bounds.ephemeral_limit_mib),
            ),
        ])),
        limits: Some(BTreeMap::from([
            ("cpu".into(), cpu(bounds.cpu_limit_milli)),
            ("memory".into(), memory(bounds.memory_limit_mib)),
            (
                "ephemeral-storage".into(),
                memory(bounds.ephemeral_limit_mib),
            ),
        ])),
        ..Default::default()
    }
}

fn security(uid: i64, capabilities: &[&str]) -> SecurityContext {
    SecurityContext {
        run_as_user: Some(uid),
        run_as_group: Some(uid),
        run_as_non_root: Some(uid != 0),
        privileged: Some(false),
        allow_privilege_escalation: Some(false),
        read_only_root_filesystem: Some(true),
        capabilities: Some(Capabilities {
            drop: Some(vec!["ALL".into()]),
            add: Some(
                capabilities
                    .iter()
                    .map(|capability| (*capability).into())
                    .collect(),
            ),
        }),
        seccomp_profile: Some(SeccompProfile {
            type_: "RuntimeDefault".into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}
