//! Shared Docker lifecycle effects. Callers own operation admission and journaling.
use crate::{
    ContainerImage, DockerEngineAuthorityRequest, DockerEngineDurability, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerGpuFunction, DockerGpuIntent,
    DockerGpuSelection, DockerGpuVendor, DockerHostEngineEndpointIdentity, DockerHostEngineRequest,
    DockerHostNamespace, DockerPrivateEnginePlan, DockerPrivateEngineRequest, DockerProduct,
    DockerResourceSet, DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget,
    DockerUserNamespaceIntent, EnsureWorkspaceRequest,
};
use jiff::Timestamp;
use spacesuit_core::{
    backend::{ProviderRequest, ProviderResponse, ProviderStatus, invoke},
    configuration::{
        ConfigurationDocument, Digest, GpuFunctionConfiguration, GpuSelectionConfiguration,
        GpuVendorConfiguration, RuntimeHostNamespace, RuntimeSeccompConfiguration,
        RuntimeUserNamespaceConfiguration,
    },
    environment::PreparedEnvironment,
    host_control::{
        HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, TerminalDisposition,
    },
    projections::{ProjectionError, SecretBytes},
};

const PRIVATE_ENGINE_IMAGE: &str = "docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b";
const PRIVATE_ENGINE_STORAGE_DRIVER: &str = "overlayfs";
const PRIVATE_ENGINE_SNAPSHOTTER: &str = "io.containerd.snapshotter.v1";

pub fn configured_runtime_security(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
) -> Result<DockerRuntimeSecurityIntent, HostControlError> {
    if configuration.private_engine_access() == "allow"
        && target.product() != DockerProduct::DockerDesktop
    {
        return Err(HostControlError::backend_unsupported());
    }
    let runtime = configuration.runtime_security();
    let seccomp = match runtime.seccomp {
        RuntimeSeccompConfiguration::RuntimeDefault => {
            DockerRuntimeSecurityIntent::development().seccomp
        }
        RuntimeSeccompConfiguration::Unconfined { acknowledged } => {
            DockerSeccompIntent::Unconfined { acknowledged }
        }
        RuntimeSeccompConfiguration::Custom { .. } => {
            return Err(HostControlError::backend_unsupported());
        }
    };
    let user_namespace = match runtime.user_namespace {
        RuntimeUserNamespaceConfiguration::RuntimeDefault => {
            DockerUserNamespaceIntent::RuntimeDefault
        }
        RuntimeUserNamespaceConfiguration::Host => DockerUserNamespaceIntent::Host,
        RuntimeUserNamespaceConfiguration::Private => {
            return Err(HostControlError::backend_unsupported());
        }
    };
    let host_namespaces = runtime
        .host_namespaces
        .into_iter()
        .map(|namespace| match namespace {
            RuntimeHostNamespace::Network => DockerHostNamespace::Network,
            RuntimeHostNamespace::Pid => DockerHostNamespace::Pid,
            RuntimeHostNamespace::Ipc => DockerHostNamespace::Ipc,
            RuntimeHostNamespace::Uts => DockerHostNamespace::Uts,
            RuntimeHostNamespace::Cgroup => DockerHostNamespace::Cgroup,
        })
        .collect();
    let intent = DockerRuntimeSecurityIntent {
        privileged: runtime.privileged,
        no_new_privileges: runtime.no_new_privileges,
        capability_add: runtime.linux_capabilities.add.into_iter().collect(),
        capability_drop: runtime.linux_capabilities.drop.into_iter().collect(),
        seccomp,
        user_namespace,
        host_namespaces,
        sys_ptrace: runtime.debugging.sys_ptrace,
    };
    intent.validate()?;
    Ok(intent)
}

pub fn configured_gpus(
    configuration: &ConfigurationDocument,
) -> Result<Vec<DockerGpuIntent>, HostControlError> {
    configuration
        .gpu_grants()
        .into_iter()
        .map(|grant| {
            let vendor = match grant.vendor {
                GpuVendorConfiguration::Nvidia => DockerGpuVendor::Nvidia,
                GpuVendorConfiguration::Amd => DockerGpuVendor::Amd,
                GpuVendorConfiguration::Intel => DockerGpuVendor::Intel,
            };
            let selection = match grant.selection {
                GpuSelectionConfiguration::All => DockerGpuSelection::All,
                GpuSelectionConfiguration::Specific { device_ids } => {
                    DockerGpuSelection::Specific {
                        device_handles: device_ids,
                    }
                }
            };
            let functions = grant
                .functions
                .into_iter()
                .map(|function| match function {
                    GpuFunctionConfiguration::Compute => DockerGpuFunction::Compute,
                    GpuFunctionConfiguration::Utility => DockerGpuFunction::Utility,
                    GpuFunctionConfiguration::Graphics => DockerGpuFunction::Graphics,
                    GpuFunctionConfiguration::Video => DockerGpuFunction::Video,
                    GpuFunctionConfiguration::Display => DockerGpuFunction::Display,
                })
                .collect();
            let gpu = DockerGpuIntent {
                grant_id: Id::new(grant.id)?,
                vendor,
                selection,
                functions,
            };
            gpu.validate()?;
            Ok(gpu)
        })
        .collect()
}

