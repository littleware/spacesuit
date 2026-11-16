pub(crate) mod kubernetes;

use spacesuit_provider_docker::DockerProviderResponse as ProviderResponse;
use spacesuit_runtime::ControllerAdministration;
use spacesuit_runtime::native_inputs::{
    NativeConfiguredSecretManager, prepare_configured_git_contexts,
};
use spacesuit_runtime::preparation::{PreparedRuntimeProjections, prepare_runtime_projections};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use spacesuit_core::{
    backend::{
        LaunchProgressObserver, LaunchStage, Provider, ProviderFailure, ProviderStatus,
        RuntimeDiscovery, RuntimeResources, RuntimeTarget,
    },
    configuration::{
        CapabilityPath, CapabilityRealization, CompilationInputs, ConfigurationDocument, Digest,
        ObservationConsistency, ObservationSupport, OperationalSelector, PolicyReport,
        RealizedState, ResolvedPlan, VerifiedState, compile_resolved_plan,
    },
    environment::{EnvironmentInstanceId, derive_environment_id, prepare_environment_instance},
    host_control::{
        AdmissionSupervisor, EnforcementState, HostControlError, Id, Journal, JournalEvent,
        ProviderDisposition, TerminalDisposition, WorkloadGate,
    },
    network_control::{
        GovernedOrigin, HostPolicyServices, NetworkCompilationInputs, NetworkId, NetworkProvider,
        OriginClass, PrivateControlIngress, RemoteAppServerTransport,
        Timestamp as NetworkTimestamp, compile_network_control, resolve_active_codex_egress,
    },
    operations::{
        CodexCompatibility, CompatibilityVerdict, ContractRecordReference, DestructiveOperation,
        DestructivePreview, EnvironmentSetGuard, EnvironmentStateRecord, LifecycleState,
        NamedRuntime, OperationScope, OperationsStore, current_timestamp,
    },
    policy::evaluate_policy,
    projections::{
        AuthenticationCapture, AuthenticationDelivery, AuthenticationMaterialization,
        AuthenticationSnapshot, PreparedGitContext, PreparedProjectionSet, ProjectionError,
        SourceVersion, capture_authentication, projection_target_claims,
    },
    runtime_control::{
        DeleteClaim, RuntimeControllerEnvironmentCapability, RuntimeControllerOutcome,
        RuntimeControllerReceipt,
    },
    workspace::prepare_workspace,
};
use spacesuit_provider_docker::lifecycle::{
    accept_foundation_response, backend_observations, configure_workspace_request,
    configured_private_engine_plan, configured_runtime_security, creation_nonce,
    docker_cleanup_scopes, invoke_foundation_response, require_success, resource_observations,
};
pub(crate) use spacesuit_provider_docker::lifecycle::{invoke_foundation, workspace_response};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CodexRuntimeIdentity, ContainerImage,
    DevContainerAttachIdentity, DockerCleanupReceipt, DockerCleanupScope, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerNetworkAdmissionRecord, DockerProduct,
    DockerResourceSet, DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget,
    EnsureNetworkedWorkspaceRequest, EnsureWorkspaceRequest, FoundationRejectionCode,
    NetworkAdmissionEvidence, ProjectionFileRecord, RemoveWorkspaceRequest, RuntimeSshReady,
    local_interface_inventory_digest, prepare_project_image,
};

use super::CommandError;
pub(crate) use spacesuit_runtime::codex_update::CodexUpdateResult;

pub(crate) struct ActiveDockerEnvironment {
    pub provider: DockerFoundationProvider,
    pub resources: DockerResourceSet,
    journal: Journal,
    store: OperationsStore,
    state: EnvironmentStateRecord,
    codex_update_result: Option<CodexUpdateResult>,
    authentication: Option<AuthenticationSnapshot>,
    _network_services: Option<HostPolicyServices>,
    _network_admission: Option<AdmissionSupervisor>,
    operation_record: DockerOperationRecord,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case", deny_unknown_fields)]
enum DockerRadioCredentialRegistration {
    Unregistered,
    Registered {
        credential_ref: Id,
        observed_environment_generation: u64,
    },
    ReplacementPending {
        previous: Id,
        next: Id,
        observed_environment_generation: u64,
    },
}

impl DockerRadioCredentialRegistration {
    fn launch_credential_ref(&self, environment_generation: u64) -> Option<&Id> {
        match self {
            Self::Registered {
                credential_ref,
                observed_environment_generation,
            } if *observed_environment_generation == environment_generation => Some(credential_ref),
            Self::ReplacementPending {
                next,
                observed_environment_generation,
                ..
            } if *observed_environment_generation <= environment_generation => Some(next),
            _ => None,
        }
    }
}

fn next_radio_credential_registration(
    recorded: &DockerRadioCredentialRegistration,
    credential_ref: Id,
    environment_generation: u64,
) -> Result<DockerRadioCredentialRegistration, HostControlError> {
    if environment_generation == 0 {
        return Err(HostControlError::provider_contract_mismatch());
    }
    match recorded {
        DockerRadioCredentialRegistration::Unregistered => {
            Ok(DockerRadioCredentialRegistration::Registered {
                credential_ref,
                observed_environment_generation: environment_generation,
            })
        }
        DockerRadioCredentialRegistration::Registered {
            credential_ref: current,
            ..
        } if current == &credential_ref => Ok(DockerRadioCredentialRegistration::Registered {
            credential_ref,
            observed_environment_generation: environment_generation,
        }),
        DockerRadioCredentialRegistration::Registered {
            credential_ref: previous,
            observed_environment_generation,
        } if *observed_environment_generation < environment_generation => {
            Ok(DockerRadioCredentialRegistration::ReplacementPending {
                previous: previous.clone(),
                next: credential_ref,
                observed_environment_generation: environment_generation,
            })
        }
        DockerRadioCredentialRegistration::ReplacementPending {
            previous,
            next,
            observed_environment_generation,
        } if next == &credential_ref
            && *observed_environment_generation <= environment_generation =>
        {
            Ok(DockerRadioCredentialRegistration::ReplacementPending {
                previous: previous.clone(),
                next: credential_ref,
                observed_environment_generation: environment_generation,
            })
        }
        DockerRadioCredentialRegistration::Registered { .. } => {
            Err(HostControlError::provider_contract_mismatch())
        }
        DockerRadioCredentialRegistration::ReplacementPending { .. } => {
            Err(HostControlError::provider_contract_mismatch())
        }
    }
}

fn completed_radio_credential_replacement(
    recorded: &DockerRadioCredentialRegistration,
    retired: &Id,
    current: &Id,
) -> Result<DockerRadioCredentialRegistration, HostControlError> {
    match recorded {
        DockerRadioCredentialRegistration::ReplacementPending {
            previous,
            next,
            observed_environment_generation,
        } if previous == retired && next == current => {
            Ok(DockerRadioCredentialRegistration::Registered {
                credential_ref: current.clone(),
                observed_environment_generation: *observed_environment_generation,
            })
        }
        DockerRadioCredentialRegistration::Unregistered
        | DockerRadioCredentialRegistration::Registered { .. }
        | DockerRadioCredentialRegistration::ReplacementPending { .. } => {
            Err(HostControlError::provider_contract_mismatch())
        }
    }
}

fn repaired_radio_credential_registration(
    recorded: &DockerRadioCredentialRegistration,
    expected: &Id,
    replacement: Id,
    environment_generation: u64,
) -> Result<DockerRadioCredentialRegistration, HostControlError> {
    let expected_radio = spacesuit_radio::RadioId::new(expected.as_str().to_owned())
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    if spacesuit_radio::environment_credential_replacement_ref(&expected_radio)
        .map_err(|_| HostControlError::provider_contract_mismatch())?
        .as_str()
        != replacement.as_str()
        || environment_generation == 0
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let previous = match recorded {
        DockerRadioCredentialRegistration::Registered {
            credential_ref,
            observed_environment_generation,
        } if credential_ref == expected
            && *observed_environment_generation == environment_generation =>
        {
            expected.clone()
        }
        DockerRadioCredentialRegistration::ReplacementPending {
            previous,
            next,
            observed_environment_generation,
        } if next == expected && *observed_environment_generation == environment_generation => {
            previous.clone()
        }
        _ => return Err(HostControlError::provider_contract_mismatch()),
    };
    Ok(DockerRadioCredentialRegistration::ReplacementPending {
        previous,
        next: replacement,
        observed_environment_generation: environment_generation,
    })
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DockerOperationRecord {
    contract_version: String,
    environment_instance_id: EnvironmentInstanceId,
    environment_generation: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    app_server_process_generation: Option<u64>,
    configuration_digest: Digest,
    plan_fingerprint: Digest,
    plan: ResolvedPlan,
    target: DockerTarget,
    resources: DockerResourceSet,
    radio_credential: DockerRadioCredentialRegistration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fresh_claim: Option<spacesuit_core::runtime_control::FreshClaim>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fresh_registration: Option<super::fresh::FreshRegistration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    codex_runtime: Option<CodexRuntimeIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    authentication_source_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    projection_sources_digest: Option<Digest>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    projection_files: Vec<ProjectionFileRecord>,
    #[serde(default)]
    remote_pairing_offered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    desktop_declaration: Option<DesktopDeclaration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    network_recovery: Option<DockerNetworkAdmissionRecord>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DesktopDeclaration {
    pub(crate) directory: PathBuf,
    pub(crate) ownership: DesktopDeclarationOwnership,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DesktopDeclarationOwnership {
    Connection,
    Workspace,
    Reused,
}

impl DockerOperationRecord {
    fn new(
        environment_instance_id: EnvironmentInstanceId,
        environment_generation: u64,
        configuration_digest: Digest,
        plan: ResolvedPlan,
        target: DockerTarget,
        resources: DockerResourceSet,
        authentication_source_version: Option<String>,
    ) -> Result<Self, HostControlError> {
        let record = Self {
            contract_version: "1.0.0".to_owned(),
            environment_instance_id,
            environment_generation,
            app_server_process_generation: None,
            configuration_digest,
            plan_fingerprint: plan.fingerprint().clone(),
            plan,
            target,
            resources,
            radio_credential: DockerRadioCredentialRegistration::Unregistered,
            fresh_claim: None,
            fresh_registration: None,
            codex_runtime: None,
            authentication_source_version,
            projection_sources_digest: None,
            projection_files: Vec::new(),
            remote_pairing_offered: false,
            desktop_declaration: None,
            network_recovery: None,
        };
        record.validate()?;
        Ok(record)
    }

    pub(crate) fn recovery_enforcement(
        &self,
        lifecycle: LifecycleState,
        observed_at: &str,
    ) -> Result<Option<EnforcementState>, HostControlError> {
        let Some(admission) = &self.network_recovery else {
            return Ok(None);
        };
        let snapshot = &admission.snapshot;
        let quiescence = snapshot
            .quiescence
            .as_ref()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let enforcement = EnforcementState::from_admission(
            snapshot,
            spacesuit_core::configuration::ProviderKind::Docker,
            &self.resources.environment_id,
            &quiescence.request.origins,
        )?
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
        if lifecycle == LifecycleState::Starting {
            enforcement
                .begin_recovery(&self.plan_fingerprint, observed_at)
                .map(Some)
        } else {
            Ok(Some(enforcement))
        }
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if self
            .desktop_declaration
            .as_ref()
            .is_some_and(|declaration| !declaration.directory.is_absolute())
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(pending) = &self.fresh_registration
            && (self.fresh_claim.is_none()
                || self.codex_runtime.as_ref() != Some(&pending.runtime)
                || self.app_server_process_generation != Some(pending.process.process_generation)
                || self.resources.container_ownership.resource_id
                    != pending.process.primary_container_id
                || pending.runtime.primary_container_id != pending.process.primary_container_id
                || pending.runtime.runtime_digest != pending.process.runtime_digest
                || !pending.process.running
                || self.radio_credential_ref().map(Id::as_str)
                    != Some(pending.credential.credential_ref.as_str()))
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if self.fresh_claim.as_ref().is_some_and(|claim| {
            claim.environment_id != self.resources.environment_id
                || claim.project_id != self.resources.owner_id
                || claim.environment_instance_id != self.environment_instance_id
        }) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if self.plan.fingerprint() != &self.plan_fingerprint
            || self.plan.configuration_digest() != &self.configuration_digest
            || !self.plan.binds_environment(
                self.resources.owner_id.as_str(),
                self.resources.environment_id.as_str(),
            )
            || self.contract_version != "1.0.0"
            || self.environment_generation == 0
            || self.app_server_process_generation == Some(0)
            || self.environment_instance_id != self.resources.environment_instance_id
            || self.target.fingerprint() != &self.resources.target_fingerprint
            || self.resources.owner_id != self.resources.container_ownership.owner_id
            || self.resources.creation_nonce != self.resources.container_ownership.creation_nonce
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if matches!(
            self.radio_credential,
            DockerRadioCredentialRegistration::Registered {
                observed_environment_generation: 0,
                ..
            } | DockerRadioCredentialRegistration::ReplacementPending {
                observed_environment_generation: 0,
                ..
            }
        ) || matches!(
            self.radio_credential,
            DockerRadioCredentialRegistration::Registered {
                observed_environment_generation,
                ..
            } if observed_environment_generation > self.environment_generation
        ) || matches!(
            self.radio_credential,
            DockerRadioCredentialRegistration::ReplacementPending {
                ref previous,
                ref next,
                observed_environment_generation,
            } if previous == next || observed_environment_generation > self.environment_generation
        ) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if let Some(version) = &self.authentication_source_version {
            SourceVersion::parse(version.clone())
                .map_err(|_| HostControlError::provider_contract_mismatch())?;
        }
        if let Some(runtime) = &self.codex_runtime
            && (runtime.primary_container_id != self.resources.container_ownership.resource_id
                || runtime.installed_path != "/opt/spacesuit/codex-package/bin/codex")
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    #[must_use]
    pub(crate) fn target(&self) -> &DockerTarget {
        &self.target
    }

    #[must_use]
    pub(crate) fn environment_instance_id(&self) -> &EnvironmentInstanceId {
        &self.environment_instance_id
    }

    #[must_use]
    pub(crate) const fn environment_generation(&self) -> u64 {
        self.environment_generation
    }

    #[must_use]
    pub(crate) const fn app_server_process_generation(&self) -> Option<u64> {
        self.app_server_process_generation
    }

    #[must_use]
    pub(crate) fn resources(&self) -> &DockerResourceSet {
        &self.resources
    }

    pub(crate) fn desktop_declaration(&self) -> Option<&DesktopDeclaration> {
        self.desktop_declaration.as_ref()
    }

    #[must_use]
    pub(crate) fn radio_credential_ref(&self) -> Option<&Id> {
        match &self.radio_credential {
            DockerRadioCredentialRegistration::Unregistered => None,
            DockerRadioCredentialRegistration::Registered { credential_ref, .. } => {
                Some(credential_ref)
            }
            DockerRadioCredentialRegistration::ReplacementPending { next, .. } => Some(next),
        }
    }

    #[must_use]
    pub(crate) fn superseded_radio_credential_ref(&self) -> Option<&Id> {
        match &self.radio_credential {
            DockerRadioCredentialRegistration::ReplacementPending { previous, .. } => {
                Some(previous)
            }
            DockerRadioCredentialRegistration::Unregistered
            | DockerRadioCredentialRegistration::Registered { .. } => None,
        }
    }

    #[must_use]
    pub(crate) fn retains_radio_state(&self) -> bool {
        self.radio_credential_ref().is_some() || self.resources.private_control_ingress.is_some()
    }

    fn set_radio_credential_ref(&mut self, credential_ref: Id) -> Result<bool, HostControlError> {
        let next = next_radio_credential_registration(
            &self.radio_credential,
            credential_ref,
            self.environment_generation,
        )?;
        let changed = next != self.radio_credential;
        self.radio_credential = next;
        self.validate()?;
        Ok(changed)
    }

    fn complete_radio_credential_replacement(
        &mut self,
        retired: &Id,
        current: &Id,
    ) -> Result<(), HostControlError> {
        self.radio_credential =
            completed_radio_credential_replacement(&self.radio_credential, retired, current)?;
        self.validate()
    }

    fn carry_remote_registration_state(
        &mut self,
        previous: &DockerOperationRecord,
    ) -> Result<(), HostControlError> {
        self.radio_credential = previous.radio_credential.clone();
        self.fresh_claim = previous.fresh_claim.clone();
        self.desktop_declaration = previous.desktop_declaration.clone();
        self.remote_pairing_offered = previous.remote_pairing_offered
            && codex_state_was_reused(&previous.resources, &self.resources);
        self.validate()
    }

    pub(crate) const fn remote_pairing_offered(&self) -> bool {
        self.remote_pairing_offered
    }

    fn validate_runtime_controller_capability(
        &self,
        capability: Option<&RuntimeControllerEnvironmentCapability>,
    ) -> Result<(), HostControlError> {
        if capability.is_some_and(|capability| {
            capability.runtime_id.as_str() != "local-runtime"
                || capability.project_id != self.resources.owner_id
                || capability.environment_id != self.resources.environment_id
                || capability.environment_generation != self.environment_generation
                || Some(capability.app_server_process_generation)
                    != self.app_server_process_generation
        }) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }

    pub(crate) fn replace_resources(
        &mut self,
        resources: DockerResourceSet,
    ) -> Result<(), HostControlError> {
        if self.codex_runtime.as_ref().is_some_and(|runtime| {
            runtime.primary_container_id != resources.container_ownership.resource_id
        }) {
            self.codex_runtime = None;
        }
        self.resources = resources;
        self.validate()
    }

    #[must_use]
    pub(crate) fn configuration_digest(&self) -> &Digest {
        &self.configuration_digest
    }

    #[must_use]
    pub(crate) fn plan(&self) -> &ResolvedPlan {
        &self.plan
    }

    #[must_use]
    pub(crate) fn plan_fingerprint(&self) -> &Digest {
        &self.plan_fingerprint
    }

    fn retained_network_resources(
        &self,
        target: &DockerTarget,
        environment_instance: &EnvironmentInstanceId,
    ) -> Option<&DockerResourceSet> {
        // These are prior ownership proofs, not authorization for the current
        // configuration. The provider rechecks the graph and admits the current
        // policy even when authored settings changed.
        (self.target == *target && self.environment_instance_id == *environment_instance)
            .then_some(&self.resources)
    }

    pub(crate) fn authentication_source_version(
        &self,
    ) -> Result<Option<SourceVersion>, ProjectionError> {
        self.authentication_source_version
            .as_ref()
            .map(|value| SourceVersion::parse(value.clone()))
            .transpose()
    }

    pub(crate) fn set_authentication_source_version(&mut self, version: &SourceVersion) {
        self.authentication_source_version = Some(version.as_str().to_owned());
    }

    pub(crate) fn set_codex_runtime(
        &mut self,
        runtime: CodexRuntimeIdentity,
    ) -> Result<(), HostControlError> {
        self.codex_runtime = Some(runtime);
        self.validate()
    }

    #[must_use]
    pub(crate) fn codex_runtime(&self) -> Option<&CodexRuntimeIdentity> {
        self.codex_runtime.as_ref()
    }

    fn set_runtime_generations(
        &mut self,
        environment_generation: u64,
        app_server_process_generation: u64,
    ) -> Result<(), HostControlError> {
        if environment_generation == 0 || app_server_process_generation == 0 {
            return Err(HostControlError::provider_contract_mismatch());
        }
        self.environment_generation = environment_generation;
        self.app_server_process_generation = Some(app_server_process_generation);
        self.validate()
    }
}

/// Persist the Controller's exact ownership-checked observation before a local
/// stop or removal mutates Docker.
pub(crate) fn reconcile_docker_operation_controller_state(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    record: &mut DockerOperationRecord,
    capability: Option<&RuntimeControllerEnvironmentCapability>,
    receipt: Option<&RuntimeControllerReceipt>,
) -> Result<(), CommandError> {
    let mut next = record.clone();
    if let Some(receipt) = receipt {
        apply_runtime_controller_observation(&mut next, receipt, false)?;
    }
    next.validate_runtime_controller_capability(capability)?;
    if next != *record {
        let lifecycle = if next.resources.running {
            LifecycleState::Ready
        } else {
            LifecycleState::Stopped
        };
        persist_docker_operation_state(store, state, &next, lifecycle)?;
        *record = next;
    }
    Ok(())
}

pub(crate) fn reconcile_docker_delete_claim(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    claim: &DeleteClaim,
    target: &Digest,
    capability: Option<&RuntimeControllerEnvironmentCapability>,
) -> Result<(), CommandError> {
    let mut record = load_docker_operation_record(store, state)?;
    validate_docker_delete_claim(&record, claim, target)?;
    if let Some(capability) = capability {
        if capability.runtime_id != claim.runtime_id
            || Some(&capability.project_id) != claim.request.project_id.as_ref()
            || capability.environment_id != claim.request.environment_id
            || capability.profile_id != claim.profile_id
            || Some(capability.profile_generation) != claim.request.profile_generation
            || Some(capability.environment_generation)
                != claim.request.expected_environment_generation
        {
            return Err(HostControlError::destructive_refused().into());
        }
        if state.lifecycle != LifecycleState::Absent {
            record.set_runtime_generations(
                capability.environment_generation,
                capability.app_server_process_generation,
            )?;
            record.validate_runtime_controller_capability(Some(capability))?;
            persist_docker_operation_state(store, state, &record, state.lifecycle)?;
        }
    } else if state.lifecycle != LifecycleState::Absent {
        return Err(HostControlError::destructive_refused().into());
    }
    if Some(record.environment_generation) != claim.request.expected_environment_generation {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(())
}

fn validate_docker_delete_claim(
    record: &DockerOperationRecord,
    claim: &DeleteClaim,
    target: &Digest,
) -> Result<(), CommandError> {
    claim.validate()?;
    if record.target.fingerprint() != target
        || Some(&record.resources.owner_id) != claim.request.project_id.as_ref()
        || record.resources.environment_id != claim.request.environment_id
        || Some(record.environment_generation) > claim.request.expected_environment_generation
        || spacesuit_runtime::RuntimeRealization::fingerprint_imported_resources(&record.resources)?
            != claim.resource_set_fingerprint
    {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(())
}

/// A failed image migration may already have replaced compute without retiring
/// its predecessor's Controller entry. Settle that entry before another image
/// change can advance beyond the permitted immediate successor. An ordinary
/// reconnect still discovers its process without consulting the Controller.
fn retire_interrupted_launch_registration(
    record: &DockerOperationRecord,
    image: &ContainerImage,
    retire: impl FnOnce(&DockerOperationRecord) -> Result<(), CommandError>,
) -> Result<(), CommandError> {
    if record.resources.image.digest() == image.digest()
        || record.app_server_process_generation.is_some()
        || record.fresh_claim.is_some()
    {
        return Ok(());
    }
    // The Controller resolves its exact inventory, including a lost release reply.
    retire(record)
}

fn apply_runtime_controller_observation(
    record: &mut DockerOperationRecord,
    receipt: &RuntimeControllerReceipt,
    require_running: bool,
) -> Result<u64, CommandError> {
    receipt.validate()?;
    let ownership_fingerprint = Digest::of_json(
        &serde_json::to_value(&record.resources.container_ownership)
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
    )?;
    let environment_generation = receipt
        .environment_generation
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let app_server_process_generation = receipt
        .app_server_process_generation
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let running = receipt
        .running
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if receipt.outcome != RuntimeControllerOutcome::Observed
        || receipt.project_id.as_ref() != Some(&record.resources.owner_id)
        || receipt.environment_id != record.resources.environment_id
        || (require_running && !running)
        || receipt.retained_workspace != Some(true)
        || receipt.retained_codex_home != Some(true)
        || receipt.ownership_fingerprint.as_ref() != Some(&ownership_fingerprint)
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }

    record.set_runtime_generations(environment_generation, app_server_process_generation)?;
    if record.resources.running != running {
        let mut resources = record.resources.clone();
        resources.running = running;
        record.replace_resources(resources)?;
    }
    Ok(app_server_process_generation)
}

impl ActiveDockerEnvironment {
    pub(crate) fn register_remote_project(
        &mut self,
        process: &AppServerProcess,
        label: &str,
    ) -> Result<(), CommandError> {
        spacesuit_runtime::register_remote_project(
            &mut self.provider,
            &self.resources,
            process,
            label,
        )
        .map_err(Into::into)
    }

    /// Transfer the provider instance that owns any active network-admission
    /// observer into the one long-lived session transport. The replacement is
    /// inert and exists only so the remaining activation state can keep the
    /// host policy services and supervisor alive until the transport drops.
    pub fn take_session_provider(&mut self) -> DockerFoundationProvider {
        let replacement = DockerFoundationProvider::new(self.provider.target().clone());
        std::mem::replace(&mut self.provider, replacement)
    }

    pub(crate) fn network_admission_permit(
        &self,
    ) -> Option<spacesuit_core::host_control::AdmissionPermit> {
        self._network_admission
            .as_ref()
            .and_then(AdmissionSupervisor::permit)
    }

    #[must_use]
    pub fn admitted_work_is_allowed(&self) -> bool {
        self._network_admission
            .as_ref()
            .is_none_or(|admission| admission.allows(WorkloadGate::Codex))
    }

    pub(crate) fn recover_network_services(&mut self) -> Result<(), CommandError> {
        if let Some(services) = &mut self._network_services {
            services.recover()?;
        }
        Ok(())
    }

    pub(crate) fn record_admitted_stop(
        &mut self,
        admission: &DockerNetworkAdmissionRecord,
    ) -> Result<(), CommandError> {
        let (state, record) = persist_admitted_stop(
            &self.store,
            &self.resources,
            admission,
            self.environment_generation(),
        )?;
        self.resources.clone_from(&record.resources);
        self.state = state;
        self.operation_record = record;
        Ok(())
    }

    pub fn activate_codex_runtime(&mut self) -> Result<CodexRuntimeIdentity, CommandError> {
        let runtime = self.inspect_codex_runtime()?;
        self.persist_codex_runtime(&runtime)?;
        Ok(runtime)
    }

    #[must_use]
    pub fn codex_update_result(&self) -> Option<&CodexUpdateResult> {
        self.codex_update_result.as_ref()
    }

    #[must_use]
    pub fn environment_instance_id(&self) -> &EnvironmentInstanceId {
        self.operation_record.environment_instance_id()
    }

    #[must_use]
    pub const fn environment_generation(&self) -> u64 {
        self.operation_record.environment_generation()
    }

    pub(crate) fn fresh_claim(&self) -> Option<&spacesuit_core::runtime_control::FreshClaim> {
        self.operation_record.fresh_claim.as_ref()
    }

    pub(crate) fn fresh_registration(&self) -> Option<&super::fresh::FreshRegistration> {
        self.operation_record.fresh_registration.as_ref()
    }

    pub(crate) fn record_fresh_registration(
        &mut self,
        pending: super::fresh::FreshRegistration,
    ) -> Result<(), CommandError> {
        let mut next = self.operation_record.clone();
        next.fresh_registration = Some(pending);
        persist_docker_operation_state(&self.store, &mut self.state, &next, LifecycleState::Ready)?;
        self.operation_record = next;
        Ok(())
    }

    pub(crate) fn desktop_declaration(&self) -> Option<&DesktopDeclaration> {
        self.operation_record.desktop_declaration.as_ref()
    }

    // Client activation already holds the environment-set lock.
    pub(crate) fn record_desktop_declaration(
        &mut self,
        declaration: DesktopDeclaration,
    ) -> Result<(), CommandError> {
        if self.operation_record.desktop_declaration.as_ref() != Some(&declaration) {
            let mut next = self.operation_record.clone();
            next.desktop_declaration = Some(declaration);
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &next,
                LifecycleState::Ready,
            )?;
            self.operation_record = next;
        }
        Ok(())
    }

    // A restarted worker and the existing network controller may both retry.
    // Accept only progress in these registration fields under the shared lock;
    // all environment, process, resource and credential identities must agree.
    pub(crate) fn lock_fresh_registration(&mut self) -> Result<EnvironmentSetGuard, CommandError> {
        let state = self
            .store
            .read_environment(&self.state.project_id, &self.state.environment_id)?
            .ok_or_else(HostControlError::destructive_refused)?;
        let record = load_docker_operation_record(&self.store, &state)?;
        let mut expected_record = self.operation_record.clone();
        if record.fresh_claim.is_some()
            && (record.fresh_claim != expected_record.fresh_claim
                || record.fresh_registration != expected_record.fresh_registration)
        {
            return Err(HostControlError::destructive_refused().into());
        }
        expected_record.fresh_claim.clone_from(&record.fresh_claim);
        expected_record
            .fresh_registration
            .clone_from(&record.fresh_registration);
        let mut expected_state = self.state.clone();
        if let (Some(expected), Some(current)) = (&mut expected_state.image, &state.image) {
            expected.evidence.clone_from(&current.evidence);
        }
        expected_state.updated_at.clone_from(&state.updated_at);
        if expected_record != record || expected_state != state {
            return Err(HostControlError::destructive_refused().into());
        }
        let guard = self.store.lock_environment_set()?;
        let current = self
            .store
            .read_environment(&state.project_id, &state.environment_id)?
            .ok_or_else(HostControlError::destructive_refused)?;
        if current != state || load_docker_operation_record(&self.store, &current)? != record {
            return Err(HostControlError::destructive_refused().into());
        }
        self.journal = self
            .store
            .open_or_create_journal(&state.project_id, &state.environment_id)?;
        self.state = state;
        self.operation_record = record;
        Ok(guard)
    }

    pub(crate) fn complete_fresh_hub_registration(&mut self) -> Result<(), CommandError> {
        if let Some(claim) = self.operation_record.fresh_claim.clone() {
            let mut next = self.operation_record.clone();
            next.fresh_claim = None;
            next.fresh_registration = None;
            if !self.journal.records().iter().any(|record| matches!(&record.event, JournalEvent::Terminal { operation_id, disposition: TerminalDisposition::Succeeded } if operation_id == &claim.operation_id)) {
                self.journal.append(current_timestamp(), JournalEvent::Terminal { operation_id: claim.operation_id.clone(), disposition: TerminalDisposition::Succeeded })?;
            }
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &next,
                LifecycleState::Ready,
            )?;
            self.operation_record = next;
            super::fresh::FreshOperation::remove_completed(
                &self.store,
                &self.journal,
                &claim.operation_id,
            )?;
        }
        Ok(())
    }

    #[must_use]
    pub const fn app_server_process_generation(&self) -> Option<u64> {
        self.operation_record.app_server_process_generation()
    }

    #[must_use]
    pub fn plan_fingerprint(&self) -> &Digest {
        self.operation_record.plan_fingerprint()
    }

    pub(crate) fn plan(&self) -> &ResolvedPlan {
        self.operation_record.plan()
    }

    pub(crate) fn record_radio_credential_ref(
        &mut self,
        credential_ref: Id,
    ) -> Result<(), CommandError> {
        if self
            .operation_record
            .set_radio_credential_ref(credential_ref)?
        {
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &self.operation_record,
                LifecycleState::Ready,
            )?;
        }
        Ok(())
    }

    pub(crate) fn record_radio_credential_repair(
        &mut self,
        expected: &Id,
        replacement: Id,
    ) -> Result<(), CommandError> {
        self.operation_record.radio_credential = repaired_radio_credential_registration(
            &self.operation_record.radio_credential,
            expected,
            replacement,
            self.environment_generation(),
        )?;
        self.operation_record.validate()?;
        persist_docker_operation_state(
            &self.store,
            &mut self.state,
            &self.operation_record,
            LifecycleState::Ready,
        )?;
        Ok(())
    }

    #[must_use]
    pub(crate) fn current_radio_credential_ref(&self) -> Option<&Id> {
        self.operation_record.radio_credential_ref()
    }

    pub(crate) fn launch_radio_credential_ref(&self) -> Option<&Id> {
        self.operation_record
            .radio_credential
            .launch_credential_ref(self.environment_generation())
    }

    #[must_use]
    pub(crate) fn superseded_radio_credential_ref(&self) -> Option<&Id> {
        self.operation_record.superseded_radio_credential_ref()
    }

    pub(crate) fn lock_unchanged_environment(&self) -> Result<EnvironmentSetGuard, CommandError> {
        lock_unchanged_docker_environment(&self.store, &self.state, &self.operation_record)
    }

    /// Concurrent clients may have recorded compatibility since this client
    /// attached. Merge only into the same realization, under the ordinary lock.
    pub(crate) fn lock_native_client_compatibility(
        &mut self,
    ) -> Result<EnvironmentSetGuard, CommandError> {
        let environment_set = self.store.lock_environment_set()?;
        let current = self
            .store
            .read_environment(&self.state.project_id, &self.state.environment_id)?
            .ok_or_else(HostControlError::destructive_refused)?;
        let mut expected = self.state.clone();
        expected.codex.clone_from(&current.codex);
        expected.updated_at.clone_from(&current.updated_at);
        if current != expected
            || load_docker_operation_record(&self.store, &current)? != self.operation_record
        {
            return Err(HostControlError::destructive_refused().into());
        }
        self.state = current;
        Ok(environment_set)
    }

    pub(crate) fn authentication_refresh_source(
        &self,
        configuration: &ConfigurationDocument,
        expected_state: Option<&Digest>,
    ) -> Result<Option<SourceVersion>, CommandError> {
        if self.state.lifecycle != LifecycleState::Ready
            || self.fresh_claim().is_some()
            || configuration.configuration_digest() != self.operation_record.configuration_digest()
            || configuration.project_id() != self.state.project_id.as_str()
            || expected_state.is_some_and(|expected| {
                Digest::of_json(&json!(self.state)).as_ref() != Ok(expected)
            })
        {
            return Err(HostControlError::invalid(
                "authentication refresh requires the unchanged ready environment; finish local launch before retrying",
            ).into());
        }
        self.operation_record
            .authentication_source_version()
            .map_err(Into::into)
    }

    pub(crate) fn publish_refreshed_authentication(
        &mut self,
        snapshot: AuthenticationSnapshot,
    ) -> Result<AuthenticationMaterialization, CommandError> {
        let source_version = snapshot.source_version().clone();
        let intent = Digest::of_json(&json!({
            "kind": "refresh-authentication",
            "projectId": self.state.project_id,
            "environmentId": self.state.environment_id,
            "planFingerprint": self.operation_record.plan_fingerprint(),
            "sourceVersion": source_version,
        }))?;
        let materialization = super::extensions::operations::journaled_provider_mutation(
            &mut self.journal,
            "refresh-authentication",
            intent,
            || {
                self.provider
                    .publish_codex_authentication(&self.resources, snapshot)
            },
        )?;
        self.operation_record
            .set_authentication_source_version(&source_version);
        persist_docker_operation_state(
            &self.store,
            &mut self.state,
            &self.operation_record,
            LifecycleState::Ready,
        )?;
        Ok(materialization)
    }

    pub(crate) fn mark_remote_pairing_offered(&mut self) -> Result<(), CommandError> {
        let _environment_set = self.lock_unchanged_environment()?;
        self.operation_record.remote_pairing_offered = true;
        persist_docker_operation_state(
            &self.store,
            &mut self.state,
            &self.operation_record,
            LifecycleState::Ready,
        )
    }

    pub(crate) fn complete_radio_credential_replacement(
        &mut self,
        retired: &Id,
        current: &Id,
    ) -> Result<(), CommandError> {
        self.operation_record
            .complete_radio_credential_replacement(retired, current)?;
        persist_docker_operation_state(
            &self.store,
            &mut self.state,
            &self.operation_record,
            LifecycleState::Ready,
        )?;
        Ok(())
    }

    pub(crate) fn reconcile_runtime_controller_state(
        &mut self,
        capability: Option<&RuntimeControllerEnvironmentCapability>,
        receipt: Option<&RuntimeControllerReceipt>,
    ) -> Result<Option<u64>, CommandError> {
        let mut next = self.operation_record.clone();
        let process_generation = receipt
            .map(|receipt| apply_runtime_controller_observation(&mut next, receipt, true))
            .transpose()?;
        next.validate_runtime_controller_capability(capability)?;
        if next != self.operation_record {
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &next,
                LifecycleState::Ready,
            )?;
            self.operation_record = next;
        }
        Ok(process_generation)
    }

    pub(crate) fn record_discovered_environment_generation(
        &mut self,
        generation: u64,
    ) -> Result<(), CommandError> {
        let process_generation = self
            .app_server_process_generation()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let mut next = self.operation_record.clone();
        next.set_runtime_generations(generation, process_generation)?;
        if next != self.operation_record {
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &next,
                LifecycleState::Ready,
            )?;
            self.operation_record = next;
        }
        Ok(())
    }

    pub(crate) fn inspect_codex_runtime(&mut self) -> Result<CodexRuntimeIdentity, CommandError> {
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "inspect-image-codex",
            self.operation_record.plan(),
            DockerFoundationRequest::InspectCodex(self.resources.clone()),
        )?;
        let runtime = match response.payload {
            DockerFoundationResponse::CodexRuntime(runtime) => runtime,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        Ok(runtime)
    }

    fn persist_codex_runtime(
        &mut self,
        runtime: &CodexRuntimeIdentity,
    ) -> Result<(), CommandError> {
        let mut published_authentication_source_version = None;
        if let Some(snapshot) = self.authentication.take() {
            published_authentication_source_version = Some(snapshot.source_version().clone());
            self.provider
                .seed_codex_authentication(
                    &self.resources,
                    snapshot,
                    self.operation_record
                        .authentication_source_version()?
                        .as_ref(),
                )
                .map_err(provider_failure)?;
        }

        self.operation_record.set_codex_runtime(runtime.clone())?;
        if let Some(version) = published_authentication_source_version {
            self.operation_record
                .set_authentication_source_version(&version);
        }
        let evidence = store_docker_operation_record(&self.store, &self.operation_record)?;
        let mut next_state = self.state.clone();
        if next_state
            .codex
            .as_ref()
            .is_some_and(|compatibility| !compatibility_matches_runtime(compatibility, runtime))
        {
            next_state.codex = None;
        }
        next_state
            .image
            .as_mut()
            .expect("an active environment always has image compatibility")
            .evidence = evidence;
        next_state.updated_at = current_timestamp();
        next_state.validate()?;
        self.store.write_environment(&next_state)?;
        remove_replaced_operation_record(&self.store, Some(&self.state), &next_state)?;
        self.state = next_state;
        Ok(())
    }

    pub fn record_native_client_compatibility(
        &mut self,
        native_release: &str,
        runtime: &CodexRuntimeIdentity,
    ) -> Result<(), CommandError> {
        if self.operation_record.codex_runtime() != Some(runtime) {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let evidence_digest = Digest::of_json(&json!({
            "compatibilityBasis": "required-operations",
            "nativeRelease": native_release,
            "environmentRelease": &runtime.release,
            "environmentDigest": &runtime.runtime_digest,
        }))?;
        let mut next_state = self.state.clone();
        next_state.codex = Some(CodexCompatibility {
            native_client_version: native_release.to_owned(),
            environment_runtime_version: runtime.release.clone(),
            environment_runtime_digest: runtime.runtime_digest.clone(),
            evidence: ContractRecordReference::new(
                "IFC-CODEX-SESSION-001",
                "5.0.0",
                "codex-required-operations",
                format!("codex-{}", self.resources.environment_id),
                evidence_digest,
            )?,
            verdict: CompatibilityVerdict::Compatible,
        });
        next_state.updated_at = current_timestamp();
        next_state.validate()?;
        self.store.write_environment(&next_state)?;
        self.state = next_state;
        Ok(())
    }

    pub(crate) fn discover_running_app_server(
        &mut self,
        runtime_digest: &Digest,
    ) -> Result<Option<AppServerProcess>, CommandError> {
        let instance = Id::new(format!("app-server-{}", self.resources.environment_id))?;
        let process = self
            .provider
            .discover_app_server(&self.resources, &instance, runtime_digest)
            .map_err(provider_failure)?;
        if let Some(process) = &process {
            self.record_app_server_process(process)?;
        }
        Ok(process)
    }

    pub fn start_app_server_with_generation(
        &mut self,
        runtime_digest: Digest,
        reconciled_generation: Option<u64>,
        before_start: impl FnOnce(&mut Self) -> Result<(), CommandError>,
    ) -> Result<AppServerProcess, CommandError> {
        let (inspected, known_generation) =
            self.inspect_app_server_with_generation(runtime_digest.clone(), reconciled_generation)?;
        let instance_id = Id::new(format!("app-server-{}", self.resources.environment_id))?;
        let process = reuse_or_start_app_server(
            self,
            inspected,
            known_generation,
            before_start,
            |active, generation| {
                let request = AppServerRequest::new(
                    active.resources.clone(),
                    instance_id,
                    generation,
                    runtime_digest,
                )?;
                let response = invoke_foundation(
                    &mut active.provider,
                    &mut active.journal,
                    &format!("start-app-server-generation-{generation}"),
                    active.operation_record.plan(),
                    DockerFoundationRequest::StartAppServer(request),
                )?;
                match response.payload {
                    DockerFoundationResponse::AppServer(process) => Ok(process),
                    _ => Err(HostControlError::provider_contract_mismatch().into()),
                }
            },
        )?;
        self.record_app_server_process(&process)?;
        Ok(process)
    }

    fn inspect_app_server_with_generation(
        &mut self,
        runtime_digest: Digest,
        reconciled_generation: Option<u64>,
    ) -> Result<(AppServerProcess, Option<u64>), CommandError> {
        let instance_id = Id::new(format!("app-server-{}", self.resources.environment_id))?;
        if reconciled_generation == Some(0) {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let recorded_generation = [
            self.operation_record.app_server_process_generation(),
            reconciled_generation,
        ]
        .into_iter()
        .flatten()
        .max();
        let mut generations = app_server_generation_candidates(
            &self.journal,
            self.operation_record.target(),
            self.operation_record.plan(),
            &self.resources,
            &runtime_digest,
            recorded_generation,
        )?;
        let known_generation = generations.last().copied();
        if generations.is_empty() {
            generations.insert(1);
        }
        let inspected = inspect_app_server_generations(&generations, |generation| {
            let inspection = AppServerRequest::new(
                self.resources.clone(),
                instance_id.clone(),
                generation,
                runtime_digest.clone(),
            )?;
            invoke_foundation_response(
                &mut self.provider,
                &mut self.journal,
                "inspect-app-server",
                self.operation_record.plan(),
                DockerFoundationRequest::InspectAppServer(inspection),
            )
            .map_err(Into::into)
        })?;
        Ok((inspected, known_generation))
    }

    pub(crate) fn stop_app_server_for_authentication(
        &mut self,
        runtime_digest: Digest,
        reconciled_generation: Option<u64>,
    ) -> Result<(), CommandError> {
        let (process, _) =
            self.inspect_app_server_with_generation(runtime_digest.clone(), reconciled_generation)?;
        let request = AppServerRequest::new(
            self.resources.clone(),
            process.app_server_instance_id.clone(),
            process.process_generation,
            runtime_digest,
        )?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "refresh-stop-app-server",
            self.operation_record.plan(),
            DockerFoundationRequest::StopAppServer(request),
        )?;
        match response.payload {
            DockerFoundationResponse::AppServer(stopped)
                if !stopped.running
                    && stopped.process_generation == process.process_generation
                    && stopped.app_server_instance_id == process.app_server_instance_id
                    && stopped.primary_container_id == process.primary_container_id
                    && stopped.runtime_digest == process.runtime_digest =>
            {
                Ok(())
            }
            _ => Err(HostControlError::provider_contract_mismatch().into()),
        }
    }

    pub(crate) fn projection_sources_are_current(
        &mut self,
        configuration: &ConfigurationDocument,
        project_root: &Path,
    ) -> Result<bool, CommandError> {
        if configuration.configuration_digest() != self.operation_record.configuration_digest() {
            return Ok(false);
        }
        let prepared = prepare_runtime_projections::<_, CommandError>(
            &mut self.provider,
            configuration,
            project_root,
            None,
        )?;
        let current = projection_sources_digest(configuration, &prepared.projections)?;
        if self.operation_record.projection_sources_digest.as_ref() != Some(&current) {
            return Ok(false);
        }
        self.provider
            .projection_files_match(&self.resources, &self.operation_record.projection_files)
            .map_err(provider_failure)
    }

    fn record_app_server_process(
        &mut self,
        process: &AppServerProcess,
    ) -> Result<(), CommandError> {
        if !process.running
            || process.process_generation == 0
            || process.primary_container_id != self.resources.container_ownership.resource_id
            || process.app_server_instance_id
                != Id::new(format!("app-server-{}", self.resources.environment_id))?
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        if self.operation_record.app_server_process_generation() != Some(process.process_generation)
        {
            self.operation_record.app_server_process_generation = Some(process.process_generation);
            self.operation_record.validate()?;
            persist_docker_operation_state(
                &self.store,
                &mut self.state,
                &self.operation_record,
                LifecycleState::Ready,
            )?;
        }
        Ok(())
    }

    pub fn start_desktop_ssh(
        &mut self,
        process: &AppServerProcess,
        authorized_public_key: &[u8],
    ) -> Result<RuntimeSshReady, CommandError> {
        self.start_environment_ssh(process, authorized_public_key, None)
    }

    /// Start the environment's one SSH transport for official clients and,
    /// when Radio is enabled, the Hub's separately restricted session key.
    pub fn start_environment_ssh(
        &mut self,
        process: &AppServerProcess,
        desktop_authorized_public_key: &[u8],
        radio_session: Option<(&[u8], u64)>,
    ) -> Result<RuntimeSshReady, CommandError> {
        self.provider
            .start_environment_ssh(
                &self.resources,
                process,
                Some(desktop_authorized_public_key),
                radio_session,
            )
            .map_err(provider_failure)
    }
}

/// Preserve a live exact process. Replacing an absent one requires local
/// lifecycle preparation before any start dispatch, even when a Controller
/// observation supplied its last generation.
fn reuse_or_start_app_server<T>(
    context: &mut T,
    inspected: AppServerProcess,
    known_generation: Option<u64>,
    before_start: impl FnOnce(&mut T) -> Result<(), CommandError>,
    start: impl FnOnce(&mut T, u64) -> Result<AppServerProcess, CommandError>,
) -> Result<AppServerProcess, CommandError> {
    if inspected.running {
        return Ok(inspected);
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

fn app_server_start_fingerprint(
    target: &DockerTarget,
    plan: &ResolvedPlan,
    resources: &DockerResourceSet,
    operation_id: &Id,
    generation: u64,
    runtime_digest: &Digest,
) -> Result<Digest, CommandError> {
    let payload = AppServerRequest::new(
        resources.clone(),
        Id::new(format!("app-server-{}", resources.environment_id))?,
        generation,
        runtime_digest.clone(),
    )?;
    Ok(DockerFoundationRequest::StartAppServer(payload)
        .bind(
            target,
            plan,
            operation_id.clone(),
            Id::new(format!("{operation_id}-key"))?,
        )?
        .envelope
        .request_fingerprint)
}

fn app_server_generation_candidates(
    journal: &Journal,
    target: &DockerTarget,
    plan: &ResolvedPlan,
    resources: &DockerResourceSet,
    runtime_digest: &Digest,
    recorded_generation: Option<u64>,
) -> Result<BTreeSet<u64>, CommandError> {
    let confirmed = successful_app_server_generation_from_events(
        journal.records().iter().map(|record| &record.event),
    )
    .into_iter()
    .chain(recorded_generation)
    .max();
    let mut generations: BTreeSet<_> = confirmed.into_iter().collect();
    let rejected: BTreeSet<_> = journal
        .records()
        .iter()
        .filter_map(|record| match &record.event {
            JournalEvent::ProviderObserved {
                operation_id,
                disposition: ProviderDisposition::Failed | ProviderDisposition::Unsupported,
                receipt_digest: None,
            } => Some(operation_id),
            _ => None,
        })
        .collect();
    for record in journal.records() {
        let JournalEvent::Intent {
            operation_id,
            intent_digest,
            ..
        } = &record.event
        else {
            continue;
        };
        let Some(intended) = app_server_generation_from_operation_id(operation_id) else {
            continue;
        };
        if rejected.contains(operation_id) || confirmed.is_some_and(|current| intended < current) {
            continue;
        }
        if *intent_digest
            == app_server_start_fingerprint(
                target,
                plan,
                resources,
                operation_id,
                intended,
                runtime_digest,
            )?
        {
            // Intent is durable before provider dispatch. A crash or uncertain
            // response may leave this exact generation running without a
            // success receipt. Reserve it for inspection, never infer liveness
            // or replay a start from the journal alone.
            generations.insert(intended);
        }
    }
    Ok(generations)
}

fn inspect_app_server_generations(
    generations: &BTreeSet<u64>,
    mut inspect: impl FnMut(u64) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError>,
) -> Result<AppServerProcess, CommandError> {
    let mut remaining = generations.iter().rev().peekable();
    while let Some(generation) = remaining.next() {
        let response = inspect(*generation)?;
        if remaining.peek().is_some()
            && response.envelope.status == ProviderStatus::Failed
            && response.envelope.receipts.is_empty()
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
            _ => Err(HostControlError::provider_contract_mismatch().into()),
        };
    }
    Err(HostControlError::provider_contract_mismatch().into())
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

    operation_id
        .as_str()
        .strip_prefix(GENERATION_PREFIX)
        .and_then(|remainder| remainder.split_once('-'))
        .and_then(|(generation, _)| generation.parse::<u64>().ok())
        .filter(|generation| *generation > 0)
}

pub(crate) fn validate_activation_configuration(
    configuration: &ConfigurationDocument,
    rebuild: bool,
) -> Result<(), CommandError> {
    if rebuild && !configuration.compose_build_enabled() {
        return Err(
            HostControlError::invalid("--rebuild requires container.compose_build: true").into(),
        );
    }
    if configuration.network_control_enabled() && configuration.host_engine_access() == "raw" {
        return Err(HostControlError::invalid(
            "strong network control cannot coexist with a raw host engine endpoint; select host engine deny or the private engine",
        )
        .into());
    }
    Ok(())
}

pub(crate) fn validate_radio_relaunch_transition(
    radio_enabled: bool,
    previous: Option<&DockerOperationRecord>,
) -> Result<(), CommandError> {
    validate_radio_relaunch_state(
        radio_enabled,
        previous.is_some_and(DockerOperationRecord::retains_radio_state),
    )
}

pub(crate) fn validate_project_radio_relaunch_transition(
    configuration: &ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
) -> Result<(), CommandError> {
    let project_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(derive_environment_id(
        configuration.project_id(),
        environment_instance,
    )?)?;
    let store = OperationsStore::for_current_user()?;
    let previous = store.read_environment(&project_id, &environment_id)?;
    let previous = prior_docker_operation_record(&store, previous.as_ref())?;
    validate_radio_relaunch_transition(configuration.radio_enabled(), previous.as_ref())
}

fn validate_radio_relaunch_state(
    radio_enabled: bool,
    retains_radio_state: bool,
) -> Result<(), CommandError> {
    if !radio_enabled && retains_radio_state {
        return Err(HostControlError::invalid(
            "Radio cannot be disabled while this environment retains Radio state; fully remove the environment with `spacesuit remove [--project NAME] [--session NAME]`, then launch it again",
        )
        .into());
    }
    Ok(())
}

fn projection_sources_digest(
    configuration: &ConfigurationDocument,
    projections: &PreparedProjectionSet,
) -> Result<Digest, CommandError> {
    Ok(Digest::of_json(&json!({
        "configuration": configuration.configuration_digest(),
        "files": projections.files.iter().map(ProjectionFileRecord::from).collect::<Vec<_>>(),
        "context": projections.context_injection.iter().map(|file| (file.source_identity(), file.integrity_digest())).collect::<Vec<_>>(),
        "mounts": projections.mounts.iter().map(spacesuit_provider_docker::DockerProjectionMountRecord::from).collect::<Vec<_>>(),
        "environment": projections.environment.iter().map(spacesuit_provider_docker::DockerProjectionEnvironmentRecord::from).collect::<Vec<_>>(),
    }))?)
}

/// Select the Docker image effect for the common registration sequence.
fn prepare_registered_project<T>(
    project_root: &Path,
    configuration: ConfigurationDocument,
    runtime: &NamedRuntime<DockerTarget>,
    rebuild: bool,
    progress: Option<&LaunchProgressObserver>,
    connect: impl FnOnce() -> Result<
        (spacesuit_core::runtime_control::RuntimeControllerQuota, T),
        CommandError,
    >,
) -> Result<(spacesuit_runtime::PreparedProject, T), CommandError> {
    LaunchStage::PreparingInputs.report(progress);
    validate_activation_configuration(&configuration, rebuild)?;
    let mut provider = DockerFoundationProvider::new(runtime.target.clone());
    let image_configuration = configuration.clone();
    spacesuit_runtime::preparation::prepare_project(
        project_root,
        configuration,
        runtime,
        &mut provider,
        None,
        |architecture| {
            LaunchStage::PreparingImage.report(progress);
            prepare_project_image(
                project_root,
                &image_configuration,
                &runtime.target,
                architecture,
                rebuild,
            )
            .map(|(image, refresh)| (image, refresh, None))
        },
        || {
            LaunchStage::CheckingRuntime.report(progress);
            connect()
        },
    )
}

fn registration_runtime(
    runtime: &NamedRuntime<DockerTarget>,
) -> Result<
    (
        spacesuit_provider_docker::DockerRadioSystem,
        spacesuit_core::runtime_control::RuntimeControllerCapabilitySnapshot,
    ),
    CommandError,
> {
    use spacesuit_core::runtime_control::{
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
    };
    let system = spacesuit_provider_docker::DockerRadioSystem::open(
        runtime.target.clone(),
        super::radio::radio_system_root()?,
    )?;
    system.ensure_runtime_controller(None)?;
    let RuntimeControllerControlResponse::Healthy { capability } =
        system.controller_request(&RuntimeControllerControlRequest::Health)?
    else {
        return Err(HostControlError::backend_failure(true).into());
    };
    if capability.runtime_id != runtime.runtime_id {
        return Err(HostControlError::invalid(
            "Controller identity differs from the selected runtime",
        )
        .into());
    }
    Ok((system, *capability))
}

fn publish_registered_project<C: ControllerAdministration>(
    system: &C,
    store: &OperationsStore,
    runtime: &NamedRuntime<<C::ResourceSet as spacesuit_core::backend::RuntimeResources>::Target>,
    project: spacesuit_runtime::PreparedProject,
    enroll_radio: impl FnOnce(&ConfigurationDocument) -> Result<(), CommandError>,
) -> Result<spacesuit_core::runtime_control::FreshTemplateCapability, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let request = ControllerAdminRequest::RegisterProject {
        project: Box::new(project),
    };
    let ControllerAdminResponse::ProjectRegistered {
        project: capability,
    } = system.controller_admin(&request)?
    else {
        return Err(HostControlError::backend_rejected(
            "project registration was rejected".to_owned(),
        )
        .into());
    };
    let ControllerAdminRequest::RegisterProject { project } = request else {
        unreachable!()
    };
    spacesuit_runtime::registration::save_registration(
        store,
        runtime,
        Id::new(project.configuration.project_id())?,
    )?;
    if let Err(error) = enroll_radio(&project.configuration) {
        eprintln!(
            "Project definition saved, but Hub enrollment is incomplete. Correct the reported cause and register the project again."
        );
        return Err(error);
    }
    super::collaboration::configure(system, &project.configuration)?;
    Ok(capability)
}

pub(crate) fn register_prepared_project(
    project_root: &Path,
    configuration: &ConfigurationDocument,
    rebuild: bool,
    refresh_sources: bool,
) -> Result<spacesuit_core::runtime_control::FreshTemplateCapability, CommandError> {
    use spacesuit_runtime::registration::NativeTarget;
    let store = OperationsStore::for_current_user()?;
    let _environment_set = store.wait_for_environment_set()?;
    let runtime = spacesuit_runtime::registration::resolve_runtime(
        &store,
        configuration.runtime_name(),
        |name| {
            discover_local_runtime(name).map(|runtime| NamedRuntime {
                name: runtime.name,
                runtime_id: runtime.runtime_id,
                target: NativeTarget::Docker(runtime.target),
            })
        },
    )?;
    match runtime.target {
        NativeTarget::Docker(target) => {
            if refresh_sources {
                return Err(HostControlError::invalid(
                    "--refresh-sources applies to Kubernetes live sources",
                )
                .into());
            }
            let runtime = NamedRuntime {
                name: runtime.name,
                runtime_id: runtime.runtime_id,
                target,
            };
            let (project, system) = prepare_registered_project(
                project_root,
                configuration.clone(),
                &runtime,
                rebuild,
                None,
                || {
                    let (system, capability) = registration_runtime(&runtime)?;
                    Ok((capability.installation_quota, system))
                },
            )?;
            publish_registered_project(&system, &store, &runtime, project, |configuration| {
                super::radio::ensure_project_for_launch(configuration, configuration.project_id())
            })
        }
        NativeTarget::Kubernetes(target) => {
            let runtime = NamedRuntime {
                name: runtime.name,
                runtime_id: runtime.runtime_id,
                target,
            };
            let (project, system) = spacesuit_runtime::native_kubernetes::prepare_project::<
                CommandError,
            >(
                project_root, configuration.clone(), &runtime, rebuild
            )?;
            spacesuit_runtime::native_kubernetes::publish_sources(
                &system,
                &project,
                refresh_sources,
            )?;
            if !configuration.network_control_enabled() {
                let instance = EnvironmentInstanceId::default();
                let environment = Id::new(spacesuit_core::environment::derive_environment_id(
                    configuration.project_id(),
                    &instance,
                )?)?;
                super::foundation::prepare_desktop_identity(
                    configuration.project_id(),
                    &instance,
                    &environment,
                )?;
            }
            publish_registered_project(&system, &store, &runtime, project, |configuration| {
                super::radio::ensure_project_for_kubernetes(&system, configuration)
            })
        }
    }
}

pub(crate) fn update_codex_through_runtime(
    project_id: &Id,
    environment_id: &Id,
) -> Result<CodexUpdateResult, CommandError> {
    if let Some(runtime) = kubernetes::for_project(project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        return update_codex_on(&system, project_id, environment_id);
    }
    let (system, _) = registration_runtime(&runtime_for_project(project_id)?)?;
    update_codex_on(&system, project_id, environment_id)
}

fn update_codex_on<C: ControllerAdministration>(
    system: &C,
    project_id: &Id,
    environment_id: &Id,
) -> Result<CodexUpdateResult, CommandError> {
    use spacesuit_core::runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerRequest,
    };
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let spacesuit_core::runtime_control::RuntimeControllerControlResponse::Healthy {
        capability: inventory,
    } = system.controller_request(
        &spacesuit_core::runtime_control::RuntimeControllerControlRequest::Health,
    )?
    else {
        return Err(HostControlError::backend_failure(true).into());
    };
    let environment = inventory
        .environments
        .iter()
        .find(|environment| {
            &environment.project_id == project_id && &environment.environment_id == environment_id
        })
        .ok_or_else(|| {
            HostControlError::invalid("environment is unavailable; launch it before updating Codex")
        })?;
    let identity = Digest::of_text(&format!("{}:{}", std::process::id(), current_timestamp()));
    let request = RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: RuntimeControllerOperation::UpdateCodex,
        runtime_id: inventory.runtime_id.clone(),
        project_id: Some(project_id.clone()),
        environment_id: environment_id.clone(),
        profile_generation: Some(environment.profile_generation),
        expected_environment_generation: Some(environment.environment_generation),
        creation_idempotency_key: None,
        idempotency_key: Id::new(format!("codex-update-{}", &identity.as_str()[7..39]))?,
        retain_state: None,
    };
    let ControllerAdminResponse::CodexUpdate { receipt, result } =
        system.controller_admin(&ControllerAdminRequest::UpdateCodex {
            request: request.clone(),
        })?
    else {
        return Err(HostControlError::backend_rejected("Controller Codex update failed").into());
    };
    receipt.validate_for_request(&request)?;
    if receipt.outcome != RuntimeControllerOutcome::Observed {
        return Err(HostControlError::backend_rejected(format!(
            "Codex update did not complete ({:?}); correct the cause and run the command again",
            receipt.error_code
        ))
        .into());
    }
    result.ok_or_else(|| HostControlError::provider_contract_mismatch().into())
}

