//! One prepared project in the Controller's existing private runtime storage.
use std::{fs, io::Read, path::Path};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{
        RuntimeEffect, RuntimeProvider, RuntimeResources, RuntimeTarget, RuntimeWorkspaceRequest,
    },
    configuration::{ConfigurationDocument, Digest, ResolvedPlan},
    host_control::{HostControlError, Id},
    projections::{AuthenticationSnapshot, PreparedProjectionSet, validate_prepared_projections},
    runtime_control::{FreshTemplateCapability, RuntimeControllerQuota},
    workspace::PreparedWorkspace,
};
use zeroize::Zeroizing;

use crate::{ContainerImage, DevContainerAttachIdentity};

/// One bounded private admin transfer, including base64 file data and metadata.
pub use spacesuit_core::runtime_control::MAX_PREPARED_PROJECT_BYTES;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedProject {
    /// Opaque identity of this accepted capture in existing private storage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared_input_reference: Option<Id>,
    pub runtime_id: Id,
    pub target_fingerprint: Digest,
    #[serde(
        serialize_with = "ConfigurationDocument::serialize_prepared",
        deserialize_with = "ConfigurationDocument::deserialize_prepared"
    )]
    pub configuration: ConfigurationDocument,
    pub plan_fingerprint: Digest,
    pub plan: ResolvedPlan,
    pub image: ContainerImage,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_root_layout: Option<spacesuit_core::backend::ImageRootLayout>,
    /// Native capture distinguishes the standard floating image/project build
    /// from an explicit pin or custom image. Older registrations stay fixed.
    #[serde(default)]
    pub codex_image_refresh_allowed: bool,
    pub workspace: PreparedWorkspace,
    pub projections: PreparedProjectionSet,
    pub authentication: Option<AuthenticationSnapshot>,
    /// Routing metadata from the selected auth mode, never credential bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codex_egress: Option<spacesuit_core::network_control::CodexEgressRequirement>,
    pub dev_container_attach: DevContainerAttachIdentity,
    pub project_quota: RuntimeControllerQuota,
}

impl std::fmt::Debug for PreparedProject {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreparedProject")
            .field("runtime_id", &self.runtime_id)
            .field("project_id", &self.configuration.project_id())
            .field("inputs", &"[REDACTED]")
            .finish()
    }
}

impl PreparedProject {
    pub fn new_input_reference() -> Result<Id, HostControlError> {
        let mut random = [0_u8; 16];
        getrandom::getrandom(&mut random)
            .map_err(|_| HostControlError::invalid("prepared input identity is unavailable"))?;
        Id::new(format!(
            "inputs-{}",
            &Digest::of_bytes(&random).as_str()[7..39]
        ))
    }

    pub fn current_inputs(
        &self,
    ) -> Result<spacesuit_core::projections::CurrentProjectionInputs, HostControlError> {
        spacesuit_core::projections::current_projection_inputs_from_prepared(
            &self.configuration,
            &self.projections,
            self.authentication.as_ref(),
        )
        .map_err(|_| HostControlError::invalid("prepared input comparison is unavailable"))
    }

    pub fn inputs_match(&self, other: &Self) -> Result<bool, HostControlError> {
        if self.runtime_id != other.runtime_id
            || self.target_fingerprint != other.target_fingerprint
            || self.dev_container_attach != other.dev_container_attach
            || self.image != other.image
            || self.image_root_layout != other.image_root_layout
            || self.configuration.configuration_digest()
                != other.configuration.configuration_digest()
        {
            return Ok(false);
        }
        Ok(
            spacesuit_core::projections::prepared_projection_inputs_equal(
                &self.projections,
                self.authentication.as_ref(),
                &other.projections,
                other.authentication.as_ref(),
            ),
        )
    }

