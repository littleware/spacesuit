//! Shared Docker lifecycle effects. Callers own operation admission and journaling.
use crate::{
    ContainerImage, DockerEngineAuthorityRequest, DockerEngineDurability, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerGpuFunction, DockerGpuIntent,
    DockerGpuSelection, DockerGpuVendor, DockerHostEngineEndpointIdentity, DockerHostEngineRequest,
    DockerHostNamespace, DockerPrivateEnginePlan, DockerPrivateEngineRequest, DockerProduct,
    DockerProviderRequest as ProviderRequest, DockerProviderResponse as ProviderResponse,
    DockerResourceSet, DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget,
    DockerUserNamespaceIntent, EnsureWorkspaceRequest,
};
use jiff::Timestamp;
use serde_json::json;
use spacesuit_core::{
    authority::{
        DockerDaemonMode as AuthorityDockerDaemonMode, DockerPrivateEngineFacts, GpuSelectionKind,
        HostEngineAccess, PrivateEngineMechanism, PrivateEngineRequirement,
        ReferenceCapabilityFact, ReferenceMechanism, ReferenceProviderSnapshot, RuntimeControl,
    },
    backend::{ProviderStatus, invoke},
    configuration::{
        ConfigurationDocument, ConfigurationError, Digest, ErrorCode, GpuFunctionConfiguration,
        GpuSelectionConfiguration, GpuVendorConfiguration, ObservationConsistency,
        ObservationSupport, ProviderKind, RuntimeHostNamespace, RuntimeSeccompConfiguration,
        RuntimeUserNamespaceConfiguration,
    },
    environment::PreparedEnvironment,
    host_control::{
        HostControlError, HostControlErrorCode, Id, Journal, JournalEvent, TerminalDisposition,
    },
    operations::{
        BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        DurabilityDecision, DurabilityDisposition, DurabilityScope, EnvironmentStateRecord,
        ImageCompatibility, LifecycleState, ResolvedSchemaVersions, ResourceActivity,
        ResourceObservation, TargetArchitecture,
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
    plan: &spacesuit_core::configuration::ResolvedPlan,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    accept_foundation_response(invoke_foundation_response(
        provider, journal, kind, plan, payload,
    )?)
}

pub fn invoke_foundation_response(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    plan: &spacesuit_core::configuration::ResolvedPlan,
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
        payload.bind(
            provider.target(),
            plan,
            operation_id.clone(),
            Id::new(format!("{operation_id}-key"))?,
        )?,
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
    let terminal = match response.envelope.status {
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
    match response.envelope.status {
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

/// Resource intent describes the selected configuration, not a delivery attempt.
/// The operation and idempotency identities still distinguish journal entries.
pub fn workspace_intent(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    request: &EnsureWorkspaceRequest,
) -> Result<Digest, HostControlError> {
    let attach = request
        .dev_container_attach
        .as_ref()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    Digest::of_json(&json!({
        "kind": "ensure-workspace",
        "configuration": configuration.configuration_digest(),
        "target": target.fingerprint(),
        "environment": request.environment_id,
        "devContainerAttach": Digest::of_json(&json!(attach))
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())
}

/// Ensure the selected workspace and start its exact owned compute if stopped.
pub fn ensure_started_workspace(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    plan: &spacesuit_core::configuration::ResolvedPlan,
    request: EnsureWorkspaceRequest,
) -> Result<DockerResourceSet, HostControlError> {
    ensure_started_workspace_with(request, |kind, payload| {
        invoke_foundation(provider, journal, kind, plan, payload)
    })
}

/// The operation owner supplies its invocation boundary. Native strong mode
/// journals effects locally; the Controller already journals the whole request.
pub fn ensure_started_workspace_with(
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

pub use spacesuit_core::backend::{at_step, effect_failure, effect_identity, launch_operation_id};

/// Invoke an effect under an already journaled Controller operation. Child
/// identities are deterministic; there is no second operation journal.
pub fn invoke_effect(
    provider: &mut DockerFoundationProvider,
    operation: &ProviderRequest<EnsureWorkspaceRequest>,
    kind: &str,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    accept_foundation_response(invoke_effect_response(provider, operation, kind, payload)?)
        .map_err(|error| at_step(kind, error))
}

pub fn invoke_effect_response(
    provider: &mut DockerFoundationProvider,
    operation: &ProviderRequest<EnsureWorkspaceRequest>,
    kind: &str,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    use spacesuit_core::backend::Provider;
    let (operation_id, idempotency_key) = effect_identity(&operation.envelope.operation_id, kind)?;
    let plan = operation
        .plan
        .as_ref()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let request = match payload {
        DockerFoundationRequest::Discover => DockerFoundationRequest::discovery(
            provider.target(),
            operation.envelope.project_id.clone(),
            operation.envelope.environment_id.clone(),
            operation_id,
            idempotency_key,
        )?,
        payload => payload.bind(provider.target(), plan, operation_id, idempotency_key)?,
    };
    let envelope = request.envelope.clone();
    let response = provider
        .invoke(request)
        .map_err(|failure| at_step(kind, effect_failure(failure)))?;
    crate::validate_provider_response(&envelope, &response)?;
    Ok(response)
}

pub use spacesuit_core::backend::removal_preview;

pub fn docker_cleanup_scopes(
    preview: &spacesuit_core::operations::DestructivePreview,
) -> Result<std::collections::BTreeSet<crate::DockerCleanupScope>, HostControlError> {
    preview
        .selected_candidates()
        .flat_map(|candidate| {
            std::iter::once(candidate.durability.scope)
                .chain(candidate.contained_scopes.iter().copied())
        })
        .map(|scope| match scope {
            DurabilityScope::Compute => Ok(crate::DockerCleanupScope::Compute),
            DurabilityScope::Workspace => Ok(crate::DockerCleanupScope::Workspace),
            DurabilityScope::CodexSession => Ok(crate::DockerCleanupScope::CodexSession),
            DurabilityScope::Engine => Ok(crate::DockerCleanupScope::Engine),
            _ => Err(HostControlError::backend_unsupported()),
        })
        .collect()
}

/// Describe exact recorded resources for lifecycle previews and state reporting.
pub fn resource_observations(
    resources: &DockerResourceSet,
) -> Result<Vec<ResourceObservation>, HostControlError> {
    let mut primary = resource_observation(
        "primary-container",
        &resources.container_ownership,
        DurabilityScope::Compute,
        DurabilityDisposition::Replaceable,
        resources.running,
    )?;
    let mut observations = Vec::new();
    for (kind, ownership, scope) in [
        (
            "workspace-volume",
            resources.volume_ownership.as_ref(),
            DurabilityScope::Workspace,
        ),
        (
            "codex-session-volume",
            resources.codex_session_volume_ownership.as_ref(),
            DurabilityScope::CodexSession,
        ),
    ] {
        if let Some(ownership) = ownership {
            observations.push(resource_observation(
                kind,
                ownership,
                scope,
                DurabilityDisposition::Durable,
                resources.running,
            )?);
        } else {
            primary.contained_scopes.push(scope);
        }
    }
    observations.insert(0, primary);
    if let Some(ownership) = &resources.network_ownership {
        observations.push(resource_observation(
            "environment-network",
            ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            resources.running,
        )?);
    }
    if let Some(engine) = &resources.private_engine {
        let disposition = match resources.engine_authority.private().durability() {
            DockerEngineDurability::Durable => DurabilityDisposition::Durable,
            DockerEngineDurability::Replaceable => DurabilityDisposition::Replaceable,
            DockerEngineDurability::Ephemeral => DurabilityDisposition::Ephemeral,
            DockerEngineDurability::NotApplicable => {
                return Err(HostControlError::provider_contract_mismatch());
            }
        };
        for (kind, ownership) in [
            ("private-engine-container", &engine.container_ownership),
            (
                "private-engine-state-volume",
                &engine.state_volume_ownership,
            ),
            (
                "private-engine-socket-volume",
                &engine.socket_volume_ownership,
            ),
        ] {
            observations.push(resource_observation(
                kind,
                ownership,
                DurabilityScope::Engine,
                disposition,
                engine.running,
            )?);
        }
    }
    Ok(observations)
}

fn resource_observation(
    resource_kind: &str,
    ownership: &spacesuit_core::host_control::OwnershipProof,
    scope: DurabilityScope,
    disposition: DurabilityDisposition,
    active: bool,
) -> Result<ResourceObservation, HostControlError> {
    Ok(ResourceObservation {
        contained_scopes: Vec::new(),
        resource_kind: Id::new(resource_kind)?,
        recorded_ownership: ownership.clone(),
        observed_ownership: Some(ownership.clone()),
        durability: DurabilityDecision::new(scope, disposition, true)?,
        activity: if active {
            ResourceActivity::Active
        } else {
            ResourceActivity::Inactive
        },
        retained_dependency: false,
        estimated_bytes: None,
    })
}

pub use spacesuit_core::backend::materialize_projections;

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

/// Build a transient report from inspected Docker facts; this grants no lifecycle authority.
pub fn engine_environment_state(
    engine: &crate::provider::DockerEngineObservation,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    resource_evidence: ContractRecordReference,
    updated_at: String,
) -> Result<EnvironmentStateRecord, HostControlError> {
    let evidence = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "5.0.0",
        "docker-engine-observation",
        engine.target.target_id().as_str(),
        Digest::of_json(&json!(engine))
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
    )?;
    observed_environment_state(
        backend_compatibility(&engine.target, &engine.version, evidence)?,
        engine.architecture,
        resources,
        plan_fingerprint,
        resource_evidence,
        // Engine inspection cannot assert compatibility with an unselected native client.
        None,
        updated_at,
    )
}

fn backend_compatibility(
    target: &DockerTarget,
    version: &str,
    evidence: ContractRecordReference,
) -> Result<BackendCompatibility, HostControlError> {
    let runtime_name = match target.product() {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    };
    Ok(BackendCompatibility {
        provider: "docker".to_owned(),
        runtime_name: Id::new(runtime_name)?,
        runtime_version: version.to_owned(),
        target_fingerprint: target.fingerprint().clone(),
        evidence,
        verdict: CompatibilityVerdict::Compatible,
    })
}

fn observed_environment_state(
    backend: BackendCompatibility,
    architecture: TargetArchitecture,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    resource_evidence: ContractRecordReference,
    codex: Option<CodexCompatibility>,
    updated_at: String,
) -> Result<EnvironmentStateRecord, HostControlError> {
    if backend.target_fingerprint != resources.target_fingerprint {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let observations = resource_observations(resources)?;
    EnvironmentStateRecord::new(
        resources.owner_id.clone(),
        resources.environment_id.clone(),
        LifecycleState::Ready,
        Some(plan_fingerprint),
        ResolvedSchemaVersions::current(),
        Some(backend),
        Some(ImageCompatibility {
            digest: resources.image.digest(),
            architecture,
            evidence: resource_evidence,
            verdict: CompatibilityVerdict::Compatible,
        }),
        codex,
        None,
        observations,
        updated_at,
    )
}

pub fn backend_observations(
    configuration: &ConfigurationDocument,
    discovery: &crate::DockerDiscovery,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, ConfigurationError> {
    observed_backend_capabilities(
        configuration,
        &json!(discovery),
        discovery.nvidia_gpu_support,
        observed_at,
        valid_until,
    )
}

pub fn engine_backend_observations(
    configuration: &ConfigurationDocument,
    engine: &crate::provider::DockerEngineObservation,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, ConfigurationError> {
    observed_backend_capabilities(
        configuration,
        &json!(engine),
        engine.nvidia_gpu_support,
        observed_at,
        valid_until,
    )
}

fn observed_backend_capabilities(
    configuration: &ConfigurationDocument,
    discovery: &serde_json::Value,
    nvidia_gpu_support: bool,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, ConfigurationError> {
    let evidence = Digest::of_json(discovery)?;
    let host_access = match configuration.host_engine_access() {
        "deny" => HostEngineAccess::Deny,
        "raw" => HostEngineAccess::Raw,
        _ => return Err(invalid_policy_configuration()),
    };
    let configured_gpus =
        configured_gpus(configuration).map_err(|_| invalid_policy_configuration())?;
    let gpu_selection = configured_gpu_selection_kind(&configured_gpus);
    let gpu_support = if configured_gpus.is_empty()
        || (nvidia_gpu_support
            && configured_gpus
                .iter()
                .all(|gpu| gpu.vendor == DockerGpuVendor::Nvidia))
    {
        ObservationSupport::Supported
    } else {
        ObservationSupport::Unsupported
    };
    let mut facts = vec![
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.host",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(host_access),
            evidence.clone(),
        )?,
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.private",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerPrivateEngine(private_engine_mechanism(configuration)?),
            evidence.clone(),
        )?,
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.devices.gpus",
            gpu_support,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerGpu(gpu_selection),
            Digest::of_json(&json!({
                "discovery": discovery,
                "mechanism": "docker-gpu",
                "selection": gpu_selection,
            }))?,
        )?,
    ];
    for capability in [
        "capabilities.hostInputs.copied",
        "capabilities.hostInputs.generated",
        "capabilities.hostInputs.liveReadOnly",
        "capabilities.hostInputs.liveReadWrite",
        "capabilities.hostInputs.environment",
        "capabilities.hostInputs.contexts",
        "capabilities.credentials.secrets",
        "capabilities.network.dns",
        "capabilities.network.egress",
        "capabilities.network.ingress",
    ] {
        facts.push(ReferenceCapabilityFact::new(
            configuration,
            capability,
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerNative,
            Digest::of_json(&json!({
                "discovery": discovery,
                "mechanism": "docker-native-projection",
                "capability": capability,
            }))?,
        )?);
    }
    for (capability, control) in [
        (
            "capabilities.privilege.runtime.privileged",
            RuntimeControl::Privileged,
        ),
        (
            "capabilities.privilege.runtime.noNewPrivileges",
            RuntimeControl::NoNewPrivileges,
        ),
        (
            "capabilities.privilege.runtime.linuxCapabilities",
            RuntimeControl::LinuxCapabilities,
        ),
        (
            "capabilities.privilege.runtime.seccomp",
            RuntimeControl::Seccomp,
        ),
        (
            "capabilities.privilege.runtime.userNamespace",
            RuntimeControl::UserNamespace,
        ),
        (
            "capabilities.privilege.runtime.hostNamespaces",
            RuntimeControl::HostNamespaces,
        ),
        (
            "capabilities.privilege.runtime.debugging.sysPtrace",
            RuntimeControl::SysPtrace,
        ),
    ] {
        facts.push(ReferenceCapabilityFact::new(
            configuration,
            capability,
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerRuntime(control),
            Digest::of_json(&json!({
                "discovery": discovery,
                "mechanism": "docker-runtime-security",
                "capability": capability,
            }))?,
        )?);
    }
    ReferenceProviderSnapshot::new(ProviderKind::Docker, observed_at, valid_until, facts)?
        .into_backend_input()
}

fn configured_gpu_selection_kind(gpus: &[DockerGpuIntent]) -> GpuSelectionKind {
    let all = gpus
        .iter()
        .any(|gpu| gpu.selection == DockerGpuSelection::All);
    let specific = gpus
        .iter()
        .any(|gpu| matches!(gpu.selection, DockerGpuSelection::Specific { .. }));
    match (all, specific) {
        (true, true) => GpuSelectionKind::Mixed,
        (true, false) => GpuSelectionKind::All,
        (false, true) => GpuSelectionKind::Specific,
        (false, false) => GpuSelectionKind::None,
    }
}

fn private_engine_mechanism(
    configuration: &ConfigurationDocument,
) -> Result<PrivateEngineMechanism, ConfigurationError> {
    match configuration.private_engine_access() {
        "deny" => Ok(PrivateEngineMechanism::Denied),
        "allow" => Ok(PrivateEngineMechanism::Available(
            DockerPrivateEngineFacts::new(
                AuthorityDockerDaemonMode::Rootless,
                PRIVATE_ENGINE_STORAGE_DRIVER,
                Some(PRIVATE_ENGINE_SNAPSHOTTER.to_owned()),
                [
                    PrivateEngineRequirement::Privileged,
                    PrivateEngineRequirement::NoNewPrivilegesDisabled,
                    PrivateEngineRequirement::SeccompUnconfined,
                ],
            )?,
        )),
        _ => Err(invalid_policy_configuration()),
    }
}

fn invalid_policy_configuration() -> ConfigurationError {
    ConfigurationError {
        code: ErrorCode::SchemaInvalid,
        path: "/capabilities".to_owned(),
        message: "Docker policy configuration is invalid".to_owned(),
        retryable: false,
    }
}