pub(crate) fn codex_update_status(
    project_id: &Id,
    environment_id: &Id,
) -> Result<spacesuit_runtime::CodexUpdateStatus, CommandError> {
    if let Some(runtime) = kubernetes::for_project(project_id)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        return codex_update_status_on(&system, project_id, environment_id);
    }
    let (system, _) = registration_runtime(&runtime_for_project(project_id)?)?;
    codex_update_status_on(&system, project_id, environment_id)
}

fn codex_update_status_on<C: ControllerAdministration>(
    system: &C,
    project_id: &Id,
    environment_id: &Id,
) -> Result<spacesuit_runtime::CodexUpdateStatus, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    match system.controller_admin(&ControllerAdminRequest::CodexUpdateStatus {
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
    })? {
        ControllerAdminResponse::CodexUpdateStatus { status } => Ok(status),
        _ => Err(HostControlError::backend_rejected("Codex update status is unavailable").into()),
    }
}

/// Read current connection facts; this neither starts compute nor requires a
/// native environment record or a live project registration source.
pub(crate) fn runtime_environment_connection(
    project_id: &Id,
    environment_id: &Id,
) -> Result<spacesuit_runtime::LaunchedEnvironment, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let system = system_for_project(project_id)?;
    let response = system.controller_admin(&ControllerAdminRequest::EnvironmentConnection {
        project_id: project_id.clone(),
        environment_id: environment_id.clone(),
    })?;
    match response {
        ControllerAdminResponse::EnvironmentConnection { connection }
            if connection.resources.owner_id == *project_id
                && connection.resources.environment_id == *environment_id =>
        {
            Ok(*connection)
        }
        _ => Err(HostControlError::invalid(
            "selected environment is unavailable; run spacesuit launch",
        )
        .into()),
    }
}

/// Prepare local inputs, submit one launch, and return connection facts. The
/// Controller owns the operation and resources even if this client disconnects.
pub(crate) fn launch_through_runtime(
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: EnvironmentInstanceId,
    rebuild: bool,
    desktop_public_key: String,
    wait_for_services: bool,
    progress: Option<LaunchProgressObserver>,
) -> Result<LaunchCompletion<DockerResourceSet>, CommandError> {
    LaunchStage::CheckingRuntime.report(progress.as_ref());
    let store = OperationsStore::for_current_user()?;
    let environment_set = store.lock_environment_set()?;
    let runtime = runtime_for_configuration(&store, &configuration)?;
    if !rebuild {
        let system = spacesuit_provider_docker::DockerRadioSystem::open(
            runtime.target.clone(),
            super::radio::radio_system_root()?,
        )?;
        if let Some(launched) = launch_with_current_inputs(
            &system,
            project_root,
            &configuration,
            &runtime,
            &environment_instance,
            &desktop_public_key,
            wait_for_services,
            progress.as_ref(),
            |configuration| {
                super::radio::ensure_project_for_launch(configuration, configuration.project_id())
            },
        )? {
            publish_compose_environment(project_root, launched.resources())?;
            return Ok(launched);
        }
    }
    let (project, system) = prepare_registered_project(
        project_root,
        configuration,
        &runtime,
        rebuild,
        progress.as_ref(),
        || {
            let (system, capability) = registration_runtime(&runtime)?;
            Ok((capability.installation_quota, system))
        },
    )?;
    let launched = launch_prepared_project(
        &system,
        &store,
        environment_set,
        &runtime,
        project,
        environment_instance,
        rebuild,
        desktop_public_key,
        wait_for_services,
        progress.as_ref(),
        |configuration| {
            super::radio::ensure_project_for_launch(configuration, configuration.project_id())
        },
    )?;
    publish_compose_environment(project_root, launched.resources())?;
    Ok(launched)
}