    pub fn validate(
        &self,
        runtime_id: &Id,
        target: &impl RuntimeTarget,
    ) -> Result<(), HostControlError> {
        if self.runtime_id != *runtime_id || self.target_fingerprint != *target.fingerprint() {
            return Err(HostControlError::invalid(
                "prepared project belongs to another runtime",
            ));
        }
        if self.plan.fingerprint() != &self.plan_fingerprint
            || !self.plan.binds_configuration(&self.configuration)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Id::new(self.configuration.project_id())?;
        ContainerImage::new(self.image.as_str())?;
        if target.provider() == spacesuit_core::backend::ProviderKind::Kubernetes
            && !self.configuration.network_control_enabled()
        {
            self.image_root_layout
                .as_ref()
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "normal Kubernetes image layout is missing; register the project again",
                    )
                })?
                .validate_for(&self.image)?;
        }
        self.project_quota.validate()?;
        validate_codex_egress(
            &self.configuration,
            target.provider(),
            self.codex_egress.as_ref(),
        )?;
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

    /// Bind captured inputs to one selected environment; provider-specific
    /// resource translation is performed only at the physical boundary.
    pub fn workspace_request<R: RuntimeResources>(
        &self,
        target: &R::Target,
        instance: &spacesuit_core::environment::EnvironmentInstanceId,
        source_ref: Option<&spacesuit_core::workspace::WorkspaceRef>,
        prior: Option<&R>,
        rebuild: bool,
    ) -> Result<RuntimeWorkspaceRequest<R>, HostControlError> {
        let environment_id = spacesuit_core::environment::derive_environment_id(
            self.configuration.project_id(),
            instance,
        )
        .map_err(|error| HostControlError::invalid(error.to_string()))?;
        if prior.is_some_and(|prior| {
            prior.target_fingerprint() != target.fingerprint()
                || prior.project_id().as_str() != self.configuration.project_id()
                || prior.environment_id().as_str() != environment_id
                || prior.environment_instance_id() != instance
        }) {
            return Err(HostControlError::invalid(
                "prior workspace belongs to another environment",
            ));
        }
        Ok(RuntimeWorkspaceRequest {
            configuration: self.configuration.clone(),
            codex_egress: self.codex_egress.clone(),
            environment_instance: instance.clone(),
            image: self.image.clone(),
            image_root_layout: self.image_root_layout.clone(),
            workspace: self
                .workspace
                .clone()
                .with_source_ref(source_ref)
                .map_err(|error| HostControlError::invalid(error.to_string()))?,
            dev_container_attach: self.dev_container_attach.clone(),
            projections: self.projections.clone(),
            prior: prior.cloned(),
            rebuild,
            cleanup: None,
        })
    }

    pub fn runtime_capability(
        &self,
        target: &impl RuntimeTarget,
    ) -> Result<spacesuit_core::runtime_control::RuntimeProjectCapability, HostControlError> {
        use spacesuit_core::runtime_control::{RuntimeProjectCapability, RuntimeProjectLaunchMode};
        let template = self.capability()?;
        let strong = self.configuration.network_control_enabled()
            && target.provider() == spacesuit_core::backend::ProviderKind::Docker;
        Ok(RuntimeProjectCapability {
            project_id: template.project_id,
            template_id: template.template_id,
            template_revision: template.template_revision,
            project_quota: template.project_quota,
            configured_ref: template.configured_ref,
            launch_mode: if strong {
                RuntimeProjectLaunchMode::NativeStrong
            } else {
                RuntimeProjectLaunchMode::Runtime
            },
            available: !strong,
        })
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

pub(crate) fn validate_codex_egress(
    configuration: &ConfigurationDocument,
    provider: spacesuit_core::backend::ProviderKind,
    egress: Option<&spacesuit_core::network_control::CodexEgressRequirement>,
) -> Result<(), HostControlError> {
    if let Some(egress) = egress {
        egress
            .validate()
            .map_err(|_| HostControlError::invalid("captured Codex endpoint is invalid"))?;
    }
    if provider == spacesuit_core::backend::ProviderKind::Kubernetes
        && configuration.network_control_enabled()
        && egress.is_none()
    {
        return Err(HostControlError::invalid(
            "strong network registration is missing its captured Codex endpoint",
        ));
    }
    Ok(())
}

/// One private launch input. It is staged only for the admitted operation and
/// becomes the environment's applied input on success, without retaining history.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedLaunch {
    pub project: PreparedProject,
    pub environment_instance: spacesuit_core::environment::EnvironmentInstanceId,
    pub idempotency_key: spacesuit_core::host_control::Id,
    pub rebuild: bool,
    /// Exact cleanup already confirmed and journaled by the Controller.
    pub cleanup: Option<spacesuit_core::operations::DestructivePreview>,
    pub desktop_public_key: Option<String>,
    pub source_ref: Option<spacesuit_core::workspace::WorkspaceRef>,
}