pub fn configure_engine_authority(
    ensure: EnsureWorkspaceRequest,
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    private_engine_plan: Option<DockerPrivateEnginePlan>,
) -> Result<EnsureWorkspaceRequest, HostControlError> {
    let host = match configuration.host_engine_access() {
        "deny" => DockerHostEngineRequest::deny(),
        "raw" => {
            DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(target))
        }
        _ => return Err(HostControlError::provider_contract_mismatch()),
    };
    match configuration.private_engine_access() {
        "deny" => {
            if private_engine_plan.is_some() {
                return Err(HostControlError::provider_contract_mismatch());
            }
            ensure.with_engine_authority(
                target,
                DockerEngineAuthorityRequest::new(
                    host,
                    DockerPrivateEngineRequest::deny(),
                    target,
                )?,
            )
        }
        "allow" => {
            let durability = match configuration.private_engine_durability() {
                "durable" => DockerEngineDurability::Durable,
                "replaceable" => DockerEngineDurability::Replaceable,
                "ephemeral" => DockerEngineDurability::Ephemeral,
                _ => return Err(HostControlError::provider_contract_mismatch()),
            };
            let plan =
                private_engine_plan.ok_or_else(HostControlError::provider_contract_mismatch)?;
            ensure.with_private_engine(target, host, durability, plan)
        }
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

pub fn configured_private_engine_plan(
    configuration: &ConfigurationDocument,
) -> Result<Option<DockerPrivateEnginePlan>, HostControlError> {
    match configuration.private_engine_access() {
        "deny" => Ok(None),
        "allow" => {
            let resources = configuration
                .private_engine_resources()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let plan = DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                ContainerImage::new(PRIVATE_ENGINE_IMAGE)?,
                PRIVATE_ENGINE_STORAGE_DRIVER,
                Some(PRIVATE_ENGINE_SNAPSHOTTER.to_owned()),
            )?
            .with_runtime_resources(resources)?;
            Ok(Some(plan))
        }
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

/// Complete the common workspace policy for both Controller-owned launches and
/// the native strong-network path. Strong admission stays with its host owner.
pub fn configure_workspace_request(
    mut request: EnsureWorkspaceRequest,
    configuration: &ConfigurationDocument,
    environment: &PreparedEnvironment,
    target: &DockerTarget,
    runtime_security: DockerRuntimeSecurityIntent,
    private_engine_plan: Option<DockerPrivateEnginePlan>,
    private_control_ingress: Option<spacesuit_core::network_control::PrivateControlIngress>,
) -> Result<EnsureWorkspaceRequest, HostControlError> {
    request = request
        .with_environment_instance(environment.instance_id().clone())
        .with_storage(configuration.storage());
    if let Some(resources) = environment.resources() {
        request = request.with_runtime_resources(resources.clone())?;
    }
    if !configuration.network_control_enabled() {
        request = request.with_unrestricted_network();
        if let Some(route) = private_control_ingress {
            request = request.with_private_control_ingress(route)?;
        }
    }
    request = request.with_runtime_security(runtime_security)?;
    request = request.with_gpus(configured_gpus(configuration)?)?;
    configure_engine_authority(request, configuration, target, private_engine_plan)
}

/// Stable across repeated launch attempts for the same owned workspace.
pub fn creation_nonce(
    owner_id: &Id,
    environment_id: &Id,
    workspace_id: &str,
    target_fingerprint: &Digest,
) -> Result<Id, HostControlError> {
    let identity = Digest::of_json(&serde_json::json!({
        "owner": owner_id,
        "environment": environment_id,
        "workspace": workspace_id,
        "target": target_fingerprint,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())?;
    Id::new(format!("creation-{}", &identity.as_str()[7..31]))
}

pub fn invoke_foundation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    accept_foundation_response(invoke_foundation_response(
        provider,
        journal,
        kind,
        intent_digest,
        payload,
    )?)
}

pub fn invoke_foundation_response(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    let sequence = journal.records().len();
    let operation_id = Id::new(format!("{kind}-{sequence}"))?;
    let timestamp = Timestamp::now().to_string();
    let response = match invoke(
        provider,
        journal,
        &timestamp,
        &timestamp,
        ProviderRequest {
            idempotency_key: Id::new(format!("{operation_id}-key"))?,
            operation_id: operation_id.clone(),
            intent_digest,
            payload,
        },
    ) {
        Ok(response) => response,
        Err(error) => {
            let disposition = if error.code == HostControlErrorCode::PartialState {
                TerminalDisposition::Partial
            } else {
                TerminalDisposition::Failed
            };
            journal.append(
                Timestamp::now().to_string(),
                JournalEvent::Terminal {
                    operation_id,
                    disposition,
                },
            )?;
            return Err(error);
        }
    };
    let terminal = match response.status {
        ProviderStatus::Succeeded => TerminalDisposition::Succeeded,
        ProviderStatus::Partial => TerminalDisposition::Partial,
        ProviderStatus::Failed | ProviderStatus::Unsupported => TerminalDisposition::Failed,
    };
    journal.append(
        Timestamp::now().to_string(),
        JournalEvent::Terminal {
            operation_id,
            disposition: terminal,
        },
    )?;
    Ok(response)
}

pub fn accept_foundation_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    if let DockerFoundationResponse::Rejected(rejection) = &response.payload {
        return Err(HostControlError::backend_rejected(
            rejection.message.clone(),
        ));
    }
    require_success(&response)?;
    Ok(response)
}

pub fn require_success<T>(response: &ProviderResponse<T>) -> Result<(), HostControlError> {
    match response.status {
        ProviderStatus::Succeeded => Ok(()),
        ProviderStatus::Unsupported => Err(HostControlError::backend_unsupported()),
        ProviderStatus::Failed => Err(HostControlError::backend_failure(false)),
        ProviderStatus::Partial => Err(HostControlError::partial_state()),
    }
}

pub fn workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<DockerResourceSet, HostControlError> {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => Ok(*resources),
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

/// Ensure the selected workspace and start its exact owned compute if stopped.
pub fn ensure_started_workspace(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    intent: Digest,
    request: EnsureWorkspaceRequest,
) -> Result<DockerResourceSet, HostControlError> {
    ensure_started_workspace_with(request, |kind, payload| {
        let effect_intent = match &payload {
            DockerFoundationRequest::Start(resources) => Digest::of_json(&serde_json::json!({
                "kind": "start-workspace", "resources": resources,
            }))
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
            _ => intent.clone(),
        };
        invoke_foundation(provider, journal, kind, effect_intent, payload)
    })
}

/// The operation owner supplies its invocation boundary. Native strong mode
/// journals effects locally; the Controller already journals the whole request.
fn ensure_started_workspace_with(
    request: EnsureWorkspaceRequest,
    mut invoke: impl FnMut(
        &str,
        DockerFoundationRequest,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError>,
) -> Result<DockerResourceSet, HostControlError> {
    let resources = workspace_response(invoke(
        "ensure-workspace",
        DockerFoundationRequest::EnsureWorkspace(request),
    )?)?;
    if resources.running {
        return Ok(resources);
    }
    workspace_response(invoke(
        "start-workspace",
        DockerFoundationRequest::Start(resources),
    )?)
}

/// Invoke an effect under an already journaled Controller operation. Child
/// identities are deterministic; there is no second operation journal.
pub(crate) fn invoke_effect(
    provider: &mut DockerFoundationProvider,
    operation: &ProviderRequest<EnsureWorkspaceRequest>,
    kind: &str,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    use spacesuit_core::backend::Provider;
    let identity = Digest::of_text(&format!("{}:{kind}", operation.operation_id));
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new(format!("effect-{}", &identity.as_str()[7..39]))?,
            idempotency_key: Id::new(format!("effect-key-{}", &identity.as_str()[7..39]))?,
            intent_digest: operation.intent_digest.clone(),
            payload,
        })
        .map_err(effect_failure)?;
    accept_foundation_response(response)
}

pub(crate) fn effect_failure(
    failure: spacesuit_core::backend::ProviderFailure,
) -> HostControlError {
    if failure.may_have_mutated {
        HostControlError::partial_state()
    } else {
        HostControlError::backend_failure(failure.retryable)
    }
}

/// Selected files and services, using the same provider operations as native
/// strong launch. This function owns no admission, inventory or progress state.
pub(crate) fn prepare_runtime_workspace(
    provider: &mut DockerFoundationProvider,
    project: &crate::DockerPreparedProject,
    operation: &ProviderRequest<EnsureWorkspaceRequest>,
) -> Result<DockerResourceSet, HostControlError> {
    let mut projections = project.projections.clone();
    configure_workspace_credentials(
        provider,
        &operation.payload.workspace,
        &projections.files,
        &mut projections.forwarded_secrets,
    )?;
    if !projections.forwarded_secrets.is_empty() {
        return Err(HostControlError::invalid(
            "selected secret has no runtime consumer",
        ));
    }
    let resources = ensure_started_workspace_with(operation.payload.clone(), |kind, payload| {
        invoke_effect(provider, operation, kind, payload)
    })?;
    materialize_projections(
        provider,
        &resources,
        &[],
        projections.files,
        projections.context_injection,
        projections.managed_codex_requirements,
    )
    .map_err(effect_failure)?;
    if let Some(authentication) = project.authentication.clone() {
        // A repeated creation must not replace credentials refreshed by Codex
        // in the same owned home. The saved input remains bound to this launch.
        let source = authentication.source_version().clone();
        provider
            .seed_codex_authentication(&resources, authentication, Some(&source))
            .map_err(effect_failure)?;
    }
    Ok(resources)
}

/// Apply captured inputs through the existing exact-target provider operations.
pub fn materialize_projections(
    provider: &mut DockerFoundationProvider,
    resources: &DockerResourceSet,
    previous: &[crate::DockerProjectionFileRecord],
    files: Vec<spacesuit_core::projections::ProjectionFile>,
    context: Vec<spacesuit_core::projections::ContextInjectionFile>,
    requirements: Option<spacesuit_core::projections::PreparedManagedCodexRequirements>,
) -> Result<Vec<crate::DockerProjectionFileRecord>, spacesuit_core::backend::ProviderFailure> {
    let files = provider.reconcile_projection_files(resources, previous, files)?;
    provider.publish_context_injection(resources, context)?;
    provider.reconcile_codex_managed_requirements(resources, requirements)?;
    Ok(files)
}

/// Select only the captured credential belonging to the configured workspace.
pub fn configure_workspace_credentials(
    provider: &mut DockerFoundationProvider,
    workspace: &spacesuit_core::workspace::PreparedWorkspace,
    files: &[spacesuit_core::projections::ProjectionFile],
    forwarded: &mut Vec<spacesuit_core::projections::ForwardedSecret>,
) -> Result<(), HostControlError> {
    use spacesuit_core::workspace::GitRemoteKind;
    let Some(intent) = workspace.remote_intent() else {
        return Ok(());
    };
    match intent.repository().canonical_remote().kind() {
        GitRemoteKind::Https => {
            if let Some(handle) = intent.repository().credential_handle() {
                let position = forwarded
                    .iter()
                    .position(|secret| secret.projection_id().as_str() == handle)
                    .ok_or_else(|| {
                        HostControlError::invalid(
                            "the selected workspace credential is unavailable",
                        )
                    })?;
                let (id, _claim, consumer, value) = forwarded.remove(position).into_parts();
                provider.configure_workspace_https_credential(id, consumer, value)?;
            }
        }
        GitRemoteKind::Ssh => {
            let handle = intent.repository().credential_handle().ok_or_else(|| {
                HostControlError::invalid(
                    "an SSH workspace requires an explicit selected SSH context",
                )
            })?;
            let (key, known_hosts) = selected_workspace_ssh_material(files, handle)
                .map_err(|error| HostControlError::invalid(error.to_string()))?;
            let host = crate::provider::ssh_remote_authority(intent.repository())
                .ok_or_else(|| HostControlError::invalid("an SSH workspace remote is invalid"))?;
            provider.configure_workspace_ssh_credential(
                Id::new(handle)?,
                host.to_owned(),
                key,
                known_hosts,
            )?;
        }
    }
    Ok(())
}

fn selected_workspace_ssh_material(
    projection_files: &[spacesuit_core::projections::ProjectionFile],
    handle: &str,
) -> Result<(SecretBytes, SecretBytes), ProjectionError> {
    let selected = projection_files
        .iter()
        .filter(|file| file.projection_id().as_str() == handle)
        .collect::<Vec<_>>();
    if selected.is_empty() || selected.iter().any(|file| file.permissions() != 0o400) {
        return Err(ProjectionError::context(
            "the selected SSH context must contain read-only files",
        ));
    }
    let known_hosts = selected
        .iter()
        .copied()
        .filter(|file| file.target_path().ends_with("/.ssh/known_hosts"))
        .collect::<Vec<_>>();
    let private_keys = selected
        .iter()
        .copied()
        .filter(|file| {
            let Some((parent, name)) = file.target_path().rsplit_once('/') else {
                return false;
            };
            parent.ends_with("/.ssh")
                && name != "known_hosts"
                && name != "config"
                && !name.ends_with(".pub")
        })
        .collect::<Vec<_>>();
    if known_hosts.len() != 1 || private_keys.len() != 1 {
        return Err(ProjectionError::context(
            "the selected SSH context must contain one key and one known_hosts file",
        ));
    }
    Ok((
        private_keys[0].try_clone_content()?,
        known_hosts[0].try_clone_content()?,
    ))
}
