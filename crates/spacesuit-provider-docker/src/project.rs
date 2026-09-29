//! One prepared project in the Controller's existing private runtime storage.
use std::{fs, io::Read, path::Path};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    configuration::{ConfigurationDocument, Digest},
    host_control::{HostControlError, Id},
    projections::{
        AuthenticationCapture, AuthenticationDelivery, AuthenticationSnapshot,
        PreparedProjectionSet, capture_authentication, validate_prepared_projections,
    },
    runtime_control::{FreshTemplateCapability, RuntimeControllerQuota},
    workspace::PreparedWorkspace,
};
use zeroize::Zeroizing;

use crate::{ContainerImage, DevContainerAttachIdentity, DockerTarget};

/// One bounded private admin transfer, including base64 file data and metadata.
pub use spacesuit_core::runtime_control::MAX_PREPARED_PROJECT_BYTES;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerPreparedProject {
    pub runtime_id: Id,
    pub target_fingerprint: Digest,
    #[serde(
        serialize_with = "ConfigurationDocument::serialize_prepared",
        deserialize_with = "ConfigurationDocument::deserialize_prepared"
    )]
    pub configuration: ConfigurationDocument,
    pub plan_fingerprint: Digest,
    pub image: ContainerImage,
    pub workspace: PreparedWorkspace,
    pub projections: PreparedProjectionSet,
    pub authentication: Option<AuthenticationSnapshot>,
    pub dev_container_attach: DevContainerAttachIdentity,
    pub project_quota: RuntimeControllerQuota,
}

impl std::fmt::Debug for DockerPreparedProject {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DockerPreparedProject")
            .field("runtime_id", &self.runtime_id)
            .field("project_id", &self.configuration.project_id())
            .field("inputs", &"[REDACTED]")
            .finish()
    }
}

impl DockerPreparedProject {
    /// Finish native capture before transport. Live auth remains a mount; only
    /// explicitly selected copy delivery reads and retains credential bytes.
    pub fn capture_authentication(&mut self) -> Result<(), HostControlError> {
        self.authentication = match self.projections.authentication.take() {
            Some(intent) if intent.delivery() == AuthenticationDelivery::Copy => {
                match capture_authentication(intent, None) {
                    AuthenticationCapture::Available(snapshot) => Some(snapshot),
                    AuthenticationCapture::Unavailable(_) => {
                        return Err(HostControlError::invalid(
                            "selected Codex authentication is unavailable",
                        ));
                    }
                }
            }
            _ => None,
        };
        Ok(())
    }

    pub fn validate(&self, runtime_id: &Id, target: &DockerTarget) -> Result<(), HostControlError> {
        if self.runtime_id != *runtime_id || self.target_fingerprint != *target.fingerprint() {
            return Err(HostControlError::invalid(
                "prepared project belongs to another runtime",
            ));
        }
        Id::new(self.configuration.project_id())?;
        ContainerImage::new(self.image.as_str())?;
        self.project_quota.validate()?;
        self.workspace
            .validate_for(&self.configuration)
            .map_err(|_| {
                HostControlError::invalid("prepared workspace differs from configuration")
            })?;
        validate_prepared_projections(
            &self.configuration,
            &self.projections,
            &self.plan_fingerprint,
            self.authentication.as_ref(),
        )
        .map_err(|_| {
            HostControlError::invalid("prepared project inputs are invalid or incomplete")
        })?;
        DevContainerAttachIdentity::from_label_values(
            self.dev_container_attach.local_folder().to_owned(),
            self.dev_container_attach.config_file().to_owned(),
        )?;
        Ok(())
    }

    pub fn capability(&self) -> Result<FreshTemplateCapability, HostControlError> {
        let project_id = Id::new(self.configuration.project_id())?;
        // Credential bytes never participate in a public template revision.
        let template_revision = Digest::of_json(&serde_json::json!({
            "configuration": self.configuration.configuration_digest(),
            "plan": self.plan_fingerprint,
            "image": self.image,
        }))
        .map_err(|_| HostControlError::invalid("prepared project identity is invalid"))?;
        Ok(FreshTemplateCapability {
            template_id: project_id.clone(),
            project_id,
            template_revision,
            project_quota: self.project_quota,
            configured_ref: self
                .workspace
                .remote_intent()
                .and_then(|workspace| workspace.requested_ref())
                .cloned(),
        })
    }
}

pub(crate) fn read(path: &Path) -> Result<DockerPreparedProject, HostControlError> {
    regular_file(path)?;
    let mut bytes = Zeroizing::new(Vec::new());
    fs::File::open(path)
        .and_then(|file| {
            file.take((MAX_PREPARED_PROJECT_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
        })
        .map_err(|_| storage_error())?;
    if bytes.len() > MAX_PREPARED_PROJECT_BYTES {
        return Err(storage_error());
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("prepared project cannot be decoded"))
}

pub(crate) fn write(path: &Path, project: &DockerPreparedProject) -> Result<(), HostControlError> {
    regular_file(path)?;
    let bytes = Zeroizing::new(serde_json::to_vec(project).map_err(|_| storage_error())?);
    if bytes.len() > MAX_PREPARED_PROJECT_BYTES {
        return Err(HostControlError::invalid(
            "prepared project exceeds its byte bound",
        ));
    }
    let stage = path.with_extension("new");
    regular_file(&stage)?;
    if stage.exists() {
        // One Controller owner serializes registration. A leftover stage is an
        // interrupted transfer, never another published project or user file.
        fs::remove_file(&stage).map_err(|_| storage_error())?;
    }
    let result = (|| {
        crate::runtime_control::write_new_file(&stage, &bytes)?;
        fs::rename(&stage, path).map_err(|_| storage_error())?;
        crate::runtime_control::sync_directory(path.parent().ok_or_else(storage_error)?)
    })();
    if result.is_err() && stage.exists() {
        fs::remove_file(&stage).map_err(|_| storage_error())?;
    }
    result
}

fn regular_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.is_file()
                && !metadata.file_type().is_symlink()
                && metadata.len() <= MAX_PREPARED_PROJECT_BYTES as u64 =>
        {
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(storage_error()),
    }
}

fn storage_error() -> HostControlError {
    HostControlError::invalid("prepared project storage is unavailable or unsafe")
}