impl PreparedLaunch {
    pub fn validate(
        &self,
        runtime: &spacesuit_core::host_control::Id,
        target: &impl RuntimeTarget,
    ) -> Result<(), HostControlError> {
        self.project.validate(runtime, target)?;
        if let Some(cleanup) = &self.cleanup {
            let environment_id = spacesuit_core::environment::derive_environment_id(
                self.project.configuration.project_id(),
                &self.environment_instance,
            )
            .map_err(|_| HostControlError::destructive_refused())?;
            if cleanup.operation != spacesuit_core::operations::DestructiveOperation::Recreate
                || !matches!(&cleanup.scope, spacesuit_core::operations::OperationScope::Environment { project_id, environment_id: selected }
                    if project_id.as_str() == self.project.configuration.project_id() && selected.as_str() == environment_id)
                || cleanup.plan_fingerprint.as_ref() != Some(&self.project.plan_fingerprint)
            {
                return Err(HostControlError::destructive_refused());
            }
        }
        if (self.project.configuration.network_control_enabled()
            && target.provider() == spacesuit_core::backend::ProviderKind::Docker)
            || (self.desktop_public_key.is_none() && !self.project.configuration.radio_enabled())
            || self.desktop_public_key.as_ref().is_some_and(|key| {
                spacesuit_core::backend::normalize_ed25519_public_key(key.as_bytes()).as_deref()
                    != Some(key.as_str())
            })
        {
            return Err(HostControlError::invalid(
                "prepared runtime launch or client identity is invalid",
            ));
        }
        Ok(())
    }

    pub(crate) fn digest(&self) -> Result<Digest, HostControlError> {
        let bytes = Zeroizing::new(serde_json::to_vec(self).map_err(|_| storage_error())?);
        if bytes.len() > MAX_PREPARED_PROJECT_BYTES {
            return Err(storage_error());
        }
        Ok(Digest::of_bytes(&bytes))
    }

    pub(crate) fn request(
        &self,
    ) -> Result<spacesuit_core::runtime_control::CreateFreshRequest, HostControlError> {
        use spacesuit_core::runtime_control::{
            CreateFreshOperation, CreateFreshRequest, RUNTIME_CONTROLLER_CONTRACT_VERSION,
        };
        let capability = self.project.capability()?;
        Ok(CreateFreshRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: CreateFreshOperation::CreateFreshEnvironment,
            runtime_id: self.project.runtime_id.clone(),
            project_id: capability.project_id,
            template_id: capability.template_id,
            template_revision: capability.template_revision,
            idempotency_key: self.idempotency_key.clone(),
            session_name: None,
            source_ref: self.source_ref.clone(),
        })
    }
}