/// Compare freshly selected local inputs without provider discovery or a new
/// registration. An equal stopped environment reuses its accepted preparation.
fn capture_current_inputs(
    root: &Path,
    configuration: &ConfigurationDocument,
) -> Result<spacesuit_core::projections::CurrentProjectionInputs, CommandError> {
    let mut manager = NativeConfiguredSecretManager::new(configuration);
    Ok(
        spacesuit_core::projections::capture_current_projection_inputs(
            configuration,
            root,
            &mut manager,
        )?,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "Keep the shared launch inputs and provider enrollment callback explicit."
)]
fn launch_with_current_inputs<C: ControllerAdministration>(
    system: &C,
    root: &Path,
    configuration: &ConfigurationDocument,
    runtime: &NamedRuntime<<C::ResourceSet as RuntimeResources>::Target>,
    instance: &EnvironmentInstanceId,
    public_key: &str,
    wait_for_services: bool,
    progress: Option<&LaunchProgressObserver>,
    enroll_radio: impl FnOnce(&ConfigurationDocument) -> Result<(), CommandError>,
) -> Result<Option<LaunchCompletion<C::ResourceSet>>, CommandError> {
    use spacesuit_core::host_control::HostControlErrorCode;
    use spacesuit_runtime::{
        ControllerAdminRequest, ControllerAdminResponse, PreparedInputComparisonOutcome,
    };
    LaunchStage::ComparingInputs.report(progress);
    let inputs = capture_current_inputs(root, configuration)?;
    let project = Id::new(configuration.project_id())?;
    let response = match system.controller_admin(&ControllerAdminRequest::ComparePreparedInputs {
        runtime_id: runtime.runtime_id.clone(),
        project_id: project.clone(),
        environment_instance: instance.clone(),
        identity: DevContainerAttachIdentity::for_project_root(root)?,
        auto_update: configuration.project_registration_auto_update(),
        desktop_public_key: Some(public_key.to_owned()),
        prepared_input_reference: None,
        nonsecret_input_fingerprint: inputs.nonsecret_input_fingerprint,
        private_input_digest: inputs.private_input_digest,
    }) {
        Ok(response) => response,
        Err(error) if error.code == HostControlErrorCode::BackendFailure => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let ControllerAdminResponse::PreparedInputsCompared {
        outcome,
        prepared_input_reference,
        connection,
        collaboration_configuration_required,
    } = response
    else {
        if matches!(
            response,
            ControllerAdminResponse::Failed {
                failure:
                    spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable,
            }
        ) {
            return Ok(None);
        }
        return Err(
            HostControlError::backend_rejected("Controller input comparison was rejected").into(),
        );
    };
    if !collaboration_configuration_required
        && (outcome != PreparedInputComparisonOutcome::Equal
            || connection.is_none()
            || configuration.collaboration().enabled)
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    if outcome != PreparedInputComparisonOutcome::Equal {
        if prepared_input_reference.is_some() || connection.is_some() {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        return Ok(None);
    }
    let reference =
        prepared_input_reference.ok_or_else(HostControlError::provider_contract_mismatch)?;
    if let Some(connection) = &connection {
        let environment = Id::new(derive_environment_id(project.as_str(), instance)?)?;
        if connection.resources.project_id() != &project
            || connection.resources.environment_id() != &environment
            || connection.resources.target_fingerprint() != runtime.target.fingerprint()
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
    }
    LaunchStage::CheckingHub.report(progress);
    enroll_radio(configuration)?;
    let launched = if let Some(connection) = connection {
        LaunchCompletion::Ready(*connection)
    } else {
        launch_registered_completion(
            system,
            &project,
            instance,
            public_key.to_owned(),
            Some(reference),
            wait_for_services || configuration.collaboration().enabled,
            progress,
        )?
    };
    if collaboration_configuration_required && matches!(launched, LaunchCompletion::Ready(_)) {
        LaunchStage::ConfiguringCollaboration.report(progress);
        super::collaboration::configure(system, configuration)?;
    }
    Ok(Some(launched))
}

fn open_exec_on<C: ControllerAdministration, S>(
    system: &C,
    request: spacesuit_runtime::ControllerAdminRequest<C::ResourceSet>,
    target_fingerprint: &Digest,
    mut open: impl FnMut(
        &spacesuit_core::backend::AppServerRequest<C::ResourceSet>,
    ) -> Result<Option<S>, CommandError>,
    configure: impl FnOnce(bool) -> Result<(), CommandError>,
    launch: impl FnOnce(
        Option<Id>,
    ) -> Result<
        spacesuit_core::backend::AppServerRequest<C::ResourceSet>,
        CommandError,
    >,
) -> Result<S, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse, ExecInputSelection};
    let ControllerAdminRequest::OpenExec {
        project_id,
        environment_instance,
        selection,
        ..
    } = &request
    else {
        return Err(HostControlError::provider_contract_mismatch().into());
    };
    let current = matches!(selection, ExecInputSelection::CurrentInputs { .. });
    let applied = matches!(selection, ExecInputSelection::Applied { .. });
    let environment = Id::new(derive_environment_id(
        project_id.as_str(),
        environment_instance,
    )?)?;
    let validate = |target: &spacesuit_core::backend::AppServerRequest<C::ResourceSet>| {
        if target.resources.project_id() != project_id
            || target.resources.environment_id() != &environment
            || target.resources.environment_instance_id() != environment_instance
            || target.resources.target_fingerprint() != target_fingerprint
            || target.process_generation == 0
        {
            Err(HostControlError::provider_contract_mismatch())
        } else {
            Ok(())
        }
    };
    let response = match system.controller_admin(&request) {
        Ok(ControllerAdminResponse::Failed {
            failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable,
        }) => None,
        Err(error)
            if error.code == spacesuit_core::host_control::HostControlErrorCode::BackendFailure
                && error.retryable =>
        {
            None
        }
        Ok(response) => Some(response),
        Err(error) => return Err(error.into()),
    };
    let reference = match response {
        Some(ControllerAdminResponse::ExecHandoff {
            target,
            prepared_input_reference,
            collaboration_configuration_required,
        }) => {
            validate(&target)?;
            if current {
                configure(collaboration_configuration_required)?;
            }
            if let Some(stream) = open(&target)? {
                return Ok(stream);
            }
            Some(prepared_input_reference)
        }
        Some(ControllerAdminResponse::ExecConfigurationMismatch {}) if current => None,
        Some(ControllerAdminResponse::ExecNotReady {
            prepared_input_reference,
        }) => prepared_input_reference,
        None => None,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    if applied {
        return Err(HostControlError::invalid(
            "the selected environment is not ready for execution",
        )
        .into());
    }
    let target = launch(reference)?;
    validate(&target)?;
    open(&target)?.ok_or_else(|| {
        HostControlError::invalid("the launched environment did not start execution").into()
    })
}

#[allow(clippy::too_many_arguments)] // One prepared native invocation and its selected Controller.
fn launch_prepared_project<C: ControllerAdministration>(
    system: &C,
    store: &OperationsStore,
    environment_set: EnvironmentSetGuard,
    runtime: &NamedRuntime<<C::ResourceSet as RuntimeResources>::Target>,
    project: spacesuit_runtime::PreparedProject,
    environment_instance: EnvironmentInstanceId,
    rebuild: bool,
    desktop_public_key: String,
    wait_for_services: bool,
    progress: Option<&LaunchProgressObserver>,
    enroll_radio: impl FnOnce(&ConfigurationDocument) -> Result<(), CommandError>,
) -> Result<LaunchCompletion<C::ResourceSet>, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, PreparedLaunch};
    LaunchStage::RegisteringProject.report(progress);
    let checked = system.controller_admin(&ControllerAdminRequest::CheckProjectName {
        project_id: Id::new(project.configuration.project_id())?,
        identity: project.dev_container_attach.clone(),
    })?;
    if !matches!(
        checked,
        spacesuit_runtime::ControllerAdminResponse::ProjectNameAvailable
    ) {
        return Err(HostControlError::backend_rejected(
            "Controller could not verify the project name",
        )
        .into());
    }
    LaunchStage::CheckingHub.report(progress);
    enroll_radio(&project.configuration)?;
    // A new collaboration payload still needs its existing native publication.
    let wait_for_services = wait_for_services || project.configuration.collaboration().enabled;
    let invocation = Digest::of_text(&format!("{}:{}", std::process::id(), Timestamp::now()));
    let key = Id::new(format!("launch-{}", &invocation.as_str()[7..39]))?;
    let environment_id = Id::new(derive_environment_id(
        project.configuration.project_id(),
        &environment_instance,
    )?)?;
    let response = initial_runtime_launch_response(
        system,
        &key,
        &ControllerAdminRequest::LaunchPrepared {
            wait_for_services,
            observe_progress: progress.is_some(),
            launch: Box::new(PreparedLaunch {
                project: project.clone(),
                environment_instance,
                idempotency_key: key.clone(),
                rebuild,
                cleanup: None,
                desktop_public_key: Some(desktop_public_key.trim().to_owned()),
                source_ref: None,
            }),
        },
        progress,
    )?;
    let receipt = match &response {
        spacesuit_runtime::ControllerAdminResponse::Launch { receipt, .. }
        | spacesuit_runtime::ControllerAdminResponse::LaunchProgress { receipt, .. } => {
            Some(receipt)
        }
        spacesuit_runtime::ControllerAdminResponse::WorkspaceReady { workspace } => {
            Some(&workspace.receipt)
        }
        _ => None,
    };
    if !receipt.is_some_and(|receipt| {
        receipt.idempotency_key == key
            && receipt.project_id.as_str() == project.configuration.project_id()
    }) {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    spacesuit_runtime::registration::save_registration(
        store,
        runtime,
        Id::new(project.configuration.project_id())?,
    )?;
    drop(environment_set);
    let launched = await_launch_completion(
        system,
        key,
        environment_id,
        response,
        wait_for_services,
        progress,
    )?;
    if matches!(launched, LaunchCompletion::Ready(_)) {
        LaunchStage::ConfiguringCollaboration.report(progress);
        super::collaboration::configure(system, &project.configuration)?;
    }
    Ok(launched)
}

