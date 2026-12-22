//! Private automatic source mappings from IFC-BACKEND-KUBERNETES-PROVIDER-001.
use crate::{Deployment, KubernetesError, KubernetesReason, ObjectName, ObjectUid};
use serde::{Deserialize, Serialize};
use spacesuit_core::{configuration::Digest, host_control::Id};
use std::{collections::BTreeSet, fmt};

mod materializer;

pub(crate) const AUTH_SOURCE_CLAIM_UID: &str = "spacesuit.dev/live-auth-claim-uid";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum ClusterInputKind {
    #[serde(rename = "cluster-pvc")]
    ClusterPvc,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputEntryType {
    File,
    Directory,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InputAccess {
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ClusterInputBinding {
    pub kind: ClusterInputKind,
    pub namespace_uid: ObjectUid,
    pub claim_name: ObjectName,
    pub claim_uid: ObjectUid,
    pub relative_path: String,
    pub target_path: String,
    pub entry_type: InputEntryType,
    pub access: InputAccess,
}

impl ClusterInputBinding {
    pub(crate) fn auth_directory(&self) -> Option<&str> {
        let directory = self.relative_path.strip_suffix("/auth.json")?;
        let digest = directory.strip_suffix("/published")?;
        (digest.len() == 64
            && digest.bytes().all(|b| b.is_ascii_hexdigit())
            && self.entry_type == InputEntryType::File
            && self.access == InputAccess::ReadOnly
            && self
                .target_path
                .strip_prefix("/home/")
                .and_then(|path| path.strip_suffix("/.codex/auth.json"))
                .is_some_and(|user| !user.is_empty() && !user.contains('/')))
        .then_some(directory)
    }

    pub fn validate(&self) -> Result<(), KubernetesError> {
        if (self.relative_path.ends_with("/published/auth.json") && self.auth_directory().is_none())
            || self.relative_path.is_empty()
            || self.relative_path.chars().count() > 4096
            || self.relative_path.contains('\\')
            || self.relative_path.chars().any(char::is_control)
            || self
                .relative_path
                .split('/')
                .any(|part| part.is_empty() || matches!(part, "." | ".."))
            || !self.target_path.starts_with('/')
            || self.target_path.chars().count() > 4096
            || self.target_path.chars().any(char::is_control)
        {
            return Err(invalid());
        }
        Ok(())
    }
}

impl fmt::Debug for ClusterInputBinding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClusterInputBinding")
            .field("namespace_uid", &self.namespace_uid)
            .field("claim_uid", &self.claim_uid)
            .field("entry_type", &self.entry_type)
            .field("access", &self.access)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum PreparedSourceVersion {
    #[serde(rename = "spacesuit.prepared-source-bindings/v1")]
    V1,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceBinding {
    pub source_id: Id,
    pub binding: ClusterInputBinding,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedSourceBindings {
    pub schema_version: PreparedSourceVersion,
    pub runtime_id: Id,
    pub workload_namespace_uid: ObjectUid,
    pub bindings: Vec<SourceBinding>,
}

impl PreparedSourceBindings {
    pub fn validate_for(&self, deployment: &Deployment) -> Result<(), KubernetesError> {
        if self.runtime_id != deployment.runtime_id
            || self.workload_namespace_uid != deployment.workload_namespace.uid
        {
            return Err(KubernetesError::new(
                KubernetesReason::TargetMismatch,
                "prepared sources belong to another installation",
            ));
        }
        if self.bindings.len() > 64
            || (!self.bindings.is_empty() && deployment.storage.sources_gib.is_none())
        {
            return Err(invalid());
        }
        let mut sources = BTreeSet::new();
        let mut targets = BTreeSet::new();
        let mut claim_uid = None;
        for source in &self.bindings {
            Id::new(source.source_id.as_str()).map_err(|_| invalid())?;
            source.binding.validate()?;
            if !sources.insert(&source.source_id)
                || !targets.insert(&source.binding.target_path)
                || source.binding.namespace_uid != self.workload_namespace_uid
                || source.binding.claim_name.as_str() != crate::installation::SOURCES
                || claim_uid.is_some_and(|uid| uid != &source.binding.claim_uid)
            {
                return Err(invalid());
            }
            claim_uid = Some(&source.binding.claim_uid);
        }
        Ok(())
    }

    pub fn digest(&self) -> Result<Digest, KubernetesError> {
        Digest::of_json(&serde_json::to_value(self).expect("typed source bindings serialize"))
            .map_err(|_| invalid())
    }
}

impl crate::KubernetesClient {
    /// Translate already checked selections without reopening native paths.
    /// The captured entry type and exact source-claim UID enter the plan digest.
    pub fn prepare_source_bindings(
        &self,
        deployment: &Deployment,
        mounts: &[spacesuit_core::projections::ProjectionMount],
    ) -> Result<PreparedSourceBindings, KubernetesError> {
        use k8s_openapi::api::core::v1::PersistentVolumeClaim;
        use spacesuit_core::projections::ProjectionEntryType;
        let mut prepared = PreparedSourceBindings {
            schema_version: PreparedSourceVersion::V1,
            runtime_id: deployment.runtime_id.clone(),
            workload_namespace_uid: deployment.workload_namespace.uid.clone(),
            bindings: Vec::new(),
        };
        if mounts.is_empty() {
            return Ok(prepared);
        }
        if deployment.storage.sources_gib.is_none() {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "this runtime has no qualified shared live-source storage",
            ));
        }
        self.check_installation(deployment)?;
        let claims: kube::Api<PersistentVolumeClaim> = kube::Api::namespaced(
            self.api.clone(),
            deployment.workload_namespace.name.as_str(),
        );
        let claim = self.call(
            "read shared source claim",
            false,
            claims.get(crate::installation::SOURCES),
        )?;
        crate::installation::objects::require_owned(
            &claim.metadata,
            deployment,
            &deployment.workload_namespace,
        )?;
        let spec = claim.spec.as_ref().ok_or_else(invalid)?;
        if spec
            .access_modes
            .as_ref()
            .is_none_or(|modes| modes != &["ReadWriteMany"])
            || spec.storage_class_name.as_deref() != Some(deployment.storage.class_name.as_str())
            || claim
                .status
                .as_ref()
                .and_then(|status| status.phase.as_deref())
                != Some("Bound")
        {
            return Err(KubernetesError::new(
                KubernetesReason::UnsupportedCapability,
                "shared live-source storage is not bound with qualified multi-node access",
            ));
        }
        let uid = ObjectUid::new(claim.metadata.uid.ok_or_else(invalid)?)?;
        for mount in mounts {
            let entry_type = match mount.entry_type().ok_or_else(invalid)? {
                ProjectionEntryType::File => InputEntryType::File,
                ProjectionEntryType::Directory => InputEntryType::Directory,
            };
            prepared.bindings.push(SourceBinding {
                source_id: mount.projection_id().clone(),
                binding: ClusterInputBinding {
                    kind: ClusterInputKind::ClusterPvc,
                    namespace_uid: deployment.workload_namespace.uid.clone(),
                    claim_name: ObjectName::new(crate::installation::SOURCES)?,
                    claim_uid: uid.clone(),
                    relative_path: format!(
                        "{}/{}",
                        &mount.source_path_digest().as_str()[7..],
                        if mount.follows_auth_symlink() {
                            "published/auth.json"
                        } else {
                            "data"
                        }
                    ),
                    target_path: mount.target_path().to_owned(),
                    entry_type,
                    access: if mount.writable() {
                        InputAccess::ReadWrite
                    } else {
                        InputAccess::ReadOnly
                    },
                },
            });
        }
        prepared.validate_for(deployment)?;
        Ok(prepared)
    }
}

fn invalid() -> KubernetesError {
    KubernetesError::new(
        KubernetesReason::StateIncompatible,
        "source bindings are incomplete, conflicting or outside their contract",
    )
}
