use crate::{Deployment, KubernetesError, KubernetesReason, NamespaceBinding, RuntimeConnection};
use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{ProviderKind, RuntimeTarget},
    configuration::Digest,
    host_control::Id,
};

/// Stable installation identity. Changing resource limits or upgrading an image
/// does not move the runtime; replacing any namespace does.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KubernetesTarget {
    runtime_id: Id,
    system_namespace: NamespaceBinding,
    workload_namespace: NamespaceBinding,
    engine_namespace: NamespaceBinding,
    #[serde(skip_serializing_if = "Option::is_none")]
    connection: Option<RuntimeConnection>,
    #[serde(skip)]
    fingerprint: Digest,
}

impl KubernetesTarget {
    pub fn new(
        deployment: &Deployment,
        connection: Option<RuntimeConnection>,
    ) -> Result<Self, KubernetesError> {
        deployment.validate()?;
        Self::from_binding(
            deployment.runtime_id.clone(),
            deployment.system_namespace.clone(),
            deployment.workload_namespace.clone(),
            deployment.network_engine.namespace.clone(),
            connection,
        )
    }

    fn from_binding(
        runtime_id: Id,
        system_namespace: NamespaceBinding,
        workload_namespace: NamespaceBinding,
        engine_namespace: NamespaceBinding,
        connection: Option<RuntimeConnection>,
    ) -> Result<Self, KubernetesError> {
        let namespaces = [&system_namespace, &workload_namespace, &engine_namespace];
        if namespaces
            .iter()
            .map(|ns| &ns.name)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != 3
            || namespaces
                .iter()
                .map(|ns| &ns.uid)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != 3
            || connection
                .as_ref()
                .is_some_and(|connection| connection.runtime_id != runtime_id)
        {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "runtime namespace or connection identities are inconsistent",
            ));
        }
        if let Some(connection) = &connection {
            connection.validate()?;
        }
        let fingerprint = installation_fingerprint(
            &runtime_id,
            &system_namespace,
            &workload_namespace,
            &engine_namespace,
        )?;
        Ok(Self {
            runtime_id,
            system_namespace,
            workload_namespace,
            engine_namespace,
            connection,
            fingerprint,
        })
    }

    pub fn runtime_id(&self) -> &Id {
        &self.runtime_id
    }
    pub fn system_namespace(&self) -> &NamespaceBinding {
        &self.system_namespace
    }
    pub fn workload_namespace(&self) -> &NamespaceBinding {
        &self.workload_namespace
    }
    pub fn engine_namespace(&self) -> &NamespaceBinding {
        &self.engine_namespace
    }
    pub fn connection(&self) -> Option<&RuntimeConnection> {
        self.connection.as_ref()
    }
}

impl RuntimeTarget for KubernetesTarget {
    fn provider(&self) -> ProviderKind {
        ProviderKind::Kubernetes
    }
    fn fingerprint(&self) -> &Digest {
        &self.fingerprint
    }
}

impl<'de> Deserialize<'de> for KubernetesTarget {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Record {
            runtime_id: Id,
            system_namespace: NamespaceBinding,
            workload_namespace: NamespaceBinding,
            engine_namespace: NamespaceBinding,
            #[serde(default)]
            connection: Option<RuntimeConnection>,
        }
        let record = Record::deserialize(deserializer)?;
        Self::from_binding(
            record.runtime_id,
            record.system_namespace,
            record.workload_namespace,
            record.engine_namespace,
            record.connection,
        )
        .map_err(serde::de::Error::custom)
    }
}

pub(crate) fn installation_fingerprint(
    runtime_id: &Id,
    system: &NamespaceBinding,
    workload: &NamespaceBinding,
    engine: &NamespaceBinding,
) -> Result<Digest, KubernetesError> {
    Digest::of_json(&serde_json::json!({"runtimeId":runtime_id, "systemNamespace":system, "workloadNamespace":workload, "engineNamespace":engine}))
        .map_err(|_| KubernetesError::new(KubernetesReason::TargetMismatch, "installation identity could not be canonicalized"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ObjectUid;

    #[test]
    fn target_binds_namespace_identity_without_binding_machine_paths_or_resource_sizes() {
        // TC-CON-BACKEND-KUBERNETES-001: frozen runtime selection / K02.
        let mut deployment: Deployment =
            serde_json::from_value(crate::test_support::deployment()).unwrap();
        let controller = KubernetesTarget::new(&deployment, None).unwrap();
        let native = KubernetesTarget::new(
            &deployment,
            Some(
                RuntimeConnection::new(
                    deployment.runtime_id.clone(),
                    std::path::Path::new("/private/kubeconfig"),
                    "selected".into(),
                )
                .unwrap(),
            ),
        )
        .unwrap();
        assert_eq!(controller.fingerprint(), native.fingerprint());
        assert_eq!(
            native,
            serde_json::from_slice::<KubernetesTarget>(&serde_json::to_vec(&native).unwrap())
                .unwrap()
        );
        assert!(!format!("{native:?}").contains("/private/kubeconfig"));
        deployment.resources.controller.cpu_limit_milli += 1;
        assert_eq!(
            controller.fingerprint(),
            KubernetesTarget::new(&deployment, None)
                .unwrap()
                .fingerprint()
        );
        deployment.system_namespace.uid =
            ObjectUid::new("00000000-0000-0000-0000-000000000099").unwrap();
        assert_ne!(
            controller.fingerprint(),
            KubernetesTarget::new(&deployment, None)
                .unwrap()
                .fingerprint()
        );
        let mut invalid = serde_json::to_value(&native).unwrap();
        invalid["connection"]["runtimeId"] = serde_json::json!("another-runtime");
        assert!(serde_json::from_value::<KubernetesTarget>(invalid).is_err());
    }
}
