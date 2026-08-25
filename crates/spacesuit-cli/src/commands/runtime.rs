use std::path::Path;

use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use spacesuit_core::{
    authority::{
        HostEngineAccess, PrivateEngineMechanism, ReferenceCapabilityFact, ReferenceMechanism,
        ReferenceProviderSnapshot,
    },
    backend::{
        Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus, invoke,
    },
    codex::{GithubReleaseSource, VersionSelector, resolve_official_pair},
    configuration::{
        CompilationInputs, ConfigurationDocument, Digest, ObservationConsistency,
        ObservationSupport, OperationalSelector, ProviderKind, compile_resolved_plan,
    },
    environment::prepare_environment,
    host_control::{
        HostControlError, Id, Journal, JournalEvent, ProviderDisposition, TerminalDisposition,
    },
    operations::{
        BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        DurabilityDecision, DurabilityDisposition, DurabilityScope, EnvironmentStateRecord,
        ImageCompatibility, LifecycleState, OperationsStore, ResolvedSchemaVersions,
        ResourceActivity, ResourceObservation, TargetArchitecture, current_timestamp,
    },
    projections::{
        AuthenticationCapture, AuthenticationIntent, ProjectionError, capture_authentication,
        compile_projection_manifest, projection_target_claims,
    },
    workspace::prepare_workspace,
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CodexInstallReceipt, ContainerImage,
    DevContainerAttachIdentity, DockerEngineAuthorityRequest, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerHostArchitecture,
    DockerHostEngineEndpointIdentity, DockerHostEngineRequest, DockerPrivateEngineRequest,
    DockerProduct, DockerResourceSet, DockerTarget, EnsureWorkspaceRequest, InstallCodexRequest,
};

use super::CommandError;

const CONFIGURATION_PATH: &str = "spacesuit.yaml";

pub(crate) struct ActiveDockerEnvironment {
    pub provider: DockerFoundationProvider,
    pub resources: DockerResourceSet,
    journal: Journal,
    store: OperationsStore,
    state: EnvironmentStateRecord,
    host_architecture: DockerHostArchitecture,
    radio_enabled: bool,
    codex_version: String,
    authentication: Option<AuthenticationIntent>,
}

pub(crate) struct InstalledCodex {
    pub receipt: CodexInstallReceipt,
    pub cache_root: std::path::PathBuf,
    pub native_client_path: std::path::PathBuf,
    pub native_digest: Digest,
    pub runtime_digest: Digest,
    pub release: String,
}