fn initial_runtime_launch_response<C: ControllerAdministration>(
    system: &C,
    key: &Id,
    request: &spacesuit_runtime::ControllerAdminRequest<C::ResourceSet>,
    progress: Option<&LaunchProgressObserver>,
) -> Result<spacesuit_runtime::ControllerAdminResponse<C::ResourceSet>, HostControlError> {
    use spacesuit_core::host_control::HostControlErrorCode;
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    LaunchStage::PreparingWorkspace.report(progress);
    let response = match progress {
        Some(observer) => system.controller_admin_with_progress(request, observer.clone()),
        None => system.controller_admin(request),
    };
    match response {
        Ok(response) => Ok(response),
        Err(error)
            if matches!(
                error.code,
                HostControlErrorCode::BackendFailure | HostControlErrorCode::PartialState
            ) =>
        {
            // A lost reply does not prove rejection. Reconcile the original
            // operation once without resending its admission request.
            match system.controller_admin(&ControllerAdminRequest::QueryLaunch {
                idempotency_key: key.clone(),
                observe_progress: progress.is_some(),
            }) {
                Ok(ControllerAdminResponse::Launch {
                    receipt,
                    connection,
                }) => {
                    if receipt.idempotency_key != *key {
                        return Err(HostControlError::provider_contract_mismatch());
                    }
                    Ok(ControllerAdminResponse::Launch {
                        receipt,
                        connection,
                    })
                }
                Ok(ControllerAdminResponse::LaunchProgress {
                    receipt,
                    progress: sample,
                }) if progress.is_some() => {
                    if receipt.idempotency_key != *key {
                        return Err(HostControlError::provider_contract_mismatch());
                    }
                    Ok(ControllerAdminResponse::LaunchProgress {
                        receipt,
                        progress: sample,
                    })
                }
                _ => Err(error),
            }
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn await_runtime_launch<C: ControllerAdministration>(
    system: &C,
    key: Id,
    environment_id: Id,
    response: spacesuit_runtime::ControllerAdminResponse<C::ResourceSet>,
) -> Result<spacesuit_runtime::LaunchedEnvironment<C::ResourceSet>, CommandError> {
    await_launch_completion(system, key, environment_id, response, true, None)?.ready()
}

pub(crate) enum LaunchCompletion<R: RuntimeResources> {
    Ready(spacesuit_runtime::LaunchedEnvironment<R>),
    Workspace(spacesuit_runtime::WorkspaceReady<R>),
}

impl<R: RuntimeResources> LaunchCompletion<R> {
    pub(crate) fn resources(&self) -> &R {
        match self {
            Self::Ready(environment) => &environment.resources,
            Self::Workspace(workspace) => &workspace.resources,
        }
    }

    pub(crate) fn ready(self) -> Result<spacesuit_runtime::LaunchedEnvironment<R>, CommandError> {
        match self {
            Self::Ready(environment) => Ok(environment),
            Self::Workspace(_) => Err(HostControlError::provider_contract_mismatch().into()),
        }
    }
}

pub(crate) fn await_launch_completion<C: ControllerAdministration>(
    system: &C,
    key: Id,
    environment_id: Id,
    mut response: spacesuit_runtime::ControllerAdminResponse<C::ResourceSet>,
    wait_for_services: bool,
    progress: Option<&LaunchProgressObserver>,
) -> Result<LaunchCompletion<C::ResourceSet>, CommandError> {
    use spacesuit_core::runtime_control::{FreshOutcome, RuntimeControllerControlFailure};
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    loop {
        if let ControllerAdminResponse::WorkspaceReady { workspace } = response {
            if wait_for_services
                || workspace.receipt.outcome != FreshOutcome::Pending
                || workspace.receipt.idempotency_key != key
                || workspace.receipt.project_id != *workspace.resources.project_id()
                || workspace.receipt.environment_id.as_ref() != Some(&environment_id)
                || workspace.resources.environment_id() != &environment_id
                || workspace.environment_generation == 0
                || !workspace.resources.running()
                || workspace.resources.defers_runtime_activation()
                || workspace.resources.requires_native_lifecycle()
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            if let Some(observer) = progress {
                observer(None);
            }
            return Ok(LaunchCompletion::Workspace(*workspace));
        }
        let mut observed = None;
        let (receipt, connection) = match response {
            ControllerAdminResponse::Launch {
                receipt,
                connection,
            } => (receipt, connection),
            ControllerAdminResponse::LaunchProgress {
                receipt,
                progress: sample,
            } => {
                if progress.is_none()
                    || receipt.outcome != FreshOutcome::Pending
                    || sample.is_some_and(|sample| !sample.is_valid())
                {
                    return Err(HostControlError::provider_contract_mismatch().into());
                }
                observed = Some(sample);
                (receipt, None)
            }
            response => {
                let category = match response {
                    ControllerAdminResponse::Failed { failure } => match failure {
                        RuntimeControllerControlFailure::Invalid => "failed-invalid",
                        RuntimeControllerControlFailure::Unavailable => "failed-unavailable",
                    },
                    _ => "unexpected-response",
                };
                return Err(HostControlError::backend_rejected(format!(
                    "Controller launch status failed: response={category} request={}",
                    Digest::of_text(key.as_str()),
                ))
                .into());
            }
        };
        if receipt.idempotency_key != key
            || receipt
                .environment_id
                .as_ref()
                .is_some_and(|id| *id != environment_id)
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        if let (Some(observer), Some(sample)) = (progress, observed) {
            observer(sample);
        }
        match receipt.outcome {
            FreshOutcome::Created => {
                if let Some(connection) = connection {
                    if connection.resources.environment_id() != &environment_id {
                        return Err(HostControlError::provider_contract_mismatch().into());
                    }
                    if let Some(observer) = progress {
                        observer(None);
                    }
                    return Ok(LaunchCompletion::Ready(*connection));
                }
            }
            FreshOutcome::Pending => std::thread::sleep(Duration::from_secs(1)),
            FreshOutcome::Failed | FreshOutcome::Uncertain => {
                return Err(HostControlError::backend_rejected(format!(
                    "Environment launch did not complete ({:?}): {}. Correct the cause and launch again, or remove the selected environment.",
                    receipt.error_code,
                    receipt.diagnostic.as_deref().unwrap_or("no further diagnostic was provided"),
                )).into());
            }
        }
        response = system.controller_admin(&ControllerAdminRequest::QueryLaunch {
            idempotency_key: key.clone(),
            observe_progress: progress.is_some(),
        })?;
    }
}

fn launch_registered_with_reference<C: ControllerAdministration>(
    system: &C,
    project: &Id,
    instance: &EnvironmentInstanceId,
    public_key: String,
    prepared_input_reference: Option<Id>,
) -> Result<spacesuit_runtime::LaunchedEnvironment<C::ResourceSet>, CommandError> {
    launch_registered_completion(
        system,
        project,
        instance,
        public_key,
        prepared_input_reference,
        true,
        None,
    )?
    .ready()
}

fn launch_registered_completion<C: ControllerAdministration>(
    system: &C,
    project: &Id,
    instance: &EnvironmentInstanceId,
    public_key: String,
    prepared_input_reference: Option<Id>,
    wait_for_services: bool,
    progress: Option<&LaunchProgressObserver>,
) -> Result<LaunchCompletion<C::ResourceSet>, CommandError> {
    let invocation = Digest::of_text(&format!("{}:{}", std::process::id(), Timestamp::now()));
    let key = Id::new(format!("launch-{}", &invocation.as_str()[7..39]))?;
    let environment = Id::new(derive_environment_id(project.as_str(), instance)?)?;
    let response = initial_runtime_launch_response(
        system,
        &key,
        &spacesuit_runtime::ControllerAdminRequest::LaunchRegistered {
            wait_for_services,
            observe_progress: progress.is_some(),
            project_id: project.clone(),
            environment_instance: instance.clone(),
            idempotency_key: key.clone(),
            desktop_public_key: Some(public_key),
            prepared_input_reference,
        },
        progress,
    )?;
    if let spacesuit_runtime::ControllerAdminResponse::EnvironmentConnection { connection } =
        response
    {
        if connection.resources.project_id() != project
            || connection.resources.environment_id() != &environment
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        return Ok(LaunchCompletion::Ready(*connection));
    }
    let receipt = match &response {
        spacesuit_runtime::ControllerAdminResponse::Launch { receipt, .. }
        | spacesuit_runtime::ControllerAdminResponse::LaunchProgress { receipt, .. } => {
            Some(receipt)
        }
        spacesuit_runtime::ControllerAdminResponse::WorkspaceReady { workspace } => {
            Some(&workspace.receipt)
        }
        _ => None,
    };
    if !receipt
        .is_some_and(|receipt| receipt.project_id == *project && receipt.idempotency_key == key)
    {
        return Err(HostControlError::backend_rejected(
            "Controller could not launch the registered project",
        )
        .into());
    }
    await_launch_completion(
        system,
        key,
        environment,
        response,
        wait_for_services,
        progress,
    )
}

pub(crate) struct NativeLaunch<P: spacesuit_core::backend::RuntimeProvider> {
    pub environment: LaunchCompletion<P::ResourceSet>,
    pub provider: P,
}

fn pending_workspace<C: ControllerAdministration>(
    system: &C,
    project: &Id,
    instance: &EnvironmentInstanceId,
    target: &Digest,
) -> Result<Option<C::ResourceSet>, CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    let response = match system.controller_admin(&ControllerAdminRequest::PendingWorkspace {
        project_id: project.clone(),
        environment_instance: instance.clone(),
    }) {
        Ok(response) => response,
        // No command has been sent. The ordinary launch path still performs
        // its own admission and ownership checks; this is not proof of absence.
        Err(error)
            if error.code == spacesuit_core::host_control::HostControlErrorCode::BackendFailure =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    match response {
        ControllerAdminResponse::NoPendingWorkspace => Ok(None),
        ControllerAdminResponse::WorkspaceReady { workspace }
            if workspace.receipt.outcome
                == spacesuit_core::runtime_control::FreshOutcome::Pending
                && workspace.receipt.project_id == *project
                && workspace.resources.project_id() == project
                && workspace.resources.environment_instance_id() == instance
                && workspace.receipt.environment_id.as_ref()
                    == Some(workspace.resources.environment_id())
                && workspace.resources.target_fingerprint() == target
                && workspace.resources.running()
                && !workspace.resources.defers_runtime_activation()
                && !workspace.resources.requires_native_lifecycle() =>
        {
            Ok(Some(workspace.resources))
        }
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub(crate) fn pending_docker_workspace(
    project: &Id,
    instance: &EnvironmentInstanceId,
) -> Result<Option<(DockerResourceSet, DockerFoundationProvider)>, CommandError> {
    let runtime = runtime_for_project(project)?;
    let system = system_for_project(project)?;
    let resources = pending_workspace(&system, project, instance, runtime.target.fingerprint())?;
    Ok(resources.map(|resources| (resources, DockerFoundationProvider::new(runtime.target))))
}

pub(crate) enum NativeEnvironment {
    Docker(Box<NativeLaunch<DockerFoundationProvider>>),
    Kubernetes(Box<NativeLaunch<spacesuit_provider_kubernetes::KubernetesRuntimeProvider>>),
}

pub(crate) fn launch_registered(
    project: &Id,
    instance: &EnvironmentInstanceId,
    public_key: String,
    wait_for_services: bool,
    progress: Option<LaunchProgressObserver>,
) -> Result<NativeEnvironment, CommandError> {
    LaunchStage::CheckingRuntime.report(progress.as_ref());
    let mut timing =
        spacesuit_core::backend::RuntimePhaseTiming::new(project, "native.saved-runtime-selection");
    if let Some(runtime) = kubernetes::for_project(project)? {
        timing.next("native.runtime-connect");
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        timing.next("native.controller-launch");
        let environment = launch_registered_completion(
            &system,
            project,
            instance,
            public_key,
            None,
            wait_for_services,
            None,
        )?;
        timing.next("native.provider-construction");
        Ok(NativeEnvironment::Kubernetes(Box::new(NativeLaunch {
            environment,
            provider: kubernetes::provider(&system)?,
        })))
    } else {
        let runtime = runtime_for_project(project)?;
        let (system, _) = registration_runtime(&runtime)?;
        Ok(NativeEnvironment::Docker(Box::new(NativeLaunch {
            environment: launch_registered_completion(
                &system,
                project,
                instance,
                public_key,
                None,
                wait_for_services,
                progress.as_ref(),
            )?,
            provider: DockerFoundationProvider::new(runtime.target),
        })))
    }
}

pub(crate) fn activate_fresh_or_retained_locked(
    environment_set: &EnvironmentSetGuard,
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
    fresh: Option<super::fresh::FreshOperation>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let project_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(derive_environment_id(
        configuration.project_id(),
        environment_instance,
    )?)?;
    let result = activate_network_environment(
        environment_set,
        project_root,
        configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
        fresh,
    );
    if result.is_err() {
        let store = OperationsStore::for_current_user()?;
        if let Some(mut state) = store.read_environment(&project_id, &environment_id)? {
            let mut record = load_docker_operation_record(&store, &state)?;
            if let Some(admission) = &mut record.network_recovery {
                let mut provider = DockerFoundationProvider::new(record.target.clone());
                // Before effects, the original cutoff remains applicable. Once
                // verification has started, settle the attempted boot as well.
                if state.lifecycle != LifecycleState::Stopped {
                    provider
                        .halt_network_recovery(&record.resources, admission)
                        .map_err(provider_failure)?;
                }
                let observed = provider.observe_cleanup_resources(&record.resources);
                let lifecycle = match observed {
                    Ok(observed) => {
                        let stopped = !observed.running
                            && observed
                                .private_engine
                                .as_ref()
                                .is_none_or(|engine| !engine.running);
                        record.replace_resources(observed)?;
                        if stopped {
                            LifecycleState::Stopped
                        } else {
                            LifecycleState::Failed
                        }
                    }
                    Err(_) => LifecycleState::Failed,
                };
                persist_docker_operation_state(&store, &mut state, &record, lifecycle)?;
            }
        }
    }
    result
}

fn activate_network_environment(
    _environment_set: &EnvironmentSetGuard,
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
    mut fresh: Option<super::fresh::FreshOperation>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    validate_activation_configuration(&configuration, rebuild)?;
    if !configuration.network_control_enabled() {
        return Err(HostControlError::invalid(
            "default-allow lifecycle belongs to the Runtime Controller",
        )
        .into());
    }
    let runtime = runtime_for_configuration(&OperationsStore::for_current_user()?, &configuration)?;
    let target = runtime.target.clone();
    let mut runtime_security = configured_runtime_security(&configuration, &target)?;
    let private_engine_plan = configured_private_engine_plan(&configuration)?;
    let local_project_root = fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    let mut provider = DockerFoundationProvider::new(target.clone());
    let PreparedRuntimeProjections {
        plan,
        projections,
        git_context_credential_ids,
        discovery,
    } = prepare_runtime_projections::<_, CommandError>(
        &mut provider,
        &configuration,
        &local_project_root,
        None,
    )?;
    let projection_sources_digest = projection_sources_digest(&configuration, &projections)?;
    let registration_inputs = (configuration.project_registration_auto_update() && fresh.is_none())
        .then(|| projections.clone());
    let PreparedProjectionSet {
        mounts: projection_mounts,
        environment: projection_environment,
        files: projection_files,
        context_injection,
        mut forwarded_secrets,
        authentication,
        managed_codex_requirements,
    } = projections;
    let live_authentication = authentication
        .as_ref()
        .is_some_and(|intent| intent.delivery() == AuthenticationDelivery::Live);
    let mut authentication = match authentication {
        Some(intent) => match capture_authentication(intent, None) {
            AuthenticationCapture::Available(snapshot) => Some(snapshot),
            AuthenticationCapture::Unavailable(_) => {
                return Err(ProjectionError::authentication_unavailable().into());
            }
        },
        None => None,
    };
    let registered_workspace = prepare_workspace(&configuration, &plan)?;
    let workspace = registered_workspace.clone().with_source_ref(
        fresh
            .as_ref()
            .and_then(|operation| operation.claim.source_ref.as_ref()),
    )?;
    spacesuit_provider_docker::lifecycle::configure_workspace_credentials(
        &mut provider,
        &workspace,
        &projection_files,
        &mut forwarded_secrets,
    )?;
    for credential_id in &git_context_credential_ids {
        if let Some(position) = forwarded_secrets
            .iter()
            .position(|secret| secret.projection_id().as_str() == credential_id.as_str())
        {
            let _ = forwarded_secrets.remove(position);
        }
    }
    if !forwarded_secrets.is_empty() {
        return Err(ProjectionError::contract(
            "an opaque forwarded secret has no selected runtime consumer",
        )
        .into());
    }
    let environment = prepare_environment_instance(&configuration, &plan, environment_instance)?;
    let owner_id = Id::new(configuration.project_id())?;
    let environment_id = Id::new(environment.environment_id())?;
    let store = OperationsStore::for_current_user()?;
    let mut prior_state = store.read_environment(&owner_id, &environment_id)?;
    let mut prior_operation_record = prior_docker_operation_record(&store, prior_state.as_ref())?;
    if let Some(record) = &prior_operation_record
        && record.network_recovery.is_some()
    {
        if rebuild
            || record.configuration_digest != *configuration.configuration_digest()
            || record.target != target
            || record.projection_sources_digest.as_ref() != Some(&projection_sources_digest)
        {
            return Err(HostControlError::invalid(
                "network recovery requires the unchanged admitted configuration and inputs",
            )
            .into());
        }
        let _ = record.recovery_enforcement(LifecycleState::Starting, &current_timestamp())?;
    }
    let local_fresh_claim = if fresh.is_none() {
        prior_operation_record
            .as_ref()
            .and_then(|record| record.fresh_claim.as_ref())
            .map(|claim| {
                super::fresh::FreshOperation::local_recovery_claim(claim, target.fingerprint())
            })
            .transpose()?
    } else {
        None
    };
    if let Some(claim) = &local_fresh_claim {
        // Interrupted local completion retains the original realization.
        // Observe it before provisioning; an
        // absent or changed owned scope requires separate reconciliation.
        let prior = prior_operation_record
            .as_ref()
            .expect("claim came from the prior record");
        let request = DockerFoundationRequest::Inspect(prior.resources.clone()).bind(
            &target,
            &plan,
            claim.operation_id.clone(),
            claim.creation_idempotency_key.clone(),
        )?;
        let response = provider.invoke(request).map_err(provider_failure)?;
        let observed = workspace_response(accept_foundation_response(response)?)?;
        if !compute_instance_was_reused(&prior.resources, &observed)
            || !codex_state_was_reused(&prior.resources, &observed)
            || prior.resources.workspace_id != observed.workspace_id
            || prior.resources.volume_ownership != observed.volume_ownership
        {
            return Err(HostControlError::destructive_refused().into());
        }
    }
    if let Some(record) = prior_operation_record.as_mut()
        && record.resources.pending_storage_predecessor.is_some()
    {
        let resources = provider
            .complete_storage_transfer(&record.resources)
            .map_err(provider_failure)?;
        record.replace_resources(resources)?;
        let state = prior_state
            .as_mut()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let lifecycle = state.lifecycle;
        persist_docker_operation_state(&store, state, record, lifecycle)?;
    }
    validate_radio_relaunch_transition(
        configuration.radio_enabled(),
        prior_operation_record.as_ref(),
    )?;
    let creation_nonce = creation_nonce(
        &owner_id,
        &environment_id,
        workspace.workspace_id(),
        target.fingerprint(),
    )?;
    let (image, codex_image_refresh_allowed) = prepare_project_image::<CommandError>(
        &local_project_root,
        &configuration,
        &target,
        discovery.architecture(),
        rebuild,
    )?;
    if prior_operation_record.as_ref().is_some_and(|record| {
        record.network_recovery.is_some() && record.resources.image.digest() != image.digest()
    }) {
        return Err(HostControlError::invalid(
            "network recovery requires the admitted image and Codex release",
        )
        .into());
    }
    if let Some(mut projections) = registration_inputs {
        // Reuse this launch's capture and image. Registration neither reads
        // credentials again nor changes the currently running environment.
        let (system, capability) = registration_runtime(&runtime)?;
        let workspace_credential = registered_workspace
            .remote_intent()
            .and_then(|intent| intent.repository().credential_handle());
        projections.forwarded_secrets.retain(|secret| {
            !git_context_credential_ids.contains(secret.projection_id().as_str())
                || Some(secret.projection_id().as_str()) == workspace_credential
        });
        projections.authentication = None;
        let project = spacesuit_runtime::PreparedProject {
            prepared_input_reference: Some(
                spacesuit_runtime::PreparedProject::new_input_reference()?,
            ),
            runtime_id: capability.runtime_id,
            target_fingerprint: target.fingerprint().clone(),
            configuration: configuration.clone(),
            plan_fingerprint: plan.fingerprint().clone(),
            plan: plan.clone(),
            image: image.clone(),
            image_root_layout: None,
            codex_image_refresh_allowed,
            workspace: registered_workspace,
            projections,
            codex_egress: None,
            authentication: if live_authentication {
                None
            } else {
                authentication.clone()
            },
            dev_container_attach: DevContainerAttachIdentity::for_project_root(project_root)?,
            project_quota: capability.installation_quota,
        };
        project.validate(&project.runtime_id, &target)?;
        publish_registered_project(&system, &store, &runtime, project, |configuration| {
            super::radio::ensure_project_for_launch(configuration, configuration.project_id())
        })?;
    }
    // A CLI upgrade does not recreate an unchanged retained container solely
    // to install the newly qualified default policy. Rebuilds opt into it.
    if !rebuild
        && fresh.is_none()
        && local_fresh_claim.is_none()
        && let (Some(state), Some(record)) = (&prior_state, &prior_operation_record)
        && matches!(
            state.lifecycle,
            LifecycleState::Ready | LifecycleState::Stopped
        )
        && record.configuration_digest == *configuration.configuration_digest()
        && record
            .retained_network_resources(&target, environment_instance)
            .is_some()
        && record.resources.image.digest() == image.digest()
        && record.projection_sources_digest.as_ref() == Some(&projection_sources_digest)
    {
        preserve_retained_seccomp(&mut runtime_security, &record.resources.runtime_security);
    }
    if fresh.is_none()
        && let Some(record) = prior_operation_record.as_ref()
    {
        retire_interrupted_launch_registration(record, &image, |record| {
            let observed = provider
                .observe_cleanup_resources(&record.resources)
                .map_err(provider_failure)?;
            super::radio::unregister_controller_before_replacement(
                record.environment_generation(),
                &observed,
            )
        })?;
    }
    let private_engine_enabled = private_engine_plan.is_some();
    let (plans, services) = {
        let authentication_mode = authentication
            .as_ref()
            .ok_or_else(ProjectionError::authentication_unavailable)?
            .codex_authentication_mode()?;
        let codex_egress = resolve_active_codex_egress(&configuration, authentication_mode)?;
        // The selected project image contains the nftables/iproute2 surface
        // used by the short-lived network setup container.
        let policy_report = plan.policy_report(current_timestamp(), &[])?;
        let mut governed_origins = vec![GovernedOrigin {
            origin_id: NetworkId::new("primary-runtime")?,
            class: OriginClass::PrimaryRuntime,
            provider: NetworkProvider::Docker,
            ownership_id: NetworkId::new(owner_id.as_str())?,
            control_handle: NetworkId::new(environment_id.as_str())?,
        }];
        if private_engine_enabled {
            governed_origins.push(GovernedOrigin {
                origin_id: NetworkId::new("private-engine-workload")?,
                class: OriginClass::PrivateEngineWorkload,
                provider: NetworkProvider::Docker,
                ownership_id: NetworkId::new(owner_id.as_str())?,
                control_handle: NetworkId::new(environment_id.as_str())?,
            });
        }
        let mut plans = compile_network_control(
            &configuration,
            &plan,
            NetworkCompilationInputs {
                policy_report: &policy_report,
                governed_origins,
                interface_inventory_digest: local_interface_inventory_digest(),
                installer_image_digest: image.digest(),
                codex_egress,
                remote_transport:
                    RemoteAppServerTransport::AuthenticatedHostLoopbackRelayToInContainerLoopback,
                private_control_ingress: private_control_ingress.clone(),
            },
        )?;
        let services = if let Some(admission) = prior_operation_record
            .as_ref()
            .and_then(|record| record.network_recovery.as_ref())
        {
            plans.retain_admitted_policy(&admission.policy)?;
            HostPolicyServices::restore(&plans.policy, &admission.services)?
        } else {
            HostPolicyServices::start(&plans.policy)?
        };
        (plans, services)
    };
    let plan_fingerprint = plans.policy.input.plan_fingerprint.clone();
    let supervisor_identity = image.admission_supervisor_identity();
    // Strong-mode admission may inspect auth kind, but live delivery never seeds
    // or replaces the mounted file with a snapshot.
    if live_authentication {
        authentication = None;
    }
    let ensure = EnsureWorkspaceRequest::new(
        owner_id.clone(),
        environment_id.clone(),
        creation_nonce,
        image,
        environment.runtime_user(),
        workspace,
    )?
    .with_dev_container_attach(DevContainerAttachIdentity::for_project_root(project_root)?)
    .with_projections(projection_mounts, projection_environment)?;
    let mut ensure = configure_workspace_request(
        ensure,
        &configuration,
        &environment,
        &target,
        runtime_security,
        private_engine_plan,
        private_control_ingress.clone(),
    )?;
    if let Some(prior) = prior_operation_record.as_ref().filter(|record| {
        record.target == target
            && record.resources.environment_instance_id == *environment.instance_id()
            && record.resources.owner_id == owner_id
            && record.resources.environment_id == environment_id
    }) {
        ensure = ensure.with_prior_resources(prior.resources.clone());
        if rebuild {
            ensure = ensure.with_prior_replaceable_compute_ownership(
                prior.resources.container_ownership.clone(),
            );
        }
    }
    let mut journal = store.open_or_create_journal(&owner_id, &environment_id)?;
    if let Some(operation) = &mut fresh {
        operation.check_current_claim()?;
        if operation.claim.environment_id != environment_id
            || operation.claim.environment_instance_id != *environment_instance
            || operation.claim.project_id != owner_id
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        let source_prefix = format!("{}-source-", operation.claim.operation_id);
        let source_operation = Id::new(format!("{source_prefix}resolve"))?;
        if operation.workspace.is_none() {
            for record in journal.records() {
                if let JournalEvent::Intent { operation_id, .. } = &record.event
                    && operation_id.as_str().starts_with(&source_prefix)
                {
                    let settled_resolution = journal.records().iter().any(|terminal| matches!(&terminal.event, JournalEvent::Terminal { operation_id: completed, disposition: TerminalDisposition::Failed | TerminalDisposition::Succeeded } if completed == operation_id));
                    if !settled_resolution || operation_id == &source_operation {
                        return Err(HostControlError::backend_failure(true).into());
                    }
                }
            }
            journal.append(
                current_timestamp(),
                JournalEvent::Intent {
                    operation_id: source_operation.clone(),
                    idempotency_key: operation.claim.creation_idempotency_key.clone(),
                    intent_digest: operation.claim.request_digest.clone(),
                },
            )?;
        }
        let pinned = match provider.resolve_workspace_checkpoint(
            &ensure.clone().bind(
                &target,
                &plan,
                operation.claim.operation_id.clone(),
                operation.claim.creation_idempotency_key.clone(),
            )?,
            operation.workspace.as_ref(),
            true,
        ) {
            Ok(pinned) => pinned,
            Err(failure) => {
                if !failure.may_have_mutated && operation.workspace.is_none() {
                    journal.append(
                        current_timestamp(),
                        JournalEvent::Terminal {
                            operation_id: source_operation,
                            disposition: TerminalDisposition::Failed,
                        },
                    )?;
                }
                return Err(provider_failure(failure));
            }
        };
        operation.workspace = Some(pinned);
        operation.persist(&store, &mut journal)?;
        if !journal.records().iter().any(|record| matches!(&record.event, JournalEvent::Terminal { operation_id, .. } if operation_id == &source_operation)) {
            journal.append(current_timestamp(), JournalEvent::Terminal { operation_id: source_operation, disposition: TerminalDisposition::Succeeded })?;
        }
    }
    let (mut resources, network_services, network_admission) = {
        let observed_at = NetworkTimestamp::new(Timestamp::now().to_string())?;
        let admission_nonce_digest = Digest::of_json(&json!({
            "kind": "network-admission-nonce",
            "plan": &plan_fingerprint,
            "observedAt": observed_at,
        }))?;
        let tls_evidence_digest = Digest::of_json(&json!({
            "kind": "operational-tls-screen",
            "plan": &plan_fingerprint,
            "routes": plans.policy.input.codex_egress.routes(),
            "observedAt": observed_at,
        }))?;
        let mut request = EnsureNetworkedWorkspaceRequest::new(
            ensure,
            plans,
            services.binding().clone(),
            NetworkAdmissionEvidence {
                admission_nonce_digest,
                supervisor_identity_digest: supervisor_identity,
                tls_evidence_id: Id::new(format!(
                    "operational-tls-{}",
                    &tls_evidence_digest.as_str()[7..39]
                ))?,
                observed_at,
            },
        )?;
        request.retained_resources = prior_operation_record.as_ref().and_then(|record| {
            record
                .retained_network_resources(&target, environment.instance_id())
                .cloned()
        });
        request.recovery = prior_operation_record
            .as_ref()
            .is_some_and(|record| record.network_recovery.is_some());
        if request.recovery {
            persist_docker_operation_state(
                &store,
                prior_state
                    .as_mut()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
                prior_operation_record
                    .as_ref()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
                LifecycleState::Starting,
            )?;
        }
        let response = invoke_foundation_response(
            &mut provider,
            &mut journal,
            "ensure-networked-workspace",
            &plan,
            DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request)),
        )?;
        let checkpoint_failure = |resources: &DockerResourceSet| {
            checkpoint_failed_network_environment(
                &store,
                prior_state.as_ref(),
                prior_operation_record.as_ref(),
                &discovery,
                configuration.configuration_digest(),
                &plan,
                resources,
                fresh
                    .as_ref()
                    .map(|operation| &operation.claim)
                    .or(local_fresh_claim.as_ref()),
            )
        };
        if response.envelope.status == ProviderStatus::Partial
            && let DockerFoundationResponse::Workspace(resources) = &response.payload
        {
            let facts_digest = response.payload.facts_digest()?;
            if response.envelope.receipts.is_empty()
                || response
                    .envelope
                    .receipts
                    .iter()
                    .any(|receipt| receipt.facts_digest != facts_digest)
            {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            checkpoint_failure(resources)?;
        }
        let networked = networked_workspace_response(accept_foundation_response(response)?)?;
        let mut admission = AdmissionSupervisor::from_journal(journal.records());
        let operation_id = Id::new(format!(
            "open-network-admission-{}",
            journal.records().len()
        ))?;
        let resources_digest = Digest::of_json(&json!(networked.resources))?;
        journal.append(
            current_timestamp(),
            JournalEvent::Intent {
                operation_id: operation_id.clone(),
                idempotency_key: Id::new(format!("{operation_id}-key"))?,
                intent_digest: Digest::of_json(&json!(networked.receipt))?,
            },
        )?;
        let opened = provider.open_operational_network_admission(
            operation_id.clone(),
            &networked,
            services.health_handle(),
            &mut admission,
            &mut journal,
        );
        journal.append(
            current_timestamp(),
            JournalEvent::ProviderObserved {
                operation_id: operation_id.clone(),
                disposition: if opened.is_ok() {
                    ProviderDisposition::Succeeded
                } else {
                    ProviderDisposition::Partial
                },
                receipt_digest: Some(resources_digest),
            },
        )?;
        journal.append(
            current_timestamp(),
            JournalEvent::Terminal {
                operation_id,
                disposition: if opened.is_ok() {
                    TerminalDisposition::Succeeded
                } else {
                    TerminalDisposition::Partial
                },
            },
        )?;
        let resources = match opened {
            Ok(resources) => resources,
            Err(_) => {
                checkpoint_failure(&networked.resources)?;
                return Err(HostControlError::partial_state().into());
            }
        };
        (resources, Some(services), Some(admission))
    };
    if let Some(prior) = &mut prior_operation_record
        && compute_instance_was_reused(&prior.resources, &resources)
        && prior.projection_sources_digest.as_ref() != Some(&projection_sources_digest)
        && prior.codex_runtime.is_some()
    {
        // A Controller may have restarted the server since the saved record.
        // Discover its exact owned runtime/socket before requesting a stop.
        let inspection = invoke_foundation(
            &mut provider,
            &mut journal,
            "inspect-image-codex",
            &plan,
            DockerFoundationRequest::InspectCodex(resources.clone()),
        )?;
        let DockerFoundationResponse::CodexRuntime(runtime) = inspection.payload else {
            return Err(HostControlError::provider_contract_mismatch().into());
        };
        let instance = Id::new(format!("app-server-{environment_id}"))?;
        if let Some(process) = provider
            .discover_app_server(&resources, &instance, &runtime.runtime_digest)
            .map_err(provider_failure)?
        {
            prior.app_server_process_generation = Some(
                prior
                    .app_server_process_generation()
                    .unwrap_or(0)
                    .max(process.process_generation),
            );
            prior.set_codex_runtime(runtime.clone())?;
            prior.replace_resources(resources.clone())?;
            persist_docker_operation_state(
                &store,
                prior_state
                    .as_mut()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?,
                prior,
                LifecycleState::Ready,
            )?;
            let request = AppServerRequest::new(
                resources.clone(),
                instance,
                process.process_generation,
                runtime.runtime_digest.clone(),
            )?;
            invoke_foundation(
                &mut provider,
                &mut journal,
                "configuration-stop-app-server",
                &plan,
                DockerFoundationRequest::StopAppServer(request),
            )?;
        }
    }
    let prior_projection_files = prior_operation_record
        .as_ref()
        .map(|record| record.projection_files.as_slice())
        .unwrap_or_default();
    let projection_files = spacesuit_provider_docker::lifecycle::materialize_projections(
        &mut provider,
        &resources,
        prior_projection_files,
        projection_files,
        context_injection,
        managed_codex_requirements,
    )
    .map_err(provider_failure)?;

    let prior_authentication_source_version = prior_operation_record
        .as_ref()
        .filter(|record| {
            record.target == target
                && codex_state_was_reused(&record.resources, &resources)
                && prior_state.as_ref().is_some_and(|state| {
                    state.resources.iter().any(|resource| {
                        &resource.recorded_ownership == resources.codex_home_ownership()
                    })
                })
        })
        .and_then(|record| record.authentication_source_version.clone());
    let prior_codex_runtime = prior_operation_record
        .as_ref()
        .filter(|record| {
            record.target == target
                && compute_instance_was_reused(&record.resources, &resources)
                && record.resources.image.digest() == resources.image.digest()
        })
        .and_then(|record| record.codex_runtime.clone());
    let prior_app_server_process_generation = prior_operation_record
        .as_ref()
        .filter(|record| {
            record.target == target && compute_instance_was_reused(&record.resources, &resources)
        })
        .and_then(DockerOperationRecord::app_server_process_generation);
    let prior_codex_compatibility = prior_state
        .as_ref()
        .and_then(|state| state.codex.clone())
        .filter(|compatibility| {
            prior_codex_runtime
                .as_ref()
                .is_some_and(|runtime| compatibility_matches_runtime(compatibility, runtime))
        });
    let environment_generation =
        local_environment_generation(prior_operation_record.as_ref(), &resources)?;
    let mut operation_record = DockerOperationRecord::new(
        environment.instance_id().clone(),
        environment_generation,
        configuration.configuration_digest().clone(),
        plan.clone(),
        target,
        resources.clone(),
        prior_authentication_source_version,
    )?;
    operation_record.projection_sources_digest = Some(projection_sources_digest);
    operation_record.projection_files = projection_files;
    if let Some(previous) = &prior_operation_record {
        operation_record.carry_remote_registration_state(previous)?;
    }
    if let Some(fresh) = fresh {
        operation_record.fresh_claim = Some(fresh.claim);
    } else if let Some(claim) = local_fresh_claim {
        operation_record.fresh_claim = Some(claim);
    }
    if !prior_state.as_ref().is_some_and(|state| {
        state
            .resources
            .iter()
            .any(|resource| &resource.recorded_ownership == resources.codex_home_ownership())
    }) {
        operation_record.remote_pairing_offered = false;
    }
    if let Some(generation) = prior_app_server_process_generation {
        operation_record.set_runtime_generations(environment_generation, generation)?;
    }
    if let Some(runtime) = prior_codex_runtime {
        operation_record.set_codex_runtime(runtime)?;
    }
    let resource_evidence = store_docker_operation_record(&store, &operation_record)?;

    let mut state = discovery.environment_state(
        &resources,
        plan_fingerprint,
        resource_evidence,
        current_timestamp(),
    )?;
    state.codex = prior_codex_compatibility;
    store.write_environment(&state)?;
    if resources.pending_storage_predecessor.is_some() {
        resources = provider
            .complete_storage_transfer(&resources)
            .map_err(provider_failure)?;
        operation_record.replace_resources(resources.clone())?;
        persist_docker_operation_state(
            &store,
            &mut state,
            &operation_record,
            LifecycleState::Ready,
        )?;
    }
    remove_replaced_operation_record(&store, prior_state.as_ref(), &state)?;
    if let Some(previous) = &prior_operation_record {
        settle_failed_network_attempts(&mut journal, &previous.resources)?;
    }

    publish_compose_environment(project_root, &resources)?;
    Ok(ActiveDockerEnvironment {
        provider,
        resources,
        journal,
        store,
        state,
        codex_update_result: None,
        authentication,
        _network_services: network_services,
        _network_admission: network_admission,
        operation_record,
    })
}

#[allow(clippy::too_many_arguments)]
fn checkpoint_failed_network_environment(
    store: &OperationsStore,
    prior_state: Option<&EnvironmentStateRecord>,
    previous: Option<&DockerOperationRecord>,
    discovery: &spacesuit_provider_docker::DockerEngineObservation,
    configuration_digest: &Digest,
    plan: &ResolvedPlan,
    resources: &DockerResourceSet,
    fresh_claim: Option<&spacesuit_core::runtime_control::FreshClaim>,
) -> Result<(), CommandError> {
    let mut record = DockerOperationRecord::new(
        resources.environment_instance_id.clone(),
        local_environment_generation(previous, resources)?,
        configuration_digest.clone(),
        plan.clone(),
        discovery.target.clone(),
        resources.clone(),
        None,
    )?;
    if let Some(previous) = previous {
        if previous.target != discovery.target
            || previous.resources.owner_id != resources.owner_id
            || previous.resources.environment_id != resources.environment_id
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        record.carry_remote_registration_state(previous)?;
        record
            .network_recovery
            .clone_from(&previous.network_recovery);
        record.projection_files = previous.projection_files.clone();
        record.projection_sources_digest = previous.projection_sources_digest.clone();
        if codex_state_was_reused(&previous.resources, resources) {
            record.authentication_source_version = previous.authentication_source_version.clone();
        }
        if compute_instance_was_reused(&previous.resources, resources) {
            record.codex_runtime = previous.codex_runtime.clone();
            record.app_server_process_generation = previous.app_server_process_generation;
            record.fresh_registration = previous.fresh_registration.clone();
        }
    }
    if let Some(claim) = fresh_claim {
        record.fresh_claim = Some(claim.clone());
    }
    record.validate()?;
    let evidence = store_docker_operation_record(store, &record)?;
    let mut state = discovery.environment_state(
        resources,
        plan.fingerprint().clone(),
        evidence,
        current_timestamp(),
    )?;
    state.lifecycle = LifecycleState::Failed;
    store.write_environment(&state)?;
    remove_replaced_operation_record(store, prior_state, &state)
}

/// Resolve only attempts whose exact known resources have since been recovered
/// or stopped through the provider's ownership checks. Unknown partials remain.
pub(crate) fn settle_failed_network_attempts(
    journal: &mut Journal,
    resources: &DockerResourceSet,
) -> Result<(), CommandError> {
    let mut pending = BTreeMap::<Id, Option<Digest>>::new();
    for record in journal.records() {
        match &record.event {
            JournalEvent::Intent { operation_id, .. }
                if operation_id
                    .as_str()
                    .starts_with("ensure-networked-workspace-")
                    || operation_id.as_str().starts_with("open-network-admission-") =>
            {
                pending.insert(operation_id.clone(), None);
            }
            JournalEvent::ProviderObserved {
                operation_id,
                disposition,
                receipt_digest,
            } if pending.contains_key(operation_id) => {
                pending.insert(
                    operation_id.clone(),
                    (*disposition == ProviderDisposition::Partial)
                        .then(|| receipt_digest.clone())
                        .flatten(),
                );
            }
            JournalEvent::Terminal {
                operation_id,
                disposition: TerminalDisposition::Succeeded | TerminalDisposition::Failed,
            } => {
                pending.remove(operation_id);
            }
            _ => {}
        }
    }
    let digest = Digest::of_json(&json!(resources))?;
    for (operation_id, receipt) in pending {
        if receipt.as_ref() == Some(&digest) {
            journal.append(
                current_timestamp(),
                JournalEvent::Terminal {
                    operation_id,
                    disposition: TerminalDisposition::Failed,
                },
            )?;
        }
    }
    Ok(())
}

/// Local editor attachment metadata is client preparation, never runtime work.
fn publish_compose_environment(
    project_root: &Path,
    resources: &DockerResourceSet,
) -> Result<(), CommandError> {
    const MARKER: &str = "# Generated by Spacesuit for this managed environment. Do not edit.\n";
    let path = project_root.join(".devcontainer/.env");
    if let Ok(metadata) = fs::symlink_metadata(&path)
        && (metadata.file_type().is_symlink()
            || !metadata.is_file()
            || !fs::read_to_string(&path).is_ok_and(|current| current.starts_with(MARKER)))
    {
        return Err(HostControlError::invalid(
            "local Dev Containers settings are not Spacesuit-owned",
        )
        .into());
    }
    let network = resources
        .network_name
        .as_deref()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let user =
        if resources.network_access == spacesuit_provider_docker::DockerNetworkAccess::Isolated {
            "0"
        } else {
            resources.runtime_user.as_str()
        };
    let mut content = MARKER.to_owned();
    for (name, value) in [
        ("COMPOSE_PROJECT_NAME", resources.container_name.as_str()),
        ("SPACESUIT_RESOLVED_IMAGE", resources.image.as_str()),
        (
            "SPACESUIT_CONTAINER_NAME",
            resources.container_name.as_str(),
        ),
        ("SPACESUIT_NETWORK_MODE", network),
        ("SPACESUIT_CONTAINER_USER", user),
    ] {
        if value.is_empty()
            || value.chars().any(char::is_whitespace)
            || value.chars().any(char::is_control)
        {
            return Err(HostControlError::provider_contract_mismatch().into());
        }
        content.push_str(&format!("{name}={value}\n"));
    }
    if fs::read(&path).is_ok_and(|current| current == content.as_bytes()) {
        return Ok(());
    }
    fs::write(&path, content).map_err(|_| {
        HostControlError::invalid("local Dev Containers settings could not be written")
    })?;
    Ok(())
}

pub(crate) fn store_docker_operation_record(
    store: &OperationsStore,
    record: &DockerOperationRecord,
) -> Result<ContractRecordReference, CommandError> {
    record.validate()?;
    let value =
        serde_json::to_value(record).map_err(|_| HostControlError::provider_contract_mismatch())?;
    let reference = ContractRecordReference::new(
        "IFC-HOST-CONTROL-OPERATIONS-001",
        "1.0.0",
        "docker-operation-record",
        record.resources.container_ownership.resource_id.as_str(),
        Digest::of_json(&value)?,
    )?;
    let bytes =
        serde_json::to_vec(&value).map_err(|_| HostControlError::provider_contract_mismatch())?;
    store.write_contract_record(&reference, &bytes)?;
    Ok(reference)
}

/// Retire only client-creation metadata; keep lifecycle and resource facts as
/// recorded until their normal recovery/removal operation observes them.
pub(crate) fn retire_desktop_declaration(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    mut record: DockerOperationRecord,
) -> Result<(), CommandError> {
    if record.desktop_declaration.take().is_none() {
        return Ok(());
    }
    let previous = state.clone();
    state
        .image
        .as_mut()
        .ok_or_else(HostControlError::provider_contract_mismatch)?
        .evidence = store_docker_operation_record(store, &record)?;
    state.updated_at = current_timestamp();
    store.write_environment(state)?;
    remove_replaced_operation_record(store, Some(&previous), state)
}

pub(crate) fn load_docker_operation_record(
    store: &OperationsStore,
    state: &EnvironmentStateRecord,
) -> Result<DockerOperationRecord, HostControlError> {
    let reference = &state
        .image
        .as_ref()
        .ok_or_else(|| HostControlError::invalid("selected environment has no image record"))?
        .evidence;
    if reference.interface_id.as_str() != "IFC-HOST-CONTROL-OPERATIONS-001"
        || reference.contract_version != "1.0.0"
        || reference.record_type.as_str() != "docker-operation-record"
    {
        return Err(HostControlError::invalid(
            "selected environment must be started once by this build before the operation",
        ));
    }
    let bytes = store.read_contract_record(reference)?;
    let record: DockerOperationRecord = serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::provider_contract_mismatch())?;
    record.validate()?;
    let backend = state.backend.as_ref().ok_or_else(|| {
        HostControlError::invalid("selected environment has no backend compatibility record")
    })?;
    let image = state.image.as_ref().expect("image presence was checked");
    if state.project_id != record.resources.owner_id
        || state.environment_id != record.resources.environment_id
        || state.plan_fingerprint.as_ref() != Some(&record.plan_fingerprint)
        || backend.target_fingerprint != record.resources.target_fingerprint
        || image.digest != record.resources.image.digest()
        || reference.record_id != record.resources.container_ownership.resource_id
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    Ok(record)
}

fn reopen_ready_environment(
    store: OperationsStore,
    state: EnvironmentStateRecord,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let record = load_docker_operation_record(&store, &state)?;
    if state.lifecycle != LifecycleState::Ready || !record.resources.running {
        return Err(HostControlError::invalid(
            "authentication refresh requires a ready environment",
        )
        .into());
    }
    let journal = store.open_or_create_journal(&state.project_id, &state.environment_id)?;
    Ok(ActiveDockerEnvironment {
        provider: DockerFoundationProvider::new(record.target.clone()),
        resources: record.resources.clone(),
        journal,
        store,
        state,
        codex_update_result: None,
        authentication: None,
        _network_services: None,
        _network_admission: None,
        operation_record: record,
    })
}

/// Reopen the saved running generation without launch, input delivery or a
/// replacement boot. Physical observation resumes with new authority closed.
pub(crate) fn resume_network_environment(
    configuration: &ConfigurationDocument,
    resources: &DockerResourceSet,
    environment_generation: u64,
    admission: &DockerNetworkAdmissionRecord,
    runtime: &CodexRuntimeIdentity,
    process: &AppServerProcess,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let _environment_set = super::foundation::lock_environment_set(&store)?;
    let state = store
        .read_environment(&resources.owner_id, &resources.environment_id)?
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let mut active = reopen_ready_environment(store, state)?;
    if active.resources != *resources
        || active.operation_record.configuration_digest != *configuration.configuration_digest()
        || active.operation_record.environment_generation != environment_generation
        || active.operation_record.target != selected_docker_target()?
        || active.operation_record.plan_fingerprint != admission.snapshot.context.plan_fingerprint
        || active.operation_record.codex_runtime.as_ref() != Some(runtime)
        || active.operation_record.app_server_process_generation != Some(process.process_generation)
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let services = HostPolicyServices::resume(&admission.policy, &admission.services)?;
    let mut supervisor = AdmissionSupervisor::from_journal(active.journal.records());
    active
        .provider
        .resume_network_admission(
            resources,
            admission,
            services.health_handle(),
            &mut supervisor,
        )
        .map_err(provider_failure)?;
    active._network_services = Some(services);
    active._network_admission = Some(supervisor);
    Ok(active)
}

/// Reopen only the registration context of an already provisioned Fresh launch.
/// This does not activate Docker, authentication, networking, or an app-server.
pub(crate) fn recover_fresh_registration(
    store: OperationsStore,
    state: EnvironmentStateRecord,
) -> Result<Option<ActiveDockerEnvironment>, CommandError> {
    let Some(record) = prior_docker_operation_record(&store, Some(&state))? else {
        return Ok(None);
    };
    if record.fresh_registration.is_none() {
        return Ok(None);
    }
    let journal = store.open_or_create_journal(&state.project_id, &state.environment_id)?;
    Ok(Some(ActiveDockerEnvironment {
        provider: DockerFoundationProvider::new(record.target.clone()),
        resources: record.resources.clone(),
        journal,
        store,
        state,
        codex_update_result: None,
        authentication: None,
        _network_services: None,
        _network_admission: None,
        operation_record: record,
    }))
}

// Strong worker completion may resume only its exact pending registration.
pub(crate) fn pending_fresh_registration(
    store: &OperationsStore,
    claim: &spacesuit_core::runtime_control::FreshClaim,
    target: &Digest,
) -> Result<Option<EnvironmentStateRecord>, CommandError> {
    let Some(state) = store.read_environment(&claim.project_id, &claim.environment_id)? else {
        return Ok(None);
    };
    let Some(record) = prior_docker_operation_record(store, Some(&state))? else {
        return Ok(None);
    };
    if record.fresh_registration.is_none() {
        return Ok(None);
    }
    if record.target.fingerprint() != target || record.fresh_claim.as_ref() != Some(claim) {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(Some(state))
}

pub(crate) fn prior_docker_operation_record(
    store: &OperationsStore,
    state: Option<&EnvironmentStateRecord>,
) -> Result<Option<DockerOperationRecord>, CommandError> {
    let Some(state) = state else {
        return Ok(None);
    };
    let Some(reference) = state.image.as_ref().map(|image| &image.evidence) else {
        return Ok(None);
    };
    if reference.record_type.as_str() != "docker-operation-record"
        || reference.interface_id.as_str() != "IFC-HOST-CONTROL-OPERATIONS-001"
    {
        return Ok(None);
    }
    Ok(Some(load_docker_operation_record(store, state)?))
}

fn compatibility_matches_runtime(
    compatibility: &CodexCompatibility,
    runtime: &CodexRuntimeIdentity,
) -> bool {
    compatibility.environment_runtime_version == runtime.release
        && compatibility.environment_runtime_digest == runtime.runtime_digest
}

pub(crate) fn persist_docker_operation_state(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    record: &DockerOperationRecord,
    lifecycle: LifecycleState,
) -> Result<(), CommandError> {
    record.validate()?;
    if state.project_id != record.resources.owner_id
        || state.environment_id != record.resources.environment_id
        || state.plan_fingerprint.as_ref() != Some(&record.plan_fingerprint)
        || (lifecycle != LifecycleState::Failed
            && (lifecycle == LifecycleState::Ready) != record.resources.running)
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    let previous_evidence = state.image.as_ref().map(|image| image.evidence.clone());
    let evidence = store_docker_operation_record(store, record)?;
    state.lifecycle = lifecycle;
    state
        .image
        .as_mut()
        .ok_or_else(HostControlError::provider_contract_mismatch)?
        .evidence = evidence;
    state.resources = resource_observations(&record.resources)?;
    state.updated_at = current_timestamp();
    state.validate()?;
    store.write_environment(state)?;
    if let Some(previous) = previous_evidence
        && previous.record_type.as_str() == "docker-operation-record"
        && previous.record_digest
            != state
                .image
                .as_ref()
                .expect("image was checked")
                .evidence
                .record_digest
    {
        store.remove_contract_record(&previous)?;
    }
    Ok(())
}

/// Recheck the complete halt under the lifecycle lock, so a later start
/// cannot race an earlier observation. Preserve unrelated current metadata.
pub(crate) fn persist_admitted_stop(
    store: &OperationsStore,
    admitted: &DockerResourceSet,
    admission: &DockerNetworkAdmissionRecord,
    environment_generation: u64,
) -> Result<(EnvironmentStateRecord, DockerOperationRecord), CommandError> {
    let _environment_set = super::foundation::lock_environment_set(store)?;
    let mut state = store
        .read_environment(&admitted.owner_id, &admitted.environment_id)?
        .ok_or_else(HostControlError::destructive_refused)?;
    let mut record = load_docker_operation_record(store, &state)?;
    let mut stopped = admitted.clone();
    stopped.running = false;
    if let Some(engine) = &mut stopped.private_engine {
        engine.running = false;
    }
    if record.plan_fingerprint() != &admission.snapshot.context.plan_fingerprint
        || record.environment_generation() != environment_generation
        || (record.resources != *admitted && record.resources != stopped)
    {
        return Err(HostControlError::destructive_refused().into());
    }
    if !DockerFoundationProvider::new(record.target.clone())
        .admitted_boot_is_stopped(admitted, admission)
        .map_err(provider_failure)?
    {
        return Err(HostControlError::destructive_refused().into());
    }
    let recovery = (admission.snapshot.observation
        == spacesuit_core::host_control::AdmissionObservation::Revoked)
        .then(|| admission.clone());
    let lifecycle = LifecycleState::Stopped;
    if record.resources != stopped
        || state.lifecycle != lifecycle
        || record.network_recovery != recovery
    {
        record.resources = stopped;
        record.network_recovery = recovery;
        let _ = record.recovery_enforcement(lifecycle, &current_timestamp())?;
        persist_docker_operation_state(store, &mut state, &record, lifecycle)?;
    }
    Ok((state, record))
}

fn lock_unchanged_docker_environment(
    store: &OperationsStore,
    expected_state: &EnvironmentStateRecord,
    expected_record: &DockerOperationRecord,
) -> Result<EnvironmentSetGuard, CommandError> {
    let environment_set = store.lock_environment_set()?;
    let current = store
        .read_environment(&expected_state.project_id, &expected_state.environment_id)?
        .ok_or_else(HostControlError::destructive_refused)?;
    if current != *expected_state
        || load_docker_operation_record(store, &current)? != *expected_record
    {
        return Err(HostControlError::destructive_refused().into());
    }
    Ok(environment_set)
}

pub(crate) fn apply_docker_cleanup(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
    preview: &DestructivePreview,
    authorization: &Id,
) -> Result<DockerCleanupReceipt, CommandError> {
    if state.lifecycle != LifecycleState::Stopped {
        return Err(HostControlError::invalid(
            "Docker cleanup requires the selected environment to be stopped",
        )
        .into());
    }
    let scope = OperationScope::Environment {
        project_id: state.project_id.clone(),
        environment_id: state.environment_id.clone(),
    };
    if preview.operation != DestructiveOperation::GarbageCollection
        && preview.plan_fingerprint != state.plan_fingerprint
    {
        return Err(HostControlError::destructive_refused().into());
    }
    let current = DestructivePreview::new(
        preview.operation,
        scope,
        preview.plan_fingerprint.clone(),
        preview.selected_scopes.clone(),
        &state.resources,
    )?;
    if preview.preview_digest != current.preview_digest
        || preview.destructive_authorization_id != *authorization
        || current.destructive_authorization_id != *authorization
    {
        return Err(HostControlError::destructive_refused().into());
    }

    let record = load_docker_operation_record(store, state)?;
    if record.resources().running {
        return Err(HostControlError::provider_contract_mismatch().into());
    }
    // The immutable operation record remains the ownership ledger after a
    // component-only removal. Compare only the resources that the current
    // lifecycle state still records so a later removal can safely use that
    // ledger without pretending an already removed component still exists.
    let current_resource_ids = state
        .resources
        .iter()
        .map(|resource| resource.recorded_ownership.resource_id.clone())
        .collect::<BTreeSet<_>>();
    let recorded_observations = resource_observations(record.resources())?
        .into_iter()
        .filter(|resource| current_resource_ids.contains(&resource.recorded_ownership.resource_id))
        .collect::<Vec<_>>();
    let recorded = DestructivePreview::new(
        preview.operation,
        current.scope.clone(),
        preview.plan_fingerprint.clone(),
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
        return Err(HostControlError::destructive_refused().into());
    }

    let docker_scopes = docker_cleanup_scopes(&current)?;
    let request = RemoveWorkspaceRequest::new(
        record.resources().clone(),
        authorization.clone(),
        docker_scopes.clone(),
    )?;
    let mut provider = DockerFoundationProvider::new(record.target().clone());
    let mut journal = store
        .open_existing_journal(&state.project_id, &state.environment_id)?
        .ok_or_else(|| {
            HostControlError::invalid("selected environment has no operation journal")
        })?;
    let response = invoke_foundation(
        &mut provider,
        &mut journal,
        "cleanup-workspace",
        record.plan(),
        DockerFoundationRequest::Remove(request),
    )?;
    let receipt = match response.payload {
        DockerFoundationResponse::Cleanup(receipt) => receipt,
        _ => return Err(HostControlError::provider_contract_mismatch().into()),
    };
    let selected: BTreeSet<_> = current
        .selected_candidates()
        .map(|candidate| candidate.ownership.resource_id.clone())
        .collect();
    let removed: BTreeSet<_> = receipt
        .removed_resources
        .iter()
        .map(|ownership| ownership.resource_id.clone())
        .collect();
    if receipt.destructive_authorization_id != *authorization
        || receipt.authorized_scopes != docker_scopes
        || selected != removed
        || receipt.target_fingerprint != *record.target().fingerprint()
        || receipt.owner_id != state.project_id
        || receipt.environment_id != state.environment_id
    {
        return Err(HostControlError::provider_contract_mismatch().into());
    }

    state
        .resources
        .retain(|resource| !removed.contains(&resource.recorded_ownership.resource_id));
    let environment_absent = state.resources.is_empty();
    state.lifecycle = if environment_absent {
        LifecycleState::Absent
    } else {
        LifecycleState::Stopped
    };
    if environment_absent || docker_scopes.contains(&DockerCleanupScope::Compute) {
        state.codex = None;
        state.session = None;
    } else if docker_scopes.contains(&DockerCleanupScope::CodexSession) {
        state.session = None;
    }
    state.updated_at = current_timestamp();
    state.validate()?;
    store.write_environment(state)?;
    Ok(receipt)
}

/// Whether external cleanup has completed and the retained operation record is
/// now only the durable marker for local finalization.
pub(crate) fn absent_docker_cleanup_is_staged(state: &EnvironmentStateRecord) -> bool {
    state.lifecycle == LifecycleState::Absent
        && state.resources.is_empty()
        && state.image.is_some()
        && state.plan_fingerprint.is_none()
        && state.backend.is_none()
        && state.codex.is_none()
        && state.session.is_none()
}

/// Persist the external-cleanup completion boundary while retaining the exact
/// operation-record reference. A retry can therefore distinguish cleanup that
/// still needs its generation fence from local finalization that may resume.
pub(crate) fn stage_absent_docker_cleanup_finalization(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
) -> Result<(), CommandError> {
    if state.lifecycle != LifecycleState::Absent
        || !state.resources.is_empty()
        || state.image.is_none()
    {
        return Err(HostControlError::invalid(
            "Docker cleanup staging requires an absent environment with an operation record",
        )
        .into());
    }
    state.plan_fingerprint = None;
    state.backend = None;
    state.codex = None;
    state.session = None;
    state.updated_at = current_timestamp();
    state.validate()?;
    store.write_environment(state)?;
    Ok(())
}

/// Remove the staged operation record and then durably clear its reference.
/// If either write boundary is interrupted, the staged environment state makes
/// this exact operation safe to repeat.
pub(crate) fn finalize_absent_docker_cleanup(
    store: &OperationsStore,
    state: &mut EnvironmentStateRecord,
) -> Result<(), CommandError> {
    if !absent_docker_cleanup_is_staged(state) {
        return Err(HostControlError::invalid(
            "Docker cleanup finalization requires a staged absent environment",
        )
        .into());
    }
    let reference = state
        .image
        .as_ref()
        .expect("staged cleanup retains its operation record")
        .evidence
        .clone();
    store.remove_contract_record(&reference)?;
    state.image = None;
    state.updated_at = current_timestamp();
    state.validate()?;
    store.write_environment(state)?;
    Ok(())
}

fn remove_replaced_operation_record(
    store: &OperationsStore,
    previous: Option<&EnvironmentStateRecord>,
    current: &EnvironmentStateRecord,
) -> Result<(), CommandError> {
    let Some(previous) = previous.and_then(|state| state.image.as_ref()) else {
        return Ok(());
    };
    let Some(current) = current.image.as_ref() else {
        return Ok(());
    };
    if previous.evidence.record_type.as_str() == "docker-operation-record"
        && previous.evidence.record_digest != current.evidence.record_digest
    {
        store.remove_contract_record(&previous.evidence)?;
    }
    Ok(())
}

fn preserve_retained_seccomp(
    requested: &mut DockerRuntimeSecurityIntent,
    recorded: &DockerRuntimeSecurityIntent,
) {
    if requested.seccomp == DockerRuntimeSecurityIntent::development().seccomp
        && recorded.seccomp == DockerSeccompIntent::RuntimeDefault
    {
        let mut retained = requested.clone();
        retained.seccomp = DockerSeccompIntent::RuntimeDefault;
        if &retained == recorded {
            *requested = retained;
        }
    }
}

fn selected_target(configuration: &ConfigurationDocument) -> Result<DockerTarget, CommandError> {
    Ok(runtime_for_configuration(&OperationsStore::for_current_user()?, configuration)?.target)
}

fn runtime_for_configuration(
    store: &OperationsStore,
    configuration: &ConfigurationDocument,
) -> Result<NamedRuntime<DockerTarget>, HostControlError> {
    if let Some(runtime) = spacesuit_runtime::registration::registered_runtime(
        store,
        &Id::new(configuration.project_id())?,
    )? {
        return Ok(runtime);
    }
    spacesuit_runtime::registration::resolve_runtime(
        store,
        configuration.runtime_name(),
        discover_local_runtime,
    )
}

pub(crate) fn runtime_for_project(
    project_id: &Id,
) -> Result<NamedRuntime<DockerTarget>, HostControlError> {
    let store = OperationsStore::for_current_user()?;
    if let Some(runtime) = spacesuit_runtime::registration::registered_runtime(&store, project_id)?
    {
        return Ok(runtime);
    }
    spacesuit_runtime::registration::resolve_runtime(&store, "docker", discover_local_runtime)
}

pub(crate) fn system_for_project(
    project_id: &Id,
) -> Result<spacesuit_provider_docker::DockerRadioSystem, CommandError> {
    Ok(spacesuit_provider_docker::DockerRadioSystem::open(
        runtime_for_project(project_id)?.target,
        super::radio::radio_system_root()?,
    )?)
}

#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum NativeObservation {
    Docker(()),
    Kubernetes(Box<spacesuit_provider_kubernetes::PhysicalObservation>),
}

fn native_runtimes()
-> Result<Vec<NamedRuntime<spacesuit_runtime::registration::NativeTarget>>, CommandError> {
    use spacesuit_runtime::registration::NativeTarget;
    let mut runtimes = OperationsStore::for_current_user()?.runtimes()?;
    if runtimes.is_empty() {
        let local = discover_local_runtime(&Id::new("docker")?)?;
        runtimes.push(NamedRuntime {
            name: local.name,
            runtime_id: local.runtime_id,
            target: NativeTarget::Docker(local.target),
        });
    }
    Ok(runtimes)
}

/// A new native client discovers registrations only in its trusted saved runtimes.
pub(crate) fn registered_native_runtime(
    project: &Id,
) -> Result<Option<NamedRuntime<spacesuit_runtime::registration::NativeTarget>>, CommandError> {
    use spacesuit_runtime::{
        ControllerAdminRequest, ControllerAdminResponse,
        registration::{self, NativeTarget},
    };
    let store = OperationsStore::for_current_user()?;
    if let Some(runtime) = registration::registered_runtime(&store, project)? {
        return Ok(Some(runtime));
    }
    fn contains<C: ControllerAdministration>(
        system: &C,
        project: &Id,
    ) -> Result<bool, CommandError> {
        let ControllerAdminResponse::Inventory {
            projects,
            environments,
            unfinished_environment,
        } = system.controller_admin(&ControllerAdminRequest::Inventory)?
        else {
            return Err(HostControlError::backend_rejected(
                "Controller project catalog is unavailable",
            )
            .into());
        };
        Ok(projects.iter().any(|entry| entry.project_id == *project)
            || environments
                .iter()
                .any(|entry| entry.environment.project_id == *project)
            || unfinished_environment.is_some_and(|entry| entry.launch.project_id == *project))
    }
    let mut selected = None;
    for runtime in store.runtimes::<NativeTarget>()? {
        let found = match &runtime.target {
            NativeTarget::Docker(target) => contains(
                &spacesuit_provider_docker::DockerRadioSystem::open(
                    target.clone(),
                    super::radio::radio_system_root()?,
                )?,
                project,
            )?,
            NativeTarget::Kubernetes(target) => contains(
                &spacesuit_runtime::KubernetesControllerAdministration::for_runtime(
                    &NamedRuntime {
                        name: runtime.name.clone(),
                        runtime_id: runtime.runtime_id.clone(),
                        target: target.clone(),
                    },
                )?,
                project,
            )?,
        };
        if found {
            if selected.is_some() {
                return Err(HostControlError::invalid("project is present in more than one saved runtime; register its selected runtime on this machine").into());
            }
            selected = Some(runtime);
        }
    }
    if let Some(runtime) = &selected {
        registration::save_registration(&store, runtime, project.clone())?;
    }
    Ok(selected)
}

pub(crate) fn inventory(
    selected: Option<Id>,
) -> Result<spacesuit_runtime::ListReport<NativeObservation>, CommandError> {
    use spacesuit_runtime::{
        ControllerAdminRequest, ControllerAdminResponse, ListReport, registration::NativeTarget,
    };
    fn read<C: ControllerAdministration>(
        system: &C,
        selected: Option<Id>,
    ) -> Result<ListReport<<C::ResourceSet as RuntimeResources>::InventoryObservation>, CommandError>
    {
        let ControllerAdminResponse::Inventory {
            projects,
            environments,
            unfinished_environment,
        } = system.controller_admin(&ControllerAdminRequest::Inventory)?
        else {
            return Err(
                HostControlError::backend_rejected("Controller inventory is unavailable").into(),
            );
        };
        Ok(ListReport::from_inventory(
            projects,
            environments,
            unfinished_environment,
            selected,
        )?)
    }
    if let Some(project) = selected {
        return if let Some(runtime) = kubernetes::for_project(&project)? {
            let system =
                spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
            Ok(
                read(&system, Some(project))?.map_observations(|observation| {
                    NativeObservation::Kubernetes(Box::new(observation))
                }),
            )
        } else {
            Ok(read(&system_for_project(&project)?, Some(project))?
                .map_observations(NativeObservation::Docker))
        };
    }
    let mut reports = Vec::new();
    for runtime in native_runtimes()? {
        reports.push(match runtime.target {
            NativeTarget::Docker(target) => {
                let system = spacesuit_provider_docker::DockerRadioSystem::open(
                    target,
                    super::radio::radio_system_root()?,
                )?;
                read(&system, None)?.map_observations(NativeObservation::Docker)
            }
            NativeTarget::Kubernetes(target) => {
                let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(
                    &NamedRuntime {
                        name: runtime.name,
                        runtime_id: runtime.runtime_id,
                        target,
                    },
                )?;
                read(&system, None)?.map_observations(|observation| {
                    NativeObservation::Kubernetes(Box::new(observation))
                })
            }
        });
    }
    Ok(ListReport::merge(reports))
}

pub(crate) fn registered_projects()
-> Result<Vec<spacesuit_core::runtime_control::RuntimeProjectCapability>, CommandError> {
    use spacesuit_runtime::{
        ControllerAdminRequest, ControllerAdminResponse, registration::NativeTarget,
    };
    fn read<C: ControllerAdministration>(
        system: &C,
    ) -> Result<Vec<spacesuit_core::runtime_control::RuntimeProjectCapability>, CommandError> {
        match system.controller_admin(&ControllerAdminRequest::ListProjects)? {
            ControllerAdminResponse::Projects { projects } => Ok(projects),
            _ => Err(HostControlError::backend_rejected(
                "Controller project catalog is unavailable",
            )
            .into()),
        }
    }
    let mut projects = Vec::new();
    for runtime in native_runtimes()? {
        projects.extend(match runtime.target {
            NativeTarget::Docker(target) => {
                read(&spacesuit_provider_docker::DockerRadioSystem::open(
                    target,
                    super::radio::radio_system_root()?,
                )?)?
            }
            NativeTarget::Kubernetes(target) => read(
                &spacesuit_runtime::KubernetesControllerAdministration::for_runtime(
                    &NamedRuntime {
                        name: runtime.name,
                        runtime_id: runtime.runtime_id,
                        target,
                    },
                )?,
            )?,
        });
    }
    projects.sort_by(|left, right| left.project_id.cmp(&right.project_id));
    Ok(projects)
}

pub(crate) fn unregister_project(project: Id) -> Result<(), CommandError> {
    use spacesuit_runtime::{ControllerAdminRequest, ControllerAdminResponse};
    fn unregister<C: ControllerAdministration>(
        system: &C,
        project: &Id,
    ) -> Result<(), CommandError> {
        match system.controller_admin(&ControllerAdminRequest::UnregisterProject {
            project_id: project.clone(),
        })? {
            ControllerAdminResponse::ProjectUnregistered { project_id }
                if &project_id == project =>
            {
                Ok(())
            }
            _ => Err(HostControlError::backend_rejected(
                "Controller did not unregister the project",
            )
            .into()),
        }
    }
    if let Some(runtime) = kubernetes::for_project(&project)? {
        unregister(
            &spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?,
            &project,
        )
    } else {
        unregister(&system_for_project(&project)?, &project)
    }
}

fn discover_local_runtime(name: &Id) -> Result<NamedRuntime<DockerTarget>, HostControlError> {
    if name.as_str() != "docker" {
        return Err(HostControlError::invalid(format!(
            "runtime {name} is not configured on this machine"
        )));
    }
    Ok(NamedRuntime {
        name: name.clone(),
        runtime_id: Id::new("local-runtime")?,
        target: discover_docker_target()?,
    })
}

fn codex_state_was_reused(previous: &DockerResourceSet, current: &DockerResourceSet) -> bool {
    match (
        &previous.codex_session_volume_ownership,
        &current.codex_session_volume_ownership,
    ) {
        (Some(previous), Some(current)) => previous == current,
        (None, None) => compute_instance_was_reused(previous, current),
        _ => false,
    }
}

fn compute_instance_was_reused(previous: &DockerResourceSet, current: &DockerResourceSet) -> bool {
    previous.compute_instance_id.is_some()
        && previous.compute_instance_id == current.compute_instance_id
}

fn local_environment_generation(
    previous: Option<&DockerOperationRecord>,
    current: &DockerResourceSet,
) -> Result<u64, CommandError> {
    next_local_environment_generation(
        previous.map(|record| {
            (
                record.environment_generation(),
                record.resources().compute_instance_id.as_ref(),
            )
        }),
        current.compute_instance_id.as_ref(),
    )
    .map_err(Into::into)
}

fn next_local_environment_generation(
    previous: Option<(u64, Option<&Id>)>,
    current_compute_instance: Option<&Id>,
) -> Result<u64, HostControlError> {
    let current_compute_instance =
        current_compute_instance.ok_or_else(HostControlError::provider_contract_mismatch)?;
    let Some((previous_generation, previous_compute_instance)) = previous else {
        return Ok(1);
    };
    if previous_generation == 0 {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let previous_compute_instance =
        previous_compute_instance.ok_or_else(HostControlError::provider_contract_mismatch)?;
    if previous_compute_instance == current_compute_instance {
        return Ok(previous_generation);
    }
    previous_generation
        .checked_add(1)
        .ok_or_else(|| HostControlError::invalid("environment generation is exhausted"))
}

pub(crate) fn selected_docker_target() -> Result<DockerTarget, CommandError> {
    Ok(spacesuit_runtime::registration::resolve_runtime(
        &OperationsStore::for_current_user()?,
        "docker",
        discover_local_runtime,
    )?
    .target)
}

fn discover_docker_target() -> Result<DockerTarget, HostControlError> {
    let context = std::env::var("DOCKER_CONTEXT")
        .ok()
        .filter(|context| !context.trim().is_empty())
        .map(|context| context.trim().to_owned())
        .map(Ok)
        .unwrap_or_else(active_docker_context)?;
    let product = if context.to_ascii_lowercase().contains("orbstack") {
        DockerProduct::OrbStack
    } else {
        DockerProduct::DockerDesktop
    };
    DockerTarget::new(product, context)
}

fn active_docker_context() -> Result<String, HostControlError> {
    let output = Command::new("docker")
        .args(["context", "show"])
        .output()
        .map_err(|_| HostControlError::invalid("Docker CLI is unavailable on the native host"))?;
    if !output.status.success() {
        return Err(HostControlError::invalid(
            "the active Docker context could not be discovered",
        ));
    }
    let context = String::from_utf8(output.stdout)
        .map_err(|_| HostControlError::invalid("the active Docker context is not UTF-8"))?;
    let context = context.trim();
    if context.is_empty() {
        return Err(HostControlError::invalid(
            "the active Docker context is empty",
        ));
    }
    Ok(context.to_owned())
}

fn discover(
    provider: &mut DockerFoundationProvider,
    target: &DockerTarget,
    configuration: &ConfigurationDocument,
    instance: &EnvironmentInstanceId,
) -> Result<(spacesuit_provider_docker::DockerDiscovery, Timestamp), CommandError> {
    let observed_at = Timestamp::now();
    let environment = spacesuit_core::environment::PreparedEnvironment::from_configuration(
        configuration,
        instance,
    )?;
    let request = DockerFoundationRequest::discovery(
        target,
        Id::new(configuration.project_id())?,
        Id::new(environment.environment_id())?,
        Id::new(format!(
            "discover-{}",
            &target.fingerprint().as_str()[7..31]
        ))?,
        Id::new(format!(
            "discover-{}-key",
            &target.fingerprint().as_str()[7..31]
        ))?,
    )?;
    let response = provider.invoke(request).map_err(provider_failure)?;
    require_success(&response)?;
    match response.payload {
        DockerFoundationResponse::Discovery(discovery) => Ok((discovery, observed_at)),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

/// Compile a redacted view using facts from the environment's lifecycle owner.
pub(crate) fn inspect_policy(
    project_root: &Path,
    configuration: &ConfigurationDocument,
    selector: &OperationalSelector,
    accepted: Option<&spacesuit_runtime::PolicyObservation>,
) -> Result<PolicyReport, CommandError> {
    if accepted.is_some_and(|observation| {
        observation.configuration_digest != *configuration.configuration_digest()
            || observation.project_id.as_str() != configuration.project_id()
    }) {
        return Err(HostControlError::invalid(
            "the selected environment uses a different configuration",
        )
        .into());
    }
    let local_project_root = fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    let mut provider_binding =
        accepted.and_then(|observation| observation.provider_binding.clone());
    let backend = if let Some(observation) = accepted {
        observation.backend.clone()
    } else if let Some(runtime) = kubernetes::for_configuration(configuration)? {
        let system = spacesuit_runtime::KubernetesControllerAdministration::for_runtime(&runtime)?;
        let discovery = system
            .client()
            .discover_runtime(system.deployment())
            .map_err(HostControlError::from)?;
        let mounts =
            spacesuit_core::projections::prepare_live_mounts(configuration, &local_project_root)?;
        let sources = system
            .client()
            .prepare_source_bindings(system.deployment(), &mounts)
            .map_err(HostControlError::from)?;
        provider_binding = Some(
            discovery
                .plan_binding(system.deployment(), &sources)
                .map_err(HostControlError::from)?,
        );
        let observed_at = Timestamp::now();
        discovery.capabilities(
            configuration,
            &observed_at.to_string(),
            &(observed_at + SignedDuration::from_mins(5)).to_string(),
        )?
    } else {
        let target = selected_target(configuration)?;
        let mut provider = DockerFoundationProvider::new(target.clone());
        let (discovery, observed_at) = discover(
            &mut provider,
            &target,
            configuration,
            &EnvironmentInstanceId::default(),
        )?;
        backend_observations(
            configuration,
            &discovery,
            &observed_at.to_string(),
            &(observed_at + SignedDuration::from_mins(5)).to_string(),
        )?
    };
    let mut secret_manager = NativeConfiguredSecretManager::new(configuration);
    let prepared =
        prepare_configured_git_contexts(configuration, &local_project_root, &mut secret_manager)?;
    let git_context_resolutions = prepared
        .contexts
        .iter()
        .map(PreparedGitContext::resolution)
        .collect::<Vec<_>>();
    let target_claims = projection_target_claims(configuration)?;
    let observed_at = Timestamp::now().to_string();
    let valid_until = backend.valid_until.clone();
    let plan = compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector,
            backend: &backend,
            provider_binding: provider_binding.as_ref(),
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;

    if accepted.is_none() {
        return evaluate_policy(&plan, &observed_at, &[&backend], &[]).map_err(Into::into);
    }

    let realizations = backend
        .observations
        .iter()
        .map(|observation| {
            let capability = CapabilityPath::from_name(&observation.capability)?;
            let supported = observation.support == ObservationSupport::Supported
                && observation.consistency == ObservationConsistency::Consistent;
            CapabilityRealization::new(
                plan.fingerprint().clone(),
                &observation.capability,
                if supported {
                    if plan.effectively_grants(capability) {
                        RealizedState::Granted
                    } else {
                        RealizedState::Denied
                    }
                } else {
                    RealizedState::Unknown
                },
                if supported {
                    VerifiedState::Verified
                } else {
                    VerifiedState::Unverifiable
                },
                &observed_at,
                &valid_until,
                vec![observation.observation_id.clone()],
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    evaluate_policy(&plan, &observed_at, &[&backend], &realizations).map_err(Into::into)
}

/// Strong-network environments keep their host-owned provider inspection.
pub(crate) fn inspect_native_policy(
    configuration: &ConfigurationDocument,
    record: &DockerOperationRecord,
) -> Result<spacesuit_runtime::PolicyObservation, CommandError> {
    if record.configuration_digest() != configuration.configuration_digest()
        || record.resources().network_access
            != spacesuit_provider_docker::DockerNetworkAccess::Isolated
    {
        return Err(HostControlError::invalid(
            "native policy inspection requires the selected strong-network configuration",
        )
        .into());
    }
    let mut provider = DockerFoundationProvider::new(record.target().clone());
    let (discovery, observed_at) = discover(
        &mut provider,
        record.target(),
        configuration,
        record.environment_instance_id(),
    )?;
    let intent_digest =
        Digest::of_json(&json!({ "kind": "inspect-policy", "resources": record.resources() }))?;
    let suffix = &intent_digest.as_str()[7..31];
    let request = DockerFoundationRequest::Inspect(record.resources().clone()).bind(
        record.target(),
        record.plan(),
        Id::new(format!("inspect-policy-{suffix}"))?,
        Id::new(format!("inspect-policy-{suffix}-key"))?,
    )?;
    let response = provider.invoke(request).map_err(provider_failure)?;
    require_success(&response)?;
    workspace_response(response)?;
    let backend = backend_observations(
        configuration,
        &discovery,
        &observed_at.to_string(),
        &(observed_at + SignedDuration::from_mins(5)).to_string(),
    )?;
    Ok(spacesuit_runtime::PolicyObservation {
        project_id: record.resources().owner_id.clone(),
        environment_id: record.resources().environment_id.clone(),
        configuration_digest: record.configuration_digest().clone(),
        provider_binding: None,
        backend,
    })
}

fn networked_workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<spacesuit_provider_docker::DockerNetworkedWorkspace, CommandError> {
    match response.payload {
        DockerFoundationResponse::NetworkedWorkspace(resources) => Ok(*resources),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

pub(crate) fn provider_failure(failure: ProviderFailure) -> CommandError {
    spacesuit_core::backend::effect_failure(failure).into()
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{
        DockerOperationRecord, DockerRadioCredentialRegistration, JournalEvent,
        ProviderDisposition, TerminalDisposition, absent_docker_cleanup_is_staged,
        app_server_generation_candidates, app_server_generation_from_operation_id,
        app_server_start_fingerprint, backend_observations, completed_radio_credential_replacement,
        creation_nonce, docker_cleanup_scopes, finalize_absent_docker_cleanup,
        inspect_app_server_generations, load_docker_operation_record,
        lock_unchanged_docker_environment, next_local_environment_generation,
        next_radio_credential_registration, reconcile_docker_operation_controller_state,
        resource_observations, reuse_or_start_app_server, stage_absent_docker_cleanup_finalization,
        store_docker_operation_record, successful_app_server_generation_from_events,
        validate_radio_relaunch_state,
    };
    use serde_json::json;
    use spacesuit_core::backend::{ProviderStatus, RuntimeResources};
    use spacesuit_core::configuration::{
        ConfigurationDocument, Digest, ErrorCode, ObservationSupport,
    };
    use spacesuit_core::environment::derive_environment_id;
    use spacesuit_core::host_control::{HostControlError, Id, Journal, OwnershipProof};
    use spacesuit_core::operations::{
        BackendCompatibility, CompatibilityVerdict, ContractRecordReference, DestructiveOperation,
        DestructivePreview, DurabilityDecision, DurabilityDisposition, DurabilityScope,
        EnvironmentStateRecord, ImageCompatibility, LifecycleState, OperationScope,
        OperationsStore, ResolvedSchemaVersions, ResourceActivity, ResourceObservation,
        TargetArchitecture,
    };
    use spacesuit_core::runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerEnvironmentCapability,
        RuntimeControllerOutcome, RuntimeControllerReceipt,
    };
    use spacesuit_provider_docker::{
        AppServerProcess, AppServerRequest, ContainerImage, DevContainerAttachIdentity,
        DockerCleanupScope, DockerDaemonMode, DockerDiscovery, DockerEndpointKind,
        DockerEngineAuthorityRequest, DockerFoundationResponse, DockerHostOperatingSystem,
        DockerNetworkAccess, DockerProduct, DockerResourceSet, DockerRuntimeIdentity,
        DockerRuntimeSecurityIntent, DockerTarget, FoundationRejection, FoundationRejectionCode,
    };

    use spacesuit_provider_docker::{
        DockerFoundationRequest, DockerProviderResponse as ProviderResponse,
    };
    mod plan_fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/support/plan.rs"
        ));
    }

    use spacesuit_core::runtime_control::{
        RuntimeControllerControlRequest, RuntimeControllerControlResponse,
    };
    use spacesuit_runtime::{
        ControllerAdminRequest as Request, ControllerAdminResponse as Response,
    };
    use std::{cell::RefCell, collections::VecDeque};

    struct Administration {
        replies: RefCell<VecDeque<Result<Response, HostControlError>>>,
        requests: RefCell<Vec<Request>>,
    }
    impl spacesuit_runtime::ControllerAdministration for Administration {
        type ResourceSet = DockerResourceSet;

        fn controller_request(
            &self,
            _: &RuntimeControllerControlRequest,
        ) -> Result<RuntimeControllerControlResponse, HostControlError> {
            unreachable!()
        }
        fn controller_request_once(
            &self,
            _: &RuntimeControllerControlRequest,
        ) -> Result<RuntimeControllerControlResponse, HostControlError> {
            unreachable!()
        }
        fn exchange_administration(
            &self,
            _: zeroize::Zeroizing<Vec<u8>>,
            _: bool,
        ) -> Result<spacesuit_core::process::SupervisedProcessOutcome, HostControlError> {
            unreachable!()
        }
        fn controller_admin(&self, request: &Request) -> Result<Response, HostControlError> {
            self.requests.borrow_mut().push(request.clone());
            self.replies
                .borrow_mut()
                .pop_front()
                .expect("unexpected administration exchange")
        }
    }

    fn exec_entry_fixture(selection: &str) -> (Request, AppServerRequest) {
        use spacesuit_runtime::ExecInputSelection;
        let mut resources = native_record_fixture().resources;
        resources.environment_id = Id::new(
            derive_environment_id(
                resources.project_id().as_str(),
                resources.environment_instance_id(),
            )
            .unwrap(),
        )
        .unwrap();
        let identity = DevContainerAttachIdentity::for_project_root(&std::env::temp_dir()).unwrap();
        let request = Request::OpenExec {
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: resources.project_id().clone(),
            environment_instance: resources.environment_instance_id().clone(),
            desktop_public_key: None,
            selection: match selection {
                "current" => ExecInputSelection::CurrentInputs {
                    identity,
                    auto_update: false,
                    nonsecret_input_fingerprint: Digest::of_text("selected inputs"),
                    private_input_digest: spacesuit_core::projections::SecretBytes::new(vec![
                        1;
                        32
                    ])
                    .unwrap(),
                },
                "saved" => ExecInputSelection::Saved {},
                "applied" => ExecInputSelection::Applied {
                    identity: Some(identity),
                },
                _ => unreachable!(),
            },
        };
        (
            request,
            AppServerRequest::new(
                resources,
                Id::new("app-server").unwrap(),
                7,
                Digest::of_text("runtime"),
            )
            .unwrap(),
        )
    }

    fn exec_handoff(target: AppServerRequest, required: bool) -> Response {
        Response::ExecHandoff {
            target: Box::new(target),
            prepared_input_reference: Id::new("accepted-inputs").unwrap(),
            collaboration_configuration_required: required,
        }
    }

    #[test]
    fn exec_handoff_opens_once_and_only_current_inputs_configure() {
        for (selection, required) in [
            ("current", false),
            ("current", true),
            ("saved", true),
            ("applied", true),
        ] {
            let (request, target) = exec_entry_fixture(selection);
            let system = Administration {
                requests: RefCell::new(Vec::new()),
                replies: RefCell::new(VecDeque::from([Ok(exec_handoff(target.clone(), required))])),
            };
            let calls = RefCell::new(Vec::new());
            let result = super::open_exec_on(
                &system,
                request,
                target.resources.target_fingerprint(),
                |actual| {
                    assert_eq!(actual, &target);
                    calls.borrow_mut().push("open");
                    Ok(Some("stream"))
                },
                |configure| {
                    assert_eq!(selection, "current");
                    assert_eq!(configure, required);
                    if configure {
                        calls.borrow_mut().push("configure");
                    }
                    Ok(())
                },
                |_| panic!("running handoff must not launch"),
            )
            .unwrap();
            assert_eq!(result, "stream");
            assert_eq!(
                *calls.borrow(),
                if selection == "current" && required {
                    vec!["configure", "open"]
                } else {
                    vec!["open"]
                }
            );
            let requests = system.requests.borrow();
            assert_eq!(requests.len(), 1);
            assert!(matches!(requests[0], Request::OpenExec { .. }));
            if selection == "applied" {
                assert!(matches!(
                    &requests[0],
                    Request::OpenExec {
                        desktop_public_key: None,
                        selection: spacesuit_runtime::ExecInputSelection::Applied {
                            identity: Some(_)
                        },
                        ..
                    }
                ));
            }
        }
    }

    #[test]
    fn exec_precommand_fallback_preserves_reference_and_uses_final_launch_facts() {
        for (selection, cause) in [
            ("current", "mismatch"),
            ("current", "missing"),
            ("saved", "missing"),
            ("current", "accepted"),
            ("saved", "accepted"),
            ("current", "not-started"),
            ("current", "unavailable"),
            ("saved", "unavailable"),
            ("current", "backend-failure"),
        ] {
            let (request, target) = exec_entry_fixture(selection);
            let reference = Id::new("accepted-inputs").unwrap();
            let response = match cause {
                "mismatch" => Ok(Response::ExecConfigurationMismatch {}),
                "missing" => Ok(Response::ExecNotReady { prepared_input_reference: None }),
                "accepted" => Ok(Response::ExecNotReady { prepared_input_reference: Some(reference.clone()) }),
                "not-started" => Ok(exec_handoff(target.clone(), false)),
                "unavailable" => Ok(Response::Failed { failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable }),
                "backend-failure" => Err(HostControlError::backend_failure(true)),
                _ => unreachable!(),
            };
            let system = Administration {
                requests: RefCell::new(Vec::new()),
                replies: RefCell::new(VecDeque::from([response])),
            };
            let calls = RefCell::new(Vec::new());
            let mut final_target = target.clone();
            final_target.process_generation += 1;
            let result = super::open_exec_on(
                &system,
                request,
                target.resources.target_fingerprint(),
                |actual| {
                    calls.borrow_mut().push("open");
                    if cause == "not-started" && actual == &target {
                        return Ok(None);
                    }
                    assert_eq!(actual, &final_target);
                    Ok(Some("stream"))
                },
                |required| {
                    assert!(!required);
                    Ok(())
                },
                |accepted| {
                    assert_eq!(
                        accepted,
                        matches!(cause, "accepted" | "not-started").then_some(reference)
                    );
                    calls.borrow_mut().push("launch");
                    Ok(final_target.clone())
                },
            )
            .unwrap();
            assert_eq!(result, "stream");
            assert_eq!(
                *calls.borrow(),
                if cause == "not-started" {
                    vec!["open", "launch", "open"]
                } else {
                    vec!["launch", "open"]
                }
            );
            assert_eq!(system.requests.borrow().len(), 1);
        }
    }

    #[test]
    fn exec_refusals_and_uncertainty_never_replay_or_gain_startup() {
        for (selection, fault, expected_opens, expected_launches) in [
            ("applied", "not-ready", 0, 0),
            ("applied", "unavailable", 0, 0),
            ("applied", "not-started", 1, 0),
            ("current", "unknown", 1, 0),
            ("current", "ownership", 0, 0),
            ("current", "zero-generation", 0, 0),
            ("current", "malformed", 0, 0),
            ("current", "admin-invalid", 0, 0),
            ("current", "admin-malformed", 0, 0),
            ("current", "prepare-failed", 0, 1),
            ("current", "not-started", 2, 1),
        ] {
            let (request, mut target) = exec_entry_fixture(selection);
            if fault == "ownership" {
                target.resources.environment_id = Id::new("another-environment").unwrap();
            }
            if fault == "zero-generation" {
                target.process_generation = 0;
            }
            let response = match fault {
                "not-ready" | "missing" => Ok(Response::ExecNotReady { prepared_input_reference: None }),
                "unavailable" => Ok(Response::Failed { failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable }),
                "malformed" => Ok(Response::ProjectNameAvailable),
                "admin-invalid" => Err(HostControlError::invalid("ownership conflict")),
                "admin-malformed" => Err(HostControlError::backend_failure(false)),
                "prepare-failed" => Ok(Response::ExecConfigurationMismatch {}),
                _ => Ok(exec_handoff(target.clone(), true)),
            };
            let system = Administration {
                requests: RefCell::new(Vec::new()),
                replies: RefCell::new(VecDeque::from([response])),
            };
            let opens = std::cell::Cell::new(0);
            let launches = std::cell::Cell::new(0);
            let result: Result<(), _> = super::open_exec_on(
                &system,
                request,
                target.resources.target_fingerprint(),
                |_| {
                    opens.set(opens.get() + 1);
                    if fault == "unknown" {
                        Err(HostControlError::backend_failure(true).into())
                    } else {
                        Ok(None)
                    }
                },
                |_| {
                    assert_eq!(selection, "current");
                    Ok(())
                },
                |_| {
                    launches.set(launches.get() + 1);
                    if fault == "prepare-failed" {
                        Err(HostControlError::invalid("required source unavailable").into())
                    } else {
                        Ok(target.clone())
                    }
                },
            );
            assert!(result.is_err(), "{selection}/{fault}");
            assert_eq!(opens.get(), expected_opens, "{selection}/{fault}");
            assert_eq!(launches.get(), expected_launches, "{selection}/{fault}");
            assert_eq!(system.requests.borrow().len(), 1);
        }
    }

    #[test]
    fn initial_launch_reply_reconciles_only_the_uncertain_original_operation() {
        let key = Id::new("launch-1").unwrap();
        let receipt = |key: &str| Response::Launch {
            receipt: serde_json::from_value(json!({
                "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation":"create-fresh-environment", "idempotencyKey":key,
                "runtimeId":"runtime-1", "projectId":"project-1", "outcome":"uncertain",
                "creationIdempotencyKey":key, "operationId":"operation-1",
                "environmentId":"environment-1", "retryable":true, "errorCode":"RTC_UNCERTAIN"
            }))
            .unwrap(),
            connection: None,
        };
        let timeout = HostControlError::process_timed_out();
        let lost = HostControlError::backend_failure(false);
        let invalid = HostControlError::invalid("invalid launch");
        for (initial, query, expected) in [
            (Ok(receipt(key.as_str())), None, Ok(key.clone())),
            (Err(timeout.clone()), Some(Ok(receipt(key.as_str()))), Ok(key.clone())),
            (Err(lost.clone()), Some(Ok(receipt(key.as_str()))), Ok(key.clone())),
            (Err(HostControlError::partial_state()), Some(Ok(receipt(key.as_str()))), Ok(key.clone())),
            (Err(timeout.clone()), Some(Err(HostControlError::backend_failure(true))), Err(timeout.clone())),
            (Err(lost.clone()), Some(Ok(Response::Failed { failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable })), Err(lost)),
            (Err(timeout), Some(Ok(receipt("another-launch"))), Err(HostControlError::provider_contract_mismatch())),
            (Err(invalid.clone()), None, Err(invalid)),
        ] {
            let exchanges = 1 + usize::from(query.is_some());
            let system = Administration {
                replies: RefCell::new(std::iter::once(initial).chain(query).collect()),
                requests: RefCell::new(Vec::new()),
            };
            let actual = super::initial_runtime_launch_response(&system, &key, &Request::LaunchRegistered {
                wait_for_services: true,
                observe_progress: false,
                project_id: Id::new("project-1").unwrap(),
                environment_instance: spacesuit_core::environment::EnvironmentInstanceId::default(),
                idempotency_key: key.clone(),
                desktop_public_key: None,
                prepared_input_reference: None,
            }, None).map(|response| match response {
                Response::Launch { receipt, .. } => receipt.idempotency_key,
                _ => panic!("unexpected launch response"),
            });
            assert_eq!(actual, expected);
            let requests = system.requests.borrow();
            assert_eq!(requests.len(), exchanges);
            assert!(matches!(&requests[0], Request::LaunchRegistered { idempotency_key, .. } if idempotency_key == &key));
            if exchanges == 2 {
                assert!(matches!(&requests[1], Request::QueryLaunch { idempotency_key, observe_progress: false } if idempotency_key == &key));
            }
        }
    }

    #[test]
    fn clone_progress_query_reuses_the_admitted_operation_without_extra_exchanges() {
        use spacesuit_core::backend::{
            ClonePhase, CloneProgress, LaunchProgressEvent, LaunchProgressObserver, LaunchStage,
        };
        use std::sync::{Arc, Mutex};

        let key = Id::new("launch-progress").unwrap();
        let receipt = serde_json::from_value(json!({
            "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
            "operation": "create-fresh-environment", "idempotencyKey": key,
            "runtimeId": "runtime-1", "projectId": "project-1", "outcome": "pending",
            "creationIdempotencyKey": key, "operationId": "operation-1",
            "environmentId": "environment-1",
        }))
        .unwrap();
        let sample = LaunchProgressEvent::Clone(CloneProgress {
            phase: ClonePhase::Receiving,
            completed: 10,
            total: 100,
        });
        let system = Administration {
            replies: RefCell::new(VecDeque::from([
                Err(HostControlError::backend_failure(false)),
                Ok(Response::LaunchProgress { receipt, progress: Some(sample) }),
                Ok(Response::Failed { failure: spacesuit_core::runtime_control::RuntimeControllerControlFailure::Unavailable }),
            ])),
            requests: RefCell::new(Vec::new()),
        };
        let observations = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&observations);
        let observer: LaunchProgressObserver =
            Arc::new(move |progress| captured.lock().unwrap().push(progress));
        let response = super::initial_runtime_launch_response(
            &system,
            &key,
            &Request::LaunchRegistered {
                wait_for_services: true,
                observe_progress: true,
                project_id: Id::new("project-1").unwrap(),
                environment_instance: spacesuit_core::environment::EnvironmentInstanceId::default(),
                idempotency_key: key.clone(),
                desktop_public_key: None,
                prepared_input_reference: None,
            },
            Some(&observer),
        )
        .unwrap();
        let result = super::await_launch_completion(
            &system,
            key.clone(),
            Id::new("environment-1").unwrap(),
            response,
            true,
            Some(&observer),
        );
        assert!(result.is_err());
        assert_eq!(
            *observations.lock().unwrap(),
            [
                Some(LaunchProgressEvent::Stage(LaunchStage::PreparingWorkspace)),
                Some(sample)
            ]
        );
        let requests = system.requests.borrow();
        assert_eq!(requests.len(), 3);
        assert!(
            matches!(&requests[0], Request::LaunchRegistered { idempotency_key, observe_progress: true, .. } if idempotency_key == &key)
        );
        for request in &requests[1..] {
            assert!(
                matches!(request, Request::QueryLaunch { idempotency_key, observe_progress: true } if idempotency_key == &key)
            );
        }
    }

    #[test]
    fn current_input_launch_skips_only_confirmed_collaboration_noop() {
        use spacesuit_core::environment::{EnvironmentInstanceId, derive_environment_id};
        use spacesuit_core::operations::NamedRuntime;
        use spacesuit_provider_docker::{
            CodexRuntimeIdentity, RuntimeSshEndpoint, RuntimeSshReady,
        };
        use spacesuit_runtime::{LaunchedEnvironment, PreparedInputComparisonOutcome};

        let root = std::env::temp_dir().join(format!(
            "spacesuit-comparison-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let configuration = ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1}\nworkspace: {mode: local-only}\nagents: {codex: {personal_instructions: false}}\n",
        ).unwrap();
        let runtime = NamedRuntime {
            name: Id::new("docker").unwrap(),
            runtime_id: Id::new("runtime-1").unwrap(),
            target: DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap(),
        };
        let instance = EnvironmentInstanceId::default();
        let mut resources = native_record_fixture().resources;
        resources.environment_id =
            Id::new(derive_environment_id("project-1", &instance).unwrap()).unwrap();
        let connection = LaunchedEnvironment {
            native_client_configuration: None,
            environment_generation: 1,
            runtime: CodexRuntimeIdentity {
                primary_container_id: resources.container_ownership.resource_id.clone(),
                installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
                release: "0.110.0".to_owned(),
                architecture: TargetArchitecture::Amd64,
                runtime_digest: Digest::of_text("runtime"),
            },
            process: inspected_app_server(true),
            ssh: RuntimeSshReady {
                endpoint: RuntimeSshEndpoint {
                    host_address: "127.0.0.1".to_owned(),
                    host_port: 2222,
                    runtime_user: resources.runtime_user.clone(),
                },
                radio_endpoint: None,
                host_public_key: "host public key".to_owned(),
            },
            resources,
            last_launch_codex_update: None,
        };
        for (required, connected) in [(false, true), (true, true), (false, false)] {
            let system = Administration {
                replies: RefCell::new(VecDeque::from([
                    Ok(Response::PreparedInputsCompared {
                        outcome: PreparedInputComparisonOutcome::Equal,
                        prepared_input_reference: Some(Id::new("prepared-1").unwrap()),
                        connection: connected.then(|| Box::new(connection.clone())),
                        collaboration_configuration_required: required,
                    }),
                    Ok(Response::CollaborationConfigured {
                        enabled: false,
                        generation: 0,
                        ready_environments: 0,
                        cleanup_pending: 0,
                    }),
                ])),
                requests: RefCell::new(Vec::new()),
            };
            let enrolled = std::cell::Cell::new(false);
            let result = super::launch_with_current_inputs(
                &system,
                &root,
                &configuration,
                &runtime,
                &instance,
                "desktop public key",
                true,
                None,
                |_| {
                    enrolled.set(true);
                    Ok(())
                },
            );
            if connected {
                assert_eq!(result.unwrap().unwrap().ready().unwrap(), connection);
                assert!(enrolled.get());
            } else {
                assert!(
                    matches!(result, Err(crate::commands::CommandError::HostControl(error))
                    if error == HostControlError::provider_contract_mismatch())
                );
                assert!(!enrolled.get());
            }
            let requests = system.requests.borrow();
            assert_eq!(requests.len(), 1 + usize::from(required));
            assert!(matches!(requests[0], Request::ComparePreparedInputs { .. }));
            if required {
                assert!(matches!(&requests[1], Request::ConfigureCollaboration {
                    configuration, bundle: None, ..
                } if !configuration.enabled));
            }
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn failed_launch_displays_the_controller_diagnostic() {
        use spacesuit_core::runtime_control::RuntimeControllerControlFailure::{
            Invalid, Unavailable,
        };
        use spacesuit_runtime::ControllerAdminResponse::{Failed, ProjectNameAvailable};

        let root = std::env::temp_dir().join(format!(
            "spacesuit-launch-diagnostic-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let target = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let system = spacesuit_provider_docker::DockerRadioSystem::open(target, &root).unwrap();
        for outcome in ["failed", "uncertain"] {
            let receipt = serde_json::from_value(json!({
                "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation":"create-fresh-environment", "idempotencyKey":"launch-1",
                "runtimeId":"runtime-1", "projectId":"project-1", "outcome":outcome,
                "creationIdempotencyKey":"launch-1", "operationId":"operation-1",
                "environmentId":"environment-1", "retryable":true,
                "errorCode":if outcome == "failed" { "RTC_RUNTIME" } else { "RTC_UNCERTAIN" },
                "diagnostic":"ensure-workspace: selected image is unavailable"
            }))
            .unwrap();
            let result = super::await_runtime_launch(
                &system,
                Id::new("launch-1").unwrap(),
                Id::new("environment-1").unwrap(),
                spacesuit_runtime::ControllerAdminResponse::Launch {
                    receipt,
                    connection: None,
                },
            );
            let error = result
                .expect_err("failed launch must be reported")
                .to_string();
            assert!(error.contains("ensure-workspace: selected image is unavailable"));
            assert!(error.contains("launch again"));
        }
        let key = Id::new("private-launch-key").unwrap();
        for (response, category) in [
            (Failed { failure: Invalid }, "failed-invalid"),
            (
                Failed {
                    failure: Unavailable,
                },
                "failed-unavailable",
            ),
            (ProjectNameAvailable, "unexpected-response"),
        ] {
            let error = super::await_runtime_launch(
                &system,
                key.clone(),
                Id::new("environment-1").unwrap(),
                response,
            )
            .unwrap_err()
            .to_string();
            assert!(error.contains(&format!("response={category}")));
            assert!(error.contains(Digest::of_text(key.as_str()).as_str()));
            assert!(!error.contains(key.as_str()));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn workspace_launch_and_exec_accept_only_the_selected_normal_pending_environment() {
        let (_, target) = exec_entry_fixture("saved");
        let mut resources = target.resources;
        resources.network_access = spacesuit_provider_docker::DockerNetworkAccess::Unrestricted;
        resources.running = true;
        let receipt = serde_json::from_value(json!({
            "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION,
            "operation":"create-fresh-environment", "idempotencyKey":"launch-1",
            "runtimeId":"runtime-1", "projectId":resources.project_id(), "outcome":"pending",
            "creationIdempotencyKey":"launch-1", "operationId":"operation-1",
            "environmentId":resources.environment_id(),
        }))
        .unwrap();
        let workspace = spacesuit_runtime::WorkspaceReady {
            receipt,
            resources: resources.clone(),
            environment_generation: 1,
        };
        for case in [
            "normal",
            "full-wait",
            "wrong-key",
            "wrong-environment",
            "strong",
            "stopped",
        ] {
            let mut candidate = workspace.clone();
            match case {
                "wrong-key" => {
                    candidate.receipt.idempotency_key = Id::new("another-launch").unwrap()
                }
                "wrong-environment" => {
                    candidate.resources.environment_id = Id::new("another-environment").unwrap()
                }
                "strong" => {
                    candidate.resources.network_access =
                        spacesuit_provider_docker::DockerNetworkAccess::Isolated
                }
                "stopped" => candidate.resources.running = false,
                _ => {}
            }
            let system = Administration {
                requests: RefCell::new(Vec::new()),
                replies: RefCell::new(VecDeque::new()),
            };
            let result = super::await_launch_completion(
                &system,
                Id::new("launch-1").unwrap(),
                resources.environment_id.clone(),
                Response::WorkspaceReady {
                    workspace: Box::new(candidate.clone()),
                },
                case == "full-wait",
                None,
            );
            assert_eq!(result.is_ok(), case == "normal", "{case}");
            assert!(system.requests.borrow().is_empty());
            if matches!(case, "full-wait" | "wrong-key") {
                continue;
            }
            system
                .replies
                .borrow_mut()
                .push_back(Ok(Response::WorkspaceReady {
                    workspace: Box::new(candidate),
                }));
            let result = super::pending_workspace(
                &system,
                resources.project_id(),
                resources.environment_instance_id(),
                resources.target_fingerprint(),
            );
            assert_eq!(result.is_ok(), case == "normal", "{case}");
            assert_eq!(system.requests.borrow().len(), 1);
            assert!(matches!(
                system.requests.borrow()[0],
                Request::PendingWorkspace { .. }
            ));
        }
    }

    fn controller_test_docker(
        target: &DockerTarget,
        arguments: &[&str],
        input: Option<Vec<u8>>,
    ) -> Result<spacesuit_core::process::SupervisedProcessOutcome, String> {
        use spacesuit_core::process::{
            CancellationToken, NativeCommand, SupervisedTermination, SupervisionLimits,
        };
        use std::time::Duration;
        let mut command = NativeCommand::new("docker")
            .map_err(|error| error.to_string())?
            .args(["--context", target.context()])
            .args(arguments.iter().copied());
        for (name, value) in std::env::vars_os() {
            command = command.env(name, value);
        }
        let limits =
            SupervisionLimits::new(4 * 1024 * 1024, 4 * 1024 * 1024, Duration::from_secs(60))
                .and_then(|limits| limits.with_drain_timeout(Duration::from_secs(2)))
                .map_err(|error| error.to_string())?;
        let result = command
            .run_supervised(input, limits, CancellationToken::default())
            .map_err(|error| error.to_string())?;
        if result.termination != SupervisedTermination::Natural {
            return Err(format!(
                "Docker test command ended {:?}",
                result.termination
            ));
        }
        Ok(result)
    }

    fn controller_test_request(
        target: &DockerTarget,
        controller: &str,
        adapter: &str,
        request: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let result = controller_test_docker(
            target,
            &[
                "exec",
                "-i",
                controller,
                "/usr/local/bin/spacesuit-runtime-controller",
                adapter,
            ],
            Some(serde_json::to_vec(&request).map_err(|error| error.to_string())?),
        )?;
        if result.process
            != (spacesuit_core::process::NativeProcessTermination::Exit { exit_code: 0 })
        {
            return Err(format!(
                "Controller test {} request failed: {}",
                request["kind"].as_str().unwrap_or("unknown"),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
        serde_json::from_slice(&result.stdout).map_err(|error| error.to_string())
    }

    // Cleanup uses the same captured Controller ID and current product fences.
    // A failed inventory or an unexpected owner preserves resources for inspection.
    fn controller_test_cleanup(
        target: &DockerTarget,
        controller: &str,
        runtime_id: &Id,
        launched: &[DockerResourceSet],
    ) -> Result<(), String> {
        let call = |adapter, request| controller_test_request(target, controller, adapter, request);
        let inventory = call("admin", json!({"kind":"inventory"}))?;
        let projects = inventory["projects"]
            .as_array()
            .ok_or("cleanup inventory has no projects")?;
        let environments = inventory["environments"]
            .as_array()
            .ok_or("cleanup inventory has no environments")?;
        if projects
            .iter()
            .any(|project| project["projectId"] != "runtime-lifecycle-canary")
            || environments
                .iter()
                .any(|entry| entry["environment"]["projectId"] != "runtime-lifecycle-canary")
            || !inventory["unfinished_environment"].is_null()
        {
            return Err(
                "cleanup found unexpected ownership or unfinished work; resources retained"
                    .to_owned(),
            );
        }
        for entry in environments {
            let environment = &entry["environment"];
            let request = json!({
                "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION, "operation":"delete-environment",
                "runtimeId":runtime_id, "projectId":"runtime-lifecycle-canary",
                "environmentId":environment["environmentId"],
                "registrationGeneration":environment["profileGeneration"],
                "expectedEnvironmentGeneration":environment["environmentGeneration"],
                "idempotencyKey":format!("cleanup-{}", environment["environmentId"].as_str().ok_or("missing environment ID")?),
                "retainState":false
            });
            let response = call("request", json!({"kind":"runtime", "request":request}))?;
            if response["receipt"]["outcome"] != "deleted" {
                return Err(format!("owned environment cleanup failed: {response}"));
            }
        }
        if !projects.is_empty() {
            let response = call(
                "admin",
                json!({"kind":"unregister-project", "project_id":"runtime-lifecycle-canary"}),
            )?;
            if response["kind"] != "project-unregistered" {
                return Err(format!("owned project cleanup failed: {response}"));
            }
        }
        let final_inventory = call("admin", json!({"kind":"inventory"}))?;
        if final_inventory["environments"] != json!([]) || final_inventory["projects"] != json!([])
        {
            return Err("owned Controller cleanup left registered resources".to_owned());
        }
        for resources in launched {
            for kind in ["container", "volume", "network"] {
                let owner = format!("label=dev.spacesuit.owner={}", resources.owner_id);
                let nonce = format!(
                    "label=dev.spacesuit.creation-nonce={}",
                    resources.creation_nonce
                );
                let mut arguments = vec![
                    kind, "ls", "--quiet", "--filter", &owner, "--filter", &nonce,
                ];
                if kind == "container" {
                    arguments.push("--all");
                }
                let observed = controller_test_docker(target, &arguments, None)?;
                if observed.process
                    != (spacesuit_core::process::NativeProcessTermination::Exit { exit_code: 0 })
                    || !observed.stdout.iter().all(u8::is_ascii_whitespace)
                {
                    return Err(format!(
                        "owned {kind} absence was not proven after Controller deletion"
                    ));
                }
            }
        }
        Ok(())
    }

    // TC-ACC-HOST-CONTROL-002 and WP-026 K31: real Controller lifecycle,
    // registered remote Fresh, and automatic installed-Codex continuation.
    // The fixture owns its state and private Hub and never registers Desktop.
    #[test]
    #[ignore = "requires an empty disposable Controller, fixed test image, and verified Codex package identities"]
    fn runtime_controller_owns_launch_stop_start_and_full_removal() {
        use spacesuit_core::process::NativeProcessTermination;
        use spacesuit_core::{
            environment::EnvironmentInstanceId, runtime_control::RuntimeControllerQuota,
        };
        use spacesuit_runtime::PreparedLaunch;
        use std::time::{Duration, Instant};
        let controller = std::env::var("SPACESUIT_TEST_CONTROLLER").unwrap();
        assert!(controller.starts_with("spacesuit-wp026-"));
        let runtime_id = Id::new(std::env::var("SPACESUIT_TEST_RUNTIME_ID").unwrap()).unwrap();
        let root = fs::canonicalize(std::env::var("SPACESUIT_TEST_PROJECT").unwrap()).unwrap();
        let image = std::env::var("SPACESUIT_TEST_IMAGE").unwrap();
        let initial_release = std::env::var("SPACESUIT_TEST_CODEX_INITIAL_RELEASE").unwrap();
        let initial_digest =
            Digest::try_from(std::env::var("SPACESUIT_TEST_CODEX_INITIAL_PACKAGE_DIGEST").unwrap())
                .unwrap();
        let expected_release = std::env::var("SPACESUIT_TEST_CODEX_RELEASE").unwrap();
        let expected_digest =
            Digest::try_from(std::env::var("SPACESUIT_TEST_CODEX_PACKAGE_DIGEST").unwrap())
                .unwrap();
        assert_eq!(
            spacesuit_core::codex::is_newer(&expected_release, &initial_release),
            Some(true)
        );
        let target = super::selected_docker_target().unwrap();
        let docker = |arguments: &[&str]| controller_test_docker(&target, arguments, None).unwrap();
        let success = |result: &spacesuit_core::process::SupervisedProcessOutcome| {
            result.process == (NativeProcessTermination::Exit { exit_code: 0 })
        };
        let inspected = docker(&["inspect", "--format", "{{.Id}}", &controller]);
        assert!(success(&inspected));
        let controller = String::from_utf8(inspected.stdout)
            .unwrap()
            .trim()
            .to_owned();
        assert!(controller.len() == 64 && controller.bytes().all(|byte| byte.is_ascii_hexdigit()));
        let call = |adapter: &str, request: serde_json::Value| {
            controller_test_request(&target, &controller, adapter, request).unwrap()
        };
        let initial = call("admin", json!({"kind":"inventory"}));
        assert_eq!(initial["environments"], json!([]));
        assert_eq!(initial["projects"], json!([]));
        let key = format!(
            "qualification-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        );
        let fresh_key = format!("fresh-{key}");
        let mut launched = Vec::new();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            fs::create_dir_all(root.join(".devcontainer")).unwrap();
            fs::write(
                root.join(".devcontainer/spacesuit.compose.yaml"),
                format!("services:\n  spacesuit:\n    image: {image}\n"),
            )
            .unwrap();
            let auth_source = root.join("auth.json");
            let read_only_source = root.join("read-only.txt");
            fs::write(&auth_source, b"{\"OPENAI_API_KEY\":\"synthetic-canary\"}").unwrap();
            fs::write(&read_only_source, b"read-only-canary").unwrap();
            let prepare = |auto_update, radio_enabled| {
                let radio = if radio_enabled {
                    json!({"enabled":true,"slack":{
                        "app_token":"env://SPACESUIT_TEST_APP_TOKEN",
                        "bot_token":"env://SPACESUIT_TEST_BOT_TOKEN"
                    }})
                } else {
                    json!({"enabled":false})
                };
                let configuration = ConfigurationDocument::from_yaml_bytes(&serde_json::to_vec(&json!({
            "schema_version":"1", "project":{"name":"runtime-lifecycle-canary"},
            "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
            "network":{"mode":"default-allow"}, "radio":radio,
            "agents":{"codex":{"auto_update":auto_update}},
            "authentication":{"codex":{"file":auth_source}},
            "mounts":{"read_only":[{"source":read_only_source,"target":"/mnt/read-only-canary"}]}
        })).unwrap()).unwrap();
                let (project, ()) = super::prepare_registered_project(
                    &root,
                    configuration,
                    &super::NamedRuntime {
                        name: Id::new("docker").unwrap(),
                        runtime_id: runtime_id.clone(),
                        target: target.clone(),
                    },
                    false,
                    None,
                    || {
                        Ok((
                            RuntimeControllerQuota {
                                max_environments: 2,
                                max_running_environments: 2,
                            },
                            (),
                        ))
                    },
                )
                .unwrap();
                assert!(
                    !project.codex_image_refresh_allowed,
                    "fixture image must be fixed by digest"
                );
                project
            };
            let project = prepare(false, false);
            let registered = call(
                "admin",
                json!({"kind":"register-project", "project":project}),
            );
            assert_eq!(registered["kind"], "project-registered", "{registered}");
            let public_key_text = fs::read_to_string(root.join("client.pub")).unwrap();
            let public_key = public_key_text
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            let launch = PreparedLaunch {
                project,
                environment_instance: EnvironmentInstanceId::new("main").unwrap(),
                idempotency_key: Id::new(key.clone()).unwrap(),
                rebuild: false,
                cleanup: None,
                desktop_public_key: Some(public_key),
                source_ref: None,
            };
            let started = Instant::now();
            let first = call("admin", json!({"kind":"launch-prepared", "launch":launch}));
            assert_eq!(first["kind"], "launch", "{first}");
            // The submission client has exited. The container owns all remaining work.
            let deadline = Instant::now() + Duration::from_secs(180);
            let completed = loop {
                let current = call(
                    "admin",
                    json!({"kind":"query-launch", "idempotency_key":key}),
                );
                if current["connection"].is_object() {
                    break current;
                }
                assert_eq!(current["receipt"]["outcome"], "pending", "{current}");
                assert!(Instant::now() < deadline, "launch did not complete");
                std::thread::sleep(Duration::from_millis(250));
            };
            let ready_elapsed = started.elapsed();
            let replay = call("admin", json!({"kind":"launch-prepared", "launch":launch}));
            assert_eq!(replay["receipt"], completed["receipt"]);
            let observed = call(
                "admin",
                json!({"kind":"query-launch", "idempotency_key":key}),
            );
            assert_eq!(
                observed["connection"]["resources"]["computeInstanceId"],
                completed["connection"]["resources"]["computeInstanceId"]
            );
            let name = completed["connection"]["resources"]["containerName"]
                .as_str()
                .unwrap();
            let resources: DockerResourceSet =
                serde_json::from_value(completed["connection"]["resources"].clone()).unwrap();
            launched.push(resources.clone());
            super::publish_compose_environment(&root, &resources).unwrap();
            assert!(
                fs::read_to_string(root.join(".devcontainer/.env"))
                    .unwrap()
                    .contains(&format!("COMPOSE_PROJECT_NAME={name}\n"))
            );
            // Dev Containers discovers an existing Compose service by these labels.
            let discovered = docker(&[
                "ps",
                "--all",
                "--quiet",
                "--no-trunc",
                "--filter",
                &format!("label=com.docker.compose.project={name}"),
                "--filter",
                "label=com.docker.compose.service=spacesuit",
            ]);
            assert!(
                success(&discovered),
                "{}",
                String::from_utf8_lossy(&discovered.stderr)
            );
            assert_eq!(
                String::from_utf8(discovered.stdout).unwrap().trim(),
                resources.compute_instance_id.as_ref().unwrap().as_str()
            );
            let compute = resources.compute_instance_id.as_ref().unwrap().as_str();
            let useful = docker(&[
                "exec",
                compute,
                "sh",
                "-c",
                "set -eu; printf 'controller-work\\n' > /workspace/lifecycle-canary; test \"$(cat /workspace/lifecycle-canary)\" = controller-work",
            ]);
            assert!(success(&useful));
            eprintln!(
                "K25 Docker prepared launch: ready_ms={} useful_work_ms={}",
                ready_elapsed.as_millis(),
                started.elapsed().as_millis()
            );
            fs::write(
                &auth_source,
                br#"{"OPENAI_API_KEY":"host-refreshed-canary"}"#,
            )
            .unwrap();
            let mounted = docker(&["exec", compute, "cat", "/home/developer/.codex/auth.json"]);
            assert!(success(&mounted));
            assert_eq!(mounted.stdout, fs::read(&auth_source).unwrap());
            assert!(success(&docker(&[
                "exec",
                compute,
                "sh",
                "-c",
                r#"printf '%s' '{"OPENAI_API_KEY":"container-refreshed-canary"}' > /home/developer/.codex/auth.json"#
            ])));
            assert_eq!(
                fs::read(&auth_source).unwrap(),
                br#"{"OPENAI_API_KEY":"container-refreshed-canary"}"#
            );
            assert!(!success(&docker(&[
                "exec",
                compute,
                "sh",
                "-c",
                "printf forbidden > /mnt/read-only-canary"
            ])));
            assert_eq!(fs::read(&read_only_source).unwrap(), b"read-only-canary");
            assert!(success(&docker(&["restart", &controller])));
            let restart_deadline = Instant::now() + Duration::from_secs(30);
            while !success(&docker(&[
                "exec",
                &controller,
                "/usr/local/bin/spacesuit-runtime-controller",
                "health",
            ])) {
                assert!(
                    Instant::now() < restart_deadline,
                    "Controller did not restart"
                );
                std::thread::sleep(Duration::from_millis(250));
            }
            for (operation, outcome, retain) in [
                ("stop-environment", "stopped-retained", Some(true)),
                ("start-environment", "started", None),
                ("delete-environment", "deleted", Some(false)),
            ] {
                let inventory = call("admin", json!({"kind":"inventory"}));
                assert_eq!(inventory["environments"].as_array().unwrap().len(), 1);
                let environment = &inventory["environments"][0]["environment"];
                let mut request = json!({
                    "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION, "operation":operation,
                    "runtimeId":runtime_id, "projectId":"runtime-lifecycle-canary",
                    "environmentId":environment["environmentId"],
                    "registrationGeneration":environment["profileGeneration"],
                    "expectedEnvironmentGeneration":environment["environmentGeneration"],
                    "idempotencyKey":format!("{operation}-{key}")
                });
                if let Some(retain) = retain {
                    request["retainState"] = json!(retain);
                }
                let response = call("request", json!({"kind":"runtime", "request":request}));
                assert_eq!(response["receipt"]["outcome"], outcome, "{response}");
                if operation == "start-environment" {
                    let read = docker(&["exec", compute, "cat", "/workspace/lifecycle-canary"]);
                    assert!(success(&read));
                    assert_eq!(read.stdout, b"controller-work\n");
                }
            }
            let final_inventory = call("admin", json!({"kind":"inventory"}));
            assert_eq!(final_inventory["environments"], json!([]));
            assert_eq!(final_inventory["projects"].as_array().unwrap().len(), 1);
            let absent = docker(&[
                "ps",
                "--all",
                "--quiet",
                "--no-trunc",
                "--filter",
                &format!("id={compute}"),
            ]);
            assert!(success(&absent));
            assert!(absent.stdout.is_empty());

            // Exercise the remote boundary using only the saved registration and
            // its advertised template. No PreparedLaunch accompanies this request.
            // Remote Fresh has no desktop key, so its saved profile needs Radio.
            let registered = call(
                "admin",
                json!({"kind":"register-project", "project":prepare(false, true)}),
            );
            assert_eq!(registered["kind"], "project-registered", "{registered}");
            let fresh_request = json!({
                "contractVersion":RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation":"create-fresh-environment", "runtimeId":runtime_id,
                "projectId":"runtime-lifecycle-canary", "templateId":registered["project"]["templateId"],
                "templateRevision":registered["project"]["templateRevision"],
                "idempotencyKey":fresh_key, "sessionName":"remote"
            });
            let started = Instant::now();
            let admitted = call(
                "request",
                json!({"kind":"runtime", "request":fresh_request}),
            );
            assert!(
                matches!(
                    admitted["receipt"]["outcome"].as_str(),
                    Some("pending" | "created")
                ),
                "{admitted}"
            );
            let deadline = Instant::now() + Duration::from_secs(180);
            let completed = loop {
                let current = call(
                    "admin",
                    json!({"kind":"query-launch", "idempotency_key":fresh_key}),
                );
                if current["connection"].is_object() {
                    break current;
                }
                assert_eq!(current["receipt"]["outcome"], "pending", "{current}");
                assert!(
                    Instant::now() < deadline,
                    "remote Fresh launch did not complete"
                );
                std::thread::sleep(Duration::from_millis(250));
            };
            let ready_elapsed = started.elapsed();
            let replay = call(
                "request",
                json!({"kind":"runtime", "request":fresh_request}),
            );
            assert_eq!(replay["receipt"], completed["receipt"]);
            let before: spacesuit_runtime::LaunchedEnvironment =
                serde_json::from_value(completed["connection"].clone()).unwrap();
            launched.push(before.resources.clone());
            let replay_inventory = call("admin", json!({"kind":"inventory"}));
            assert_eq!(
                replay_inventory["environments"].as_array().unwrap().len(),
                1
            );
            assert_eq!(
                replay_inventory["environments"][0]["environment"]["environmentId"],
                before.resources.environment_id.as_str()
            );
            let replayed = call(
                "admin",
                json!({"kind":"query-launch", "idempotency_key":fresh_key}),
            );
            assert_eq!(
                replayed["connection"]["resources"],
                completed["connection"]["resources"]
            );
            assert_eq!(before.runtime.release, initial_release);
            assert_eq!(before.runtime.runtime_digest, initial_digest);
            let environment = before.resources.environment_id.as_str();
            let compute = before
                .resources
                .compute_instance_id
                .as_ref()
                .unwrap()
                .as_str();
            let mut provider = super::DockerFoundationProvider::new(target.clone());
            let mut rpc = |connection: &spacesuit_runtime::LaunchedEnvironment,
                           method: &str,
                           params: serde_json::Value| {
                spacesuit_runtime::app_server_session(
                    &mut provider,
                    &connection.resources,
                    &connection.process,
                    |request| request(method, &params),
                )
                .unwrap()
            };
            let thread = rpc(
                &before,
                "thread/start",
                json!({"cwd":"/workspace", "approvalPolicy":"never", "sandbox":"danger-full-access"}),
            );
            let thread = thread["thread"]["id"]
                .as_str()
                .expect("official thread ID")
                .to_owned();
            let has_success = |history: &serde_json::Value, marker: &str| {
                history["thread"]["turns"].as_array().is_some_and(|turns| {
                    turns.iter().any(|turn| {
                        turn["items"].as_array().is_some_and(|items| {
                            items.iter().any(|item| {
                                item["type"] == "commandExecution"
                                    && item["source"] == "userShell"
                                    && item["exitCode"] == 0
                                    && item["status"] == "completed"
                                    && item["aggregatedOutput"]
                                        .as_str()
                                        .is_some_and(|output| output.trim() == marker)
                            })
                        })
                    })
                })
            };
            rpc(
                &before,
                "thread/shellCommand",
                json!({"threadId":thread,
            "command":r#"set -eu; cd /workspace; printf '%s\n' 'total() {' '  result=0' '  for number do result=$((result + number)); done' '  printf "%s\n" "$result"' '}' > controller_total.sh; . ./controller_total.sh; test "$(total 2 3)" = 5; test "$(total)" = 0; printf 'fresh-before-update-ok\n'"#, "timeoutMs":10000}),
            );
            let deadline = Instant::now() + Duration::from_secs(20);
            let original = loop {
                let history = rpc(
                    &before,
                    "thread/read",
                    json!({"threadId":thread, "includeTurns":true}),
                );
                if has_success(&history, "fresh-before-update-ok") {
                    break history;
                }
                assert!(
                    Instant::now() < deadline,
                    "Fresh app-server useful work did not complete"
                );
                std::thread::sleep(Duration::from_millis(250));
            };
            eprintln!(
                "K25 Docker remote Fresh: ready_ms={} useful_work_ms={}",
                ready_elapsed.as_millis(),
                started.elapsed().as_millis()
            );
            let original_turns: Vec<_> = original["thread"]["turns"]
                .as_array()
                .unwrap()
                .iter()
                .map(|turn| turn["id"].clone())
                .collect();
            assert!(!original_turns.is_empty());

            // Enable ordinary automatic policy only after old-package useful work.
            // The Controller must discover, verify, prepare and idle-activate the
            // pinned official successor without an explicit update/start request.
            let enabled = call(
                "admin",
                json!({"kind":"register-project", "project":prepare(true, true)}),
            );
            assert_eq!(enabled["kind"], "project-registered", "{enabled}");
            let update_started = Instant::now();
            let deadline = update_started + Duration::from_secs(600);
            let after: spacesuit_runtime::LaunchedEnvironment = loop {
                let status = call(
                    "admin",
                    json!({"kind":"codex-update-status", "project_id":"runtime-lifecycle-canary", "environment_id":environment}),
                );
                assert_eq!(status["kind"], "codex-update-status", "{status}");
                assert_ne!(status["status"]["phase"], "failed", "{status}");
                if let Some(available) = status["status"]["availableRelease"].as_str() {
                    assert_eq!(
                        available, expected_release,
                        "official successor changed; select and verify fresh metadata"
                    );
                }
                let connection = call(
                    "admin",
                    json!({"kind":"environment-connection", "project_id":"runtime-lifecycle-canary", "environment_id":environment}),
                );
                if connection["connection"]["runtime"]["release"] == expected_release {
                    break serde_json::from_value(connection["connection"].clone()).unwrap();
                }
                assert!(
                    Instant::now() < deadline,
                    "automatic Codex update did not complete: {status}"
                );
                std::thread::sleep(Duration::from_secs(2));
            };
            assert_eq!(after.runtime.runtime_digest, expected_digest);
            assert_eq!(after.resources, before.resources);
            assert_eq!(after.environment_generation, before.environment_generation);
            assert!(after.process.running);
            assert!(after.process.process_generation > before.process.process_generation);
            assert_eq!(after.process.runtime_digest, expected_digest);
            let resumed = rpc(
                &after,
                "thread/resume",
                json!({"threadId":thread, "cwd":"/workspace", "approvalPolicy":"never", "sandbox":"danger-full-access"}),
            );
            assert_eq!(resumed["thread"]["id"], thread);
            let retained = resumed["thread"]["turns"].as_array().unwrap();
            assert!(
                original_turns
                    .iter()
                    .all(|id| retained.iter().any(|turn| turn["id"] == *id))
            );
            rpc(
                &after,
                "thread/shellCommand",
                json!({"threadId":thread,
            "command":r#"set -eu; cd /workspace; printf '\nupdated=true\n' >> controller_total.sh; . ./controller_total.sh; test "$(total -4 7 1)" = 4; test "$updated" = true; printf 'fresh-after-update-ok\n'"#, "timeoutMs":10000}),
            );
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let history = rpc(
                    &after,
                    "thread/read",
                    json!({"threadId":thread, "includeTurns":true}),
                );
                if has_success(&history, "fresh-after-update-ok") {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "retained thread could not perform useful work after the automatic update"
                );
                std::thread::sleep(Duration::from_millis(250));
            }
            let useful = docker(&[
                "exec",
                compute,
                "sh",
                "-c",
                r#"set -eu; . /workspace/controller_total.sh; test "$(total 2 3)" = 5; test "$updated" = true"#,
            ]);
            assert!(success(&useful));
            eprintln!(
                "K31 Docker automatic update: {initial_release} -> {expected_release}; retained compute/storage/thread and useful work passed in {} ms",
                update_started.elapsed().as_millis()
            );
        }));
        let cleanup = controller_test_cleanup(&target, &controller, &runtime_id, &launched);
        if let Err(error) = &cleanup {
            eprintln!("Controller fixture cleanup: {error}");
        }
        if let Err(panic) = outcome {
            std::panic::resume_unwind(panic);
        }
        cleanup.unwrap();
    }

    fn inspected_app_server(running: bool) -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: Id::new("app-server-environment-1").unwrap(),
            process_generation: 4,
            primary_container_id: Id::new("spacesuit-project-1").unwrap(),
            socket_path: "/run/spacesuit/app-server-4.sock".to_owned(),
            pid: running.then_some(100),
            running,
            runtime_digest: Digest::of_text("runtime"),
        }
    }

    fn app_server_inspection_response(
        generation: u64,
        process: &AppServerProcess,
    ) -> ProviderResponse<DockerFoundationResponse> {
        let exact = generation == process.process_generation;
        let record = native_record_fixture();
        let request = DockerFoundationRequest::InspectAppServer(
            AppServerRequest::new(
                record.resources().clone(),
                process.app_server_instance_id.clone(),
                generation,
                process.runtime_digest.clone(),
            )
            .unwrap(),
        )
        .bind(
            record.target(),
            record.plan(),
            Id::new(format!("inspect-app-server-{generation}")).unwrap(),
            Id::new(format!("inspect-app-server-{generation}-key")).unwrap(),
        )
        .unwrap();
        let payload = if exact {
            DockerFoundationResponse::AppServer(process.clone())
        } else {
            DockerFoundationResponse::Rejected(FoundationRejection {
                code: FoundationRejectionCode::DkrProcessConflict,
                message: "app-server inspection found a different or additional process".to_owned(),
            })
        };
        payload
            .bind(
                &request.envelope,
                record.target(),
                Some(record.resources()),
                if exact {
                    ProviderStatus::Succeeded
                } else {
                    ProviderStatus::Failed
                },
            )
            .unwrap()
    }

    // TC-CON-HOST-CONTROL-001: a retained local launch preserves an exact live
    // app-server and restores a missing process only after lifecycle fencing.
    #[test]
    fn retained_launch_reuses_a_live_app_server_without_retiring_remote_authority() {
        let inspected = inspected_app_server(true);
        let process = reuse_or_start_app_server(
            &mut (),
            inspected.clone(),
            Some(4),
            |_| panic!("a live app-server must not be quiesced for replacement"),
            |_, _| panic!("a live app-server must not be started again"),
        )
        .unwrap();
        assert_eq!(process, inspected);
    }

    #[test]
    fn retained_launch_fences_remote_authority_before_replacing_a_missing_app_server() {
        let mut prepared = false;
        let process = reuse_or_start_app_server(
            &mut prepared,
            inspected_app_server(false),
            Some(7),
            |prepared| {
                *prepared = true;
                Ok(())
            },
            |prepared, generation| {
                assert!(*prepared);
                assert_eq!(generation, 8);
                let mut process = inspected_app_server(true);
                process.process_generation = generation;
                Ok(process)
            },
        )
        .unwrap();
        assert!(process.running);
        assert_eq!(process.process_generation, 8);
    }

    #[test]
    fn failed_lifecycle_preparation_prevents_app_server_start() {
        let error = reuse_or_start_app_server(
            &mut (),
            inspected_app_server(false),
            Some(4),
            |_| Err(HostControlError::partial_state().into()),
            |_, _| panic!("failed lifecycle preparation must prevent start dispatch"),
        )
        .unwrap_err();
        assert!(matches!(
            error,
            super::CommandError::HostControl(error)
                if error.code.as_str() == "OPS_PARTIAL_STATE"
        ));
    }

    #[test]
    fn exhausted_app_server_generation_prevents_lifecycle_mutation() {
        assert!(
            reuse_or_start_app_server(
                &mut (),
                inspected_app_server(false),
                Some(u64::MAX),
                |_| panic!("generation exhaustion must be rejected before mutation"),
                |_, _| panic!("generation exhaustion must prevent start dispatch"),
            )
            .is_err()
        );
    }

    // TC-CON-HOST-CONTROL-001: the durable start intent survives loss of the
    // provider receipt and guides exact inspection rather than a blind replay.
    #[test]
    fn retained_launch_reopens_and_reuses_a_started_but_unrecorded_app_server() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-unrecorded-app-server-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let record = native_record_fixture();
        let process = inspected_app_server(true);
        for (index, (disposition, rejected_higher)) in [
            (None, true),
            (Some(ProviderDisposition::Partial), true),
            (Some(ProviderDisposition::ContractMismatch), true),
            (None, false),
        ]
        .into_iter()
        .enumerate()
        {
            let path = root.join(format!("journal-{index}.jsonl"));
            let operation_id = Id::new("start-app-server-generation-4-0").unwrap();
            let mut journal = Journal::open(&path).unwrap();
            journal
                .append(
                    "2026-09-04T00:00:00Z",
                    JournalEvent::Intent {
                        operation_id: operation_id.clone(),
                        idempotency_key: Id::new(format!("{operation_id}-key")).unwrap(),
                        intent_digest: app_server_start_fingerprint(
                            record.target(),
                            record.plan(),
                            record.resources(),
                            &operation_id,
                            process.process_generation,
                            &process.runtime_digest,
                        )
                        .unwrap(),
                    },
                )
                .unwrap();
            if let Some(disposition) = disposition {
                journal
                    .append(
                        "2026-09-04T00:00:01Z",
                        JournalEvent::ProviderObserved {
                            operation_id,
                            disposition,
                            receipt_digest: None,
                        },
                    )
                    .unwrap();
            }
            // A later attempted generation was rejected before mutation, for
            // example because the prior delayed process appeared meanwhile.
            let rejected_id = Id::new("start-app-server-generation-5-2").unwrap();
            journal
                .append(
                    "2026-09-04T00:00:02Z",
                    JournalEvent::Intent {
                        operation_id: rejected_id.clone(),
                        idempotency_key: Id::new(format!("{rejected_id}-key")).unwrap(),
                        intent_digest: app_server_start_fingerprint(
                            record.target(),
                            record.plan(),
                            record.resources(),
                            &rejected_id,
                            5,
                            &process.runtime_digest,
                        )
                        .unwrap(),
                    },
                )
                .unwrap();
            if rejected_higher {
                journal
                    .append(
                        "2026-09-04T00:00:03Z",
                        JournalEvent::ProviderObserved {
                            operation_id: rejected_id,
                            disposition: ProviderDisposition::Failed,
                            receipt_digest: None,
                        },
                    )
                    .unwrap();
            }
            // The provider started generation 4, but local state still says 3
            // and the launcher exits before recording a successful observation.
            drop(journal);
            let reopened = Journal::open(&path).unwrap();
            let generations = app_server_generation_candidates(
                &reopened,
                record.target(),
                record.plan(),
                record.resources(),
                &process.runtime_digest,
                Some(3),
            )
            .unwrap();
            assert!(generations.contains(&process.process_generation));
            assert_eq!(generations.contains(&5), !rejected_higher);
            let mut inspected = Vec::new();
            let observed = inspect_app_server_generations(&generations, |generation| {
                inspected.push(generation);
                Ok(app_server_inspection_response(generation, &process))
            })
            .unwrap();
            assert_eq!(
                inspected,
                if rejected_higher { vec![4] } else { vec![5, 4] }
            );
            let recovered = reuse_or_start_app_server(
                &mut (),
                observed,
                generations.last().copied(),
                |_| panic!("the exact recovered process must retain remote authority"),
                |_, _| panic!("the uncertain start must never be replayed"),
            )
            .unwrap();
            assert_eq!(recovered, process);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn app_server_recovery_ignores_intent_for_a_different_runtime_or_identity() {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-app-server-intent-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let mut journal = Journal::open(root.join("journal.jsonl")).unwrap();
        let record = native_record_fixture();
        let environment_id = record.resources().environment_id.clone();
        let process = inspected_app_server(true);
        for (index, environment, instance, runtime) in [
            (
                0,
                Id::new("another-environment").unwrap(),
                process.app_server_instance_id.clone(),
                process.runtime_digest.clone(),
            ),
            (
                1,
                environment_id.clone(),
                Id::new("another-instance").unwrap(),
                process.runtime_digest.clone(),
            ),
            (
                2,
                environment_id.clone(),
                process.app_server_instance_id.clone(),
                Digest::of_text("another-runtime"),
            ),
        ] {
            let operation_id = Id::new(format!("start-app-server-generation-9-{index}")).unwrap();
            let mut resources = record.resources().clone();
            resources.environment_id = environment;
            let intended = DockerFoundationRequest::StartAppServer(
                AppServerRequest::new(resources, instance, 9, runtime).unwrap(),
            )
            .bind(
                record.target(),
                record.plan(),
                operation_id.clone(),
                Id::new(format!("{operation_id}-key")).unwrap(),
            )
            .unwrap();
            journal
                .append(
                    "2026-09-04T00:00:00Z",
                    JournalEvent::Intent {
                        operation_id: operation_id.clone(),
                        idempotency_key: Id::new(format!("{operation_id}-key")).unwrap(),
                        intent_digest: intended.envelope.request_fingerprint,
                    },
                )
                .unwrap();
        }
        assert!(
            app_server_generation_candidates(
                &journal,
                record.target(),
                record.plan(),
                record.resources(),
                &process.runtime_digest,
                None
            )
            .unwrap()
            .is_empty()
        );
        drop(journal);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recorded_candidates_do_not_accept_an_unknown_process_or_hide_other_failures() {
        let generations = BTreeSet::from([3, 4, 5]);
        let mut unknown = inspected_app_server(true);
        unknown.process_generation = 9;
        assert!(
            inspect_app_server_generations(&generations, |generation| {
                Ok(app_server_inspection_response(generation, &unknown))
            })
            .is_err()
        );
        for code in [
            FoundationRejectionCode::DkrOwnershipMismatch,
            FoundationRejectionCode::DkrArtifactIntegrity,
            FoundationRejectionCode::DkrContractMismatch,
        ] {
            let mut calls = 0;
            assert!(
                inspect_app_server_generations(&generations, |generation| {
                    calls += 1;
                    let mut response = app_server_inspection_response(generation, &unknown);
                    let DockerFoundationResponse::Rejected(rejection) = &mut response.payload
                    else {
                        unreachable!()
                    };
                    rejection.code = code;
                    Ok(response)
                })
                .is_err()
            );
            assert_eq!(calls, 1);
        }
    }

    #[test]
    fn radio_cannot_be_disabled_while_radio_state_is_retained() {
        assert!(validate_radio_relaunch_state(true, true).is_ok());
        assert!(validate_radio_relaunch_state(false, false).is_ok());

        let error = validate_radio_relaunch_state(false, true).unwrap_err();
        assert!(matches!(
            error,
            crate::commands::CommandError::HostControl(error)
                if error.code.as_str() == "OPS_INVALID_REQUEST"
                    && error.message.contains("spacesuit remove")
        ));
    }

    #[test]
    fn remote_only_controller_registration_allows_relaunch_with_radio_disabled() {
        let (root, store, _state, mut record) = registered_native_environment_fixture();
        assert!(super::validate_radio_relaunch_transition(false, Some(&record)).is_err());
        record.radio_credential = DockerRadioCredentialRegistration::Unregistered;
        assert!(!record.retains_radio_state());
        assert!(super::validate_radio_relaunch_transition(false, Some(&record)).is_ok());
        drop(store);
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

    fn controller_capability(
        profile_id: &str,
        profile_generation: u64,
        environment_generation: u64,
    ) -> RuntimeControllerEnvironmentCapability {
        RuntimeControllerEnvironmentCapability {
            runtime_id: Id::new("local-runtime").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            profile_id: Id::new(profile_id).unwrap(),
            profile_generation,
            environment_generation,
            app_server_process_generation: environment_generation,
            running: true,
            restart_supported: true,
            delete_supported: false,
        }
    }

    #[test]
    fn radio_credential_identity_survives_remote_generation_advance() {
        let original = Id::new("environment-environment-1-generation-1").unwrap();
        let registered = next_radio_credential_registration(
            &DockerRadioCredentialRegistration::Unregistered,
            original.clone(),
            1,
        )
        .unwrap();

        let after_remote_restart =
            next_radio_credential_registration(&registered, original.clone(), 2).unwrap();
        assert_eq!(
            after_remote_restart,
            DockerRadioCredentialRegistration::Registered {
                credential_ref: original,
                observed_environment_generation: 2,
            }
        );
        assert!(
            next_radio_credential_registration(
                &after_remote_restart,
                Id::new("unexpected-credential").unwrap(),
                2,
            )
            .is_err()
        );
    }

    #[test]
    fn radio_credential_repair_accepts_only_the_exact_successor_and_keeps_retirement_pending() {
        let previous = Id::new("environment-retained-generation-1").unwrap();
        let next = Id::new(
            spacesuit_radio::environment_credential_replacement_ref(
                &spacesuit_radio::RadioId::new(previous.as_str()).unwrap(),
            )
            .unwrap()
            .as_str(),
        )
        .unwrap();
        let registered = next_radio_credential_registration(
            &DockerRadioCredentialRegistration::Unregistered,
            previous.clone(),
            1,
        )
        .unwrap();
        assert!(next_radio_credential_registration(&registered, next.clone(), 1).is_err());
        let pending =
            super::repaired_radio_credential_registration(&registered, &previous, next.clone(), 1)
                .unwrap();
        let recovered: DockerRadioCredentialRegistration =
            serde_json::from_slice(&serde_json::to_vec(&pending).unwrap()).unwrap();
        assert_eq!(
            next_radio_credential_registration(&recovered, next.clone(), 1).unwrap(),
            pending
        );
        assert_eq!(
            completed_radio_credential_replacement(&pending, &previous, &next).unwrap(),
            DockerRadioCredentialRegistration::Registered {
                credential_ref: next.clone(),
                observed_environment_generation: 1
            }
        );
        assert!(
            super::repaired_radio_credential_registration(
                &registered,
                &previous,
                Id::new("arbitrary-key").unwrap(),
                1
            )
            .is_err()
        );
        assert!(
            super::repaired_radio_credential_registration(&registered, &previous, next, 2).is_err()
        );
    }

    #[test]
    fn radio_credential_replacement_retains_the_previous_ref_until_completion() {
        let previous = Id::new("environment-environment-1-generation-1").unwrap();
        let next = Id::new("environment-environment-1-generation-2").unwrap();
        let registered = next_radio_credential_registration(
            &DockerRadioCredentialRegistration::Unregistered,
            previous.clone(),
            1,
        )
        .unwrap();
        let pending = next_radio_credential_registration(&registered, next.clone(), 2).unwrap();
        assert_eq!(
            pending,
            DockerRadioCredentialRegistration::ReplacementPending {
                previous: previous.clone(),
                next: next.clone(),
                observed_environment_generation: 2,
            }
        );
        let recovered: DockerRadioCredentialRegistration =
            serde_json::from_slice(&serde_json::to_vec(&pending).unwrap()).unwrap();
        assert_eq!(recovered, pending);
        assert_eq!(
            next_radio_credential_registration(&recovered, next.clone(), 2).unwrap(),
            pending
        );
        assert_eq!(
            completed_radio_credential_replacement(&pending, &previous, &next).unwrap(),
            DockerRadioCredentialRegistration::Registered {
                credential_ref: next,
                observed_environment_generation: 2,
            }
        );
    }

    #[test]
    fn pending_radio_credential_replacement_survives_another_compute_replacement() {
        let previous = Id::new("environment-environment-1-generation-1").unwrap();
        let next = Id::new("environment-environment-1-generation-2").unwrap();
        let registered = next_radio_credential_registration(
            &DockerRadioCredentialRegistration::Unregistered,
            previous.clone(),
            1,
        )
        .unwrap();
        assert!(registered.launch_credential_ref(2).is_none());
        let pending = next_radio_credential_registration(&registered, next.clone(), 2).unwrap();
        let recovered: DockerRadioCredentialRegistration =
            serde_json::from_slice(&serde_json::to_vec(&pending).unwrap()).unwrap();
        assert!(recovered.launch_credential_ref(1).is_none());

        // Rollback replaced compute before the optional Controller accepted
        // generation 2. Resume that journaled key, keeping the first key until
        // both registrations settle, rather than starting a third rotation.
        let selected = recovered.launch_credential_ref(3).cloned();
        assert_eq!(selected, Some(next.clone()));
        let advanced =
            next_radio_credential_registration(&recovered, selected.unwrap(), 3).unwrap();
        assert_eq!(
            advanced,
            DockerRadioCredentialRegistration::ReplacementPending {
                previous: previous.clone(),
                next: next.clone(),
                observed_environment_generation: 3,
            }
        );
        assert!(
            next_radio_credential_registration(
                &advanced,
                Id::new("unrelated-credential").unwrap(),
                3,
            )
            .is_err()
        );
        assert!(completed_radio_credential_replacement(&advanced, &next, &previous).is_err());
        let completed =
            completed_radio_credential_replacement(&advanced, &previous, &next).unwrap();
        assert_eq!(completed.launch_credential_ref(3), Some(&next));
        assert!(completed.launch_credential_ref(4).is_none());
    }

    fn absent_cleanup_fixture() -> (
        std::path::PathBuf,
        OperationsStore,
        EnvironmentStateRecord,
        ContractRecordReference,
    ) {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-cleanup-finalization-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = OperationsStore::open(&root).unwrap();
        let record = br#"{"record":"retained operation record"}"#;
        let reference = ContractRecordReference::new(
            "IFC-HOST-CONTROL-OPERATIONS-001",
            "1.0.0",
            "docker-operation-record",
            "environment-container",
            Digest::of_bytes(record),
        )
        .unwrap();
        store.write_contract_record(&reference, record).unwrap();
        let state = EnvironmentStateRecord::new(
            Id::new("project-1").unwrap(),
            Id::new("environment-1").unwrap(),
            LifecycleState::Absent,
            Some(Digest::of_text("plan")),
            ResolvedSchemaVersions::current(),
            None,
            Some(ImageCompatibility {
                digest: Digest::of_text("image"),
                architecture: TargetArchitecture::Amd64,
                evidence: reference.clone(),
                verdict: CompatibilityVerdict::Compatible,
            }),
            None,
            None,
            Vec::new(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        store.write_environment(&state).unwrap();
        (root, store, state, reference)
    }

    #[test]
    fn absent_cleanup_resumes_after_the_staged_state_boundary() {
        let (root, store, mut state, reference) = absent_cleanup_fixture();
        stage_absent_docker_cleanup_finalization(&store, &mut state).unwrap();

        let mut recovered = store
            .read_environment(&state.project_id, &state.environment_id)
            .unwrap()
            .unwrap();
        assert!(absent_docker_cleanup_is_staged(&recovered));
        assert_eq!(
            store.read_contract_record(&reference).unwrap(),
            br#"{"record":"retained operation record"}"#
        );

        finalize_absent_docker_cleanup(&store, &mut recovered).unwrap();
        assert!(recovered.image.is_none());
        assert!(store.read_contract_record(&reference).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn absent_cleanup_resumes_after_the_operation_record_boundary() {
        let (root, store, mut state, reference) = absent_cleanup_fixture();
        stage_absent_docker_cleanup_finalization(&store, &mut state).unwrap();
        store.remove_contract_record(&reference).unwrap();

        let mut recovered = store
            .read_environment(&state.project_id, &state.environment_id)
            .unwrap()
            .unwrap();
        assert!(absent_docker_cleanup_is_staged(&recovered));
        finalize_absent_docker_cleanup(&store, &mut recovered).unwrap();
        assert!(recovered.image.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recovered_network_resources_settle_only_their_known_partial_attempts() {
        let (root, store, state, record) = registered_native_environment_fixture();
        let mut journal = store
            .open_or_create_journal(&state.project_id, &state.environment_id)
            .unwrap();
        let exact = Digest::of_json(&json!(record.resources)).unwrap();
        for (name, receipt) in [
            ("ensure-networked-workspace-1", Some(exact.clone())),
            ("open-network-admission-2", Some(exact.clone())),
            ("ensure-networked-workspace-3", None),
            (
                "ensure-networked-workspace-4",
                Some(Digest::of_text("other-resources")),
            ),
            ("unrelated-mutation-5", Some(exact)),
        ] {
            let operation_id = Id::new(name).unwrap();
            journal
                .append(
                    super::current_timestamp(),
                    JournalEvent::Intent {
                        operation_id: operation_id.clone(),
                        idempotency_key: operation_id.clone(),
                        intent_digest: Digest::of_text(name),
                    },
                )
                .unwrap();
            journal
                .append(
                    super::current_timestamp(),
                    JournalEvent::ProviderObserved {
                        operation_id: operation_id.clone(),
                        disposition: ProviderDisposition::Partial,
                        receipt_digest: receipt,
                    },
                )
                .unwrap();
            journal
                .append(
                    super::current_timestamp(),
                    JournalEvent::Terminal {
                        operation_id,
                        disposition: TerminalDisposition::Partial,
                    },
                )
                .unwrap();
        }
        super::settle_failed_network_attempts(&mut journal, &record.resources).unwrap();
        let inspection = spacesuit_core::operations::RecoveryInspection::inspect(
            &journal,
            record.plan_fingerprint.clone(),
        )
        .unwrap();
        assert_eq!(
            inspection
                .actions
                .iter()
                .map(|action| action.operation_id.as_str())
                .collect::<Vec<_>>(),
            [
                "ensure-networked-workspace-3",
                "ensure-networked-workspace-4",
                "unrelated-mutation-5",
            ]
        );
        assert!(inspection.actions.iter().all(|action| !action.applicable));
        drop(journal);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_update_deferral_requires_a_proven_nonmutating_rejection() {
        // TC-CON-CODEX-001: an unknown or partially applied update cannot defer.
        for status in [
            ProviderStatus::Failed,
            ProviderStatus::Partial,
            ProviderStatus::Unsupported,
            ProviderStatus::Succeeded,
        ] {
            for refused in [false, true] {
                for mutation_receipt in [false, true] {
                    let mut response =
                        app_server_inspection_response(4, &inspected_app_server(true));
                    response.envelope.status = status;
                    if !mutation_receipt {
                        response.envelope.receipts.clear();
                    }
                    let response = spacesuit_core::backend::ProviderResponse {
                        envelope: response.envelope,
                        extension: response.extension,
                        payload: refused.then(|| {
                            spacesuit_core::backend::RuntimePackageActivation::Refused {
                                reason: "rejected before publication".to_owned(),
                            }
                        }),
                    };
                    assert_eq!(
                        spacesuit_runtime::codex_update::deferral_reason(&response).is_some(),
                        status == ProviderStatus::Failed && !mutation_receipt && refused
                    );
                }
            }
        }
    }

    // TC-ACC-HOST-CONTROL-001: opt-in fault injection uses only this initialized
    // disposable project and local images; no Desktop registration or model call.
    #[test]
    #[ignore = "requires explicit disposable project and good/fault local image references"]
    fn native_failed_network_start_can_retry_stop_and_remove() {
        use clap::Parser as _;
        use spacesuit_core::{environment::EnvironmentInstanceId, operations::RecoveryInspection};
        let root =
            std::path::PathBuf::from(std::env::var("SPACESUIT_WP016_RECOVERY_PROJECT").unwrap());
        let fault_image = std::env::var("SPACESUIT_WP016_RECOVERY_FAULT_IMAGE").unwrap();
        let good_image = std::env::var("SPACESUIT_WP016_RECOVERY_GOOD_IMAGE").unwrap();
        let config_path = root.join(".devcontainer/spacesuit.yaml");
        let configuration =
            ConfigurationDocument::from_yaml_bytes(&fs::read(&config_path).unwrap()).unwrap();
        assert!(configuration.network_control_enabled());
        assert!(!configuration.radio_enabled());
        let project = Id::new(configuration.project_id()).unwrap();
        let instance = EnvironmentInstanceId::default();
        let environment =
            Id::new(super::derive_environment_id(project.as_str(), &instance).unwrap()).unwrap();
        let store = OperationsStore::for_current_user().unwrap();
        assert!(
            store
                .read_environment(&project, &environment)
                .unwrap()
                .is_none(),
            "use a fresh disposable project"
        );
        let select_image = |image: &str| {
            fs::write(
                root.join(".devcontainer/spacesuit.compose.yaml"),
                format!("services:\n  spacesuit:\n    image: {image}\n"),
            )
            .unwrap();
        };
        let activate = || {
            let guard = store.lock_environment_set().unwrap();
            super::activate_fresh_or_retained_locked(
                &guard,
                &root,
                configuration.clone(),
                &instance,
                false,
                None,
                None,
            )
        };
        let docker = |arguments: &[&str]| {
            let output = std::process::Command::new("docker")
                .args(arguments)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "Docker fixture operation failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        };
        let cli = |arguments: &[&str]| {
            super::super::Cli::try_parse_from(arguments)
                .unwrap()
                .run()
                .unwrap();
        };
        select_image(&fault_image);
        let failure = activate().err().expect("fault image must fail admission");
        assert!(
            matches!(&failure, super::CommandError::HostControl(error) if error.code == spacesuit_core::host_control::HostControlErrorCode::PartialState),
            "expected recoverable partial state, got {failure:?}"
        );
        let failed = store
            .read_environment(&project, &environment)
            .unwrap()
            .unwrap();
        assert_eq!(failed.lifecycle, LifecycleState::Failed);
        let failed_record = load_docker_operation_record(&store, &failed).unwrap();
        let mut crossed = failed_record.resources.clone();
        crossed.container_ownership.creation_nonce = Id::new("not-the-recorded-owner").unwrap();
        assert!(
            super::DockerFoundationProvider::new(failed_record.target.clone())
                .observe_cleanup_resources(&crossed)
                .is_err()
        );
        {
            let journal = store
                .open_or_create_journal(&project, &environment)
                .unwrap();
            let inspection =
                RecoveryInspection::inspect(&journal, failed_record.plan_fingerprint.clone())
                    .unwrap();
            assert_eq!(inspection.actions.len(), 1);
            assert!(!inspection.actions[0].applicable);
        }
        let sentinel = root.join("recovery-sentinel.txt");
        fs::write(&sentinel, b"owned workspace and history survive recovery\n").unwrap();
        for destination in [
            "/workspace/issue113-recovery.txt",
            "/home/developer/.codex/issue113-recovery.txt",
        ] {
            docker(&[
                "cp",
                sentinel.to_str().unwrap(),
                &format!("{}:{destination}", failed_record.resources.container_name),
            ]);
        }
        select_image(&good_image);
        let mut active = activate().expect("retry must recover the failed owned environment");
        assert_eq!(active.state.lifecycle, LifecycleState::Ready);
        for path in [
            "/workspace/issue113-recovery.txt",
            "/home/developer/.codex/issue113-recovery.txt",
        ] {
            assert_eq!(
                docker(&[
                    "exec",
                    "--user",
                    active.resources.runtime_user.as_str(),
                    &active.resources.container_name,
                    "cat",
                    path
                ]),
                fs::read(&sentinel).unwrap()
            );
        }
        assert!(
            RecoveryInspection::inspect(
                &active.journal,
                active.operation_record.plan_fingerprint.clone()
            )
            .unwrap()
            .actions
            .is_empty()
        );
        // TC-ACC-HOST-CONTROL-001: Codex can maintain its configuration without
        // losing reuse; unsafe targets and removal still require exact proof.
        let config_target = format!("/home/{}/.codex/config.toml", active.resources.runtime_user);
        let config_file = active
            .operation_record
            .projection_files
            .iter()
            .find(|file| file.target_path == config_target)
            .expect("fixture must declare agents.codex.configuration")
            .clone();
        let edit_config = |script: &str| {
            docker(&[
                "exec",
                "--user",
                active.resources.runtime_user.as_str(),
                &active.resources.container_name,
                "/bin/sh",
                "-c",
                script,
                "issue113-config-reuse",
                &config_target,
            ]);
        };
        edit_config("printf '\n# Codex runtime configuration\n' >> \"$1\"");
        assert!(
            active
                .provider
                .projection_files_match(&active.resources, std::slice::from_ref(&config_file))
                .unwrap()
        );
        assert!(
            active
                .provider
                .reconcile_projection_files(
                    &active.resources,
                    std::slice::from_ref(&config_file),
                    Vec::new(),
                )
                .is_err(),
            "removal must not erase runtime changes"
        );
        edit_config("chmod 644 -- \"$1\"");
        assert!(
            !active
                .provider
                .projection_files_match(&active.resources, std::slice::from_ref(&config_file))
                .unwrap()
        );
        edit_config(
            "chmod 600 -- \"$1\"; mv -- \"$1\" \"$1.issue113\"; ln -s -- \"$1.issue113\" \"$1\"",
        );
        assert!(
            active
                .provider
                .projection_files_match(&active.resources, std::slice::from_ref(&config_file))
                .is_err()
        );
        edit_config("rm -- \"$1\"; mv -- \"$1.issue113\" \"$1\"");
        drop(active);
        cli(&[
            "spacesuit",
            "stop",
            "--project",
            project.as_str(),
            "--format",
            "json",
        ]);
        assert_eq!(
            store
                .read_environment(&project, &environment)
                .unwrap()
                .unwrap()
                .lifecycle,
            LifecycleState::Stopped
        );
        select_image(&fault_image);
        assert!(activate().is_err());
        assert_eq!(
            store
                .read_environment(&project, &environment)
                .unwrap()
                .unwrap()
                .lifecycle,
            LifecycleState::Failed
        );
        cli(&[
            "spacesuit",
            "remove",
            "--project",
            project.as_str(),
            "--yes",
            "--format",
            "json",
        ]);
        assert!(
            store
                .read_environment(&project, &environment)
                .unwrap()
                .is_none()
        );
    }

    fn native_record_fixture() -> DockerOperationRecord {
        let target = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let owner_id = Id::new("project-1").unwrap();
        let environment_id = Id::new("environment-1").unwrap();
        let creation_nonce = Id::new("nonce-1").unwrap();
        let ownership = |resource_id: &str| OwnershipProof {
            owner_id: owner_id.clone(),
            resource_id: Id::new(resource_id).unwrap(),
            provider_id: Id::new("docker-1").unwrap(),
            creation_nonce: creation_nonce.clone(),
            receipt_digest: Digest::of_text(resource_id),
        };
        let resources = DockerResourceSet {
            target_fingerprint: target.fingerprint().clone(),
            owner_id: owner_id.clone(),
            environment_id: environment_id.clone(),
            environment_instance_id: spacesuit_core::environment::EnvironmentInstanceId::default(),
            workspace_id: Id::new("workspace-1").unwrap(),
            creation_nonce: creation_nonce.clone(),
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            runtime_user: Id::new("developer").unwrap(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            network_access: DockerNetworkAccess::Unrestricted,
            private_control_ingress: None,
            runtime_security: DockerRuntimeSecurityIntent::default(),
            runtime_resources: None,
            gpus: Vec::new(),
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            pending_storage_predecessor: None,
            volume_name: Some("workspace-volume".to_owned()),
            codex_session_volume_name: Some("codex-session-volume".to_owned()),
            container_name: "spacesuit-project-1".to_owned(),
            compute_instance_id: Some(Id::new("compute-instance-1").unwrap()),
            volume_ownership: Some(ownership("workspace-volume-1")),
            codex_session_volume_ownership: Some(ownership("codex-session-volume-1")),
            container_ownership: ownership("spacesuit-project-1"),
            network_name: None,
            network_ownership: None,
            private_engine: None,
            running: true,
        };
        let configuration = ConfigurationDocument::from_yaml_bytes(
            b"schema_version: \"1\"\nproject: {name: project-1}\nworkspace: {mode: local-only}\n",
        )
        .unwrap();
        let plan = plan_fixture::compile(&configuration);
        let mut record = DockerOperationRecord::new(
            spacesuit_core::environment::EnvironmentInstanceId::default(),
            1,
            configuration.configuration_digest().clone(),
            plan,
            target,
            resources.clone(),
            None,
        )
        .unwrap();
        record.set_runtime_generations(1, 1).unwrap();
        record.remote_pairing_offered = true;
        let credential_ref = Id::new("environment-environment-1-generation-1").unwrap();
        record
            .set_radio_credential_ref(credential_ref.clone())
            .unwrap();
        record
    }

    fn registered_native_environment_fixture() -> (
        std::path::PathBuf,
        OperationsStore,
        EnvironmentStateRecord,
        DockerOperationRecord,
    ) {
        let root = std::env::temp_dir().join(format!(
            "spacesuit-remote-restart-remove-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = OperationsStore::open(&root).unwrap();
        let record = native_record_fixture();
        let resources = record.resources();
        let owner_id = resources.owner_id.clone();
        let environment_id = resources.environment_id.clone();
        let credential_ref = record.radio_credential_ref().unwrap().clone();
        let reference = store_docker_operation_record(&store, &record).unwrap();
        let persisted_before_hub_ensure: DockerOperationRecord =
            serde_json::from_slice(&store.read_contract_record(&reference).unwrap()).unwrap();
        assert_eq!(
            persisted_before_hub_ensure.radio_credential_ref(),
            Some(&credential_ref)
        );
        let state = EnvironmentStateRecord::new(
            owner_id.clone(),
            environment_id.clone(),
            LifecycleState::Ready,
            Some(record.plan_fingerprint().clone()),
            ResolvedSchemaVersions::current(),
            Some(BackendCompatibility {
                provider: "docker".to_owned(),
                runtime_name: Id::new("docker-desktop").unwrap(),
                runtime_version: "test".to_owned(),
                target_fingerprint: resources.target_fingerprint.clone(),
                evidence: ContractRecordReference::new(
                    "IFC-BACKEND-DOCKER-PROVIDER-001",
                    "1.0.0",
                    "docker-discovery",
                    "desktop-linux",
                    Digest::of_text("docker-discovery"),
                )
                .unwrap(),
                verdict: CompatibilityVerdict::Compatible,
            }),
            Some(ImageCompatibility {
                digest: resources.image.digest(),
                architecture: TargetArchitecture::Amd64,
                evidence: reference,
                verdict: CompatibilityVerdict::Compatible,
            }),
            None,
            None,
            resource_observations(resources).unwrap(),
            "2026-09-02T00:00:00Z",
        )
        .unwrap();
        store.write_environment(&state).unwrap();
        (root, store, state, record)
    }

    // TC-CON-HOST-CONTROL-002: Controller-only changes do not rewrite native state.
    #[test]
    fn profile_revision_changes_leave_native_runtime_state_unchanged() {
        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let original_record = record.clone();
        let original_state = state.clone();
        for revision in [2, 41, 9] {
            reconcile_docker_operation_controller_state(
                &store,
                &mut state,
                &mut record,
                Some(&controller_capability("profile-1", revision, 1)),
                None,
            )
            .unwrap();
            assert_eq!(record, original_record);
            assert_eq!(state, original_state);
        }
        let mut active = super::reopen_ready_environment(store, state).unwrap();
        active.record_discovered_environment_generation(1).unwrap();
        assert_eq!(active.state, original_state);
        assert_eq!(
            active
                .store
                .read_environment(&original_state.project_id, &original_state.environment_id)
                .unwrap()
                .unwrap(),
            original_state
        );
        drop(active);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-BACKEND-DOCKER-001: upgrading the default does not replace retained compute.
    #[test]
    fn retained_seccomp_preserves_only_an_otherwise_identical_security_intent() {
        let old = DockerRuntimeSecurityIntent::restrictive();
        let mut requested = DockerRuntimeSecurityIntent::development();
        super::preserve_retained_seccomp(&mut requested, &old);
        assert_eq!(requested, old);

        let mut requested = DockerRuntimeSecurityIntent::development();
        requested.sys_ptrace = true;
        let changed = requested.clone();
        super::preserve_retained_seccomp(&mut requested, &old);
        assert_eq!(requested, changed);

        let mut requested = DockerRuntimeSecurityIntent::development();
        let current = requested.clone();
        super::preserve_retained_seccomp(&mut requested, &current);
        assert_eq!(requested, current);
    }

    // TC-ACC-RADIO-003: independent clients can finish in either order without
    // relaxing lifecycle guards or reverting the current compatibility record.
    #[test]
    fn overlapping_clients_merge_compatibility_into_the_same_realization() {
        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let runtime = spacesuit_provider_docker::CodexRuntimeIdentity {
            primary_container_id: record.resources.container_ownership.resource_id.clone(),
            installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
            release: "0.155.0".to_owned(),
            architecture: TargetArchitecture::Amd64,
            runtime_digest: Digest::of_text("runtime"),
        };
        record.set_codex_runtime(runtime.clone()).unwrap();
        super::persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready)
            .unwrap();
        let mut first =
            super::reopen_ready_environment(OperationsStore::open(&root).unwrap(), state.clone())
                .unwrap();
        let mut second =
            super::reopen_ready_environment(OperationsStore::open(&root).unwrap(), state.clone())
                .unwrap();
        for (client, release) in [(&mut second, "0.153.4"), (&mut first, "0.154.0")] {
            let guard = client.lock_native_client_compatibility().unwrap();
            client
                .record_native_client_compatibility(release, &runtime)
                .unwrap();
            drop(guard);
            let observed = store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap()
                .unwrap();
            assert_eq!(
                observed.codex.as_ref().unwrap().native_client_version,
                release
            );
            assert_eq!(
                load_docker_operation_record(&store, &observed).unwrap(),
                record
            );
            let mut comparable = observed;
            comparable.codex = state.codex.clone();
            comparable.updated_at.clone_from(&state.updated_at);
            assert_eq!(comparable, state);
        }
        assert!(second.lock_unchanged_environment().is_err());
        let guard = second.lock_native_client_compatibility().unwrap();
        second
            .record_native_client_compatibility("0.153.4", &runtime)
            .unwrap();
        drop(guard);

        // A changed lifecycle or operation record is never a metadata merge.
        let current = second.state.clone();
        let mut stopped = current.clone();
        stopped.lifecycle = LifecycleState::Stopped;
        store.write_environment(&stopped).unwrap();
        assert!(first.lock_native_client_compatibility().is_err());
        assert_eq!(
            store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap(),
            Some(stopped)
        );
        store.write_environment(&current).unwrap();
        let mut replaced = record.clone();
        replaced.set_runtime_generations(2, 2).unwrap();
        let mut replacement_state = current;
        super::persist_docker_operation_state(
            &store,
            &mut replacement_state,
            &replaced,
            LifecycleState::Ready,
        )
        .unwrap();
        assert!(first.lock_native_client_compatibility().is_err());
        assert_eq!(
            store
                .read_environment(&state.project_id, &state.environment_id)
                .unwrap(),
            Some(replacement_state)
        );
        drop(first);
        drop(second);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-001: a queued refresh cannot cross a lifecycle or
    // accepted-configuration change while waiting for its controller.
    #[test]
    fn authentication_refresh_rejects_changed_state_and_configuration() {
        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let configuration = ConfigurationDocument::from_yaml_bytes(
            br#"
schema_version: "1"
project: {name: project-1}
workspace: {mode: local-only}
container: {engine: {host: deny}}
"#,
        )
        .unwrap();
        record.configuration_digest = configuration.configuration_digest().clone();
        record.plan = plan_fixture::compile(&configuration);
        record.plan_fingerprint = record.plan.fingerprint().clone();
        state.plan_fingerprint = Some(record.plan_fingerprint.clone());
        super::persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready)
            .unwrap();
        let mut active =
            super::reopen_ready_environment(OperationsStore::open(&root).unwrap(), state.clone())
                .unwrap();
        let expected = Digest::of_json(&serde_json::json!(state)).unwrap();
        assert!(
            active
                .authentication_refresh_source(&configuration, Some(&expected))
                .is_ok()
        );
        assert!(
            active
                .authentication_refresh_source(
                    &configuration,
                    Some(&Digest::of_text("stale-state"))
                )
                .is_err()
        );
        active.operation_record.configuration_digest = Digest::of_text("changed-configuration");
        assert!(
            active
                .authentication_refresh_source(&configuration, Some(&expected))
                .is_err()
        );
        active.operation_record = record;
        active.state.lifecycle = LifecycleState::Stopped;
        assert!(
            active
                .authentication_refresh_source(&configuration, None)
                .is_err()
        );
        active.state = state.clone();
        state.updated_at = "2026-09-09T00:00:00Z".to_owned();
        store.write_environment(&state).unwrap();
        assert!(active.lock_unchanged_environment().is_err());
        drop(active);
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-HOST-CONTROL-002 / FR-HOST-CONTROL-009-RUNTIME-CONTROLLER.
    #[test]
    fn native_compute_recreation_preserves_storage_and_retirement_fences_across_retry() {
        let (root, store, mut state, previous) = registered_native_environment_fixture();
        let mut resources = previous.resources().clone();
        resources.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        let generation = super::local_environment_generation(Some(&previous), &resources).unwrap();
        let mut recreated = DockerOperationRecord::new(
            previous.environment_instance_id.clone(),
            generation,
            previous.configuration_digest.clone(),
            previous.plan.clone(),
            previous.target.clone(),
            resources.clone(),
            previous.authentication_source_version.clone(),
        )
        .unwrap();
        recreated
            .carry_remote_registration_state(&previous)
            .unwrap();
        assert_eq!(generation, 2);
        assert_eq!(recreated.app_server_process_generation(), None);
        assert_eq!(
            resources.volume_ownership,
            previous.resources.volume_ownership
        );
        assert_eq!(
            resources.codex_session_volume_ownership,
            previous.resources.codex_session_volume_ownership
        );
        super::persist_docker_operation_state(
            &store,
            &mut state,
            &recreated,
            LifecycleState::Ready,
        )
        .unwrap();

        // Losing the Controller reply preserves the exact owned resources
        // for an idempotent retry against the Controller's own inventory.
        let mut recovered = load_docker_operation_record(&store, &state).unwrap();
        let before_rejection = state.clone();
        let next_image = ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap();
        let retained_image = recovered.resources.image.clone();
        super::retire_interrupted_launch_registration(&recovered, &retained_image, |_| {
            panic!("an unchanged image must discover its process independently")
        })
        .unwrap();
        assert_eq!(state, before_rejection);
        assert_eq!(recovered, recreated);
        assert!(
            reconcile_docker_operation_controller_state(
                &store,
                &mut state,
                &mut recovered,
                Some(&controller_capability("other-profile", 3, generation)),
                None,
            )
            .is_err()
        );
        assert_eq!(state, before_rejection);
        assert_eq!(
            load_docker_operation_record(&store, &state).unwrap(),
            recreated
        );

        // A refused release, or a committed release whose reply was lost,
        // must stop activation with the same durable resources and native
        // generation. Reopen before the next attempt, just as launch does.
        for _ in 0..2 {
            let mut release_requested = false;
            assert!(
                super::retire_interrupted_launch_registration(&recovered, &next_image, |record| {
                    release_requested = true;
                    assert_eq!(record.environment_generation(), generation);
                    assert_eq!(record.resources(), &resources);
                    Err(HostControlError::backend_failure(true).into())
                },)
                .is_err()
            );
            assert!(release_requested);
            assert_eq!(state, before_rejection);
            recovered = load_docker_operation_record(&store, &state).unwrap();
            assert_eq!(recovered, recreated);
        }

        // Every retry confirms the Controller's exact result. No native
        // acknowledgement record needs to change after that confirmation.
        for _ in 0..2 {
            let mut release_requested = false;
            super::retire_interrupted_launch_registration(&recovered, &next_image, |record| {
                release_requested = true;
                assert_eq!(record.environment_generation(), generation);
                assert_eq!(record.resources(), &resources);
                Ok(())
            })
            .unwrap();
            assert!(release_requested);
            recovered = load_docker_operation_record(&store, &state).unwrap();
            assert_eq!(recovered.resources(), &resources);
            assert_eq!(recovered.environment_generation(), generation);
            assert_eq!(
                recovered.radio_credential_ref(),
                previous.radio_credential_ref()
            );
            assert_eq!(state, before_rejection);
            assert_eq!(recovered, recreated);
        }
        assert_eq!(recovered.resources(), &resources);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn native_delete_matches_frozen_ownership_and_preserves_its_controller_fence() {
        use super::{DeleteClaim, reconcile_docker_delete_claim};
        let (root, store, mut state, record) = registered_native_environment_fixture();
        let capability = controller_capability("profile-1", 1, 2);
        let request = spacesuit_core::runtime_control::RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation:
                spacesuit_core::runtime_control::RuntimeControllerOperation::DeleteEnvironment,
            runtime_id: capability.runtime_id.clone(),
            project_id: Some(state.project_id.clone()),
            environment_id: state.environment_id.clone(),
            profile_generation: Some(1),
            expected_environment_generation: Some(2),
            creation_idempotency_key: None,
            idempotency_key: Id::new("native-delete").unwrap(),
            retain_state: Some(false),
        };
        let claim = DeleteClaim {
            operation_id: Id::new("delete-operation").unwrap(),
            request_digest: request.digest().unwrap(),
            runtime_id: request.runtime_id.clone(),
            host_id: Id::new("host-1").unwrap(),
            host_generation: 1,
            request,
            profile_id: capability.profile_id.clone(),
            resource_set_fingerprint:
                spacesuit_runtime::RuntimeRealization::fingerprint_imported_resources(
                    record.resources(),
                )
                .unwrap(),
        };
        let before = state.clone();
        for dimension in [
            "project",
            "environment",
            "profile",
            "generation",
            "resources",
            "target",
        ] {
            let mut crossed = claim.clone();
            let mut target = record.target.fingerprint().clone();
            match dimension {
                "project" => crossed.request.project_id = Some(Id::new("project-2").unwrap()),
                "environment" => crossed.request.environment_id = Id::new("environment-2").unwrap(),
                "profile" => crossed.profile_id = Id::new("profile-2").unwrap(),
                "generation" => crossed.request.profile_generation = Some(2),
                "resources" => {
                    crossed.resource_set_fingerprint = Digest::of_text("different-resources")
                }
                "target" => target = Digest::of_text("different-target"),
                _ => unreachable!(),
            }
            crossed.request_digest = crossed.request.digest().unwrap();
            assert!(
                reconcile_docker_delete_claim(
                    &store,
                    &mut state,
                    &crossed,
                    &target,
                    Some(&capability)
                )
                .is_err(),
                "{dimension}"
            );
            assert_eq!(state, before);
            assert_eq!(
                load_docker_operation_record(&store, &state).unwrap(),
                record
            );
        }
        reconcile_docker_delete_claim(
            &store,
            &mut state,
            &claim,
            record.target.fingerprint(),
            Some(&capability),
        )
        .unwrap();
        let recovered = load_docker_operation_record(&store, &state).unwrap();
        assert_eq!(recovered.environment_generation(), 2);
        assert_eq!(recovered.app_server_process_generation(), Some(2));
        assert_eq!(recovered.resources(), record.resources());
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn current_owned_process_refreshes_a_native_cache_ahead_of_the_runtime() {
        let (root, store, state, _) = registered_native_environment_fixture();
        let mut active = super::reopen_ready_environment(store, state).unwrap();
        active.operation_record.app_server_process_generation = Some(9);
        let process = AppServerProcess {
            app_server_instance_id: Id::new(format!(
                "app-server-{}",
                active.resources.environment_id
            ))
            .unwrap(),
            primary_container_id: active.resources.container_ownership.resource_id.clone(),
            process_generation: 5,
            ..inspected_app_server(true)
        };
        active.record_app_server_process(&process).unwrap();
        assert_eq!(active.app_server_process_generation(), Some(5));
        let persisted = load_docker_operation_record(&active.store, &active.state).unwrap();
        assert_eq!(persisted.app_server_process_generation(), Some(5));
        let mut foreign = process;
        foreign.primary_container_id = Id::new("another-container").unwrap();
        assert!(active.record_app_server_process(&foreign).is_err());
        assert_eq!(active.operation_record, persisted);
        drop(active);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn exact_controller_observation_refreshes_native_counters_in_either_direction() {
        let (root, store, mut state, original) = registered_native_environment_fixture();
        let ownership = Digest::of_json(
            &serde_json::to_value(&original.resources.container_ownership).unwrap(),
        )
        .unwrap();
        let receipt = RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: Id::new("observe-current-runtime").unwrap(),
            outcome: RuntimeControllerOutcome::Observed,
            runtime_id: Id::new("local-runtime").unwrap(),
            project_id: Some(original.resources.owner_id.clone()),
            environment_id: original.resources.environment_id.clone(),
            environment_generation: Some(2),
            app_server_process_generation: Some(4),
            running: Some(true),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(ownership),
            error_code: None,
            retryable: None,
        };
        let mut capability = controller_capability("profile-1", 3, 2);
        capability.app_server_process_generation = 4;
        for (environment, process) in [(1, 5), (3, 9)] {
            let mut record = original.clone();
            record
                .set_runtime_generations(environment, process)
                .unwrap();
            reconcile_docker_operation_controller_state(
                &store,
                &mut state,
                &mut record,
                Some(&capability),
                Some(&receipt),
            )
            .unwrap();
            assert_eq!(record.environment_generation(), 2);
            assert_eq!(record.app_server_process_generation(), Some(4));
            assert_eq!(record.resources, original.resources);
            let mut foreign = receipt.clone();
            foreign.ownership_fingerprint = Some(Digest::of_text("another-container"));
            let previous = record.clone();
            assert!(
                reconcile_docker_operation_controller_state(
                    &store,
                    &mut state,
                    &mut record,
                    Some(&capability),
                    Some(&foreign),
                )
                .is_err()
            );
            assert_eq!(record, previous);
        }
        drop(store);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remote_runtime_observation_is_durable_before_local_stop() {
        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let connected_record = record.clone();
        let image = ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap();
        super::retire_interrupted_launch_registration(&record, &image, |_| {
            panic!("a recorded process must use ordinary client reconciliation")
        })
        .unwrap();
        assert_eq!(record, connected_record);
        let resources = record.resources.clone();
        let owner_id = resources.owner_id.clone();
        let environment_id = resources.environment_id.clone();
        let credential_ref = record.radio_credential_ref().unwrap().clone();
        let ownership_fingerprint =
            Digest::of_json(&serde_json::to_value(&resources.container_ownership).unwrap())
                .unwrap();
        let receipt = RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: Id::new("local-stop-observe-test").unwrap(),
            outcome: RuntimeControllerOutcome::Observed,
            runtime_id: Id::new("local-runtime").unwrap(),
            project_id: Some(owner_id),
            environment_id,
            environment_generation: Some(2),
            app_server_process_generation: Some(2),
            running: Some(true),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(ownership_fingerprint),
            error_code: None,
            retryable: None,
        };
        let capability = controller_capability("profile-1", 1, 2);

        reconcile_docker_operation_controller_state(
            &store,
            &mut state,
            &mut record,
            Some(&capability),
            Some(&receipt),
        )
        .unwrap();

        assert_eq!(record.environment_generation(), 2);
        assert_eq!(record.app_server_process_generation(), Some(2));
        assert_eq!(state.lifecycle, LifecycleState::Ready);
        let reference = &state.image.as_ref().unwrap().evidence;
        let recovered: DockerOperationRecord =
            serde_json::from_slice(&store.read_contract_record(reference).unwrap()).unwrap();
        assert_eq!(recovered.environment_generation(), 2);
        assert_eq!(recovered.app_server_process_generation(), Some(2));
        assert_eq!(recovered.radio_credential_ref(), Some(&credential_ref));
        assert_eq!(
            recovered.resources().compute_instance_id,
            Some(Id::new("compute-instance-1").unwrap())
        );

        let environment_set = lock_unchanged_docker_environment(&store, &state, &record).unwrap();
        assert!(recovered.remote_pairing_offered());
        let mut relaunched = recovered.clone();
        relaunched.remote_pairing_offered = false;
        relaunched
            .carry_remote_registration_state(&recovered)
            .unwrap();
        assert!(relaunched.remote_pairing_offered());
        relaunched
            .resources
            .codex_session_volume_ownership
            .as_mut()
            .unwrap()
            .creation_nonce = Id::new("new-session-state").unwrap();
        relaunched
            .carry_remote_registration_state(&recovered)
            .unwrap();
        assert!(!relaunched.remote_pairing_offered());
        assert!(store.lock_environment_set().is_err());
        drop(environment_set);
        let expected_state = state.clone();
        let mut drifted = state;
        drifted.updated_at = "2099-01-01T00:00:00Z".to_owned();
        store.write_environment(&drifted).unwrap();
        assert!(lock_unchanged_docker_environment(&store, &expected_state, &record).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-001: registration retirement preserves the retained
    // resource ledger and cannot leave authority to delete a later manual entry.
    #[test]
    fn desktop_ownership_survives_relaunch_and_retires_without_resource_changes() {
        use super::{
            DesktopDeclaration, DesktopDeclarationOwnership, persist_docker_operation_state,
            retire_desktop_declaration,
        };
        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let guard = store.lock_environment_set().unwrap();
        record.desktop_declaration = Some(DesktopDeclaration {
            directory: root.join("codex-app"),
            ownership: DesktopDeclarationOwnership::Connection,
        });
        persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready).unwrap();
        let mut relaunched = record.clone();
        relaunched.desktop_declaration = None;
        relaunched.carry_remote_registration_state(&record).unwrap();
        assert_eq!(relaunched.desktop_declaration, record.desktop_declaration);
        let resources = state.resources.clone();
        let lifecycle = state.lifecycle;
        retire_desktop_declaration(&store, &mut state, record).unwrap();
        assert_eq!(state.resources, resources);
        assert_eq!(state.lifecycle, lifecycle);
        let current = load_docker_operation_record(&store, &state).unwrap();
        assert!(current.desktop_declaration.is_none());
        let before = state.clone();
        retire_desktop_declaration(&store, &mut state, current).unwrap();
        assert_eq!(state, before);
        drop(guard);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-HOST-CONTROL-002: process loss after Created must retain enough
    // native context for registration without activating another environment.
    #[test]
    fn fresh_registration_survives_restart_and_converges_on_completion() {
        use crate::commands::{fresh::FreshRegistration, radio::RadioEnvironmentCredential};
        use spacesuit_core::runtime_control::FreshClaim;
        use spacesuit_provider_docker::{
            CodexRuntimeIdentity, RuntimeSshEndpoint, RuntimeSshReady,
        };

        let (root, store, mut state, mut record) = registered_native_environment_fixture();
        let claim = FreshClaim {
            operation_id: Id::new("fresh-registration").unwrap(),
            request_digest: Digest::of_text("request"),
            runtime_id: Id::new("local-runtime").unwrap(),
            host_id: Id::new("local-host").unwrap(),
            host_generation: 1,
            creation_idempotency_key: Id::new("fresh-registration-key").unwrap(),
            project_id: state.project_id.clone(),
            template_id: Id::new("standard").unwrap(),
            template_revision: Digest::of_text("registered-template-mapping"),
            environment_id: state.environment_id.clone(),
            environment_instance_id: record.environment_instance_id.clone(),
            source_ref: None,
        };
        let mut unfinished = record.clone();
        unfinished.app_server_process_generation = None;
        unfinished.fresh_claim = Some(claim.clone());
        let expected = unfinished.clone();
        let image = ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap();
        super::retire_interrupted_launch_registration(&unfinished, &image, |_| {
            panic!("Fresh recovery must retain its claimed Controller transaction")
        })
        .unwrap();
        assert_eq!(unfinished, expected);
        let mut journal = store
            .open_or_create_journal(&state.project_id, &state.environment_id)
            .unwrap();
        journal
            .append(
                "2026-09-06T00:00:00Z",
                JournalEvent::Intent {
                    operation_id: claim.operation_id.clone(),
                    idempotency_key: claim.creation_idempotency_key.clone(),
                    intent_digest: claim.request_digest.clone(),
                },
            )
            .unwrap();
        let runtime = CodexRuntimeIdentity {
            primary_container_id: record.resources.container_ownership.resource_id.clone(),
            installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
            release: "0.110.0".to_owned(),
            architecture: TargetArchitecture::Amd64,
            runtime_digest: Digest::of_text("runtime"),
        };
        let pending = FreshRegistration {
            credential: RadioEnvironmentCredential {
                credential_ref: spacesuit_radio::RadioId::new(
                    record.radio_credential_ref().unwrap().as_str(),
                )
                .unwrap(),
                public_key: b"radio public key".to_vec(),
            },
            desktop_public_key: b"desktop public key".to_vec(),
            ssh: RuntimeSshReady {
                endpoint: RuntimeSshEndpoint {
                    host_address: "127.0.0.1".to_owned(),
                    host_port: 2222,
                    runtime_user: record.resources.runtime_user.clone(),
                },
                radio_endpoint: None,
                host_public_key: "host public key".to_owned(),
            },
            process: AppServerProcess {
                primary_container_id: runtime.primary_container_id.clone(),
                process_generation: 1,
                ..inspected_app_server(true)
            },
            runtime: runtime.clone(),
        };
        record.codex_runtime = Some(runtime);
        record.fresh_claim = Some(claim);
        record.fresh_registration = Some(pending.clone());
        super::persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready)
            .unwrap();
        let mut original =
            super::recover_fresh_registration(OperationsStore::open(&root).unwrap(), state.clone())
                .unwrap()
                .unwrap();
        let mut recovered =
            super::recover_fresh_registration(OperationsStore::open(&root).unwrap(), state.clone())
                .unwrap()
                .unwrap();
        assert_eq!(recovered.fresh_registration(), Some(&pending));
        assert_eq!(recovered.resources, original.resources);
        assert_eq!(recovered.app_server_process_generation(), Some(1));
        assert!(recovered.authentication.is_none());
        assert!(recovered._network_services.is_none());

        let mut drifted = record.clone();
        drifted
            .fresh_registration
            .as_mut()
            .unwrap()
            .process
            .process_generation += 1;
        assert!(store_docker_operation_record(&store, &drifted).is_err());
        drifted = record.clone();
        drifted.environment_generation += 1;
        super::persist_docker_operation_state(&store, &mut state, &drifted, LifecycleState::Ready)
            .unwrap();
        assert!(original.lock_fresh_registration().is_err());
        super::persist_docker_operation_state(&store, &mut state, &record, LifecycleState::Ready)
            .unwrap();

        // Both readers retain the same claim until Hub registration completes.
        let original_lock = original.lock_fresh_registration().unwrap();
        assert_eq!(original.fresh_claim(), record.fresh_claim.as_ref());
        assert_eq!(original.fresh_registration(), Some(&pending));
        assert_eq!(original.resources, record.resources);
        assert_eq!(
            original.operation_record.configuration_digest,
            record.configuration_digest
        );
        drop(original_lock);
        let recovery_lock = recovered.lock_fresh_registration().unwrap();
        recovered.complete_fresh_hub_registration().unwrap();
        drop(recovery_lock);
        let original_lock = original.lock_fresh_registration().unwrap();
        assert!(original.fresh_claim().is_none());
        assert!(original.fresh_registration().is_none());
        drop(original_lock);
        let completed = store
            .read_environment(&state.project_id, &state.environment_id)
            .unwrap()
            .unwrap();
        assert!(
            super::recover_fresh_registration(OperationsStore::open(&root).unwrap(), completed)
                .unwrap()
                .is_none()
        );
        drop(original);
        drop(recovered);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn operation_record_rejects_a_resource_set_for_another_session() {
        let target = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let owner_id = Id::new("project-1").unwrap();
        let creation_nonce = Id::new("nonce-1").unwrap();
        let ownership = |resource_id: &str| OwnershipProof {
            owner_id: owner_id.clone(),
            resource_id: Id::new(resource_id).unwrap(),
            provider_id: Id::new("docker-1").unwrap(),
            creation_nonce: creation_nonce.clone(),
            receipt_digest: Digest::of_text(resource_id),
        };
        let resources = DockerResourceSet {
            target_fingerprint: target.fingerprint().clone(),
            owner_id: owner_id.clone(),
            environment_id: Id::new("environment-1").unwrap(),
            environment_instance_id: spacesuit_core::environment::EnvironmentInstanceId::new(
                "review",
            )
            .unwrap(),
            workspace_id: Id::new("workspace-1").unwrap(),
            creation_nonce: creation_nonce.clone(),
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            runtime_user: Id::new("developer").unwrap(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            network_access: DockerNetworkAccess::Unrestricted,
            private_control_ingress: None,
            runtime_security: DockerRuntimeSecurityIntent::default(),
            runtime_resources: None,
            gpus: Vec::new(),
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            pending_storage_predecessor: None,
            volume_name: Some("workspace-volume".to_owned()),
            codex_session_volume_name: Some("codex-session-volume".to_owned()),
            container_name: "spacesuit-project-1-review".to_owned(),
            compute_instance_id: None,
            volume_ownership: Some(ownership("workspace-volume-1")),
            codex_session_volume_ownership: Some(ownership("codex-session-volume-1")),
            container_ownership: ownership("container-1"),
            network_name: None,
            network_ownership: None,
            private_engine: None,
            running: true,
        };

        let fixture = native_record_fixture();
        let error = DockerOperationRecord::new(
            spacesuit_core::environment::EnvironmentInstanceId::default(),
            1,
            fixture.configuration_digest.clone(),
            fixture.plan.clone(),
            target,
            resources,
            None,
        )
        .unwrap_err();

        assert_eq!(error.code.as_str(), "OPS_PROVIDER_CONTRACT_MISMATCH");
    }

    #[test]
    fn retained_network_resources_require_the_same_target_and_environment() {
        let (root, store, _state, record) = registered_native_environment_fixture();
        assert!(
            record
                .retained_network_resources(&record.target, &record.environment_instance_id)
                .is_some()
        );
        let different_target =
            DockerTarget::new(DockerProduct::DockerDesktop, "other-context").unwrap();
        let different_instance =
            spacesuit_core::environment::EnvironmentInstanceId::new("other-session").unwrap();
        for (target, instance) in [
            (&different_target, &record.environment_instance_id),
            (&record.target, &different_instance),
        ] {
            assert!(
                record
                    .retained_network_resources(target, instance)
                    .is_none()
            );
        }
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
    }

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
    fn environment_generation_advances_only_for_compute_replacement() {
        let first_compute = Id::new("compute-1").unwrap();
        let replacement_compute = Id::new("compute-2").unwrap();
        assert_eq!(
            next_local_environment_generation(None, Some(&first_compute)).unwrap(),
            1
        );
        assert_eq!(
            next_local_environment_generation(
                Some((4, Some(&first_compute))),
                Some(&first_compute)
            )
            .unwrap(),
            4
        );
        assert_eq!(
            next_local_environment_generation(
                Some((4, Some(&first_compute))),
                Some(&replacement_compute)
            )
            .unwrap(),
            5
        );
    }

    #[test]
    fn successful_app_server_generation_uses_completed_current_operations() {
        let events = [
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

    #[test]
    fn creation_nonce_is_stable_for_one_owned_workspace() {
        let owner = Id::new("owner-1").unwrap();
        let environment = Id::new("environment-1").unwrap();
        let target = Digest::of_text("target");
        let first = creation_nonce(&owner, &environment, "workspace-1", &target).unwrap();
        let second = creation_nonce(&owner, &environment, "workspace-1", &target).unwrap();
        assert_eq!(first, second);
        assert_ne!(
            first,
            creation_nonce(&owner, &environment, "workspace-2", &target).unwrap()
        );
    }

    #[test]
    fn docker_observations_cover_strong_network_and_gpu_capabilities() {
        let configuration = ConfigurationDocument::from_yaml_bytes(
            br#"
schema_version: "1"
project:
  name: network-observations
workspace:
  mode: local-only
container:
  engine:
    host: deny
  gpu:
    vendor: nvidia
    devices: all
    functions: [compute, utility]
network:
  mode: default-deny
  dns_servers: [1.1.1.1]
"#,
        )
        .unwrap();
        let target = DockerTarget::new(DockerProduct::DockerDesktop, "desktop-linux").unwrap();
        let discovery = DockerDiscovery {
            target: target.clone(),
            runtime: DockerRuntimeIdentity {
                target_fingerprint: target.fingerprint().clone(),
                product: DockerProduct::DockerDesktop,
                version: "29.3.1".to_owned(),
                host_os: DockerHostOperatingSystem::Windows,
                host_architecture: TargetArchitecture::Amd64,
                context_id: Id::new("desktop-linux").unwrap(),
                engine_api: "1.52".to_owned(),
                endpoint_kind: DockerEndpointKind::WindowsNamedPipe,
                daemon_mode: DockerDaemonMode::Rootful,
                storage_driver: "overlayfs".to_owned(),
                snapshotter: Some("io.containerd.snapshotter.v1".to_owned()),
            },
            nvidia_gpu_support: true,
        };
        let backend = backend_observations(
            &configuration,
            &discovery,
            "2026-08-26T00:00:00Z",
            "2026-08-26T00:05:00Z",
        )
        .unwrap();

        for capability in [
            "capabilities.network.dns",
            "capabilities.network.egress",
            "capabilities.network.ingress",
        ] {
            assert!(
                backend
                    .observations
                    .iter()
                    .any(|observation| observation.capability == capability)
            );
        }
        assert_eq!(
            backend
                .observations
                .iter()
                .find(|observation| observation.capability == "capabilities.devices.gpus")
                .unwrap()
                .support,
            ObservationSupport::Supported
        );

        let mut unsupported_discovery = discovery;
        unsupported_discovery.nvidia_gpu_support = false;
        let unsupported = backend_observations(
            &configuration,
            &unsupported_discovery,
            "2026-08-26T00:00:00Z",
            "2026-08-26T00:05:00Z",
        )
        .unwrap();
        assert_eq!(
            unsupported
                .observations
                .iter()
                .find(|observation| observation.capability == "capabilities.devices.gpus")
                .unwrap()
                .support,
            ObservationSupport::Unsupported
        );
    }

    #[test]
    fn production_configuration_parser_rejects_the_internal_plan_shape() {
        let source = include_str!("../../../../tests/fixtures/configuration/valid/minimal.yaml");
        let error = ConfigurationDocument::from_yaml_bytes(source.as_bytes())
            .expect_err("the internal compiler fixture must not be accepted as project config");
        assert_eq!(error.code, ErrorCode::SchemaInvalid);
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

#[test]
fn activation_preflight_rejects_raw_host_engine_only_in_strong_mode() {
    let configuration = |network_mode: &str, host_engine: &str| {
        ConfigurationDocument::from_yaml_bytes(
            format!(
                r#"
schema_version: "1"
project:
  name: activation-preflight
workspace:
  mode: local-only
container:
  engine:
    host: {host_engine}
network:
  mode: {network_mode}
"#,
            )
            .as_bytes(),
        )
        .unwrap()
    };

    assert!(
        validate_activation_configuration(&configuration("default-deny", "raw"), false,).is_err()
    );
    assert!(
        validate_activation_configuration(&configuration("default-allow", "raw"), false,).is_ok()
    );
    assert!(
        validate_activation_configuration(&configuration("default-deny", "deny"), false,).is_ok()
    );
}
