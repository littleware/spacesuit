//! Shared Docker lifecycle effects. The caller owns locking and state commits.

use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

use spacesuit_core::{
    authority::{
        DockerDaemonMode as AuthorityDockerDaemonMode, DockerPrivateEngineFacts, GpuSelectionKind,
        HostEngineAccess, PrivateEngineMechanism, PrivateEngineRequirement,
        ReferenceCapabilityFact, ReferenceMechanism, ReferenceProviderSnapshot, RuntimeControl,
    },
    backend::{
        OperationJournal, Provider, ProviderFailure, ProviderRequest, ProviderResponse,
        ProviderStatus, invoke_recorded_effect, invoke_recorded_operation,
    },
    configuration::{
        ConfigurationDocument, ConfigurationError, Digest, GpuFunctionConfiguration,
        GpuSelectionConfiguration, GpuVendorConfiguration, ObservationConsistency,
        ObservationSupport, ProviderKind, RuntimeHostNamespace, RuntimeSeccompConfiguration,
        RuntimeUserNamespaceConfiguration,
    },
    host_control::{HostControlError, Id, JournalEvent, ProviderDisposition, TerminalDisposition},
    operations::{
        BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        DestructivePreview, DurabilityDecision, DurabilityDisposition, DurabilityScope,
        EnvironmentStateRecord, ImageCompatibility, LifecycleState, ResolvedSchemaVersions,
        ResourceActivity, ResourceObservation, TargetArchitecture,
    },
    projections::{
        ContextInjectionFile, PreparedManagedCodexRequirements, PreparedProjectionSet,
        ProjectionError, ProjectionFile, SecretBytes,
    },
    workspace::{
        GitRemoteKind, PreparedWorkspace, RemoteWorkspaceIntent, WorkspaceError, WorkspacePlan,
        WorkspaceRef, prepare_workspace,
    },
};

use crate::{
    AppServerProcess, AppServerRequest, CodexRuntimeIdentity, DockerCleanupReceipt,
    DockerCleanupScope, DockerEngineAuthorityRequest, DockerEngineDurability,
    DockerFoundationProvider, DockerFoundationRequest, DockerFoundationResponse, DockerGpuFunction,
    DockerGpuIntent, DockerGpuSelection, DockerGpuVendor, DockerHostArchitecture,
    DockerHostEngineEndpointIdentity, DockerHostEngineRequest, DockerHostNamespace,
    DockerNetworkAccess, DockerPrivateEnginePlan, DockerPrivateEngineRequest, DockerProduct,
    DockerProjectionFileRecord, DockerResourceSet, DockerRuntimeSecurityIntent,
    DockerSeccompIntent, DockerTarget, DockerUserNamespaceIntent, EnsureWorkspaceRequest,
    FoundationRejectionCode, RemoveWorkspaceRequest,
};

/// Preserve the existing configuration and backend diagnostics across native
/// and runtime preparation without coupling the provider to CLI error types.
#[derive(Debug)]
pub enum DockerPreparationError {
    Configuration(ConfigurationError),
    HostControl(HostControlError),
    Projection(ProjectionError),
    Workspace(WorkspaceError),
}

impl From<ConfigurationError> for DockerPreparationError {
    fn from(error: ConfigurationError) -> Self {
        Self::Configuration(error)
    }
}
impl From<HostControlError> for DockerPreparationError {
    fn from(error: HostControlError) -> Self {
        Self::HostControl(error)
    }
}
impl From<ProjectionError> for DockerPreparationError {
    fn from(error: ProjectionError) -> Self {
        Self::Projection(error)
    }
}
impl From<WorkspaceError> for DockerPreparationError {
    fn from(error: WorkspaceError) -> Self {
        Self::Workspace(error)
    }
}
impl std::fmt::Display for DockerPreparationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Configuration(error) => write!(formatter, "{error}"),
            Self::HostControl(error) => write!(formatter, "{error}"),
            Self::Projection(error) => write!(formatter, "{error}"),
            Self::Workspace(error) => write!(formatter, "{error}"),
        }
    }
}
impl std::error::Error for DockerPreparationError {}

/// Compile captured launch inputs against the caller's current backend facts.
/// Native and Controller placement use the same selector and target claims.
pub fn compile_launch_plan(
    configuration: &ConfigurationDocument,
    backend: &spacesuit_core::configuration::BackendCapabilityInput,
    git_context_resolutions: &[spacesuit_core::configuration::GitContextResolution],
    observed_at: &str,
) -> Result<spacesuit_core::configuration::ResolvedPlan, DockerPreparationError> {
    use spacesuit_core::configuration::{
        CompilationInputs, OperationalSelector, compile_resolved_plan,
    };
    let selector = OperationalSelector::policy_for_project(configuration.project_id())?;
    let claims = spacesuit_core::projections::projection_target_claims(configuration)?;
    Ok(compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend,
            target_claims: &claims,
            reserved_target_claims: &[],
            observed_now: observed_at,
            git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?)
}

pub fn prepare_launch_workspace(
    configuration: &ConfigurationDocument,
    plan: &spacesuit_core::configuration::ResolvedPlan,
    source_ref: Option<&WorkspaceRef>,
) -> Result<PreparedWorkspace, DockerPreparationError> {
    let mut workspace = prepare_workspace(configuration, plan)?;
    if let Some(reference) = source_ref {
        let PreparedWorkspace::Remote(intent) = &workspace else {
            return Err(HostControlError::provider_contract_mismatch().into());
        };
        workspace = PreparedWorkspace::Remote(
            RemoteWorkspaceIntent::new(
                intent.workspace_id(),
                intent.repository().canonical_remote().clone(),
                intent.repository().credential_handle().map(str::to_owned),
                Some(reference.clone()),
                intent.submodules(),
                intent.lfs(),
            )?
            .with_clone_depth(intent.shallow(), intent.depth())?,
        );
    }
    Ok(workspace)
}

/// Apply the same workload policy after either caller has prepared its inputs.
/// Native strong admission still supplies enforcement before compute starts.
pub fn configure_launch_workspace(
    request: EnsureWorkspaceRequest,
    configuration: &ConfigurationDocument,
    environment: &spacesuit_core::environment::PreparedEnvironment,
    target: &DockerTarget,
    security: DockerRuntimeSecurityIntent,
    private_engine: Option<DockerPrivateEnginePlan>,
    ingress: Option<spacesuit_core::network_control::PrivateControlIngress>,
) -> Result<EnsureWorkspaceRequest, DockerPreparationError> {
    let mut request = request
        .with_environment_instance(environment.instance_id().clone())
        .with_storage(configuration.storage())
        .with_runtime_security(security)?
        .with_gpus(configured_gpus(configuration)?)?;
    if let Some(resources) = environment.resources() {
        request = request.with_runtime_resources(resources.clone())?;
    }
    if !configuration.network_control_enabled() {
        request = request.with_unrestricted_network();
        if let Some(ingress) = ingress {
            request = request.with_private_control_ingress(ingress)?;
        }
    }
    configure_engine_authority(request, configuration, target, private_engine)
}

/// Already captured launch content. No host path is resolved by reconciliation.
pub struct DockerLaunchContent {
    pub configuration_digest: Digest,
    pub source_digest: Digest,
    pub files: Vec<ProjectionFile>,
    pub context: Vec<ContextInjectionFile>,
    pub requirements: Option<PreparedManagedCodexRequirements>,
}

/// The caller's retained realization, without native client or registration data.
pub struct DockerLaunchHistory {
    pub resources: DockerResourceSet,
    pub source_digest: Option<Digest>,
    pub codex_runtime: Option<CodexRuntimeIdentity>,
    pub files: Vec<DockerProjectionFileRecord>,
}

/// Network enforcement is selected before the common content phase. Strong
/// admission and its heartbeat remain owned by the native caller.
pub enum DockerLaunchCompute {
    Unrestricted {
        request: Box<EnsureWorkspaceRequest>,
        intent_digest: Digest,
        workspace_checkpoint: Option<Box<WorkspacePlan>>,
    },
    Retained(Box<DockerResourceSet>),
    AdmittedStrong(Box<DockerResourceSet>),
}

pub struct DockerLaunchWorkspace {
    pub resources: DockerResourceSet,
    pub files: Vec<DockerProjectionFileRecord>,
}

