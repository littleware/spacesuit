//! Private registration bindings from IFC-CONFIGURATION-POLICY-PLAN-001.
//! These contain identities and digests, never Kubernetes API objects or credentials.
use serde::{Deserialize, Serialize};

use super::{ConfigurationDocument, ConfigurationError, Digest, schema};
use crate::host_control::Id;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesNamespaceBinding {
    pub name: String,
    pub uid: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    rename = "kubernetes",
    rename_all = "camelCase",
    deny_unknown_fields
)]
pub struct KubernetesBackendConfiguration {
    pub runtime_id: Id,
    pub system_namespace: KubernetesNamespaceBinding,
    pub workload_namespace: KubernetesNamespaceBinding,
    pub deployment_digest: Digest,
}

impl<'de> Deserialize<'de> for KubernetesBackendConfiguration {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Serde's tag on a struct affects serialization only. Read through the
        // closed tagged union so the discriminator is checked in both directions.
        #[derive(Deserialize)]
        #[serde(
            tag = "kind",
            rename_all = "kebab-case",
            rename_all_fields = "camelCase",
            deny_unknown_fields
        )]
        enum Record {
            Kubernetes {
                runtime_id: Id,
                system_namespace: KubernetesNamespaceBinding,
                workload_namespace: KubernetesNamespaceBinding,
                deployment_digest: Digest,
            },
        }
        let Record::Kubernetes {
            runtime_id,
            system_namespace,
            workload_namespace,
            deployment_digest,
        } = Record::deserialize(deserializer)?;
        Ok(Self {
            runtime_id,
            system_namespace,
            workload_namespace,
            deployment_digest,
        })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KubernetesProviderBinding {
    pub backend: KubernetesBackendConfiguration,
    pub qualification_digest: Digest,
    pub source_bindings_digest: Digest,
}

pub(super) fn validate_binding(
    configuration: &ConfigurationDocument,
    binding: Option<&KubernetesProviderBinding>,
    input: &super::BackendCapabilityInput,
) -> Result<(), ConfigurationError> {
    use super::{ErrorCode, ProviderKind};
    let matches = match (input.provider, binding) {
        (ProviderKind::Docker, None) => configuration.value()["backend"]["kind"] == "docker",
        (ProviderKind::Kubernetes, Some(binding)) => {
            let backend = serde_json::to_value(&binding.backend).expect("typed binding serializes");
            schema::validate_kubernetes_backend(&backend)?;
            configuration.value()["backend"] == backend
                && input.runtime_id.as_ref() == Some(&binding.backend.runtime_id)
                && input.workload_namespace_uid.as_ref()
                    == Some(&binding.backend.workload_namespace.uid)
                && input.qualification_digest.as_ref() == Some(&binding.qualification_digest)
        }
        _ => false,
    };
    if matches {
        Ok(())
    } else {
        Err(ConfigurationError::new(
            ErrorCode::ObservationInvalid,
            "/providerBinding",
            "provider observations do not match the selected installation and qualification",
            true,
        ))
    }
}