pub(crate) fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, HostControlError> {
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

pub(crate) fn write(path: &Path, project: &impl Serialize) -> Result<(), HostControlError> {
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

pub(crate) fn prepare_runtime_workspace<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    operation: &RuntimeEffect<'_>,
    input: RuntimeWorkspaceRequest<P::ResourceSet>,
    applied_inputs: Option<&crate::PreparedProject>,
    progress: Option<&spacesuit_core::backend::LaunchProgressObserver>,
) -> Result<
    (
        P::ResourceSet,
        Option<spacesuit_core::projections::materialize::LaunchInputs>,
    ),
    HostControlError,
> {
    use crate::codex_update::backend_failure;
    use spacesuit_core::backend::{LaunchStage, RuntimePhaseTiming, at_step, effect_failure};
    use spacesuit_core::{
        backend::{ProviderOperation, ProviderStatus, materialize_projections},
        projections::ProjectionFileRecord,
    };
    let mut timing = RuntimePhaseTiming::new(&operation.operation_id, "runtime.workspace-inputs");
    let project_id = Id::new(input.configuration.project_id())?;
    let environment_id = Id::new(
        spacesuit_core::environment::derive_environment_id(
            input.configuration.project_id(),
            &input.environment_instance,
        )
        .map_err(|error| HostControlError::invalid(error.to_string()))?,
    )?;
    let kind = if input.prior.is_some() {
        ProviderOperation::Reconcile
    } else {
        ProviderOperation::Create
    };
    let image = input.image.clone();
    let projections = input.projections.clone();
    let mut effect =
        RuntimeEffect::new(&operation.operation_id, "ensure-workspace", operation.plan)?;
    RuntimePhaseTiming::link(&operation.operation_id, &effect.operation_id);
    effect.staged_runtime = operation.staged_runtime;
    effect.process_generation = operation.process_generation;
    LaunchStage::PreparingWorkspace.report(progress);
    timing.next("runtime.provider-realize");
    let response = provider
        .realize(&effect, input)
        .map_err(|failure| at_step("ensure-workspace", effect_failure(failure)))?;
    timing.next("runtime.workspace-observation");
    let target = provider.target();
    crate::runtime_control::validate_effect_metadata(
        &effect,
        &target,
        &project_id,
        &environment_id,
        kind,
        &response.envelope,
        &response.extension,
    )
    .map_err(backend_failure)?;
    let mut resources = match response.envelope.status {
        ProviderStatus::Succeeded => response
            .payload
            .ok_or_else(HostControlError::provider_contract_mismatch)?,
        ProviderStatus::Partial => return Err(HostControlError::partial_state()),
        ProviderStatus::Failed | ProviderStatus::Unsupported => {
            return Err(HostControlError::backend_failure(false));
        }
    };
    if resources.project_id() != &project_id
        || resources.environment_id() != &environment_id
        || resources.target_fingerprint() != target.fingerprint()
        || resources.image() != &image
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    if !resources.running() {
        LaunchStage::StartingEnvironment.report(progress);
        timing.next("runtime.provider-start");
        let mut effect =
            RuntimeEffect::new(&operation.operation_id, "start-workspace", operation.plan)?;
        RuntimePhaseTiming::link(&operation.operation_id, &effect.operation_id);
        effect.staged_runtime = operation.staged_runtime;
        effect.process_generation = operation.process_generation;
        let response = provider
            .start_compute(&effect, resources.clone())
            .map_err(|failure| at_step("start-workspace", effect_failure(failure)))?;
        resources = crate::runtime_control::accept_resource_effect(
            &effect,
            &target,
            &resources,
            ProviderOperation::Start,
            response,
        )
        .map_err(backend_failure)?;
        if !resources.running() {
            return Err(HostControlError::partial_state());
        }
    }
    LaunchStage::PreparingInputs.report(progress);
    timing.next("runtime.input-publication");
    let previous_files = applied_inputs
        .into_iter()
        .flat_map(|applied| &applied.projections.files)
        .map(ProjectionFileRecord::from)
        .collect::<Vec<_>>();
    if provider.supports_launch_input_batch(&resources) {
        return Ok((
            resources,
            Some(spacesuit_core::projections::materialize::LaunchInputs {
                previous: previous_files,
                files: projections.files,
                context: projections.context_injection,
                requirements: projections.managed_codex_requirements,
                authentication: None,
                authentication_source_changed: false,
            }),
        ));
    }
    materialize_projections(
        provider,
        &resources,
        &previous_files,
        projections.files,
        projections.context_injection,
        projections.managed_codex_requirements,
    )
    .map_err(|failure| at_step("materialize-project-inputs", effect_failure(failure)))?;
    Ok((resources, None))
}