/// Recover a completed setup step from its exact intent and success receipt.
/// The caller reconstructs only its private result metadata, never current file
/// contents. An acknowledged write must not overwrite subsequent workspace or
/// credential changes merely because a later launch step was interrupted.
pub(crate) fn completed_launch_effect(
    journal: &mut impl OperationJournal,
    request: &ProviderRequest<()>,
    receipt: &Digest,
    clock: &mut impl FnMut() -> String,
) -> Result<bool, HostControlError> {
    let mut intended = false;
    let mut observed = None;
    let mut terminal = None;
    for record in journal.records() {
        match &record.event {
            JournalEvent::Intent {
                operation_id,
                idempotency_key,
                intent_digest,
            } if operation_id == &request.operation_id => {
                if idempotency_key != &request.idempotency_key
                    || intent_digest != &request.intent_digest
                {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                intended = true;
                observed = None;
                terminal = None;
            }
            JournalEvent::ProviderObserved {
                operation_id,
                disposition,
                receipt_digest,
            } if operation_id == &request.operation_id => {
                observed = Some((disposition, receipt_digest));
            }
            JournalEvent::Terminal {
                operation_id,
                disposition,
            } if operation_id == &request.operation_id => terminal = Some(disposition),
            _ => {}
        }
    }
    match observed {
        Some((ProviderDisposition::Succeeded, Some(recorded)))
            if intended && recorded == receipt => {}
        Some((ProviderDisposition::Succeeded, _)) => {
            return Err(HostControlError::provider_contract_mismatch());
        }
        _ if terminal == Some(&TerminalDisposition::Succeeded) => {
            return Err(HostControlError::partial_state());
        }
        _ => return Ok(false),
    }
    match terminal {
        Some(TerminalDisposition::Succeeded) => {}
        Some(_) => return Err(HostControlError::partial_state()),
        None => journal
            .append(
                &clock(),
                JournalEvent::Terminal {
                    operation_id: request.operation_id.clone(),
                    disposition: TerminalDisposition::Succeeded,
                },
            )
            .map_err(|_| HostControlError::partial_state())?,
    }
    Ok(true)
}

/// After excluding a completed step, only a recorded no-effect failure permits
/// replay without inspection. A missing acknowledgement says nothing about the
/// target bytes, even if the caller recorded a failed/partial terminal result.
pub(crate) fn launch_effect_needs_inspection(
    journal: &impl OperationJournal,
    operation: &Id,
) -> bool {
    let mut intended = false;
    let mut failed_without_effect = false;
    for record in journal.records() {
        match &record.event {
            JournalEvent::Intent { operation_id, .. } if operation_id == operation => {
                intended = true;
                failed_without_effect = false;
            }
            JournalEvent::ProviderObserved {
                operation_id,
                disposition,
                ..
            } if operation_id == operation => {
                failed_without_effect = matches!(
                    disposition,
                    ProviderDisposition::Failed | ProviderDisposition::Unsupported
                );
            }
            _ => {}
        }
    }
    intended && !failed_without_effect
}

/// Realize prepared workspace inputs without consulting a client filesystem or
/// store. Both callers use this sequence; their owner commits the returned state.
/// The strong adapter must keep its admission authority alive throughout this call.
#[allow(clippy::too_many_arguments)]
pub fn realize_launch_workspace<E: From<HostControlError>>(
    provider: &mut DockerFoundationProvider,
    journal: &mut impl OperationJournal,
    compute: DockerLaunchCompute,
    prior: Option<&DockerLaunchHistory>,
    content: DockerLaunchContent,
    mut commit_workspace: impl FnMut(&DockerResourceSet) -> Result<(), E>,
    mut commit_service: impl FnMut(
        &DockerResourceSet,
        &CodexRuntimeIdentity,
        &AppServerProcess,
    ) -> Result<(), E>,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<DockerLaunchWorkspace, E> {
    let resources = match compute {
        DockerLaunchCompute::Unrestricted {
            request,
            intent_digest,
            workspace_checkpoint,
        } => {
            let recovered = if let Some(workspace) = workspace_checkpoint.as_deref() {
                recover_workspace_start(
                    provider,
                    journal,
                    &request,
                    &intent_digest,
                    workspace,
                    operation_identity,
                    clock,
                )?
            } else {
                None
            };
            match recovered {
                Some(resources) => resources,
                None => ensure_started_workspace(
                    provider,
                    journal,
                    *request,
                    intent_digest,
                    operation_identity,
                    clock,
                )?,
            }
        }
        DockerLaunchCompute::Retained(resources) => {
            if !resources.running
                || resources.target_fingerprint != *provider.target().fingerprint()
                || resources.network_access != DockerNetworkAccess::Unrestricted
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            // Retained creation resumes preparation on this exact compute.
            // It must never ensure/recreate an externally removed workspace.
            resume_launch_workspace(provider, journal, &resources, operation_identity, clock)?
        }
        DockerLaunchCompute::AdmittedStrong(resources) => {
            if !resources.running
                || resources.network_access != DockerNetworkAccess::Isolated
                || resources.target_fingerprint != *provider.target().fingerprint()
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            *resources
        }
    };
    commit_workspace(&resources)?;
    let files = reconcile_launch_content(
        provider,
        journal,
        &resources,
        prior,
        content,
        |runtime, process| commit_service(&resources, runtime, process),
        operation_identity,
        clock,
    )?;
    Ok(DockerLaunchWorkspace { resources, files })
}

// Inspect an interrupted start against the pinned acquisition before another
// mutation can be admitted. This preserves the original checkout and compute.
#[allow(clippy::too_many_arguments)]
fn recover_workspace_start(
    provider: &mut DockerFoundationProvider,
    journal: &mut impl OperationJournal,
    request: &EnsureWorkspaceRequest,
    intent_digest: &Digest,
    workspace: &WorkspacePlan,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<Option<DockerResourceSet>, HostControlError> {
    provider.retain_workspace_checkpoint(workspace.clone());
    let start = operation_identity("start-workspace", journal.records().len())?;
    let last_start = journal
        .records()
        .iter()
        .rev()
        .find_map(|record| match &record.event {
            JournalEvent::Intent { operation_id, .. }
            | JournalEvent::ProviderObserved { operation_id, .. }
            | JournalEvent::Terminal { operation_id, .. }
                if operation_id == &start =>
            {
                Some(&record.event)
            }
            _ => None,
        });
    if last_start.is_none_or(|event| matches!(event, JournalEvent::Terminal { .. })) {
        return Ok(None);
    }
    let ensure = operation_identity("ensure-workspace", journal.records().len())?;
    let resources = provider
        .inspect_prepared_runtime_workspace(
            &ProviderRequest {
                idempotency_key: Id::new(format!("{ensure}-key"))?,
                operation_id: ensure,
                intent_digest: intent_digest.clone(),
                payload: request.clone(),
            },
            workspace,
        )
        .map_err(|_| HostControlError::partial_state())?;
    settle_workspace_start(&start, &resources, journal, clock)?;
    Ok(resources.running.then_some(resources))
}

/// Settle only this launch's unfinished start after exact provider inspection.
/// A live process is retained, and an absent process permits the next start;
/// neither outcome recreates compute or rewrites the workspace.
pub(crate) fn settle_workspace_start(
    operation: &Id,
    resources: &DockerResourceSet,
    journal: &mut impl OperationJournal,
    clock: &mut impl FnMut() -> String,
) -> Result<(), HostControlError> {
    use spacesuit_core::host_control::{ProviderDisposition, TerminalDisposition};
    let mut observation = None;
    let mut request = None;
    for record in journal.records() {
        match &record.event {
            JournalEvent::Intent {
                operation_id,
                idempotency_key,
                intent_digest,
            } if operation_id == operation => {
                request = Some(ProviderRequest {
                    operation_id: operation.clone(),
                    idempotency_key: idempotency_key.clone(),
                    intent_digest: intent_digest.clone(),
                    payload: (),
                });
                observation = None;
            }
            JournalEvent::ProviderObserved {
                operation_id,
                disposition,
                ..
            } if operation_id == operation => observation = Some(*disposition),
            _ => (),
        }
    }
    let request = request.ok_or_else(HostControlError::provider_contract_mismatch)?;
    if resources.running && observation != Some(ProviderDisposition::Succeeded) {
        let receipt = Digest::of_json(&serde_json::json!(resources))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        return invoke_recorded_effect(journal, request, clock, || Ok(((), receipt)));
    }
    if observation.is_none() {
        journal.append(
            &clock(),
            JournalEvent::ProviderObserved {
                operation_id: operation.clone(),
                disposition: if resources.running {
                    ProviderDisposition::Succeeded
                } else {
                    ProviderDisposition::Failed
                },
                receipt_digest: resources
                    .running
                    .then(|| Digest::of_json(&serde_json::json!(resources)))
                    .transpose()
                    .map_err(|_| HostControlError::provider_contract_mismatch())?,
            },
        )?;
    }
    journal.append(
        &clock(),
        JournalEvent::Terminal {
            operation_id: operation.clone(),
            disposition: if observation == Some(ProviderDisposition::Succeeded)
                || (observation.is_none() && resources.running)
            {
                TerminalDisposition::Succeeded
            } else {
                TerminalDisposition::Failed
            },
        },
    )?;
    Ok(())
}

/// Preserve a running service unless its captured inputs changed on the same
/// compute. The caller must durably accept a discovered service before it stops;
/// a failed state commit prevents both stop and input publication.
#[allow(clippy::too_many_arguments)]
pub fn reconcile_launch_content<E: From<HostControlError>>(
    provider: &mut DockerFoundationProvider,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    prior: Option<&DockerLaunchHistory>,
    content: DockerLaunchContent,
    mut commit_service: impl FnMut(&CodexRuntimeIdentity, &AppServerProcess) -> Result<(), E>,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<Vec<DockerProjectionFileRecord>, E> {
    if prior.is_some_and(|prior| {
        compute_instance_was_reused(&prior.resources, resources)
            && prior.source_digest.as_ref() != Some(&content.source_digest)
            && prior.codex_runtime.is_some()
    }) {
        stop_launch_service(
            provider,
            journal,
            resources,
            "configuration-stop-app-server",
            &content.configuration_digest,
            &mut commit_service,
            operation_identity,
            clock,
        )?;
    }
    provider
        .materialize_launch_inputs(
            journal,
            resources,
            prior.map_or(&[], |prior| prior.files.as_slice()),
            content,
            operation_identity,
            clock,
        )
        .map_err(Into::into)
}

/// Stop only the observed owned app-server before replacing its inputs. Both
/// configuration and authentication use the same journaled process boundary.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stop_launch_service<E: From<HostControlError>>(
    provider: &mut DockerFoundationProvider,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    step: &str,
    input_digest: &Digest,
    mut commit_service: impl FnMut(&CodexRuntimeIdentity, &AppServerProcess) -> Result<(), E>,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<(), E> {
    let runtime = inspect_codex_for_launch(provider, resources)?;
    let instance = Id::new(format!("app-server-{}", resources.environment_id))?;
    if let Some(process) = provider
        .discover_app_server(resources, &instance, &runtime.runtime_digest)
        .map_err(lifecycle_provider_failure)?
    {
        commit_service(&runtime, &process)?;
        let request = AppServerRequest::new(
            resources.clone(),
            instance,
            process.process_generation,
            runtime.runtime_digest.clone(),
        )?;
        let intent_digest = Digest::of_json(&json!({
            "kind": step, "environment": resources.environment_id,
            "generation": process.process_generation, "runtime": runtime.runtime_digest,
            "configuration": input_digest,
        }))
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let operation_id = operation_identity(step, journal.records().len())?;
        accept_foundation_response(invoke_recorded_operation(
            provider,
            journal,
            ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest,
                payload: DockerFoundationRequest::StopAppServer(request),
            },
            clock,
        )?)?;
    }
    Ok(())
}

fn lifecycle_provider_failure(failure: ProviderFailure) -> HostControlError {
    if failure.may_have_mutated {
        HostControlError::partial_state()
    } else {
        HostControlError::backend_failure(failure.retryable)
    }
}

impl DockerFoundationProvider {
    /// Refresh only the generated files selected by the caller's accepted
    /// configuration. Native strong mode and the Controller use this same effect.
    pub fn synchronize_generated_projections(
        &mut self,
        journal: &mut impl OperationJournal,
        resources: &DockerResourceSet,
        plan: &Digest,
        files: Vec<ProjectionFile>,
        operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
        clock: &mut impl FnMut() -> String,
    ) -> Result<Vec<spacesuit_core::projections::MaterializationReceipt>, HostControlError> {
        files.into_iter().enumerate().map(|(index, file)| {
            let operation_id = operation_identity(&format!("sync-generated-{index}"), journal.records().len())?;
            let request = ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest: Digest::of_json(&json!({
                    "resources": resources, "plan": plan,
                    "projection": file.projection_id(), "file": DockerProjectionFileRecord::from(&file),
                })).map_err(|_| HostControlError::provider_contract_mismatch())?,
                payload: (),
            };
            invoke_recorded_effect(journal, request, clock, || {
                let receipt = self.publish_projection_file(resources, file)?;
                let digest = Digest::of_json(&json!(receipt)).map_err(|_| ProviderFailure {
                    retryable: false, may_have_mutated: true,
                })?;
                Ok((receipt, digest))
            })
        }).collect()
    }

    /// Apply already prepared content in the same order for native and runtime launch.
    /// Source capture and persistence of the returned records belong to the caller.
    pub fn materialize_launch_inputs(
        &mut self,
        journal: &mut impl OperationJournal,
        resources: &DockerResourceSet,
        prior: &[DockerProjectionFileRecord],
        content: DockerLaunchContent,
        operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
        clock: &mut impl FnMut() -> String,
    ) -> Result<Vec<DockerProjectionFileRecord>, HostControlError> {
        let mut request = |kind: &str, sequence| {
            let operation_id = operation_identity(kind, sequence)?;
            Ok::<_, HostControlError>(ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest: Digest::of_json(&json!({
                    "kind": kind, "resources": resources, "priorFiles": prior,
                    "configuration": content.configuration_digest,
                    "source": content.source_digest,
                }))
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
                payload: (),
            })
        };
        let files = request("materialize-files", journal.records().len())?;
        let records: Vec<_> = content
            .files
            .iter()
            .map(DockerProjectionFileRecord::from)
            .collect();
        let files_digest = Digest::of_json(&json!(records))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if !completed_launch_effect(journal, &files, &files_digest, clock)? {
            if launch_effect_needs_inspection(journal, &files.operation_id) {
                if !self
                    .projection_materialization_matches(resources, prior, &records)
                    .map_err(lifecycle_provider_failure)?
                {
                    return Err(HostControlError::partial_state());
                }
                // Record the inspected outcome through the same owner journal;
                // losing this acknowledgement still cannot cause another write.
                invoke_recorded_effect(journal, files, clock, || Ok(((), files_digest)))?;
            } else {
                invoke_recorded_effect(journal, files, clock, || {
                    self.reconcile_projection_files(resources, prior, content.files)?;
                    Ok(((), files_digest))
                })?;
            }
        }
        let context = request("materialize-context", journal.records().len())?;
        let context_digest = context.intent_digest.clone();
        if !completed_launch_effect(journal, &context, &context_digest, clock)? {
            if launch_effect_needs_inspection(journal, &context.operation_id) {
                self.inspect_context_injection(resources, content.context)
                    .map_err(|_| HostControlError::partial_state())?;
                invoke_recorded_effect(journal, context, clock, || Ok(((), context_digest)))?;
            } else {
                invoke_recorded_effect(journal, context, clock, || {
                    self.publish_context_injection(resources, content.context)?;
                    Ok(((), context_digest))
                })?;
            }
        }
        let requirements = request("materialize-policy", journal.records().len())?;
        let requirements_digest = requirements.intent_digest.clone();
        if !completed_launch_effect(journal, &requirements, &requirements_digest, clock)? {
            let inspected = launch_effect_needs_inspection(journal, &requirements.operation_id);
            if inspected {
                self.inspect_codex_managed_requirements(resources, content.requirements.as_ref())
                    .map_err(|_| HostControlError::partial_state())?;
            }
            invoke_recorded_effect(journal, requirements, clock, || {
                if !inspected {
                    self.reconcile_codex_managed_requirements(resources, content.requirements)?;
                }
                Ok(((), requirements_digest))
            })?;
        }
        Ok(records)
    }
}

pub fn inspect_codex_for_launch(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    resources: &DockerResourceSet,
) -> Result<CodexRuntimeIdentity, HostControlError> {
    let intent_digest = Digest::of_json(&json!({
        "kind": "inspect-image-codex", "resources": resources,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let response = accept_foundation_response(observe_launch_state(
        provider,
        intent_digest,
        DockerFoundationRequest::InspectCodex(resources.clone()),
    )?)?;
    match response.payload {
        DockerFoundationResponse::CodexRuntime(runtime) => Ok(runtime),
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

/// Reconcile one service and register its workspace before client enrollment.
/// A healthy service never needs the owner's permission to start a successor.
#[allow(clippy::too_many_arguments)]
pub fn realize_launch_services<E: From<HostControlError>>(
    provider: &mut DockerFoundationProvider,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    runtime_digest: &Digest,
    recorded_generation: Option<u64>,
    project_label: &str,
    before_start: impl FnOnce() -> Result<(), E>,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<AppServerProcess, E> {
    let (inspected, known_generation) = reconcile_app_server_for_launch(
        provider,
        journal,
        resources,
        runtime_digest,
        recorded_generation,
        clock,
    )?;
    let process = reuse_or_start_app_server(
        provider,
        inspected,
        known_generation,
        |_| before_start(),
        |provider, generation| {
            Ok(start_app_server_for_launch(
                provider,
                journal,
                resources,
                runtime_digest,
                generation,
                operation_identity,
                clock,
            )?)
        },
    )?;
    let intent = Digest::of_json(&json!({
        "environment": resources.environment_id,
        "container": resources.container_ownership.resource_id,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let operation = operation_identity("register-project", journal.records().len())?;
    let request = ProviderRequest {
        idempotency_key: Id::new(format!("{operation}-key"))?,
        operation_id: operation,
        intent_digest: intent.clone(),
        payload: (),
    };
    if !completed_launch_effect(journal, &request, &intent, clock)? {
        invoke_recorded_effect(journal, request, clock, || {
            crate::ensure_app_server_project::<HostControlError>(
                &resources.environment_id,
                project_label,
                |method, params| {
                    crate::app_server_requests(provider, resources, &process, &[(method, params)])
                        .map_err(|_| HostControlError::backend_failure(true))?
                        .pop()
                        .ok_or_else(HostControlError::provider_contract_mismatch)
                },
            )
            .map_err(|_| ProviderFailure {
                retryable: true,
                may_have_mutated: true,
            })?;
            Ok(((), intent))
        })?;
    }
    Ok(process)
}

/// Reuse a live exact process. Only an absent process needs the caller's
/// lifecycle fence before starting its successor; attachment has no such gate.
pub fn reuse_or_start_app_server<T, E: From<HostControlError>>(
    context: &mut T,
    inspected: AppServerProcess,
    known_generation: Option<u64>,
    before_start: impl FnOnce(&mut T) -> Result<(), E>,
    start: impl FnOnce(&mut T, u64) -> Result<AppServerProcess, E>,
) -> Result<AppServerProcess, E> {
    if inspected.running {
        return Ok(inspected);
    }
    if inspected.pid.is_some() {
        return Err(HostControlError::partial_state().into());
    }
    let generation = match known_generation {
        Some(generation) => generation.checked_add(1).ok_or_else(|| {
            HostControlError::invalid("app-server process generation is exhausted")
        })?,
        None => 1,
    };
    before_start(context)?;
    start(context, generation)
}

/// Inspect and settle prior starts in this environment's journal before another
/// effect. Both execution owners use this recovery; the journal implementation
/// determines where each durable acknowledgement is committed.
pub fn reconcile_app_server_for_launch(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    runtime_digest: &Digest,
    recorded_generation: Option<u64>,
    clock: &mut impl FnMut() -> String,
) -> Result<(AppServerProcess, Option<u64>), HostControlError> {
    if recorded_generation == Some(0) {
        return Err(HostControlError::provider_contract_mismatch());
    }
    // Attempted starts identify processes independently of installed Codex
    // packages. Updating Codex must not hide an interrupted start's endpoint.
    let generations = journal
        .records()
        .iter()
        .filter_map(|record| match &record.event {
            JournalEvent::Intent { operation_id, .. } => {
                app_server_generation_from_operation_id(operation_id)
            }
            _ => None,
        })
        .chain(recorded_generation)
        .collect();
    let (process, known) =
        inspect_launch_app_server_candidates(provider, resources, runtime_digest, generations)?;
    settle_app_server_start(&process, journal, clock)?;
    Ok((process, known))
}

fn settle_app_server_start(
    process: &AppServerProcess,
    journal: &mut impl OperationJournal,
    clock: &mut impl FnMut() -> String,
) -> Result<(), HostControlError> {
    use spacesuit_core::host_control::{ProviderDisposition, TerminalDisposition};
    let mut starts = BTreeMap::new();
    for record in journal.records() {
        if let JournalEvent::Intent {
            operation_id,
            idempotency_key,
            intent_digest,
        } = &record.event
            && let Some(generation) = app_server_generation_from_operation_id(operation_id)
        {
            if idempotency_key.as_str() != format!("{operation_id}-key") {
                return Err(HostControlError::provider_contract_mismatch());
            }
            starts.insert(
                operation_id.clone(),
                (
                    generation,
                    ProviderRequest {
                        operation_id: operation_id.clone(),
                        idempotency_key: idempotency_key.clone(),
                        intent_digest: intent_digest.clone(),
                        payload: (),
                    },
                ),
            );
        }
    }
    for (operation, (generation, request)) in starts {
        let last = journal
            .records()
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                JournalEvent::Intent { operation_id, .. }
                | JournalEvent::ProviderObserved { operation_id, .. }
                | JournalEvent::Terminal { operation_id, .. }
                    if operation_id == &operation =>
                {
                    Some(record.event.clone())
                }
                _ => None,
            });
        if matches!(last, Some(JournalEvent::Terminal { .. })) {
            continue;
        }
        let saved_success = matches!(
            last,
            Some(JournalEvent::ProviderObserved {
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(_),
                ..
            })
        );
        if !saved_success && process.running && process.process_generation == generation {
            let receipt = Digest::of_json(&serde_json::json!(process))
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            invoke_recorded_effect(journal, request, clock, || Ok(((), receipt)))?;
            continue;
        }
        if !saved_success && !process.running && process.pid.is_some() {
            // The original process exists but is not ready yet. Do not label it
            // absent or start a second process against the same workspace.
            return Err(HostControlError::partial_state());
        }
        if matches!(last, Some(JournalEvent::Intent { .. })) {
            journal.append(
                &clock(),
                JournalEvent::ProviderObserved {
                    operation_id: operation.clone(),
                    disposition: ProviderDisposition::Failed,
                    receipt_digest: None,
                },
            )?;
        }
        journal.append(
            &clock(),
            JournalEvent::Terminal {
                operation_id: operation,
                disposition: if saved_success {
                    TerminalDisposition::Succeeded
                } else {
                    TerminalDisposition::Failed
                },
            },
        )?;
    }
    Ok(())
}

fn inspect_launch_app_server_candidates(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    resources: &DockerResourceSet,
    runtime_digest: &Digest,
    mut generations: BTreeSet<u64>,
) -> Result<(AppServerProcess, Option<u64>), HostControlError> {
    let instance_id = Id::new(format!("app-server-{}", resources.environment_id))?;
    let known_generation = generations.last().copied();
    if generations.is_empty() {
        generations.insert(1);
    }
    let inspected = inspect_app_server_generations(&generations, |generation| {
        let inspection = AppServerRequest::new(
            resources.clone(),
            instance_id.clone(),
            generation,
            runtime_digest.clone(),
        )?;
        let intent = Digest::of_json(&serde_json::json!({
            "kind": "inspect-app-server", "environment": resources.environment_id,
            "instance": inspection.instance_id, "generation": inspection.process_generation,
            "runtime": inspection.runtime_digest,
        }))
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        observe_launch_state(
            provider,
            intent,
            DockerFoundationRequest::InspectAppServer(inspection),
        )
    })?;
    Ok((inspected, known_generation))
}

/// Read-only inspection must remain possible while a mutation is unsettled.
/// It neither obtains mutation authority nor changes the operation journal.
fn observe_launch_state(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    if !matches!(
        payload,
        DockerFoundationRequest::InspectCodex(_) | DockerFoundationRequest::InspectAppServer(_)
    ) {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let operation_id = Id::new(format!("inspect-{}", &intent_digest.as_str()[7..31]))?;
    let idempotency_key = Id::new(format!("{operation_id}-key"))?;
    let response = provider
        .invoke(ProviderRequest {
            operation_id: operation_id.clone(),
            idempotency_key: idempotency_key.clone(),
            intent_digest,
            payload,
        })
        .map_err(lifecycle_provider_failure)?;
    if response.operation_id != operation_id
        || response.idempotency_key != idempotency_key
        || (response.status == ProviderStatus::Succeeded && response.receipt_digest.is_none())
        || (matches!(
            response.status,
            ProviderStatus::Failed | ProviderStatus::Unsupported
        ) && response.receipt_digest.is_some())
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(response)
}

pub fn start_app_server_for_launch(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    runtime_digest: &Digest,
    generation: u64,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<AppServerProcess, HostControlError> {
    let request = AppServerRequest::new(
        resources.clone(),
        Id::new(format!("app-server-{}", resources.environment_id))?,
        generation,
        runtime_digest.clone(),
    )?;
    let intent_digest = app_server_start_intent(
        &resources.environment_id,
        &request.instance_id,
        generation,
        runtime_digest,
    )?;
    let operation_id = operation_identity(
        &format!("start-app-server-generation-{generation}"),
        journal.records().len(),
    )?;
    let response = accept_foundation_response(invoke_recorded_operation(
        provider,
        journal,
        ProviderRequest {
            idempotency_key: Id::new(format!("{operation_id}-key"))?,
            operation_id,
            intent_digest,
            payload: DockerFoundationRequest::StartAppServer(request),
        },
        clock,
    )?)?;
    match response.payload {
        DockerFoundationResponse::AppServer(process) => Ok(process),
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

/// Realize and start prepared default-allow compute through the shared provider.
/// Input capture/builds, lifecycle ownership and client setup belong to the caller.
pub fn ensure_started_workspace(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    request: EnsureWorkspaceRequest,
    intent_digest: Digest,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<DockerResourceSet, HostControlError> {
    if request.network_access != DockerNetworkAccess::Unrestricted {
        return Err(HostControlError::backend_unsupported());
    }
    let owner = request.owner_id.clone();
    let environment = request.environment_id.clone();
    let instance = request.environment_instance_id.clone();
    let mut invoke = |kind: &str, intent_digest, payload| {
        let operation_id = operation_identity(kind, journal.records().len())?;
        accept_foundation_response(invoke_recorded_operation(
            provider,
            journal,
            ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest,
                payload,
            },
            clock,
        )?)
    };
    let response = invoke(
        "ensure-workspace",
        intent_digest,
        DockerFoundationRequest::EnsureWorkspace(request),
    )?;
    let DockerFoundationResponse::Workspace(resources) = response.payload else {
        return Err(HostControlError::provider_contract_mismatch());
    };
    if resources.owner_id != owner
        || resources.environment_id != environment
        || resources.environment_instance_id != instance
        || resources.network_access != DockerNetworkAccess::Unrestricted
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let started =
        start_observed_workspace(provider, journal, *resources, operation_identity, clock)?;
    if started.owner_id != owner
        || started.environment_id != environment
        || started.environment_instance_id != instance
        || !started.running
        || started.network_access != DockerNetworkAccess::Unrestricted
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(started)
}

/// Resume only the exact retained compute. Inspection may discover it stopped,
/// but an absent or replaced container never authorizes recreation here.
pub(crate) fn resume_launch_workspace(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    resources: &DockerResourceSet,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<DockerResourceSet, HostControlError> {
    let operation_id = operation_identity("inspect-retained-workspace", journal.records().len())?;
    let idempotency_key = Id::new(format!("{operation_id}-key"))?;
    let response = provider
        .invoke(ProviderRequest {
            operation_id: operation_id.clone(),
            idempotency_key: idempotency_key.clone(),
            intent_digest: Digest::of_json(&json!(resources))
                .map_err(|_| HostControlError::provider_contract_mismatch())?,
            payload: DockerFoundationRequest::Inspect(resources.clone()),
        })
        .map_err(|_| HostControlError::partial_state())?;
    if response.operation_id != operation_id || response.idempotency_key != idempotency_key {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let DockerFoundationResponse::Workspace(observed) =
        accept_foundation_response(response)?.payload
    else {
        return Err(HostControlError::provider_contract_mismatch());
    };
    let mut expected = resources.clone();
    expected.running = observed.running;
    if let (Some(expected), Some(observed)) =
        (&mut expected.private_engine, &observed.private_engine)
    {
        expected.running = observed.running;
    }
    if expected != *observed {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let start = operation_identity("start-workspace", journal.records().len())?;
    if launch_effect_needs_inspection(journal, &start) {
        settle_workspace_start(&start, &observed, journal, clock)?;
    }
    start_observed_workspace(provider, journal, *observed, operation_identity, clock)
}

pub(crate) fn start_observed_workspace(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    resources: DockerResourceSet,
    operation_identity: &mut impl FnMut(&str, usize) -> Result<Id, HostControlError>,
    clock: &mut impl FnMut() -> String,
) -> Result<DockerResourceSet, HostControlError> {
    if resources.running
        && resources
            .private_engine
            .as_ref()
            .is_none_or(|engine| engine.running)
    {
        return Ok(resources);
    }
    let operation_id = operation_identity("start-workspace", journal.records().len())?;
    let intent_digest =
        Digest::of_json(&json!({ "kind": "start-workspace", "resources": resources }))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
    let response = accept_foundation_response(invoke_recorded_operation(
        provider,
        journal,
        ProviderRequest {
            idempotency_key: Id::new(format!("{operation_id}-key"))?,
            operation_id,
            intent_digest,
            payload: DockerFoundationRequest::Start(resources),
        },
        clock,
    )?)?;
    match response.payload {
        DockerFoundationResponse::Workspace(started)
            if started.running
                && started
                    .private_engine
                    .as_ref()
                    .is_none_or(|engine| engine.running) =>
        {
            Ok(*started)
        }
        _ => Err(HostControlError::provider_contract_mismatch()),
    }
}

pub fn accept_foundation_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError> {
    if let DockerFoundationResponse::Rejected(rejection) = &response.payload {
        return Err(HostControlError::backend_rejected(
            rejection.message.clone(),
        ));
    }
    match response.status {
        ProviderStatus::Succeeded => Ok(response),
        ProviderStatus::Unsupported => Err(HostControlError::backend_unsupported()),
        ProviderStatus::Failed => Err(HostControlError::backend_failure(false)),
        ProviderStatus::Partial => Err(HostControlError::partial_state()),
    }
}

pub fn app_server_start_intent(
    environment_id: &Id,
    instance_id: &Id,
    generation: u64,
    runtime_digest: &Digest,
) -> Result<Digest, HostControlError> {
    Digest::of_json(&json!({
        "kind": "start-app-server",
        "environment": environment_id,
        "instance": instance_id,
        "generation": generation,
        "runtime": runtime_digest,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())
}

pub fn inspect_app_server_generations(
    generations: &BTreeSet<u64>,
    mut inspect: impl FnMut(u64) -> Result<ProviderResponse<DockerFoundationResponse>, HostControlError>,
) -> Result<AppServerProcess, HostControlError> {
    let mut remaining = generations.iter().rev().peekable();
    while let Some(generation) = remaining.next() {
        let response = inspect(*generation)?;
        if remaining.peek().is_some()
            && response.status == ProviderStatus::Failed
            && response.receipt_digest.is_none()
            && matches!(&response.payload, DockerFoundationResponse::Rejected(rejection)
                if rejection.code == FoundationRejectionCode::DkrProcessConflict)
        {
            // An uncertain later start can coexist with an earlier pending
            // intent. Inspect each exact candidate instead of assuming the
            // highest journaled generation is the running process.
            continue;
        }
        return match accept_foundation_response(response)?.payload {
            DockerFoundationResponse::AppServer(process) => Ok(process),
            _ => Err(HostControlError::provider_contract_mismatch()),
        };
    }
    Err(HostControlError::provider_contract_mismatch())
}

pub fn app_server_generation_from_operation_id(operation_id: &Id) -> Option<u64> {
    const GENERATION_PREFIX: &str = "start-app-server-generation-";

    operation_id
        .as_str()
        .rsplit_once(GENERATION_PREFIX)
        .filter(|(prefix, _)| prefix.is_empty() || prefix.ends_with('-'))
        .and_then(|(_, remainder)| remainder.split('-').next())
        .and_then(|generation| generation.parse::<u64>().ok())
        .filter(|generation| *generation > 0)
}

/// Build the caller-owned state from one already inspected Docker realization.
pub fn docker_environment_state(
    discovery: &crate::DockerDiscovery,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    resource_evidence: ContractRecordReference,
    codex: Option<CodexCompatibility>,
    updated_at: String,
) -> Result<EnvironmentStateRecord, HostControlError> {
    let discovery_evidence = ContractRecordReference::new(
        "IFC-BACKEND-DOCKER-PROVIDER-001",
        "1.0.0",
        "docker-discovery",
        discovery.target.target_id().as_str(),
        Digest::of_json(
            &serde_json::to_value(discovery)
                .expect("a typed Docker discovery result always serializes"),
        )
        .map_err(|_| HostControlError::provider_contract_mismatch())?,
    )?;
    let runtime_name = match discovery.runtime.product {
        DockerProduct::DockerDesktop => "docker-desktop",
        DockerProduct::OrbStack => "orbstack",
    };
    let architecture = match discovery.runtime.host_architecture {
        DockerHostArchitecture::Arm64 => TargetArchitecture::Arm64,
        DockerHostArchitecture::Amd64 => TargetArchitecture::Amd64,
    };
    let observations = resource_observations(resources)?;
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
        codex,
        None,
        observations,
        updated_at,
    )
}

pub fn codex_state_was_reused(previous: &DockerResourceSet, current: &DockerResourceSet) -> bool {
    match (
        &previous.codex_session_volume_ownership,
        &current.codex_session_volume_ownership,
    ) {
        (Some(previous), Some(current)) => previous == current,
        (None, None) => compute_instance_was_reused(previous, current),
        _ => false,
    }
}

pub fn compute_instance_was_reused(
    previous: &DockerResourceSet,
    current: &DockerResourceSet,
) -> bool {
    previous.compute_instance_id.is_some()
        && previous.compute_instance_id == current.compute_instance_id
}

/// A frozen, ownership-checked removal. Contains no ambient paths or store access.
pub struct DockerCleanupOperation {
    state: EnvironmentStateRecord,
    preview: DestructivePreview,
    request: RemoveWorkspaceRequest,
}

impl DockerCleanupOperation {
    pub fn prepare(
        state: &EnvironmentStateRecord,
        resources: &DockerResourceSet,
        preview: &DestructivePreview,
        authorization: &Id,
    ) -> Result<Self, HostControlError> {
        let current = preview.validate_environment(state, authorization)?;
        if resources.running
            || resources.owner_id != state.project_id
            || resources.environment_id != state.environment_id
            || state
                .backend
                .as_ref()
                .is_some_and(|backend| backend.target_fingerprint != resources.target_fingerprint)
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        // The immutable ownership ledger can include a component removed earlier.
        // Compare only resources that the current state still records.
        let current_ids = state
            .resources
            .iter()
            .map(|resource| &resource.recorded_ownership.resource_id)
            .collect::<BTreeSet<_>>();
        let recorded_observations = resource_observations(resources)?
            .into_iter()
            .filter(|resource| current_ids.contains(&resource.recorded_ownership.resource_id))
            .collect::<Vec<_>>();
        let recorded = DestructivePreview::new(
            current.operation,
            current.scope.clone(),
            current.plan_fingerprint.clone(),
            current.selected_scopes.clone(),
            &recorded_observations,
        )?;
        if recorded.preview_digest != current.preview_digest
            || recorded.candidates.iter().any(|candidate| {
                current
                    .selected_scopes
                    .contains(&candidate.durability.scope)
                    && !candidate.is_selected()
            })
        {
            return Err(HostControlError::destructive_refused());
        }
        let request = RemoveWorkspaceRequest::new(
            resources.clone(),
            authorization.clone(),
            docker_cleanup_scopes(&current)?,
        )?;
        Ok(Self {
            state: state.clone(),
            preview: current,
            request,
        })
    }

    /// Execute the existing provider effect and return state for its owner to commit.
    pub fn execute(
        self,
        provider: &mut impl Provider<
            Request = DockerFoundationRequest,
            Response = DockerFoundationResponse,
        >,
        journal: &mut impl OperationJournal,
        operation_id: Id,
        clock: &mut impl FnMut() -> String,
    ) -> Result<(EnvironmentStateRecord, DockerCleanupReceipt), HostControlError> {
        let receipt = execute_workspace_removal(
            provider,
            journal,
            ProviderRequest {
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                operation_id,
                intent_digest: self.preview.preview_digest.clone(),
                payload: self.request,
            },
            clock,
        )?;
        let next = self.preview.complete_environment_cleanup(
            &self.state,
            &receipt.removed_resources,
            clock(),
        )?;
        Ok((next, receipt))
    }
}

/// One removal effect shared by native cleanup and the Controller executor.
/// The caller has already admitted the exact request and owns state commits.
fn execute_workspace_removal(
    provider: &mut impl Provider<Request = DockerFoundationRequest, Response = DockerFoundationResponse>,
    journal: &mut impl OperationJournal,
    request: ProviderRequest<RemoveWorkspaceRequest>,
    clock: &mut impl FnMut() -> String,
) -> Result<DockerCleanupReceipt, HostControlError> {
    request.payload.validate()?;
    let expected = request.payload;
    let response = invoke_recorded_operation(
        provider,
        journal,
        ProviderRequest {
            operation_id: request.operation_id,
            idempotency_key: request.idempotency_key,
            intent_digest: request.intent_digest,
            payload: DockerFoundationRequest::Remove(expected.clone()),
        },
        clock,
    )?;
    let DockerFoundationResponse::Cleanup(receipt) = accept_foundation_response(response)?.payload
    else {
        return Err(HostControlError::provider_contract_mismatch());
    };
    validate_cleanup_receipt(&expected, &receipt)?;
    Ok(receipt)
}

pub(crate) fn validate_cleanup_receipt(
    expected: &RemoveWorkspaceRequest,
    receipt: &DockerCleanupReceipt,
) -> Result<(), HostControlError> {
    if receipt.destructive_authorization_id != expected.destructive_authorization_id
        || receipt.authorized_scopes != expected.authorized_scopes
        || receipt.target_fingerprint != expected.resources.target_fingerprint
        || receipt.owner_id != expected.resources.owner_id
        || receipt.environment_id != expected.resources.environment_id
        || receipt.workspace_id != expected.resources.workspace_id
        || receipt.creation_nonce != expected.resources.creation_nonce
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let expected_ownership = resource_observations(&expected.resources)?
        .into_iter()
        .filter(|resource| {
            let scope = match resource.durability.scope {
                DurabilityScope::Compute => DockerCleanupScope::Compute,
                DurabilityScope::Workspace => DockerCleanupScope::Workspace,
                DurabilityScope::CodexSession => DockerCleanupScope::CodexSession,
                DurabilityScope::Engine => DockerCleanupScope::Engine,
                _ => return false,
            };
            expected.authorized_scopes.contains(&scope)
        })
        .map(|resource| resource.recorded_ownership)
        .collect::<Vec<_>>();
    if receipt.removed_resources.len() != expected_ownership.len()
        || expected_ownership.iter().any(|ownership| {
            receipt
                .removed_resources
                .iter()
                .filter(|actual| *actual == ownership)
                .count()
                != 1
        })
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(())
}

impl DockerFoundationProvider {
    /// Execute an admitted removal from frozen handles and optional selection.
    /// No native state, host files, task state or current configuration is read.
    /// The caller durably acknowledges journal events and commits the result.
    pub fn remove_runtime_environment(
        &mut self,
        recorded: &DockerResourceSet,
        preview: Option<&DestructivePreview>,
        authorization: &Id,
        operation: &Id,
        journal: &mut impl OperationJournal,
        clock: &mut impl FnMut() -> String,
    ) -> Result<DockerCleanupReceipt, HostControlError> {
        if recorded.network_access != DockerNetworkAccess::Unrestricted {
            return Err(HostControlError::backend_unsupported());
        }
        let mut scopes = vec![
            DockerCleanupScope::Compute,
            DockerCleanupScope::Workspace,
            DockerCleanupScope::CodexSession,
        ];
        if recorded.private_engine.is_some() {
            scopes.push(DockerCleanupScope::Engine);
        }
        if let Some(preview) = preview {
            scopes = docker_cleanup_scopes(preview)?.into_iter().collect();
        }
        // Refuse physically coupled selections before stopping any component.
        RemoveWorkspaceRequest::new(recorded.clone(), authorization.clone(), scopes.clone())?;
        // Freeze the ownership ledger, including already absent components.
        // Running is an observation, not a change to removal authority.
        let mut expected = recorded.clone();
        expected.running = false;
        if let Some(engine) = &mut expected.private_engine {
            engine.running = false;
        }
        let intent = Digest::of_json(
            &json!({"resources": expected, "authorization": authorization, "scopes": scopes}),
        )
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let mut resources = self
            .observe_cleanup_resources(recorded)
            .map_err(|failure| {
                if failure.may_have_mutated {
                    HostControlError::partial_state()
                } else {
                    HostControlError::backend_failure(failure.retryable)
                }
            })?;
        let stop_request = ProviderRequest {
            operation_id: Id::new(format!("{operation}-stop"))?,
            idempotency_key: Id::new(format!("{operation}-stop-key"))?,
            intent_digest: intent.clone(),
            payload: (),
        };
        if resources.running
            || resources
                .private_engine
                .as_ref()
                .is_some_and(|engine| engine.running)
        {
            let response = invoke_recorded_operation(
                self,
                journal,
                ProviderRequest {
                    operation_id: stop_request.operation_id.clone(),
                    idempotency_key: stop_request.idempotency_key.clone(),
                    intent_digest: stop_request.intent_digest.clone(),
                    payload: DockerFoundationRequest::Stop(resources),
                },
                clock,
            )?;
            let DockerFoundationResponse::Workspace(stopped) =
                accept_foundation_response(response)?.payload
            else {
                return Err(HostControlError::provider_contract_mismatch());
            };
            resources = *stopped;
        }
        if resources != expected {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if launch_effect_needs_inspection(journal, &stop_request.operation_id) {
            let receipt = Digest::of_json(&json!(resources))
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
            if !completed_launch_effect(journal, &stop_request, &receipt, clock)? {
                // The exact owned compute is already stopped/absent. Settle a
                // lost stop acknowledgement before admitting the removal effect.
                invoke_recorded_effect(journal, stop_request, clock, || Ok(((), receipt)))?;
            }
        }
        execute_workspace_removal(
            self,
            journal,
            ProviderRequest {
                operation_id: Id::new(format!("{operation}-remove"))?,
                idempotency_key: Id::new(format!("{operation}-remove-key"))?,
                intent_digest: intent,
                payload: RemoveWorkspaceRequest::new(resources, authorization.clone(), scopes)?,
            },
            clock,
        )
    }
}

/// Map an already verified resource record; this does not inspect the engine.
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

pub(crate) fn docker_cleanup_scopes(
    preview: &DestructivePreview,
) -> Result<BTreeSet<DockerCleanupScope>, HostControlError> {
    preview
        .selected_candidates()
        .flat_map(|candidate| {
            std::iter::once(candidate.durability.scope)
                .chain(candidate.contained_scopes.iter().copied())
        })
        .map(|scope| match scope {
            DurabilityScope::Compute => Ok(DockerCleanupScope::Compute),
            DurabilityScope::Workspace => Ok(DockerCleanupScope::Workspace),
            DurabilityScope::CodexSession => Ok(DockerCleanupScope::CodexSession),
            DurabilityScope::Engine => Ok(DockerCleanupScope::Engine),
            _ => Err(HostControlError::backend_unsupported()),
        })
        .collect()
}

pub const PRIVATE_ENGINE_STORAGE_DRIVER: &str = "overlayfs";
pub const PRIVATE_ENGINE_SNAPSHOTTER: &str = "io.containerd.snapshotter.v1";
const PRIVATE_ENGINE_IMAGE: &str = "docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b";

pub fn configured_private_engine_plan(
    configuration: &ConfigurationDocument,
) -> Result<Option<DockerPrivateEnginePlan>, DockerPreparationError> {
    match configuration.private_engine_access() {
        "deny" => Ok(None),
        "allow" => {
            let resources = configuration
                .private_engine_resources()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let plan = DockerPrivateEnginePlan::docker_desktop_rootless_dind(
                crate::ContainerImage::new(PRIVATE_ENGINE_IMAGE)?,
                PRIVATE_ENGINE_STORAGE_DRIVER,
                Some(PRIVATE_ENGINE_SNAPSHOTTER.to_owned()),
            )?
            .with_runtime_resources(resources)?;
            Ok(Some(plan))
        }
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub fn configured_runtime_security(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
) -> Result<DockerRuntimeSecurityIntent, DockerPreparationError> {
    if configuration.private_engine_access() == "allow"
        && target.product() != DockerProduct::DockerDesktop
    {
        return Err(HostControlError::backend_unsupported().into());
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
            return Err(HostControlError::backend_unsupported().into());
        }
    };
    let user_namespace = match runtime.user_namespace {
        RuntimeUserNamespaceConfiguration::RuntimeDefault => {
            DockerUserNamespaceIntent::RuntimeDefault
        }
        RuntimeUserNamespaceConfiguration::Host => DockerUserNamespaceIntent::Host,
        RuntimeUserNamespaceConfiguration::Private => {
            return Err(HostControlError::backend_unsupported().into());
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
) -> Result<Vec<DockerGpuIntent>, DockerPreparationError> {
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
) -> Result<EnsureWorkspaceRequest, DockerPreparationError> {
    let host = match configuration.host_engine_access() {
        "deny" => DockerHostEngineRequest::deny(),
        "raw" => {
            DockerHostEngineRequest::raw(DockerHostEngineEndpointIdentity::selected_backend(target))
        }
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    match configuration.private_engine_access() {
        "deny" => {
            if private_engine_plan.is_some() {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            ensure
                .with_engine_authority(
                    target,
                    DockerEngineAuthorityRequest::new(
                        host,
                        DockerPrivateEngineRequest::deny(),
                        target,
                    )?,
                )
                .map_err(Into::into)
        }
        "allow" => {
            let durability = match configuration.private_engine_durability() {
                "durable" => DockerEngineDurability::Durable,
                "replaceable" => DockerEngineDurability::Replaceable,
                "ephemeral" => DockerEngineDurability::Ephemeral,
                _ => return Err(HostControlError::provider_contract_mismatch().into()),
            };
            let plan =
                private_engine_plan.ok_or_else(HostControlError::provider_contract_mismatch)?;
            ensure
                .with_private_engine(target, host, durability, plan)
                .map_err(Into::into)
        }
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn private_engine_mechanism(
    configuration: &ConfigurationDocument,
) -> Result<PrivateEngineMechanism, DockerPreparationError> {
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
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub fn backend_observations(
    configuration: &ConfigurationDocument,
    discovery: &crate::DockerDiscovery,
    observed_at: &str,
    valid_until: &str,
) -> Result<spacesuit_core::configuration::BackendCapabilityInput, DockerPreparationError> {
    let evidence = Digest::of_json(
        &serde_json::to_value(discovery)
            .expect("a typed Docker discovery result always serializes"),
    )?;
    let host_access = match configuration.host_engine_access() {
        "deny" => HostEngineAccess::Deny,
        "raw" => HostEngineAccess::Raw,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let configured_gpus = configured_gpus(configuration)?;
    let gpu_selection = configured_gpu_selection_kind(&configured_gpus);
    let gpu_support = if configured_gpus.is_empty()
        || (discovery.runtime.nvidia_gpu_support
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
        .map_err(Into::into)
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

pub fn ssh_remote_authority_text(remote_url: &str) -> Option<&str> {
    if let Some(authority) = remote_url.strip_prefix("ssh://") {
        let authority = authority.split_once('/')?.0;
        let authority = authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host);
        return Some(
            authority
                .split_once(':')
                .map_or(authority, |(host, _)| host),
        );
    }
    let authority = remote_url.split_once(':')?.0;
    Some(
        authority
            .rsplit_once('@')
            .map_or(authority, |(_, host)| host),
    )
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

pub fn projection_sources_digest(
    configuration: &ConfigurationDocument,
    projections: &PreparedProjectionSet,
) -> Result<Digest, DockerPreparationError> {
    Ok(Digest::of_json(&json!({
        "configuration": configuration.configuration_digest(),
        "files": projections.files.iter().map(DockerProjectionFileRecord::from).collect::<Vec<_>>(),
        "context": projections.context_injection.iter().map(|file| (file.source_identity(), file.integrity_digest())).collect::<Vec<_>>(),
        "mounts": projections.mounts.iter().map(crate::DockerProjectionMountRecord::from).collect::<Vec<_>>(),
        "environment": projections.environment.iter().map(crate::DockerProjectionEnvironmentRecord::from).collect::<Vec<_>>(),
    }))?)
}

pub fn configure_workspace_credentials(
    provider: &mut DockerFoundationProvider,
    workspace: &PreparedWorkspace,
    projections: &mut PreparedProjectionSet,
    git_context_credential_ids: BTreeSet<String>,
) -> Result<(), DockerPreparationError> {
    if let Some(intent) = workspace.remote_intent() {
        match intent.repository().canonical_remote().kind() {
            GitRemoteKind::Https => {
                if let Some(handle) = intent.repository().credential_handle() {
                    let position = projections
                        .forwarded_secrets
                        .iter()
                        .position(|secret| secret.projection_id().as_str() == handle)
                        .ok_or_else(|| {
                            ProjectionError::source(
                                "the selected workspace credential is unavailable",
                            )
                        })?;
                    let (projection_id, _claim, consumer, value) =
                        projections.forwarded_secrets.remove(position).into_parts();
                    provider.configure_workspace_https_credential(
                        projection_id,
                        consumer,
                        value,
                    )?;
                }
            }
            GitRemoteKind::Ssh => {
                let handle = intent.repository().credential_handle().ok_or_else(|| {
                    ProjectionError::contract(
                        "an SSH workspace requires an explicit selected SSH context",
                    )
                })?;
                let (private_key, known_hosts) =
                    selected_workspace_ssh_material(&projections.files, handle)?;
                let host = ssh_remote_authority_text(intent.repository().canonical_remote().url())
                    .ok_or_else(|| {
                        ProjectionError::contract("an SSH workspace remote is invalid")
                    })?;
                provider.configure_workspace_ssh_credential(
                    Id::new(handle)?,
                    host.to_owned(),
                    private_key,
                    known_hosts,
                )?;
            }
        }
    }
    for credential_id in git_context_credential_ids {
        if let Some(position) = projections
            .forwarded_secrets
            .iter()
            .position(|secret| secret.projection_id().as_str() == credential_id)
        {
            let _ = projections.forwarded_secrets.remove(position);
        }
    }
    if !projections.forwarded_secrets.is_empty() {
        return Err(ProjectionError::contract(
            "an opaque forwarded secret has no selected runtime consumer",
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::{
        configuration::Digest,
        host_control::OwnershipProof,
        operations::{DestructiveOperation, OperationScope},
    };

    #[test]
    fn i03_completed_setup_recovery_requires_exact_success_and_repairs_terminal() {
        use spacesuit_core::host_control::{Journal, JournalRecord};

        // TC-INT-HOST-CONTROL-001 I03: a durable provider success is sufficient
        // to finish a lost terminal acknowledgement, without repeating its write.
        struct DenyAppend<'a>(&'a mut Journal);
        impl OperationJournal for DenyAppend<'_> {
            fn records(&self) -> &[JournalRecord] {
                self.0.records()
            }
            fn append(&mut self, _: &str, _: JournalEvent) -> Result<(), HostControlError> {
                Err(HostControlError::backend_failure(true))
            }
        }
        let serial = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("spacesuit-setup-recovery-{serial}"));
        std::fs::create_dir(&root).unwrap();
        let request = ProviderRequest {
            operation_id: Id::new("creation-1-materialize-files").unwrap(),
            idempotency_key: Id::new("creation-1-materialize-files-key").unwrap(),
            intent_digest: Digest::of_text("retained-definition-and-resources"),
            payload: (),
        };
        let receipt = Digest::of_text("materialized-records");
        let mut clock = || "2026-09-27T00:00:00Z".to_owned();
        for disposition in [
            None,
            Some(ProviderDisposition::Failed),
            Some(ProviderDisposition::Unsupported),
            Some(ProviderDisposition::Partial),
            Some(ProviderDisposition::ContractMismatch),
            Some(ProviderDisposition::Succeeded),
        ] {
            let path = root.join(format!("{disposition:?}.jsonl"));
            let mut journal = Journal::open(&path).unwrap();
            assert!(
                !completed_launch_effect(&mut journal, &request, &receipt, &mut clock).unwrap()
            );
            assert!(!launch_effect_needs_inspection(
                &journal,
                &request.operation_id
            ));
            journal
                .append(
                    clock(),
                    JournalEvent::Intent {
                        operation_id: request.operation_id.clone(),
                        idempotency_key: request.idempotency_key.clone(),
                        intent_digest: request.intent_digest.clone(),
                    },
                )
                .unwrap();
            if let Some(disposition) = disposition {
                journal
                    .append(
                        clock(),
                        JournalEvent::ProviderObserved {
                            operation_id: request.operation_id.clone(),
                            disposition,
                            receipt_digest: (disposition == ProviderDisposition::Succeeded)
                                .then(|| receipt.clone()),
                        },
                    )
                    .unwrap();
            }
            drop(journal);
            let mut journal = Journal::open(&path).unwrap();
            let before = journal.records().to_vec();
            let succeeded = disposition == Some(ProviderDisposition::Succeeded);
            assert_eq!(
                launch_effect_needs_inspection(&journal, &request.operation_id),
                !matches!(
                    disposition,
                    Some(ProviderDisposition::Failed | ProviderDisposition::Unsupported)
                )
            );
            if succeeded {
                assert_eq!(
                    completed_launch_effect(
                        &mut DenyAppend(&mut journal),
                        &request,
                        &receipt,
                        &mut clock
                    )
                    .unwrap_err()
                    .code,
                    HostControlError::partial_state().code
                );
                assert_eq!(journal.records(), before);
                // Neither changed identity/content nor a mismatching success
                // receipt may turn an earlier write into a skipped operation.
                for changed in ["key", "intent", "receipt"] {
                    let mut candidate = ProviderRequest {
                        operation_id: request.operation_id.clone(),
                        idempotency_key: request.idempotency_key.clone(),
                        intent_digest: request.intent_digest.clone(),
                        payload: (),
                    };
                    let mut expected = receipt.clone();
                    match changed {
                        "key" => candidate.idempotency_key = Id::new("different-key").unwrap(),
                        "intent" => candidate.intent_digest = Digest::of_text("different-intent"),
                        _ => expected = Digest::of_text("different-receipt"),
                    }
                    assert!(
                        completed_launch_effect(&mut journal, &candidate, &expected, &mut clock)
                            .is_err()
                    );
                    assert_eq!(journal.records(), before);
                }
            }
            assert_eq!(
                completed_launch_effect(&mut journal, &request, &receipt, &mut clock).unwrap(),
                succeeded
            );
            assert_eq!(
                journal.records().len(),
                before.len() + usize::from(succeeded)
            );
            drop(journal);
            let mut journal = Journal::open(&path).unwrap();
            let before = journal.records().to_vec();
            assert_eq!(
                completed_launch_effect(&mut journal, &request, &receipt, &mut clock).unwrap(),
                succeeded
            );
            assert_eq!(journal.records(), before);
            drop(journal);
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    fn cleanup_observation(kind: &str, scope: DurabilityScope) -> ResourceObservation {
        let ownership = OwnershipProof {
            owner_id: Id::new("project-1").unwrap(),
            resource_id: Id::new(format!("{kind}-1")).unwrap(),
            provider_id: Id::new("docker-1").unwrap(),
            creation_nonce: Id::new("nonce-1").unwrap(),
            receipt_digest: Digest::of_text(kind),
        };
        ResourceObservation {
            contained_scopes: Vec::new(),
            resource_kind: Id::new(kind).unwrap(),
            recorded_ownership: ownership.clone(),
            observed_ownership: Some(ownership),
            durability: DurabilityDecision::new(
                scope,
                if scope == DurabilityScope::Credentials {
                    DurabilityDisposition::Refreshable
                } else {
                    DurabilityDisposition::Replaceable
                },
                true,
            )
            .unwrap(),
            activity: ResourceActivity::Inactive,
            retained_dependency: false,
            estimated_bytes: None,
        }
    }

    #[test]
    fn docker_cleanup_ignores_selected_scopes_without_provider_resources() {
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            [
                DurabilityScope::Compute,
                DurabilityScope::Credentials,
                DurabilityScope::ControllerJournal,
            ]
            .to_vec(),
            &[cleanup_observation("compute", DurabilityScope::Compute)],
        )
        .unwrap();

        assert_eq!(
            docker_cleanup_scopes(&preview).unwrap(),
            [DockerCleanupScope::Compute].into_iter().collect()
        );
    }

    #[test]
    fn docker_cleanup_carries_authorized_container_data_scopes_to_the_provider() {
        let mut container = cleanup_observation("compute", DurabilityScope::Compute);
        container.contained_scopes =
            vec![DurabilityScope::Workspace, DurabilityScope::CodexSession];
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            vec![
                DurabilityScope::Compute,
                DurabilityScope::Workspace,
                DurabilityScope::CodexSession,
            ],
            &[container],
        )
        .unwrap();
        assert_eq!(
            docker_cleanup_scopes(&preview).unwrap(),
            [
                DockerCleanupScope::Compute,
                DockerCleanupScope::Workspace,
                DockerCleanupScope::CodexSession
            ]
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn docker_cleanup_rejects_an_actual_non_docker_candidate_before_mutation() {
        let preview = DestructivePreview::new(
            DestructiveOperation::Remove,
            OperationScope::Global,
            None,
            [DurabilityScope::Compute, DurabilityScope::Credentials].to_vec(),
            &[
                cleanup_observation("compute", DurabilityScope::Compute),
                cleanup_observation("credential", DurabilityScope::Credentials),
            ],
        )
        .unwrap();

        assert!(docker_cleanup_scopes(&preview).is_err());
    }
}