impl ActiveDockerEnvironment {
    pub fn install_codex(&mut self) -> Result<InstalledCodex, CommandError> {
        let cache_root = dirs::cache_dir()
            .ok_or_else(|| HostControlError::invalid("native user cache directory is unavailable"))?
            .join("spacesuit")
            .join("codex");
        let selector = VersionSelector::parse(&self.codex_version)?;
        let resolved_at = Timestamp::now().to_string();
        let mut source = GithubReleaseSource::new(&cache_root)?;
        let resolved = resolve_official_pair(&mut source, &selector, &resolved_at)?;
        let package_digest = resolved.pair.environment_runtime().digest().clone();
        let runtime_digest = resolved.linux_runtime_digest.clone();
        let native_digest = resolved.native_client_digest.clone();
        let release = resolved.pair.pair_key().release().as_str().to_owned();
        let intent = Digest::of_json(&json!({
            "kind": "install-codex",
            "resources": &self.resources,
            "pair": &resolved.pair,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "install-codex",
            intent,
            DockerFoundationRequest::InstallCodex(InstallCodexRequest::new(
                self.resources.clone(),
                cache_root.clone(),
                resolved.linux_package_archive_path,
                package_digest,
                resolved.linux_package_files,
                runtime_digest.clone(),
                release.clone(),
                resolved.linux_target,
            )?),
        )?;
        let receipt = match response.payload {
            DockerFoundationResponse::CodexInstall(receipt) => receipt,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        if let Some(intent) = self.authentication.take() {
            let snapshot = match capture_authentication(intent, None) {
                AuthenticationCapture::Available(snapshot) => snapshot,
                AuthenticationCapture::Unavailable(_) => {
                    return Err(ProjectionError::authentication_unavailable().into());
                }
            };
            self.provider
                .publish_codex_authentication(&self.resources, snapshot)
                .map_err(provider_failure)?;
        }
        let evidence_digest = Digest::of_json(&json!({
            "pair": &resolved.pair,
            "receipt": &receipt,
        }))?;
        let mut next_state = self.state.clone();
        next_state.codex = Some(CodexCompatibility {
            native_client_version: release.clone(),
            environment_runtime_version: release.clone(),
            native_client_digest: native_digest.clone(),
            environment_runtime_digest: runtime_digest.clone(),
            evidence: ContractRecordReference::new(
                "IFC-CODEX-SESSION-001",
                "1.0.0",
                "codex-install",
                format!("codex-{}", self.resources.environment_id),
                evidence_digest,
            )?,
            verdict: CompatibilityVerdict::Compatible,
        });
        next_state.updated_at = current_timestamp();
        next_state.validate()?;
        self.store.write_environment(&next_state)?;
        self.state = next_state;
        Ok(InstalledCodex {
            receipt,
            cache_root,
            native_client_path: resolved.native_client_path,
            native_digest,
            runtime_digest,
            release,
        })
    }

    pub fn start_app_server(
        &mut self,
        runtime_digest: Digest,
    ) -> Result<AppServerProcess, CommandError> {
        let instance_id = Id::new(format!("app-server-{}", self.resources.environment_id))?;
        let known_generation = successful_app_server_generation(&self.journal);
        let inspected_generation = known_generation.unwrap_or(1);
        let inspection = AppServerRequest::new(
            self.resources.clone(),
            instance_id.clone(),
            inspected_generation,
            runtime_digest.clone(),
        )?;
        let inspection_intent = Digest::of_json(&json!({
            "kind": "inspect-app-server",
            "environment": self.resources.environment_id,
            "instance": inspection.instance_id,
            "generation": inspection.process_generation,
            "runtime": inspection.runtime_digest,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "inspect-app-server",
            inspection_intent,
            DockerFoundationRequest::InspectAppServer(inspection),
        )?;
        let inspected = match response.payload {
            DockerFoundationResponse::AppServer(process) => process,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        if inspected.running {
            return Ok(inspected);
        }

        let generation = match known_generation {
            Some(generation) => generation.checked_add(1).ok_or_else(|| {
                HostControlError::invalid("app-server process generation is exhausted")
            })?,
            None => 1,
        };
        let request = AppServerRequest::new(
            self.resources.clone(),
            instance_id,
            generation,
            runtime_digest,
        )?;
        let intent = Digest::of_json(&json!({
            "kind": "start-app-server",
            "environment": self.resources.environment_id,
            "instance": request.instance_id,
            "generation": request.process_generation,
            "runtime": request.runtime_digest,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            &format!("start-app-server-generation-{generation}"),
            intent,
            DockerFoundationRequest::StartAppServer(request),
        )?;
        match response.payload {
            DockerFoundationResponse::AppServer(process) => Ok(process),
            _ => Err(HostControlError::provider_contract_mismatch().into()),
        }
    }

    #[must_use]
    pub const fn project_id(&self) -> &Id {
        &self.state.project_id
    }

    pub fn plan_fingerprint(&self) -> Result<&Digest, CommandError> {
        self.state
            .plan_fingerprint
            .as_ref()
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
    }

    #[must_use]
    pub const fn host_architecture(&self) -> DockerHostArchitecture {
        self.host_architecture
    }

    #[must_use]
    pub const fn radio_enabled(&self) -> bool {
        self.radio_enabled
    }
}

fn successful_app_server_generation(journal: &Journal) -> Option<u64> {
    successful_app_server_generation_from_events(
        journal.records().iter().map(|record| &record.event),
    )
}

fn successful_app_server_generation_from_events<'a>(
    events: impl Iterator<Item = &'a JournalEvent>,
) -> Option<u64> {
    events
        .filter_map(|event| match event {
            JournalEvent::ProviderObserved {
                operation_id,
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(_),
            }
            | JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded,
            } => app_server_generation_from_operation_id(operation_id),
            _ => None,
        })
        .max()
}

fn app_server_generation_from_operation_id(operation_id: &Id) -> Option<u64> {
    const GENERATION_PREFIX: &str = "start-app-server-generation-";
    const LEGACY_PREFIX: &str = "start-app-server-";

    if let Some(remainder) = operation_id.as_str().strip_prefix(GENERATION_PREFIX) {
        return remainder
            .split_once('-')
            .and_then(|(generation, _)| generation.parse::<u64>().ok())
            .filter(|generation| *generation > 0);
    }
    operation_id.as_str().strip_prefix(LEGACY_PREFIX).map(|_| 1)
}

pub(crate) fn activate() -> Result<ActiveDockerEnvironment, CommandError> {
    let project_root = std::env::current_dir()
        .map_err(|_| HostControlError::invalid("the native host workspace is unavailable"))?;
    activate_for_project(&project_root)
}

pub(crate) fn activate_for_project(
    project_root: &Path,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let configuration = ConfigurationDocument::from_path(Path::new(CONFIGURATION_PATH))?;
    let radio_enabled = configuration.radio_enabled();
    let target = selected_target(&configuration)?;
    let mut provider = DockerFoundationProvider::new(target.clone());
    let (discovery, observed_at) = discover(&mut provider, &target)?;
    let valid_until = (observed_at + SignedDuration::from_mins(5)).to_string();
    let observed_at = observed_at.to_string();
    let backend = backend_observations(&configuration, &discovery, &observed_at, &valid_until)?;
    let selector = OperationalSelector::policy_for_project(configuration.project_id())?;
    let target_claims = projection_target_claims(&configuration)?;
    let plan = compile_resolved_plan(
        &configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            kubernetes_targets_backend: None,
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            host_engine_mediation: None,
            git_context_resolutions: &[],
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;
    let projection_manifest = compile_projection_manifest(&configuration, &plan)?;
    let workspace = prepare_workspace(&configuration, &plan)?;
    let environment = prepare_environment(&configuration, &plan, None)?;
    let owner_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(environment.environment_id())?;
    let creation_identity = Digest::of_json(&json!({
        "configuration": configuration.configuration_digest(),
        "target": target.fingerprint(),
        "environment": environment.environment_id(),
    }))?;
    let creation_nonce = Id::new(format!("creation-{}", &creation_identity.as_str()[7..31]))?;
    let (reference, digest) = configuration
        .prebuilt_image()
        .ok_or_else(HostControlError::backend_unsupported)?;
    let image = ContainerImage::new(format!("{reference}@{digest}"))?;
    let mut ensure = EnsureWorkspaceRequest::new(
        owner_id.clone(),
        environment_id.clone(),
        creation_nonce,
        image,
        environment.runtime_user(),
        workspace,
    )?
    .with_dev_container_attach(DevContainerAttachIdentity::for_project_root(project_root)?);
    if configuration.network_control_enabled() {
        return Err(HostControlError::backend_unsupported().into());
    }
    ensure = ensure.with_unrestricted_network();
    ensure = match configuration.host_engine_access() {
        "deny" => ensure,
        "raw" => ensure.with_engine_authority(
            &target,
            DockerEngineAuthorityRequest::new(
                DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(
                    &target,
                )),
                DockerPrivateEngineRequest::deny(),
                &target,
            )?,
        )?,
        "mediated" => return Err(HostControlError::backend_unsupported().into()),
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };

    let store = OperationsStore::for_current_user()?;
    let mut journal = store.open_or_create_journal(&owner_id, &environment_id)?;
    let ensure_intent = Digest::of_json(&json!({
        "kind": "ensure-workspace",
        "configuration": configuration.configuration_digest(),
        "target": target.fingerprint(),
        "environment": environment.environment_id(),
        "devContainerAttach": Digest::of_json(&json!(
            ensure
                .dev_container_attach
                .as_ref()
                .expect("the project activation always binds Dev Containers attach identity")
        ))?,
    }))?;
    let response = invoke_foundation(
        &mut provider,
        &mut journal,
        "ensure-workspace",
        ensure_intent,
        DockerFoundationRequest::EnsureWorkspace(ensure),
    )?;
    let resources = workspace_response(response)?;
    let resources = if resources.running {
        resources
    } else {
        let start_intent = Digest::of_json(&json!({
            "kind": "start-workspace",
            "resources": &resources,
        }))?;
        workspace_response(invoke_foundation(
            &mut provider,
            &mut journal,
            "start-workspace",
            start_intent,
            DockerFoundationRequest::Start(resources),
        )?)?
    };

    let state = environment_state(
        &discovery,
        &resources,
        plan.fingerprint().clone(),
        current_timestamp(),
    )?;
    store.write_environment(&state)?;

    Ok(ActiveDockerEnvironment {
        provider,
        resources,
        journal,
        store,
        state,
        host_architecture: discovery.runtime.host_architecture,
        radio_enabled,
        codex_version: configuration.codex_version().to_owned(),
        authentication: projection_manifest.into_authentication(),
    })
}

fn environment_state(
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    updated_at: String,
) -> Result<EnvironmentStateRecord, CommandError> {
    let discovery_evidence = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-discovery",
        discovery.target.target_id().as_str(),
        Digest::of_json(
            &serde_json::to_value(discovery)
                .expect("a typed Docker discovery result always serializes"),
        )?,
    )?;
    let resource_evidence = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-resource-set",
        resources.container_ownership.resource_id.as_str(),
        Digest::of_json(
            &serde_json::to_value(resources)
                .expect("a typed Docker resource set always serializes"),
        )?,
    )?;
    let runtime_name = match discovery.runtime.product {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    };
    let architecture = match discovery.runtime.host_architecture {
        DockerHostArchitecture::Arm64 => TargetArchitecture::Arm64,
        DockerHostArchitecture::Amd64 => TargetArchitecture::Amd64,
    };
    let mut observations = vec![
        resource_observation(
            "primary-container",
            &resources.container_ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            resources.running,
        )?,
        resource_observation(
            "workspace-volume",
            &resources.volume_ownership,
            DurabilityScope::Workspace,
            DurabilityDisposition::Durable,
            true,
        )?,
        resource_observation(
            "codex-session-volume",
            &resources.codex_session_volume_ownership,
            DurabilityScope::CodexSession,
            DurabilityDisposition::Durable,
            true,
        )?,
    ];
    if let Some(ownership) = &resources.network_ownership {
        observations.push(resource_observation(
            "environment-network",
            ownership,
            DurabilityScope::Compute,
            DurabilityDisposition::Replaceable,
            true,
        )?);
    }
    EnvironmentStateRecord::new(
        resources.owner_id.clone(),
        resources.environment_id.clone(),
        LifecycleState::Ready,
        Some(plan_fingerprint),
        ResolvedSchemaVersions::current(),
        Some(BackendCompatibility {
            provider: "docker".to_owned(),
            runtime_name: Id::new(runtime_name)?,
            runtime_version: discovery.runtime.version.clone(),
            target_fingerprint: resources.target_fingerprint.clone(),
            evidence: discovery_evidence,
            verdict: CompatibilityVerdict::Compatible,
        }),
        Some(ImageCompatibility {
            digest: resources.image.digest(),
            architecture,
            evidence: resource_evidence,
            verdict: CompatibilityVerdict::Compatible,
        }),
        None,
        None,
        observations,
        updated_at,
    )
    .map_err(Into::into)
}

fn resource_observation(
    resource_kind: &str,
    ownership: &spacesuit_core::host_control::OwnershipProof,
    scope: DurabilityScope,
    disposition: DurabilityDisposition,
    active: bool,
) -> Result<ResourceObservation, CommandError> {
    Ok(ResourceObservation {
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

fn selected_target(configuration: &ConfigurationDocument) -> Result<DockerTarget, CommandError> {
    let product = match configuration.docker_product() {
        "docker-desktop" => DockerProduct::DockerDesktop,
        "orbstack" => DockerProduct::OrbStack,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    DockerTarget::new(product, configuration.docker_context()).map_err(Into::into)
}

fn discover(
    provider: &mut DockerFoundationProvider,
    target: &DockerTarget,
) -> Result<(spacesuit_provider_docker::DockerDiscovery, Timestamp), CommandError> {
    let observed_at = Timestamp::now();
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new(format!(
                "discover-{}",
                &target.fingerprint().as_str()[7..31]
            ))?,
            idempotency_key: Id::new(format!(
                "discover-{}-key",
                &target.fingerprint().as_str()[7..31]
            ))?,
            intent_digest: Digest::of_json(&json!({
                "kind": "discover",
                "target": target.fingerprint(),
            }))?,
            payload: DockerFoundationRequest::Discover,
        })
        .map_err(provider_failure)?;
    require_success(&response)?;
    match response.payload {
        DockerFoundationResponse::Discovery(discovery) => Ok((discovery, observed_at)),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn backend_observations(
    configuration: &ConfigurationDocument,
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, CommandError> {
    if configuration.private_engine_access() != "deny" {
        return Err(HostControlError::backend_unsupported().into());
    }
    let evidence = Digest::of_json(
        &serde_json::to_value(discovery)
            .expect("a typed Docker discovery result always serializes"),
    )?;
    let host_access = match configuration.host_engine_access() {
        "deny" => HostEngineAccess::Deny,
        "mediated" => HostEngineAccess::Mediated,
        "raw" => HostEngineAccess::Raw,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let host_support = if host_access == HostEngineAccess::Mediated {
        ObservationSupport::Unsupported
    } else {
        ObservationSupport::Supported
    };
    let facts = vec![
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.host",
            host_support,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerHostEngine(host_access),
            evidence.clone(),
        )?,
        ReferenceCapabilityFact::new(
            configuration,
            "capabilities.engines.private",
            ObservationSupport::Supported,
            ObservationConsistency::Consistent,
            ReferenceMechanism::DockerPrivateEngine(PrivateEngineMechanism::Denied),
            evidence,
        )?,
    ];
    ReferenceProviderSnapshot::new(ProviderKind::Docker, observed_at, valid_until, facts)?
        .into_backend_input()
        .map_err(Into::into)
}

fn invoke_foundation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    let sequence = journal.records().len();
    let operation_id = Id::new(format!("{kind}-{sequence}"))?;
    let timestamp = Timestamp::now().to_string();
    let response = invoke(
        provider,
        journal,
        &timestamp,
        &timestamp,
        ProviderRequest {
            idempotency_key: Id::new(format!("{operation_id}-key"))?,
            operation_id,
            intent_digest,
            payload,
        },
    )?;
    require_success(&response)?;
    Ok(response)
}

fn require_success<T>(response: &ProviderResponse<T>) -> Result<(), CommandError> {
    match response.status {
        ProviderStatus::Succeeded => Ok(()),
        ProviderStatus::Unsupported => Err(HostControlError::backend_unsupported().into()),
        ProviderStatus::Failed => Err(HostControlError::backend_failure(false).into()),
        ProviderStatus::Partial => Err(HostControlError::partial_state().into()),
    }
}

fn workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<DockerResourceSet, CommandError> {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => Ok(*resources),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub(crate) fn provider_failure(failure: ProviderFailure) -> CommandError {
    if failure.may_have_mutated {
        HostControlError::partial_state().into()
    } else {
        HostControlError::backend_failure(failure.retryable).into()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        JournalEvent, ProviderDisposition, TerminalDisposition,
        app_server_generation_from_operation_id, successful_app_server_generation_from_events,
    };
    use spacesuit_core::configuration::Digest;
    use spacesuit_core::host_control::Id;

    fn terminal(operation_id: &str, disposition: TerminalDisposition) -> JournalEvent {
        JournalEvent::Terminal {
            operation_id: Id::new(operation_id).unwrap(),
            disposition,
        }
    }

    fn observed(operation_id: &str, disposition: ProviderDisposition) -> JournalEvent {
        JournalEvent::ProviderObserved {
            operation_id: Id::new(operation_id).unwrap(),
            disposition,
            receipt_digest: Some(Digest::of_text(operation_id)),
        }
    }

    #[test]
    fn successful_app_server_generation_recovers_new_and_legacy_operations() {
        let events = [
            observed("start-app-server-12", ProviderDisposition::Succeeded),
            observed(
                "start-app-server-generation-2-24",
                ProviderDisposition::Succeeded,
            ),
            observed(
                "start-app-server-generation-4-36",
                ProviderDisposition::Failed,
            ),
            observed("inspect-app-server-40", ProviderDisposition::Succeeded),
            terminal(
                "start-app-server-generation-3-44",
                TerminalDisposition::Succeeded,
            ),
        ];

        assert_eq!(
            successful_app_server_generation_from_events(events.iter()),
            Some(3)
        );
    }

    #[test]
    fn generation_operation_id_parser_rejects_invalid_encoded_generations() {
        assert_eq!(
            app_server_generation_from_operation_id(
                &Id::new("start-app-server-generation-7-20").unwrap()
            ),
            Some(7)
        );
        assert_eq!(
            app_server_generation_from_operation_id(
                &Id::new("start-app-server-generation-0-20").unwrap()
            ),
            None
        );
        assert_eq!(
            app_server_generation_from_operation_id(&Id::new("inspect-app-server-20").unwrap()),
            None
        );
    }
}
