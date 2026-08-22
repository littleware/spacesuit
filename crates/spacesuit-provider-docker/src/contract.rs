use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use spacesuit_core::{
    configuration::Digest,
    host_control::{HostControlError, Id, OwnershipProof},
    workspace::PreparedWorkspace,
};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DockerProduct {
    #[serde(rename = "docker-desktop")]
    DockerDesktop,
    #[serde(rename = "orbstack")]
    OrbStack,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerTarget {
    product: DockerProduct,
    context: Id,
    fingerprint: Digest,
}

impl DockerTarget {
    pub fn new(
        product: DockerProduct,
        context: impl Into<String>,
    ) -> Result<Self, HostControlError> {
        let context = Id::new(context)?;
        let fingerprint = Digest::of_json(&serde_json::json!({
            "product": product,
            "context": context,
        }))
        .map_err(|_| HostControlError::invalid("Docker target could not be canonicalized"))?;
        Ok(Self {
            product,
            context,
            fingerprint,
        })
    }

    #[must_use]
    pub const fn product(&self) -> DockerProduct {
        self.product
    }

    #[must_use]
    pub fn context(&self) -> &str {
        self.context.as_str()
    }

    #[must_use]
    pub fn fingerprint(&self) -> &Digest {
        &self.fingerprint
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ContainerImage(String);

impl ContainerImage {
    pub fn new(value: impl Into<String>) -> Result<Self, HostControlError> {
        let value = value.into();
        let digest = match value.split_once('@') {
            Some((name, digest)) if !name.is_empty() && !digest.contains('@') => digest,
            Some(_) => "",
            None => value.as_str(),
        };
        let valid = Digest::try_from(digest.to_owned()).is_ok()
            && value.len() <= 2048
            && !value
                .chars()
                .any(|character| character.is_control() || character.is_whitespace());
        if valid {
            Ok(Self(value))
        } else {
            Err(HostControlError::invalid(
                "container image must be an immutable digest or digest-qualified reference",
            ))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnsureWorkspaceRequest {
    pub owner_id: Id,
    pub environment_id: Id,
    pub creation_nonce: Id,
    pub image: ContainerImage,
    pub runtime_user: Id,
    pub workspace: PreparedWorkspace,
}

impl EnsureWorkspaceRequest {
    pub fn new(
        owner_id: Id,
        environment_id: Id,
        creation_nonce: Id,
        image: ContainerImage,
        runtime_user: impl Into<String>,
        workspace: PreparedWorkspace,
    ) -> Result<Self, HostControlError> {
        let runtime_user = Id::new(runtime_user)?;
        if runtime_user.as_str().contains(['.', ':']) {
            return Err(HostControlError::invalid(
                "runtime user is not a portable Linux account name",
            ));
        }
        Ok(Self {
            owner_id,
            environment_id,
            creation_nonce,
            image,
            runtime_user,
            workspace,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedExecRequest {
    pub resources: DockerResourceSet,
    pub argv: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallCodexRequest {
    pub resources: DockerResourceSet,
    pub cache_root: PathBuf,
    pub artifact_path: PathBuf,
    pub digest: Digest,
}

impl InstallCodexRequest {
    pub fn new(
        resources: DockerResourceSet,
        cache_root: PathBuf,
        artifact_path: PathBuf,
        digest: Digest,
    ) -> Result<Self, HostControlError> {
        if !cache_root.is_absolute() || !artifact_path.is_absolute() {
            return Err(HostControlError::invalid(
                "Codex cache and artifact paths must be absolute",
            ));
        }
        Ok(Self {
            resources,
            cache_root,
            artifact_path,
            digest,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppServerRequest {
    pub resources: DockerResourceSet,
    pub instance_id: Id,
    pub process_generation: u64,
    pub runtime_digest: Digest,
}

impl AppServerRequest {
    pub fn new(
        resources: DockerResourceSet,
        instance_id: Id,
        process_generation: u64,
        runtime_digest: Digest,
    ) -> Result<Self, HostControlError> {
        if process_generation == 0 {
            return Err(HostControlError::invalid(
                "app-server process generation must be positive",
            ));
        }
        Ok(Self {
            resources,
            instance_id,
            process_generation,
            runtime_digest,
        })
    }
}

impl CapturedExecRequest {
    pub fn new(resources: DockerResourceSet, argv: Vec<String>) -> Result<Self, HostControlError> {
        let valid = !argv.is_empty()
            && argv.len() <= 256
            && argv.iter().all(|argument| {
                argument.len() <= 32 * 1024 && !argument.chars().any(char::is_control)
            });
        if valid {
            Ok(Self { resources, argv })
        } else {
            Err(HostControlError::invalid(
                "captured exec argv is empty or outside its bounded contract",
            ))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DockerFoundationRequest {
    Discover,
    EnsureWorkspace(EnsureWorkspaceRequest),
    Inspect(DockerResourceSet),
    Start(DockerResourceSet),
    Stop(DockerResourceSet),
    Exec(CapturedExecRequest),
    InstallCodex(InstallCodexRequest),
    StartAppServer(AppServerRequest),
    InspectAppServer(AppServerRequest),
    StopAppServer(AppServerRequest),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerDiscovery {
    pub target: DockerTarget,
    pub server_version: String,
    pub operating_system: String,
    pub architecture: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerResourceSet {
    pub target_fingerprint: Digest,
    pub owner_id: Id,
    pub environment_id: Id,
    pub workspace_id: Id,
    pub creation_nonce: Id,
    pub image: ContainerImage,
    pub runtime_user: Id,
    pub volume_name: String,
    pub container_name: String,
    pub volume_ownership: OwnershipProof,
    pub container_ownership: OwnershipProof,
    pub running: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CapturedExecResult {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stdout_digest: Digest,
    pub stderr_digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CodexInstallReceipt {
    pub primary_container_id: Id,
    pub installed_path: String,
    pub digest: Digest,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppServerProcess {
    pub app_server_instance_id: Id,
    pub process_generation: u64,
    pub primary_container_id: Id,
    pub socket_path: String,
    pub pid: Option<u32>,
    pub running: bool,
    pub runtime_digest: Digest,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FoundationRejectionCode {
    DkrCapabilityUnsupported,
    DkrOwnershipMismatch,
    DkrContractMismatch,
    DkrArtifactIntegrity,
    DkrProcessConflict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FoundationRejection {
    pub code: FoundationRejectionCode,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DockerFoundationResponse {
    Discovery(DockerDiscovery),
    Workspace(Box<DockerResourceSet>),
    Exec(CapturedExecResult),
    CodexInstall(CodexInstallReceipt),
    AppServer(AppServerProcess),
    Rejected(FoundationRejection),
}

#[cfg(test)]
mod tests {
    use super::{ContainerImage, DockerProduct, DockerTarget};

    #[test]
    fn target_identity_is_explicit_stable_and_product_separated() {
        let docker = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let repeated = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let orbstack = DockerTarget::new(DockerProduct::OrbStack, "desktop-linux").unwrap();
        assert_eq!(docker, repeated);
        assert_ne!(docker.fingerprint(), orbstack.fingerprint());
        assert_eq!(
            serde_json::to_string(&DockerProduct::OrbStack).unwrap(),
            "\"orbstack\""
        );
    }

    #[test]
    fn image_identity_must_be_one_immutable_digest() {
        let digest = format!("sha256:{}", "a".repeat(64));
        assert!(ContainerImage::new(&digest).is_ok());
        assert!(ContainerImage::new(format!("example.test/image@{digest}")).is_ok());
        assert!(ContainerImage::new("example.test/image:latest").is_err());
        assert!(ContainerImage::new(format!("first@second@{digest}")).is_err());
    }
}
