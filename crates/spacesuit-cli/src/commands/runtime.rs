use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use spacesuit_core::{
    authority::{
        DockerDaemonMode as AuthorityDockerDaemonMode, DockerPrivateEngineFacts, GpuSelectionKind,
        HostEngineAccess, PrivateEngineMechanism, PrivateEngineRequirement,
        ReferenceCapabilityFact, ReferenceMechanism, ReferenceProviderSnapshot, RuntimeControl,
    },
    backend::{
        Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus, invoke,
    },
    configuration::{
        CapabilityPath, CapabilityRealization, CompilationInputs, ConfigurationDocument, Digest,
        GpuFunctionConfiguration, GpuSelectionConfiguration, GpuVendorConfiguration,
        ObservationConsistency, ObservationSupport, OperationalSelector, PolicyReport,
        ProviderKind, RealizedState, ResolvedPlan, RuntimeHostNamespace,
        RuntimeSeccompConfiguration, RuntimeUserNamespaceConfiguration, VerifiedState,
        compile_resolved_plan,
    },
    environment::{
        EnvironmentInstanceId, Platform, derive_environment_id, prepare_environment_instance,
    },
    host_control::{
        AdmissionSupervisor, HostControlError, HostControlErrorCode, Id, Journal, JournalEvent,
        ProviderDisposition, TerminalDisposition, WorkloadGate,
    },
    network_control::{
        GovernedOrigin, HostPolicyServices, NetworkCompilationInputs, NetworkId, NetworkProvider,
        OriginClass, PrivateControlIngress, RemoteAppServerTransport,
        Timestamp as NetworkTimestamp, compile_network_control, resolve_active_codex_egress,
    },
    operations::{
        BackendCompatibility, CodexCompatibility, CompatibilityVerdict, ContractRecordReference,
        DestructiveOperation, DestructivePreview, DurabilityDecision, DurabilityDisposition,
        DurabilityScope, EnvironmentSetGuard, EnvironmentStateRecord, ImageCompatibility,
        LifecycleState, OperationScope, OperationsStore, ResolvedSchemaVersions, ResourceActivity,
        ResourceObservation, TargetArchitecture, current_timestamp,
    },
    policy::evaluate_policy,
    process::{
        CancellationToken, NativeCommand, NativeProcessTermination, SupervisedTermination,
        SupervisionLimits,
    },
    projections::{
        AuthenticationCapture, AuthenticationMaterialization, AuthenticationSnapshot,
        ConfiguredSecretManager, PreparedGitContext, PreparedProjectionSet, ProjectionError,
        SecretBytes, SourceVersion, capture_authentication, compile_projection_manifest,
        configured_git_context_declarations, prepare_git_context_checkout,
        prepare_projection_set_with_git_contexts_and_manager, projection_target_claims,
        resolve_declared_forward_secret, resolve_declared_ssh_material,
    },
    runtime_control::{
        DeleteClaim, RuntimeControllerEnvironmentCapability, RuntimeControllerOutcome,
        RuntimeControllerReceipt,
    },
    workspace::{GitRemoteKind, PreparedWorkspace, RemoteWorkspaceIntent, prepare_workspace},
};
use spacesuit_provider_docker::{
    AppServerProcess, AppServerRequest, CodexRuntimeIdentity, CodexUpdateRequest, ContainerImage,
    DevContainerAttachIdentity, DockerCleanupReceipt, DockerCleanupScope,
    DockerComposeProjectImageBuilder, DockerDesktopSshReady, DockerEngineAuthorityRequest,
    DockerEngineDurability, DockerFoundationProvider, DockerFoundationRequest,
    DockerFoundationResponse, DockerGpuFunction, DockerGpuIntent, DockerGpuSelection,
    DockerGpuVendor, DockerHostArchitecture, DockerHostEngineEndpointIdentity,
    DockerHostEngineRequest, DockerHostNamespace, DockerImageResolver, DockerPrivateEnginePlan,
    DockerPrivateEngineRequest, DockerProduct, DockerProjectionFileRecord, DockerResourceSet,
    DockerRuntimeSecurityIntent, DockerSeccompIntent, DockerTarget, DockerUserNamespaceIntent,
    EnsureNetworkedWorkspaceRequest, EnsureWorkspaceRequest, FoundationRejectionCode,
    NetworkAdmissionEvidence, RemoveWorkspaceRequest, local_interface_inventory_digest,
};
use zeroize::Zeroizing;

use super::{CommandError, codex_update};

const DEVCONTAINER_COMPOSE_PATH: &str = ".devcontainer/spacesuit.compose.yaml";
const PRIVATE_ENGINE_IMAGE: &str = "docker.io/library/docker@sha256:5fd70e50e710078a3c8c3eaa96c0e788740ee71934f48efce17573a47db7cf4b";
const PRIVATE_ENGINE_STORAGE_DRIVER: &str = "overlayfs";
const PRIVATE_ENGINE_SNAPSHOTTER: &str = "io.containerd.snapshotter.v1";

pub(crate) struct ActiveDockerEnvironment {
    pub provider: DockerFoundationProvider,
    pub resources: DockerResourceSet,
    journal: Journal,
    store: OperationsStore,
    state: EnvironmentStateRecord,
    codex_auto_update: bool,
    codex_update_checked: bool,
    codex_update_result: Option<CodexUpdateResult>,
    authentication: Option<AuthenticationSnapshot>,
    _network_services: Option<HostPolicyServices>,
    _network_admission: Option<AdmissionSupervisor>,
    operation_record: DockerOperationRecord,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CodexUpdateResult {
    pub disposition: CodexUpdateDisposition,
    pub previous_release: String,
    pub release: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum CodexUpdateDisposition {
    Current,
    Updated,
    Deferred,
}

// Keep the existing record field readable by prior native releases. Historical
// registration hints have no authority and are discarded when a record is read.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
enum ControllerRegistrationCompatibility {
    Unregistered,
}

impl<'de> Deserialize<'de> for ControllerRegistrationCompatibility {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        serde::de::IgnoredAny::deserialize(deserializer)?;
        Ok(Self::Unregistered)
    }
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
    target: DockerTarget,
    resources: DockerResourceSet,
    radio_credential: DockerRadioCredentialRegistration,
    #[serde(rename = "runtimeController")]
    runtime_controller_compatibility: ControllerRegistrationCompatibility,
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
    projection_files: Vec<DockerProjectionFileRecord>,
    #[serde(default)]
    remote_pairing_offered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    desktop_declaration: Option<DesktopDeclaration>,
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
        plan_fingerprint: Digest,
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
            plan_fingerprint,
            target,
            resources,
            radio_credential: DockerRadioCredentialRegistration::Unregistered,
            runtime_controller_compatibility: ControllerRegistrationCompatibility::Unregistered,
            fresh_claim: None,
            fresh_registration: None,
            codex_runtime: None,
            authentication_source_version,
            projection_sources_digest: None,
            projection_files: Vec::new(),
            remote_pairing_offered: false,
            desktop_declaration: None,
        };
        record.validate()?;
        Ok(record)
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
        if self.contract_version != "1.0.0"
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

    fn matches_running_launch_inputs(
        &self,
        configuration_digest: &Digest,
        target: &DockerTarget,
        environment_instance: &EnvironmentInstanceId,
        image: &ContainerImage,
        projection_sources_digest: &Digest,
        private_control_ingress: Option<&PrivateControlIngress>,
    ) -> bool {
        self.configuration_digest == *configuration_digest
            && self.target == *target
            && self.environment_instance_id == *environment_instance
            && self.resources.image.digest() == image.digest()
            && self.projection_sources_digest.as_ref() == Some(projection_sources_digest)
            && self.resources.private_control_ingress.as_ref() == private_control_ingress
            && self.resources.running
            && self.resources.pending_storage_predecessor.is_none()
            && self.fresh_claim.is_none()
            && self.fresh_registration.is_none()
            && self.codex_runtime.is_some()
            && self.app_server_process_generation.is_some()
            && !matches!(
                self.radio_credential,
                DockerRadioCredentialRegistration::ReplacementPending { .. }
            )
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
        || spacesuit_provider_docker::DockerRuntimeRealization::fingerprint_imported_resources(
            &record.resources,
        )? != claim.resource_set_fingerprint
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

struct NativeConfiguredSecretManager<'a> {
    configuration: &'a ConfigurationDocument,
    cache: BTreeMap<(String, String), SecretBytes>,
}

impl<'a> NativeConfiguredSecretManager<'a> {
    fn new(configuration: &'a ConfigurationDocument) -> Self {
        Self {
            configuration,
            cache: BTreeMap::new(),
        }
    }
}

impl ConfiguredSecretManager for NativeConfiguredSecretManager<'_> {
    fn resolve(
        &mut self,
        manager_id: &str,
        entry_id: &str,
    ) -> Result<SecretBytes, ProjectionError> {
        let cache_key = (manager_id.to_owned(), entry_id.to_owned());
        if let Some(value) = self.cache.get(&cache_key) {
            return value.try_clone();
        }
        if manager_id == "spacesuit-configuration" {
            let Some(spacesuit_core::configuration::ConfiguredSecretValue::Literal(value)) =
                self.configuration.configured_secret(entry_id)
            else {
                return Err(ProjectionError::source(
                    "the selected configuration secret is unavailable",
                ));
            };
            let value = SecretBytes::new(value.as_bytes().to_vec())?;
            self.cache.insert(cache_key, value.try_clone()?);
            return Ok(value);
        }
        let (program, arguments): (&str, Vec<&str>) = match manager_id {
            "github-cli" => ("gh", vec!["auth", "token", "--hostname", entry_id]),
            "git-config" if matches!(entry_id, "user.name" | "user.email") => {
                ("git", vec!["config", "--global", "--get", entry_id])
            }
            "one-password-cli" if entry_id.starts_with("op://") => {
                ("op", vec!["read", "--no-newline", entry_id])
            }
            _ => {
                return Err(ProjectionError::source(
                    "the selected configured secret manager is unavailable",
                ));
            }
        };
        let mut command = NativeCommand::new(program)
            .map_err(|_| ProjectionError::source("the configured secret manager is unavailable"))?
            .args(arguments);
        for name in [
            "PATH",
            "PATHEXT",
            "SystemRoot",
            "USERPROFILE",
            "HOME",
            "APPDATA",
            "LOCALAPPDATA",
            "GH_CONFIG_DIR",
        ] {
            if let Some(value) = std::env::var_os(name) {
                command = command.env(name, value);
            }
        }
        let limits = SupervisionLimits::new(1024 * 1024, 64 * 1024, Duration::from_secs(30))
            .map_err(|_| ProjectionError::source("the secret manager limits are invalid"))?;
        let outcome = command
            .run_supervised(None, limits, CancellationToken::default())
            .map_err(|_| ProjectionError::source("the configured secret manager failed"))?;
        if outcome.termination != SupervisedTermination::Natural
            || !matches!(
                outcome.process,
                NativeProcessTermination::Exit { exit_code: 0 }
            )
        {
            return Err(ProjectionError::source(
                "the configured secret manager failed",
            ));
        }
        let mut bytes = outcome.stdout;
        while bytes
            .last()
            .is_some_and(|byte| matches!(byte, b'\r' | b'\n'))
        {
            bytes.pop();
        }
        let value = SecretBytes::new(bytes)?;
        self.cache.insert(cache_key, value.try_clone()?);
        Ok(value)
    }
}

struct PreparedConfiguredGitContexts {
    contexts: Vec<PreparedGitContext>,
    forwarded_credential_ids: BTreeSet<String>,
}

enum HostGitAuthentication {
    Https {
        host: String,
        authorization_header: SecretBytes,
    },
    Ssh {
        host: String,
        private_key: SecretBytes,
        known_hosts: SecretBytes,
    },
}

struct TemporaryGitCheckout {
    temp_root: PathBuf,
    root: PathBuf,
    repository: PathBuf,
}

impl TemporaryGitCheckout {
    fn create() -> Result<Self, ProjectionError> {
        let temp_root = std::env::temp_dir();
        for _ in 0..16 {
            let mut random = [0_u8; 16];
            getrandom::getrandom(&mut random).map_err(|_| {
                ProjectionError::source("secure temporary Git context creation is unavailable")
            })?;
            let suffix = random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let root = temp_root.join(format!("spacesuit-git-context-{suffix}"));
            match fs::create_dir(&root) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt as _;
                        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(
                            |_| ProjectionError::source("temporary Git context is unavailable"),
                        )?;
                    }
                    return Ok(Self {
                        temp_root,
                        repository: root.join("repository"),
                        root,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => {
                    return Err(ProjectionError::source(
                        "temporary Git context is unavailable",
                    ));
                }
            }
        }
        Err(ProjectionError::source(
            "a unique temporary Git context could not be created",
        ))
    }

    fn install_ssh_material(
        &self,
        private_key: &SecretBytes,
        known_hosts: &SecretBytes,
    ) -> Result<(), ProjectionError> {
        let directory = self.root.join("ssh");
        fs::create_dir(&directory)
            .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
        }
        write_private_git_file(&directory.join("identity"), private_key)?;
        write_private_git_file(&directory.join("known_hosts"), known_hosts)?;
        write_private_git_bytes(&directory.join("global_known_hosts"), b"")?;

        let identity = ssh_configuration_path(&directory.join("identity"))?;
        let selected_known_hosts = ssh_configuration_path(&directory.join("known_hosts"))?;
        let global_known_hosts = ssh_configuration_path(&directory.join("global_known_hosts"))?;
        let configuration = Zeroizing::new(format!(
            "Host *\n  BatchMode yes\n  IdentitiesOnly yes\n  IdentityAgent none\n  IdentityFile \"{identity}\"\n  UserKnownHostsFile \"{selected_known_hosts}\"\n  GlobalKnownHostsFile \"{global_known_hosts}\"\n  StrictHostKeyChecking yes\n  PasswordAuthentication no\n  KbdInteractiveAuthentication no\n  UpdateHostKeys no\n  ProxyCommand none\n  ProxyJump none\n"
        ));
        write_private_git_bytes(&directory.join("config"), configuration.as_bytes())
    }
}

fn write_private_git_file(path: &Path, value: &SecretBytes) -> Result<(), ProjectionError> {
    value.expose(|bytes| write_private_git_bytes(path, bytes))
}

fn write_private_git_bytes(path: &Path, bytes: &[u8]) -> Result<(), ProjectionError> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| ProjectionError::source("temporary Git SSH setup is unavailable"))
}

fn ssh_configuration_path(path: &Path) -> Result<String, ProjectionError> {
    let value = path
        .to_str()
        .ok_or_else(|| ProjectionError::source("temporary Git SSH setup is unavailable"))?
        .replace('\\', "/");
    if value.contains(['\r', '\n', '"']) {
        return Err(ProjectionError::source(
            "temporary Git SSH setup is unavailable",
        ));
    }
    Ok(value)
}

impl Drop for TemporaryGitCheckout {
    fn drop(&mut self) {
        let safe_name = self
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("spacesuit-git-context-"));
        let safe_parent = self.root.parent() == Some(self.temp_root.as_path());
        let safe_type = fs::symlink_metadata(&self.root)
            .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink());
        if safe_name && safe_parent && safe_type {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

fn prepare_configured_git_contexts(
    configuration: &ConfigurationDocument,
    project_root: &Path,
    manager: &mut dyn ConfiguredSecretManager,
) -> Result<PreparedConfiguredGitContexts, ProjectionError> {
    let declarations = configured_git_context_declarations(configuration);
    let mut contexts = Vec::new();
    let mut forwarded_credential_ids = BTreeSet::new();
    for declaration in &declarations {
        let remote_url = declaration
            .get("remoteUrl")
            .and_then(Value::as_str)
            .ok_or_else(|| ProjectionError::contract("a Git context remote is absent"))?;
        let authentication =
            if let Some(authentication) = declaration.get("hostFetchAuthentication") {
                let credential_id = authentication
                    .pointer("/credential/id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ProjectionError::contract("a Git context credential handle is absent")
                    })?;
                if let Some(authority) = https_remote_authority(remote_url) {
                    let (consumer, token) = resolve_declared_forward_secret(
                        configuration,
                        credential_id,
                        project_root,
                        manager,
                    )?;
                    if !consumer.eq_ignore_ascii_case(authority) {
                        return Err(ProjectionError::context(
                            "a Git context credential is not scoped to its exact host",
                        ));
                    }
                    forwarded_credential_ids.insert(credential_id.to_owned());
                    Some(git_https_authentication(authority, token)?)
                } else if let Some(authority) = ssh_remote_authority_text(remote_url) {
                    let (private_key, known_hosts) =
                        resolve_declared_ssh_material(configuration, credential_id, project_root)?;
                    Some(HostGitAuthentication::Ssh {
                        host: authority.to_owned(),
                        private_key,
                        known_hosts,
                    })
                } else {
                    return Err(ProjectionError::contract(
                        "a Git context remote is unsupported",
                    ));
                }
            } else if https_remote_authority(remote_url).is_some() {
                None
            } else {
                return Err(ProjectionError::contract(
                    "an SSH Git context requires explicit selected SSH authentication",
                ));
            };
        let checkout = fetch_git_context(declaration, remote_url, authentication.as_ref())?;
        let resolved_commit =
            resolve_git_context_commit(declaration, &checkout, authentication.as_ref())?;
        contexts.push(prepare_git_context_checkout(
            declaration,
            &checkout.repository,
            project_root,
            &resolved_commit,
        )?);
    }
    Ok(PreparedConfiguredGitContexts {
        contexts,
        forwarded_credential_ids,
    })
}

fn git_https_authentication(
    host: &str,
    token: SecretBytes,
) -> Result<HostGitAuthentication, ProjectionError> {
    let token = token.into_zeroizing();
    let mut basic = Zeroizing::new(b"x-access-token:".to_vec());
    basic.extend_from_slice(&token);
    let encoded = Zeroizing::new(general_purpose::STANDARD.encode(&basic));
    let mut header = Zeroizing::new(b"Authorization: Basic ".to_vec());
    header.extend_from_slice(encoded.as_bytes());
    Ok(HostGitAuthentication::Https {
        host: host.to_owned(),
        authorization_header: SecretBytes::new(header.to_vec())?,
    })
}

fn https_remote_authority(remote_url: &str) -> Option<&str> {
    remote_url
        .strip_prefix("https://")?
        .split_once('/')
        .map(|(authority, _)| authority)
}

fn ssh_remote_authority_text(remote_url: &str) -> Option<&str> {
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

fn fetch_git_context(
    declaration: &Value,
    remote_url: &str,
    authentication: Option<&HostGitAuthentication>,
) -> Result<TemporaryGitCheckout, ProjectionError> {
    let checkout = TemporaryGitCheckout::create()?;
    if let Some(HostGitAuthentication::Ssh {
        private_key,
        known_hosts,
        ..
    }) = authentication
    {
        checkout.install_ssh_material(private_key, known_hosts)?;
    }
    run_host_git(
        &checkout.root,
        None,
        None,
        &[
            "init",
            "--quiet",
            "--initial-branch=spacesuit",
            "repository",
        ],
    )?;
    let exact_ref = declaration
        .get("exactRef")
        .ok_or_else(|| ProjectionError::contract("a Git context exact ref is absent"))?;
    let kind = exact_ref
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a Git context ref kind is absent"))?;
    let value = exact_ref
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| ProjectionError::contract("a Git context ref value is absent"))?;
    let refspec = match kind {
        "branch" => format!("+refs/heads/{value}:refs/spacesuit/context"),
        "tag" => format!("+refs/tags/{value}:refs/spacesuit/context"),
        "commit" => format!("+{value}:refs/spacesuit/context"),
        _ => {
            return Err(ProjectionError::contract(
                "a Git context ref kind is unsupported",
            ));
        }
    };
    run_host_git(
        &checkout.repository,
        Some(remote_url),
        authentication,
        &[
            "fetch",
            "--quiet",
            "--force",
            "--no-tags",
            "--no-recurse-submodules",
            "--depth=1",
            "origin",
            &refspec,
        ],
    )?;
    run_host_git(
        &checkout.repository,
        None,
        None,
        &[
            "checkout",
            "--quiet",
            "--detach",
            "--force",
            "refs/spacesuit/context^{commit}",
        ],
    )?;
    Ok(checkout)
}

fn resolve_git_context_commit(
    _declaration: &Value,
    checkout: &TemporaryGitCheckout,
    _authentication: Option<&HostGitAuthentication>,
) -> Result<String, ProjectionError> {
    let outcome = run_host_git(
        &checkout.repository,
        None,
        None,
        &["rev-parse", "--verify", "HEAD^{commit}"],
    )?;
    let value = std::str::from_utf8(trim_ascii_bytes(&outcome.stdout))
        .map_err(|_| ProjectionError::context("a Git context commit is invalid"))?;
    let valid = matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if valid {
        Ok(value.to_owned())
    } else {
        Err(ProjectionError::context("a Git context commit is invalid"))
    }
}

fn run_host_git(
    current_directory: &Path,
    remote_url: Option<&str>,
    authentication: Option<&HostGitAuthentication>,
    arguments: &[&str],
) -> Result<spacesuit_core::process::NativeProcessOutcome, ProjectionError> {
    let null_path = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let hooks_path = if cfg!(windows) {
        "core.hooksPath=NUL"
    } else {
        "core.hooksPath=/dev/null"
    };
    let mut command = NativeCommand::new("git")
        .map_err(|_| ProjectionError::source("the native Git client is unavailable"))?
        .args([
            "-c",
            "credential.helper=",
            "-c",
            "core.askPass=",
            "-c",
            hooks_path,
            "-c",
            "http.followRedirects=false",
        ])
        .current_dir(current_directory)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null_path);
    for name in ["PATH", "PATHEXT", "SystemRoot"] {
        if let Some(value) = std::env::var_os(name) {
            command = command.env(name, value);
        }
    }
    if let Some(remote_url) = remote_url {
        command = command
            .arg("--config-env=remote.origin.url=SPACESUIT_GIT_CONTEXT_REMOTE")
            .env("SPACESUIT_GIT_CONTEXT_REMOTE", remote_url);
    }
    if let Some(authentication) = authentication {
        match authentication {
            HostGitAuthentication::Https {
                host,
                authorization_header,
            } => {
                let expected = remote_url.and_then(https_remote_authority).ok_or_else(|| {
                    ProjectionError::contract("Git context authentication has no HTTPS remote")
                })?;
                if !host.eq_ignore_ascii_case(expected) {
                    return Err(ProjectionError::context(
                        "Git context authentication is scoped to another host",
                    ));
                }
                let key = format!("http.https://{expected}/.extraHeader");
                command = command.arg(format!(
                    "--config-env={key}=SPACESUIT_GIT_CONTEXT_AUTHORIZATION"
                ));
                let header = authorization_header
                    .expose(|bytes| std::str::from_utf8(bytes).map(str::to_owned))
                    .map_err(|_| {
                        ProjectionError::source("Git context authentication is invalid")
                    })?;
                command = command.env("SPACESUIT_GIT_CONTEXT_AUTHORIZATION", header);
            }
            HostGitAuthentication::Ssh { host, .. } => {
                let expected = remote_url
                    .and_then(ssh_remote_authority_text)
                    .ok_or_else(|| {
                        ProjectionError::contract("Git context authentication has no SSH remote")
                    })?;
                if !host.eq_ignore_ascii_case(expected) {
                    return Err(ProjectionError::context(
                        "Git context authentication is scoped to another host",
                    ));
                }
                command = command
                    .env("GIT_SSH_COMMAND", "ssh -F ../ssh/config")
                    .env("GIT_SSH_VARIANT", "ssh");
            }
        }
    }
    command = command.args(arguments.iter().copied());
    let limits = SupervisionLimits::new(16 * 1024 * 1024, 1024 * 1024, Duration::from_secs(120))
        .map_err(|_| ProjectionError::source("Git context process limits are invalid"))?;
    let outcome = command
        .run_supervised(None, limits, CancellationToken::default())
        .map_err(|_| ProjectionError::source("the selected Git context could not be fetched"))?;
    if outcome.termination != SupervisedTermination::Natural
        || !matches!(
            outcome.process,
            NativeProcessTermination::Exit { exit_code: 0 }
        )
    {
        return Err(ProjectionError::source(
            "the selected Git context could not be fetched",
        ));
    }
    Ok(spacesuit_core::process::NativeProcessOutcome {
        exit_code: Some(0),
        stdout: outcome.stdout,
        stderr: outcome.stderr,
        stdout_truncated: false,
        stderr_truncated: false,
    })
}

fn trim_ascii_bytes(mut value: &[u8]) -> &[u8] {
    while value.first().is_some_and(u8::is_ascii_whitespace) {
        value = &value[1..];
    }
    while value.last().is_some_and(u8::is_ascii_whitespace) {
        value = &value[..value.len() - 1];
    }
    value
}

impl ActiveDockerEnvironment {
    pub(crate) fn register_remote_project(
        &mut self,
        process: &AppServerProcess,
        label: &str,
    ) -> Result<(), CommandError> {
        super::remote::register_project(&mut self.provider, &self.resources, process, label)
    }

    /// Transfer the provider instance that owns any active network-admission
    /// heartbeat into the one long-lived session transport. The replacement is
    /// inert and exists only so the remaining activation state can keep the
    /// host policy services and supervisor alive until the transport drops.
    pub fn take_session_provider(&mut self) -> DockerFoundationProvider {
        let replacement = DockerFoundationProvider::new(self.provider.target().clone());
        std::mem::replace(&mut self.provider, replacement)
    }

    #[must_use]
    pub fn controller_is_healthy(&self) -> bool {
        self._network_services
            .as_ref()
            .is_none_or(HostPolicyServices::is_healthy)
            && self
                ._network_admission
                .as_ref()
                .is_none_or(|admission| admission.allows(WorkloadGate::Codex))
    }

    pub fn activate_codex_runtime(&mut self) -> Result<CodexRuntimeIdentity, CommandError> {
        let mut runtime = self.inspect_codex_runtime()?;
        if self.codex_auto_update && !self.codex_update_checked {
            runtime = self.update_codex_runtime(runtime, false)?;
        }
        self.persist_codex_runtime(&runtime)?;
        Ok(runtime)
    }

    pub fn update_codex_runtime_explicit(&mut self) -> Result<CodexUpdateResult, CommandError> {
        let current = self.inspect_codex_runtime()?;
        let runtime = self.update_codex_runtime(current, true)?;
        self.persist_codex_runtime(&runtime)?;
        self.codex_update_result
            .clone()
            .ok_or_else(|| HostControlError::provider_contract_mismatch().into())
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
        self.lock_fresh_registration_with(|claim| {
            let operation = super::fresh::FreshOperation::load(
                claim.project_id.as_str(),
                &claim.environment_instance_id,
                &claim.operation_id,
            )?;
            if operation.claim != *claim {
                return Err(HostControlError::destructive_refused().into());
            }
            Ok(())
        })
    }

    fn lock_fresh_registration_with(
        &mut self,
        validate_recorded_successor: impl FnOnce(
            &spacesuit_core::runtime_control::FreshClaim,
        ) -> Result<(), CommandError>,
    ) -> Result<EnvironmentSetGuard, CommandError> {
        let state = self
            .store
            .read_environment(&self.state.project_id, &self.state.environment_id)?
            .ok_or_else(HostControlError::destructive_refused)?;
        let record = load_docker_operation_record(&self.store, &state)?;
        let mut expected_record = self.operation_record.clone();
        if let (Some(previous), Some(current)) = (&expected_record.fresh_claim, &record.fresh_claim)
            && previous != current
        {
            if !fresh_registration_successor(previous, current) {
                return Err(HostControlError::destructive_refused().into());
            }
            // The worker authorized this native successor before persisting
            // it. It may now be Uncertain or Created and no longer claimable;
            // the exact completion fence still governs registration effects.
            validate_recorded_successor(current)?;
            expected_record.fresh_claim = Some(current.clone());
        }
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

    pub(crate) const fn remote_pairing_offered(&self) -> bool {
        self.operation_record.remote_pairing_offered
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
        let intent = Digest::of_json(&json!({
            "kind": "inspect-image-codex",
            "resources": &self.resources,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "inspect-image-codex",
            intent,
            DockerFoundationRequest::InspectCodex(self.resources.clone()),
        )?;
        let runtime = match response.payload {
            DockerFoundationResponse::CodexRuntime(runtime) => runtime,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        Ok(runtime)
    }

    fn update_codex_runtime(
        &mut self,
        current: CodexRuntimeIdentity,
        explicit: bool,
    ) -> Result<CodexRuntimeIdentity, CommandError> {
        self.codex_update_checked = true;
        let latest = match codex_update::latest(current.architecture) {
            Ok(latest) => latest,
            Err(error) if !explicit => {
                self.codex_update_result = Some(CodexUpdateResult {
                    disposition: CodexUpdateDisposition::Deferred,
                    previous_release: current.release.clone(),
                    release: current.release.clone(),
                    reason: Some(error.message().to_owned()),
                });
                return Ok(current);
            }
            Err(error) => return Err(error.into_host_control().into()),
        };
        let Some(is_newer) = codex_update::is_newer(&latest.release, &current.release) else {
            if explicit {
                return Err(HostControlError::provider_contract_mismatch().into());
            }
            self.codex_update_result = Some(CodexUpdateResult {
                disposition: CodexUpdateDisposition::Deferred,
                previous_release: current.release.clone(),
                release: current.release.clone(),
                reason: Some("the active Codex release cannot be compared safely".to_owned()),
            });
            return Ok(current);
        };
        if !is_newer {
            self.codex_update_result = Some(CodexUpdateResult {
                disposition: CodexUpdateDisposition::Current,
                previous_release: current.release.clone(),
                release: current.release.clone(),
                reason: None,
            });
            return Ok(current);
        }
        if !self
            .provider
            .codex_runtime_is_quiescent(&self.resources)
            .map_err(provider_failure)?
        {
            self.codex_update_result = Some(CodexUpdateResult {
                disposition: CodexUpdateDisposition::Deferred,
                previous_release: current.release.clone(),
                release: current.release.clone(),
                reason: Some("the environment has active Codex work".to_owned()),
            });
            return Ok(current);
        }
        let archive = match codex_update::download(&latest) {
            Ok(archive) => archive,
            Err(error) if !explicit => {
                self.codex_update_result = Some(CodexUpdateResult {
                    disposition: CodexUpdateDisposition::Deferred,
                    previous_release: current.release.clone(),
                    release: current.release.clone(),
                    reason: Some(error.message().to_owned()),
                });
                return Ok(current);
            }
            Err(error) => return Err(error.into_host_control().into()),
        };
        let request = CodexUpdateRequest::new(
            self.resources.clone(),
            latest.release.clone(),
            latest.architecture,
            latest.package_digest.clone(),
            archive,
        )?;
        let intent = Digest::of_json(&json!({
            "kind": "update-codex-runtime",
            "environment": self.resources.environment_id,
            "fromRelease": &current.release,
            "toRelease": &latest.release,
            "packageDigest": &latest.package_digest,
        }))?;
        if self.inspect_codex_runtime()? == current
            && self
                .provider
                .codex_runtime_is_quiescent(&self.resources)
                .map_err(provider_failure)?
        {
            settle_interrupted_codex_updates(&mut self.journal, &self.resources, &intent)?;
        }
        let response = invoke_foundation_response(
            &mut self.provider,
            &mut self.journal,
            &format!(
                "update-codex-runtime-{}",
                &latest.package_digest.as_str()[7..31]
            ),
            intent,
            DockerFoundationRequest::UpdateCodex(Box::new(request)),
        )?;
        if !explicit
            && let Some(reason) = codex_update_deferral_reason(&response)
            && self.inspect_codex_runtime()? == current
        {
            self.codex_update_result = Some(CodexUpdateResult {
                disposition: CodexUpdateDisposition::Deferred,
                previous_release: current.release.clone(),
                release: current.release.clone(),
                reason: Some(reason.to_owned()),
            });
            return Ok(current);
        }
        let updated = match accept_foundation_response(response)?.payload {
            DockerFoundationResponse::CodexRuntime(runtime) => runtime,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        self.codex_update_result = Some(CodexUpdateResult {
            disposition: CodexUpdateDisposition::Updated,
            previous_release: current.release,
            release: updated.release.clone(),
            reason: None,
        });
        Ok(updated)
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
                let intent = app_server_start_intent(
                    &active.resources.environment_id,
                    &request.instance_id,
                    request.process_generation,
                    &request.runtime_digest,
                )?;
                let response = invoke_foundation(
                    &mut active.provider,
                    &mut active.journal,
                    &format!("start-app-server-generation-{generation}"),
                    intent,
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
            &self.resources.environment_id,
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
            let inspection_intent = Digest::of_json(&json!({
                "kind": "inspect-app-server",
                "environment": self.resources.environment_id,
                "instance": inspection.instance_id,
                "generation": inspection.process_generation,
                "runtime": inspection.runtime_digest,
            }))?;
            invoke_foundation_response(
                &mut self.provider,
                &mut self.journal,
                "inspect-app-server",
                inspection_intent,
                DockerFoundationRequest::InspectAppServer(inspection),
            )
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
        let intent = Digest::of_json(&json!({
            "kind": "refresh-stop-app-server",
            "environment": self.resources.environment_id,
            "container": process.primary_container_id,
            "instance": request.instance_id,
            "generation": request.process_generation,
            "runtime": request.runtime_digest,
        }))?;
        let response = invoke_foundation(
            &mut self.provider,
            &mut self.journal,
            "refresh-stop-app-server",
            intent,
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
        let prepared = prepare_runtime_projections(
            &mut self.provider,
            &self.operation_record.target,
            configuration,
            project_root,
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
    ) -> Result<DockerDesktopSshReady, CommandError> {
        self.start_environment_ssh(process, authorized_public_key, None)
    }

    /// Start the environment's one SSH transport for official clients and,
    /// when Radio is enabled, the Hub's separately restricted session key.
    pub fn start_environment_ssh(
        &mut self,
        process: &AppServerProcess,
        desktop_authorized_public_key: &[u8],
        radio_session: Option<(&[u8], u64)>,
    ) -> Result<DockerDesktopSshReady, CommandError> {
        self.provider
            .start_environment_ssh(
                &self.resources,
                process,
                desktop_authorized_public_key,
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

fn app_server_start_intent(
    environment_id: &Id,
    instance_id: &Id,
    generation: u64,
    runtime_digest: &Digest,
) -> Result<Digest, CommandError> {
    Digest::of_json(&json!({
        "kind": "start-app-server",
        "environment": environment_id,
        "instance": instance_id,
        "generation": generation,
        "runtime": runtime_digest,
    }))
    .map_err(Into::into)
}

fn app_server_generation_candidates(
    journal: &Journal,
    environment_id: &Id,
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
    let instance_id = Id::new(format!("app-server-{environment_id}"))?;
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
            == app_server_start_intent(environment_id, &instance_id, intended, runtime_digest)?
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

pub(crate) fn activate_persistent_for_project_instance_with_configuration(
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    let store = OperationsStore::for_current_user()?;
    let _environment_set = store.lock_environment_set()?;
    activate_persistent_for_project_instance_with_configuration_locked(
        &_environment_set,
        project_root,
        configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
    )
}

pub(crate) fn activate_persistent_for_project_instance_with_configuration_locked(
    _environment_set: &EnvironmentSetGuard,
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    activate_fresh_or_retained_locked(
        _environment_set,
        project_root,
        configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
        None,
    )
}

pub(crate) fn activate_fresh_or_retained_locked(
    _environment_set: &EnvironmentSetGuard,
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
    fresh: Option<super::fresh::FreshOperation>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    activate_for_project_with_configuration(
        project_root,
        configuration,
        environment_instance,
        rebuild,
        private_control_ingress,
        fresh,
    )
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

struct PreparedRuntimeProjections {
    plan: ResolvedPlan,
    projections: PreparedProjectionSet,
    git_context_credential_ids: BTreeSet<String>,
    discovery: spacesuit_provider_docker::DockerDiscovery,
}

fn prepare_runtime_projections(
    provider: &mut DockerFoundationProvider,
    target: &DockerTarget,
    configuration: &ConfigurationDocument,
    local_project_root: &Path,
) -> Result<PreparedRuntimeProjections, CommandError> {
    let mut secret_manager = NativeConfiguredSecretManager::new(configuration);
    let PreparedConfiguredGitContexts {
        contexts: prepared_git_contexts,
        forwarded_credential_ids: git_context_credential_ids,
    } = prepare_configured_git_contexts(configuration, local_project_root, &mut secret_manager)?;
    let git_context_resolutions = prepared_git_contexts
        .iter()
        .map(PreparedGitContext::resolution)
        .collect::<Vec<_>>();
    let (discovery, observed_at) = discover(provider, target)?;
    let valid_until = (observed_at + SignedDuration::from_mins(5)).to_string();
    let observed_at = observed_at.to_string();
    let backend = backend_observations(configuration, &discovery, &observed_at, &valid_until)?;
    let selector = OperationalSelector::policy_for_project(configuration.project_id())?;
    let target_claims = projection_target_claims(configuration)?;
    let plan = compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector: &selector,
            backend: &backend,
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;
    let projection_manifest = compile_projection_manifest(configuration, &plan)?;
    let bound_git_contexts = prepared_git_contexts
        .into_iter()
        .map(|context| context.bind(plan.fingerprint().clone()))
        .collect();
    let projections = prepare_projection_set_with_git_contexts_and_manager(
        projection_manifest,
        local_project_root,
        bound_git_contexts,
        &mut secret_manager,
    )?;
    Ok(PreparedRuntimeProjections {
        plan,
        projections,
        git_context_credential_ids,
        discovery,
    })
}

fn projection_sources_digest(
    configuration: &ConfigurationDocument,
    projections: &PreparedProjectionSet,
) -> Result<Digest, CommandError> {
    Ok(Digest::of_json(&json!({
        "configuration": configuration.configuration_digest(),
        "files": projections.files.iter().map(DockerProjectionFileRecord::from).collect::<Vec<_>>(),
        "context": projections.context_injection.iter().map(|file| (file.source_identity(), file.integrity_digest())).collect::<Vec<_>>(),
        "mounts": projections.mounts.iter().map(spacesuit_provider_docker::DockerProjectionMountRecord::from).collect::<Vec<_>>(),
        "environment": projections.environment.iter().map(spacesuit_provider_docker::DockerProjectionEnvironmentRecord::from).collect::<Vec<_>>(),
    }))?)
}

fn activate_for_project_with_configuration(
    project_root: &Path,
    configuration: ConfigurationDocument,
    environment_instance: &EnvironmentInstanceId,
    rebuild: bool,
    private_control_ingress: Option<PrivateControlIngress>,
    mut fresh: Option<super::fresh::FreshOperation>,
) -> Result<ActiveDockerEnvironment, CommandError> {
    validate_activation_configuration(&configuration, rebuild)?;
    let strong_network_control = configuration.network_control_enabled();
    let codex_auto_update = configuration.codex_auto_update_enabled();
    let compose_build = configuration.compose_build_enabled();
    let target = selected_target(&configuration)?;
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
    } = prepare_runtime_projections(&mut provider, &target, &configuration, &local_project_root)?;
    let projection_sources_digest = projection_sources_digest(&configuration, &projections)?;
    let PreparedProjectionSet {
        mounts: projection_mounts,
        environment: projection_environment,
        files: projection_files,
        context_injection,
        mut forwarded_secrets,
        authentication,
        managed_codex_requirements,
    } = projections;
    let authentication = match authentication {
        Some(intent) => match capture_authentication(intent, None) {
            AuthenticationCapture::Available(snapshot) => Some(snapshot),
            AuthenticationCapture::Unavailable(_) => {
                return Err(ProjectionError::authentication_unavailable().into());
            }
        },
        None => None,
    };
    let mut workspace = prepare_workspace(&configuration, &plan)?;
    if let Some(reference) = fresh
        .as_ref()
        .and_then(|operation| operation.claim.source_ref.as_ref())
    {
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
    if let Some(intent) = workspace.remote_intent() {
        match intent.repository().canonical_remote().kind() {
            GitRemoteKind::Https => {
                if let Some(handle) = intent.repository().credential_handle() {
                    let position = forwarded_secrets
                        .iter()
                        .position(|secret| secret.projection_id().as_str() == handle)
                        .ok_or_else(|| {
                            ProjectionError::source(
                                "the selected workspace credential is unavailable",
                            )
                        })?;
                    let (projection_id, _claim, consumer, value) =
                        forwarded_secrets.remove(position).into_parts();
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
                    selected_workspace_ssh_material(&projection_files, handle)?;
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
        if let Some(position) = forwarded_secrets
            .iter()
            .position(|secret| secret.projection_id().as_str() == credential_id)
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
        // Local completion after exhausted remote retries is limited to the
        // original retained realization. Observe it before provisioning; an
        // absent or changed owned scope requires separate reconciliation.
        let prior = prior_operation_record
            .as_ref()
            .expect("claim came from the prior record");
        let response = provider
            .invoke(ProviderRequest {
                operation_id: claim.operation_id.clone(),
                idempotency_key: claim.creation_idempotency_key.clone(),
                intent_digest: claim.request_digest.clone(),
                payload: DockerFoundationRequest::Inspect(prior.resources.clone()),
            })
            .map_err(provider_failure)?;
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
    let platform = match discovery.runtime.host_architecture {
        DockerHostArchitecture::Amd64 => Platform::LinuxAmd64,
        DockerHostArchitecture::Arm64 => Platform::LinuxArm64,
    };
    let image = if compose_build {
        let reference = compose_project_image_reference(configuration.project_id());
        let local = if rebuild {
            None
        } else {
            DockerImageResolver::new(target.clone()).resolve_local(&reference, platform)?
        };
        if let Some(image) = local {
            image
        } else {
            DockerComposeProjectImageBuilder::new(target.clone()).build(
                &local_project_root,
                &reference,
                platform,
            )?
        }
    } else {
        let reference = compose_default_image_reference(&local_project_root)?;
        DockerImageResolver::new(target.clone())
            .resolve_with_refresh(&reference, platform, false)?
    };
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
    // Compilation above verifies fresh capability observations and projected
    // inputs. Their timestamps do not replace an otherwise unchanged running
    // realization or its Radio route merely because another client connects.
    if !rebuild
        && !strong_network_control
        && fresh.is_none()
        && local_fresh_claim.is_none()
        && let (Some(state), Some(record)) = (&prior_state, &prior_operation_record)
        && state.lifecycle == LifecycleState::Ready
        && record.resources.runtime_security == runtime_security
        && record
            .resources
            .private_engine
            .as_ref()
            .map(|engine| &engine.plan)
            == private_engine_plan.as_ref()
        && state
            .backend
            .as_ref()
            .map(|backend| &backend.evidence.record_digest)
            == Some(&Digest::of_json(&json!(discovery))?)
        && record.matches_running_launch_inputs(
            configuration.configuration_digest(),
            &target,
            environment_instance,
            &image,
            &projection_sources_digest,
            private_control_ingress.as_ref(),
        )
    {
        let intent = Digest::of_json(&json!({
            "kind": "inspect-running-launch",
            "resources": record.resources,
        }))?;
        let suffix = &intent.as_str()[7..31];
        let response = provider
            .invoke(ProviderRequest {
                operation_id: Id::new(format!("inspect-launch-{suffix}"))?,
                idempotency_key: Id::new(format!("inspect-launch-{suffix}-key"))?,
                intent_digest: intent.clone(),
                payload: DockerFoundationRequest::Inspect(record.resources.clone()),
            })
            .map_err(provider_failure)?;
        // Absence or changed ownership cannot authorize reuse. Normal guarded
        // activation below still owns recovery, creation and rejection.
        let inspected = match response.payload {
            DockerFoundationResponse::Workspace(resources)
                if response.status == ProviderStatus::Succeeded =>
            {
                Some(*resources)
            }
            DockerFoundationResponse::Rejected(_) => None,
            _ => return Err(HostControlError::provider_contract_mismatch().into()),
        };
        if inspected.as_ref() == Some(&record.resources)
            && provider
                .projection_files_match(&record.resources, &record.projection_files)
                .map_err(provider_failure)?
            && let Some(runtime) = record.codex_runtime()
            && let Some(process) = provider
                .discover_app_server(
                    &record.resources,
                    &Id::new(format!("app-server-{environment_id}"))?,
                    &runtime.runtime_digest,
                )
                .map_err(provider_failure)?
            && Some(process.process_generation) == record.app_server_process_generation()
        {
            let mut active = reopen_ready_environment(store, state.clone())?;
            active.provider = provider;
            active.authentication = authentication;
            active.codex_auto_update = codex_auto_update;
            active.codex_update_checked = false;
            return Ok(active);
        }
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
    let network_setup = if strong_network_control {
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
        let plans = compile_network_control(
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
        let services = HostPolicyServices::start(&plans.policy)?;
        Some((plans, services))
    } else {
        None
    };
    let supervisor_identity = image.admission_supervisor_identity();
    let mut ensure = EnsureWorkspaceRequest::new(
        owner_id.clone(),
        environment_id.clone(),
        creation_nonce,
        image,
        environment.runtime_user(),
        workspace,
    )?
    .with_environment_instance(environment.instance_id().clone())
    .with_storage(configuration.storage())
    .with_dev_container_attach(DevContainerAttachIdentity::for_project_root(project_root)?)
    .with_projections(projection_mounts, projection_environment)?;
    if let Some(resources) = environment.resources() {
        ensure = ensure.with_runtime_resources(resources.clone())?;
    }
    if !strong_network_control {
        ensure = ensure.with_unrestricted_network();
    }
    if !strong_network_control && let Some(route) = private_control_ingress.clone() {
        ensure = ensure.with_private_control_ingress(route)?;
    }
    ensure = ensure.with_runtime_security(runtime_security)?;
    ensure = ensure.with_gpus(configured_gpus(&configuration)?)?;
    ensure = configure_engine_authority(ensure, &configuration, &target, private_engine_plan)?;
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
        let source_operation = Id::new(format!("{source_prefix}{}", operation.claim.attempt))?;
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
            &ProviderRequest {
                operation_id: operation.claim.operation_id.clone(),
                idempotency_key: operation.claim.creation_idempotency_key.clone(),
                intent_digest: operation.claim.request_digest.clone(),
                payload: ensure.clone(),
            },
            operation.workspace.as_ref(),
            strong_network_control,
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
    let (mut resources, network_services, network_admission) =
        if let Some((plans, services)) = network_setup {
            let observed_at = NetworkTimestamp::new(Timestamp::now().to_string())?;
            let admission_nonce_digest = Digest::of_json(&json!({
                "kind": "network-admission-nonce",
                "plan": plan.fingerprint(),
                "observedAt": observed_at,
            }))?;
            let tls_evidence_digest = Digest::of_json(&json!({
                "kind": "operational-tls-screen",
                "plan": plan.fingerprint(),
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
            let response = invoke_foundation_response(
                &mut provider,
                &mut journal,
                "ensure-networked-workspace",
                ensure_intent,
                DockerFoundationRequest::EnsureNetworkedWorkspace(Box::new(request)),
            )?;
            let checkpoint_failure = |resources: &DockerResourceSet| {
                checkpoint_failed_network_environment(
                    &store,
                    prior_state.as_ref(),
                    prior_operation_record.as_ref(),
                    &discovery,
                    configuration.configuration_digest(),
                    plan.fingerprint(),
                    resources,
                    fresh
                        .as_ref()
                        .map(|operation| &operation.claim)
                        .or(local_fresh_claim.as_ref()),
                )
            };
            if response.status == ProviderStatus::Partial
                && let DockerFoundationResponse::Workspace(resources) = &response.payload
            {
                if response.receipt_digest.as_ref() != Some(&Digest::of_json(&json!(resources))?) {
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
            if opened.is_err() {
                checkpoint_failure(&networked.resources)?;
                return Err(HostControlError::partial_state().into());
            }
            (networked.resources, Some(services), Some(admission))
        } else {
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
            (resources, None, None)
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
            Digest::of_json(&json!({"kind": "inspect-image-codex", "resources": &resources}))?,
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
            let intent = Digest::of_json(
                &json!({ "kind": "configuration-stop-app-server", "environment": environment_id,
                "generation": process.process_generation, "runtime": runtime.runtime_digest, "configuration": configuration.configuration_digest() }),
            )?;
            invoke_foundation(
                &mut provider,
                &mut journal,
                "configuration-stop-app-server",
                intent,
                DockerFoundationRequest::StopAppServer(request),
            )?;
        }
    }
    let prior_projection_files = prior_operation_record
        .as_ref()
        .map(|record| record.projection_files.as_slice())
        .unwrap_or_default();
    let projection_files = provider
        .reconcile_projection_files(&resources, prior_projection_files, projection_files)
        .map_err(provider_failure)?;
    provider
        .publish_context_injection(&resources, context_injection)
        .map_err(provider_failure)?;
    provider
        .reconcile_codex_managed_requirements(&resources, managed_codex_requirements)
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
        plan.fingerprint().clone(),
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

    let mut state = environment_state(
        &discovery,
        &resources,
        plan.fingerprint().clone(),
        resource_evidence,
        prior_codex_compatibility,
        current_timestamp(),
    )?;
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
    if strong_network_control && let Some(previous) = &prior_operation_record {
        settle_failed_network_attempts(&mut journal, &previous.resources)?;
    }

    Ok(ActiveDockerEnvironment {
        provider,
        resources,
        journal,
        store,
        state,
        codex_auto_update,
        codex_update_checked: false,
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
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    configuration_digest: &Digest,
    plan_fingerprint: &Digest,
    resources: &DockerResourceSet,
    fresh_claim: Option<&spacesuit_core::runtime_control::FreshClaim>,
) -> Result<(), CommandError> {
    let mut record = DockerOperationRecord::new(
        resources.environment_instance_id.clone(),
        local_environment_generation(previous, resources)?,
        configuration_digest.clone(),
        plan_fingerprint.clone(),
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
    let mut state = environment_state(
        discovery,
        resources,
        plan_fingerprint.clone(),
        evidence,
        None,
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

fn codex_update_deferral_reason(
    response: &ProviderResponse<DockerFoundationResponse>,
) -> Option<&str> {
    match (
        &response.status,
        &response.receipt_digest,
        &response.payload,
    ) {
        (ProviderStatus::Failed, None, DockerFoundationResponse::Rejected(rejection))
            if matches!(
                rejection.code,
                FoundationRejectionCode::DkrArtifactIntegrity
                    | FoundationRejectionCode::DkrProcessConflict
            ) =>
        {
            Some(&rejection.message)
        }
        _ => None,
    }
}

/// Called only after fresh inspection proves the prior package is still active
/// and quiescent. A later exact container stop also proves an abandoned updater
/// cannot still publish after that observation. Never infer this from an ID.
fn settle_interrupted_codex_updates(
    journal: &mut Journal,
    resources: &DockerResourceSet,
    retry_intent: &Digest,
) -> Result<(), CommandError> {
    let mut stopped = resources.clone();
    stopped.running = false;
    if let Some(engine) = &mut stopped.private_engine {
        engine.running = false;
    }
    let stopped_digest = Digest::of_json(&json!(stopped))?;
    let mut pending = BTreeMap::<Id, bool>::new();
    for record in journal.records() {
        match &record.event {
            JournalEvent::Intent {
                operation_id,
                intent_digest,
                ..
            } if operation_id.as_str().starts_with("update-codex-runtime-")
                && intent_digest == retry_intent =>
            {
                pending.insert(operation_id.clone(), false);
            }
            JournalEvent::ProviderObserved {
                operation_id,
                disposition: ProviderDisposition::Succeeded,
                receipt_digest: Some(receipt),
            } if operation_id.as_str().starts_with("stop-workspace-")
                && receipt == &stopped_digest =>
            {
                pending.values_mut().for_each(|stopped| *stopped = true);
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
    for (operation_id, was_stopped) in pending {
        if was_stopped {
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

fn compose_default_image_reference(project_root: &Path) -> Result<String, HostControlError> {
    let path = project_root.join(DEVCONTAINER_COMPOSE_PATH);
    let metadata = fs::symlink_metadata(&path).map_err(|_| {
        HostControlError::invalid("the project has no regular .devcontainer/spacesuit.compose.yaml")
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(HostControlError::invalid(
            "the project has no regular .devcontainer/spacesuit.compose.yaml",
        ));
    }
    let source = fs::read_to_string(path)
        .map_err(|_| HostControlError::invalid("the project Compose service cannot be read"))?;
    let document: serde_yaml_ng::Value = serde_yaml_ng::from_str(&source)
        .map_err(|_| HostControlError::invalid("the project Compose service is invalid"))?;
    let image = document
        .get("services")
        .and_then(|value| value.get("spacesuit"))
        .and_then(|value| value.get("image"))
        .and_then(serde_yaml_ng::Value::as_str)
        .ok_or_else(|| HostControlError::invalid("the project Compose service has no image"))?;
    let reference = image
        .strip_prefix("${SPACESUIT_RESOLVED_IMAGE:-")
        .and_then(|value| value.strip_suffix('}'))
        .unwrap_or(image);
    if reference.is_empty()
        || reference.contains("${")
        || reference.chars().any(char::is_whitespace)
    {
        return Err(HostControlError::invalid(
            "the project Compose service has no concrete default image",
        ));
    }
    Ok(reference.to_owned())
}

fn compose_project_image_reference(project_id: &str) -> String {
    format!("spacesuit-project:{project_id}")
}

fn creation_nonce(
    owner_id: &Id,
    environment_id: &Id,
    workspace_id: &str,
    target_fingerprint: &Digest,
) -> Result<Id, CommandError> {
    let identity = Digest::of_json(&json!({
        "owner": owner_id,
        "environment": environment_id,
        "workspace": workspace_id,
        "target": target_fingerprint,
    }))?;
    Id::new(format!("creation-{}", &identity.as_str()[7..31])).map_err(Into::into)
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

/// Reopen an exact ready environment without activating projections, compute,
/// networking, or runtime updates. The caller holds the environment-set lock.
pub(crate) fn reopen_ready_environment(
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
        codex_auto_update: false,
        codex_update_checked: true,
        codex_update_result: None,
        authentication: None,
        _network_services: None,
        _network_admission: None,
        operation_record: record,
    })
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
        codex_auto_update: false,
        codex_update_checked: true,
        codex_update_result: None,
        authentication: None,
        _network_services: None,
        _network_admission: None,
        operation_record: record,
    }))
}

fn fresh_registration_successor(
    previous: &spacesuit_core::runtime_control::FreshClaim,
    current: &spacesuit_core::runtime_control::FreshClaim,
) -> bool {
    let cancellation = previous.attempt == current.attempt
        && previous.attempt_idempotency_key == current.attempt_idempotency_key
        && !previous.cancellation_requested
        && current.cancellation_requested;
    let retry = !previous.cancellation_requested
        && previous.attempt.checked_add(1) == Some(current.attempt)
        && previous.attempt_idempotency_key != current.attempt_idempotency_key;
    if !cancellation && !retry {
        return false;
    }
    let mut expected = previous.clone();
    expected.attempt = current.attempt;
    expected
        .attempt_idempotency_key
        .clone_from(&current.attempt_idempotency_key);
    expected.cancellation_requested = current.cancellation_requested;
    expected == *current
}

// The caller verifies the current Controller claim before acquiring the native
// environment-set lock. A retry may reuse this exact pending registration;
// it cannot adopt another source, configuration, target, or environment.
pub(crate) fn advance_fresh_registration_attempt(
    store: &OperationsStore,
    claim: &spacesuit_core::runtime_control::FreshClaim,
    target: &Digest,
) -> Result<Option<EnvironmentStateRecord>, CommandError> {
    let Some(mut state) = store.read_environment(&claim.project_id, &claim.environment_id)? else {
        return Ok(None);
    };
    let Some(mut record) = prior_docker_operation_record(store, Some(&state))? else {
        return Ok(None);
    };
    if record.fresh_registration.is_none() {
        return Ok(None);
    }
    if record.target.fingerprint() != target
        || !record.fresh_claim.as_ref().is_some_and(|previous| {
            previous == claim || fresh_registration_successor(previous, claim)
        })
    {
        return Err(HostControlError::destructive_refused().into());
    }
    if record.fresh_claim.as_ref() != Some(claim) {
        record.fresh_claim = Some(claim.clone());
        persist_docker_operation_state(store, &mut state, &record, LifecycleState::Ready)?;
    }
    Ok(Some(state))
}

fn prior_docker_operation_record(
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

fn environment_state(
    discovery: &spacesuit_provider_docker::DockerDiscovery,
    resources: &DockerResourceSet,
    plan_fingerprint: Digest,
    resource_evidence: ContractRecordReference,
    codex: Option<CodexCompatibility>,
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
    .map_err(Into::into)
}

fn compatibility_matches_runtime(
    compatibility: &CodexCompatibility,
    runtime: &CodexRuntimeIdentity,
) -> bool {
    compatibility.environment_runtime_version == runtime.release
        && compatibility.environment_runtime_digest == runtime.runtime_digest
}

fn resource_observations(
    resources: &DockerResourceSet,
) -> Result<Vec<ResourceObservation>, CommandError> {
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
                return Err(HostControlError::provider_contract_mismatch().into());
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
        current.preview_digest.clone(),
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

fn docker_cleanup_scopes(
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

fn resource_observation(
    resource_kind: &str,
    ownership: &spacesuit_core::host_control::OwnershipProof,
    scope: DurabilityScope,
    disposition: DurabilityDisposition,
    active: bool,
) -> Result<ResourceObservation, CommandError> {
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

fn configured_runtime_security(
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
) -> Result<DockerRuntimeSecurityIntent, CommandError> {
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

fn configured_gpus(
    configuration: &ConfigurationDocument,
) -> Result<Vec<DockerGpuIntent>, CommandError> {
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

fn configure_engine_authority(
    ensure: EnsureWorkspaceRequest,
    configuration: &ConfigurationDocument,
    target: &DockerTarget,
    private_engine_plan: Option<DockerPrivateEnginePlan>,
) -> Result<EnsureWorkspaceRequest, CommandError> {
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

fn configured_private_engine_plan(
    configuration: &ConfigurationDocument,
) -> Result<Option<DockerPrivateEnginePlan>, CommandError> {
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
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
}

fn private_engine_mechanism(
    configuration: &ConfigurationDocument,
) -> Result<PrivateEngineMechanism, CommandError> {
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

fn selected_target(_configuration: &ConfigurationDocument) -> Result<DockerTarget, CommandError> {
    selected_docker_target()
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
    DockerTarget::new(product, context).map_err(Into::into)
}

fn active_docker_context() -> Result<String, CommandError> {
    let output = Command::new("docker")
        .args(["context", "show"])
        .output()
        .map_err(|_| HostControlError::invalid("Docker CLI is unavailable on the native host"))?;
    if !output.status.success() {
        return Err(
            HostControlError::invalid("the active Docker context could not be discovered").into(),
        );
    }
    let context = String::from_utf8(output.stdout)
        .map_err(|_| HostControlError::invalid("the active Docker context is not UTF-8"))?;
    let context = context.trim();
    if context.is_empty() {
        return Err(HostControlError::invalid("the active Docker context is empty").into());
    }
    Ok(context.to_owned())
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

/// Compile a fresh redacted policy view without starting or changing an
/// environment. When an accepted operation record is supplied, exact Docker
/// inspection must succeed before any capability is reported as verified.
pub(crate) fn inspect_policy(
    project_root: &Path,
    configuration: &ConfigurationDocument,
    selector: &OperationalSelector,
    accepted: Option<&DockerOperationRecord>,
) -> Result<PolicyReport, CommandError> {
    let target = selected_target(configuration)?;
    if accepted.is_some_and(|record| {
        record.configuration_digest() != configuration.configuration_digest()
            || record.target() != &target
    }) {
        return Err(HostControlError::invalid(
            "the selected environment is not bound to this configuration and Docker target",
        )
        .into());
    }

    let local_project_root = fs::canonicalize(project_root)
        .map_err(|_| HostControlError::invalid("project root cannot be resolved"))?;
    let mut provider = DockerFoundationProvider::new(target.clone());
    let (discovery, observed_at) = discover(&mut provider, &target)?;
    let valid_until = (observed_at + SignedDuration::from_mins(5)).to_string();
    let observed_at = observed_at.to_string();
    let backend = backend_observations(configuration, &discovery, &observed_at, &valid_until)?;

    let mut secret_manager = NativeConfiguredSecretManager::new(configuration);
    let prepared =
        prepare_configured_git_contexts(configuration, &local_project_root, &mut secret_manager)?;
    let git_context_resolutions = prepared
        .contexts
        .iter()
        .map(PreparedGitContext::resolution)
        .collect::<Vec<_>>();
    let target_claims = projection_target_claims(configuration)?;
    let plan = compile_resolved_plan(
        configuration,
        &CompilationInputs {
            selector,
            backend: &backend,
            target_claims: &target_claims,
            reserved_target_claims: &[],
            observed_now: &observed_at,
            git_context_resolutions: &git_context_resolutions,
            owner_command_bindings: &[],
            owner_command_consents: &[],
        },
    )?;

    let Some(record) = accepted else {
        return evaluate_policy(&plan, &observed_at, &[&backend], &[]).map_err(Into::into);
    };
    let inspection_digest = Digest::of_json(&json!({
        "kind": "inspect-policy",
        "planFingerprint": plan.fingerprint(),
        "resources": record.resources(),
    }))?;
    let suffix = &inspection_digest.as_str()[7..31];
    let response = provider
        .invoke(ProviderRequest {
            operation_id: Id::new(format!("inspect-policy-{suffix}"))?,
            idempotency_key: Id::new(format!("inspect-policy-{suffix}-key"))?,
            intent_digest: inspection_digest,
            payload: DockerFoundationRequest::Inspect(record.resources().clone()),
        })
        .map_err(provider_failure)?;
    require_success(&response)?;
    let _observed_resources = workspace_response(response)?;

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

pub(crate) fn invoke_foundation(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    accept_foundation_response(invoke_foundation_response(
        provider,
        journal,
        kind,
        intent_digest,
        payload,
    )?)
}

fn invoke_foundation_response(
    provider: &mut DockerFoundationProvider,
    journal: &mut Journal,
    kind: &str,
    intent_digest: Digest,
    payload: DockerFoundationRequest,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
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
            return Err(error.into());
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

fn accept_foundation_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<ProviderResponse<DockerFoundationResponse>, CommandError> {
    if let DockerFoundationResponse::Rejected(rejection) = &response.payload {
        return Err(HostControlError::backend_rejected(rejection.message.clone()).into());
    }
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

pub(crate) fn workspace_response(
    response: ProviderResponse<DockerFoundationResponse>,
) -> Result<DockerResourceSet, CommandError> {
    match response.payload {
        DockerFoundationResponse::Workspace(resources) => Ok(*resources),
        _ => Err(HostControlError::provider_contract_mismatch().into()),
    }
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
    if failure.may_have_mutated {
        HostControlError::partial_state().into()
    } else {
        HostControlError::backend_failure(failure.retryable).into()
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{
        DockerOperationRecord, DockerRadioCredentialRegistration, HostGitAuthentication,
        JournalEvent, ProviderDisposition, TerminalDisposition, absent_docker_cleanup_is_staged,
        app_server_generation_candidates, app_server_generation_from_operation_id,
        app_server_start_intent, backend_observations, completed_radio_credential_replacement,
        compose_project_image_reference, creation_nonce, docker_cleanup_scopes, fetch_git_context,
        finalize_absent_docker_cleanup, inspect_app_server_generations,
        load_docker_operation_record, lock_unchanged_docker_environment,
        next_local_environment_generation, next_radio_credential_registration,
        prepare_git_context_checkout, reconcile_docker_operation_controller_state,
        resolve_git_context_commit, resource_observations, reuse_or_start_app_server,
        ssh_remote_authority_text, stage_absent_docker_cleanup_finalization,
        store_docker_operation_record, successful_app_server_generation_from_events,
        validate_radio_relaunch_state,
    };
    use serde_json::json;
    use spacesuit_core::backend::{ProviderResponse, ProviderStatus};
    use spacesuit_core::configuration::{
        ConfigurationDocument, Digest, ErrorCode, ObservationSupport,
    };
    use spacesuit_core::host_control::{HostControlError, Id, Journal, OwnershipProof};
    use spacesuit_core::operations::{
        BackendCompatibility, CompatibilityVerdict, ContractRecordReference, DestructiveOperation,
        DestructivePreview, DurabilityDecision, DurabilityDisposition, DurabilityScope,
        EnvironmentStateRecord, ImageCompatibility, LifecycleState, OperationScope,
        OperationsStore, ResolvedSchemaVersions, ResourceActivity, ResourceObservation,
        TargetArchitecture,
    };
    use spacesuit_core::projections::SecretBytes;
    use spacesuit_core::runtime_control::{
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerEnvironmentCapability,
        RuntimeControllerOutcome, RuntimeControllerReceipt,
    };
    use spacesuit_provider_docker::{
        AppServerProcess, ContainerImage, DockerCleanupScope, DockerDaemonMode, DockerDiscovery,
        DockerEndpointKind, DockerEngineAuthorityRequest, DockerFoundationResponse,
        DockerHostArchitecture, DockerHostOperatingSystem, DockerNetworkAccess, DockerProduct,
        DockerResourceSet, DockerRuntimeIdentity, DockerRuntimeSecurityIntent, DockerTarget,
        FoundationRejection, FoundationRejectionCode,
    };

    fn inspected_app_server(running: bool) -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: Id::new("app-server-environment-1").unwrap(),
            process_generation: 4,
            primary_container_id: Id::new("container-1").unwrap(),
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
        ProviderResponse {
            operation_id: Id::new(format!("inspect-app-server-{generation}")).unwrap(),
            idempotency_key: Id::new(format!("inspect-app-server-{generation}-key")).unwrap(),
            status: if exact {
                ProviderStatus::Succeeded
            } else {
                ProviderStatus::Failed
            },
            receipt_digest: exact.then(|| Digest::of_text("inspection")),
            payload: if exact {
                DockerFoundationResponse::AppServer(process.clone())
            } else {
                DockerFoundationResponse::Rejected(FoundationRejection {
                    code: FoundationRejectionCode::DkrProcessConflict,
                    message: "app-server inspection found a different or additional process"
                        .to_owned(),
                })
            },
        }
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
        let environment_id = Id::new("environment-1").unwrap();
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
                        intent_digest: app_server_start_intent(
                            &environment_id,
                            &process.app_server_instance_id,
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
                        intent_digest: app_server_start_intent(
                            &environment_id,
                            &process.app_server_instance_id,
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
                &environment_id,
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
        let environment_id = Id::new("environment-1").unwrap();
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
            journal
                .append(
                    "2026-09-04T00:00:00Z",
                    JournalEvent::Intent {
                        operation_id: operation_id.clone(),
                        idempotency_key: Id::new(format!("{operation_id}-key")).unwrap(),
                        intent_digest: app_server_start_intent(
                            &environment,
                            &instance,
                            9,
                            &runtime,
                        )
                        .unwrap(),
                    },
                )
                .unwrap();
        }
        assert!(
            app_server_generation_candidates(
                &journal,
                &environment_id,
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
        // TC-CON-CODEX-001: an unknown update must not become a fallback.
        for status in [
            ProviderStatus::Failed,
            ProviderStatus::Partial,
            ProviderStatus::Unsupported,
            ProviderStatus::Succeeded,
        ] {
            for code in [
                FoundationRejectionCode::DkrArtifactIntegrity,
                FoundationRejectionCode::DkrProcessConflict,
                FoundationRejectionCode::DkrOwnershipMismatch,
                FoundationRejectionCode::DkrContractMismatch,
            ] {
                for receipt in [None, Some(Digest::of_text("mutation"))] {
                    let mut response =
                        app_server_inspection_response(1, &inspected_app_server(true));
                    response.status = status;
                    response.receipt_digest = receipt.clone();
                    response.payload = DockerFoundationResponse::Rejected(FoundationRejection {
                        code,
                        message: "rejected before publication".to_owned(),
                    });
                    assert_eq!(
                        super::codex_update_deferral_reason(&response).is_some(),
                        status == ProviderStatus::Failed
                            && receipt.is_none()
                            && matches!(
                                code,
                                FoundationRejectionCode::DkrArtifactIntegrity
                                    | FoundationRejectionCode::DkrProcessConflict
                            )
                    );
                }
            }
        }
    }

    #[test]
    fn interrupted_codex_update_requires_exact_intent_and_subsequent_owned_stop() {
        // TC-CON-CODEX-001: reopen actual journal bytes; do not reset history.
        for stop_case in ["exact", "crossed", "uncertain", "absent"] {
            let (root, store, state, record) = registered_native_environment_fixture();
            let intent = Digest::of_text("exact-update-intent");
            let mut journal = store
                .open_or_create_journal(&state.project_id, &state.environment_id)
                .unwrap();
            for (name, digest) in [
                ("update-codex-runtime-matching", intent.clone()),
                (
                    "update-codex-runtime-other",
                    Digest::of_text("other-update"),
                ),
                ("other-mutation", intent.clone()),
            ] {
                let operation_id = Id::new(name).unwrap();
                journal
                    .append(
                        super::current_timestamp(),
                        JournalEvent::Intent {
                            operation_id: operation_id.clone(),
                            idempotency_key: operation_id.clone(),
                            intent_digest: digest,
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
            if stop_case != "absent" {
                let mut stopped = record.resources.clone();
                stopped.running = false;
                if let Some(engine) = &mut stopped.private_engine {
                    engine.running = false;
                }
                if stop_case == "crossed" {
                    stopped.container_ownership.resource_id = Id::new("another-container").unwrap();
                }
                let operation_id = Id::new("stop-workspace-1").unwrap();
                journal
                    .append(
                        super::current_timestamp(),
                        JournalEvent::Intent {
                            operation_id: operation_id.clone(),
                            idempotency_key: operation_id.clone(),
                            intent_digest: Digest::of_text("stop-intent"),
                        },
                    )
                    .unwrap();
                journal
                    .append(
                        super::current_timestamp(),
                        JournalEvent::ProviderObserved {
                            operation_id: operation_id.clone(),
                            disposition: if stop_case == "uncertain" {
                                ProviderDisposition::Partial
                            } else {
                                ProviderDisposition::Succeeded
                            },
                            receipt_digest: Some(Digest::of_json(&json!(stopped)).unwrap()),
                        },
                    )
                    .unwrap();
                journal
                    .append(
                        super::current_timestamp(),
                        JournalEvent::Terminal {
                            operation_id,
                            disposition: if stop_case == "uncertain" {
                                TerminalDisposition::Partial
                            } else {
                                TerminalDisposition::Succeeded
                            },
                        },
                    )
                    .unwrap();
            }
            let later = Id::new("update-codex-runtime-after-stop").unwrap();
            journal
                .append(
                    super::current_timestamp(),
                    JournalEvent::Intent {
                        operation_id: later.clone(),
                        idempotency_key: later,
                        intent_digest: intent.clone(),
                    },
                )
                .unwrap();
            let count = journal.records().len();
            drop(journal);
            let mut journal = store
                .open_existing_journal(&state.project_id, &state.environment_id)
                .unwrap()
                .unwrap();
            super::settle_interrupted_codex_updates(&mut journal, &record.resources, &intent)
                .unwrap();
            assert_eq!(
                journal.records().len(),
                count + usize::from(stop_case == "exact")
            );
            let inspection = spacesuit_core::operations::RecoveryInspection::inspect(
                &journal,
                record.plan_fingerprint.clone(),
            )
            .unwrap();
            assert_eq!(
                inspection
                    .actions
                    .iter()
                    .any(|action| action.operation_id.as_str() == "update-codex-runtime-matching"),
                stop_case != "exact"
            );
            for unresolved in [
                "update-codex-runtime-other",
                "other-mutation",
                "update-codex-runtime-after-stop",
            ] {
                assert!(
                    inspection
                        .actions
                        .iter()
                        .any(|action| action.operation_id.as_str() == unresolved)
                );
            }
            super::settle_interrupted_codex_updates(&mut journal, &record.resources, &intent)
                .unwrap();
            assert_eq!(
                journal.records().len(),
                count + usize::from(stop_case == "exact")
            );
            drop(journal);
            fs::remove_dir_all(root).unwrap();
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
                root.join(super::DEVCONTAINER_COMPOSE_PATH),
                format!("services:\n  spacesuit:\n    image: {image}\n"),
            )
            .unwrap();
        };
        let activate = || {
            super::activate_persistent_for_project_instance_with_configuration(
                &root,
                configuration.clone(),
                &instance,
                false,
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
            matches!(&failure, super::CommandError::HostControl(error) if error.code == super::HostControlErrorCode::PartialState),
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
        let mut record = DockerOperationRecord::new(
            spacesuit_core::environment::EnvironmentInstanceId::default(),
            1,
            Digest::of_text("configuration"),
            Digest::of_text("plan"),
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
            resource_observations(&resources).unwrap(),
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

    // TC-ACC-RADIO-003: only unchanged launch inputs can reuse a live realization.
    #[test]
    fn running_launch_reuse_rejects_changed_inputs_and_incomplete_runtime() {
        let (root, _, _, mut record) = registered_native_environment_fixture();
        let runtime = spacesuit_provider_docker::CodexRuntimeIdentity {
            primary_container_id: record.resources.container_ownership.resource_id.clone(),
            installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
            release: "0.155.0".to_owned(),
            architecture: DockerHostArchitecture::Amd64,
            runtime_digest: Digest::of_text("runtime"),
        };
        record.set_codex_runtime(runtime).unwrap();
        let sources = Digest::of_text("current-projections");
        record.projection_sources_digest = Some(sources.clone());
        let reusable = |candidate: &DockerOperationRecord| {
            candidate.matches_running_launch_inputs(
                &record.configuration_digest,
                &record.target,
                &record.environment_instance_id,
                &record.resources.image,
                &sources,
                None,
            )
        };
        assert!(reusable(&record));
        let mutations: [fn(&mut DockerOperationRecord); 8] = [
            |candidate| candidate.configuration_digest = Digest::of_text("changed-config"),
            |candidate| {
                candidate.target =
                    DockerTarget::new(DockerProduct::DockerDesktop, "another-context").unwrap();
            },
            |candidate| {
                candidate.environment_instance_id =
                    spacesuit_core::environment::EnvironmentInstanceId::new("another").unwrap();
            },
            |candidate| {
                candidate.resources.image =
                    ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap();
            },
            |candidate| {
                candidate.projection_sources_digest = Some(Digest::of_text("changed-input"))
            },
            |candidate| candidate.resources.running = false,
            |candidate| candidate.app_server_process_generation = None,
            |candidate| candidate.codex_runtime = None,
        ];
        for mutate in mutations {
            let mut changed = record.clone();
            mutate(&mut changed);
            assert!(!reusable(&changed));
        }
        fs::remove_dir_all(root).unwrap();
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
            architecture: DockerHostArchitecture::Amd64,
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
            previous.plan_fingerprint.clone(),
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
                spacesuit_provider_docker::DockerRuntimeRealization::fingerprint_imported_resources(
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
    fn fresh_registration_survives_restart_and_converges_with_an_existing_retry() {
        use crate::commands::{fresh::FreshRegistration, radio::RadioEnvironmentCredential};
        use spacesuit_core::runtime_control::FreshClaim;
        use spacesuit_provider_docker::{
            CodexRuntimeIdentity, DockerDesktopSshEndpoint, DockerDesktopSshReady,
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
            cancellation_requested: false,
            attempt: 1,
            attempt_idempotency_key: Id::new("fresh-registration-key").unwrap(),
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
            architecture: DockerHostArchitecture::Amd64,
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
            ssh: DockerDesktopSshReady {
                endpoint: DockerDesktopSshEndpoint {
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

        // The Controller admitted attempt 2 after attempt 1 became Uncertain.
        // Advance only the native claim; the existing controller keeps the
        // exact registration, resources, process and configuration it launched.
        let mut next_claim = record.fresh_claim.clone().unwrap();
        next_claim.attempt += 1;
        next_claim.attempt_idempotency_key = Id::new("fresh-registration-retry").unwrap();
        let native_lock = store.lock_environment_set().unwrap();
        assert!(
            super::advance_fresh_registration_attempt(
                &store,
                &next_claim,
                &Digest::of_text("another target"),
            )
            .is_err()
        );
        let mut crossed_claim = next_claim.clone();
        crossed_claim.source_ref = Some(
            spacesuit_core::workspace::WorkspaceRef::new(
                spacesuit_core::workspace::WorkspaceRefKind::Branch,
                "different-source",
            )
            .unwrap(),
        );
        assert!(
            super::advance_fresh_registration_attempt(
                &store,
                &crossed_claim,
                record.target.fingerprint(),
            )
            .is_err()
        );
        crossed_claim = next_claim.clone();
        crossed_claim.attempt += 1;
        assert!(
            super::advance_fresh_registration_attempt(
                &store,
                &crossed_claim,
                record.target.fingerprint(),
            )
            .is_err()
        );
        super::advance_fresh_registration_attempt(&store, &next_claim, record.target.fingerprint())
            .unwrap();
        drop(native_lock);
        assert!(
            original
                .lock_fresh_registration_with(|_| {
                    Err(HostControlError::destructive_refused().into())
                })
                .is_err()
        );
        let original_lock = original
            .lock_fresh_registration_with(|claim| {
                assert_eq!(claim, &next_claim);
                // Reading the corresponding operation precedes the locked reread.
                drop(store.lock_environment_set().unwrap());
                Ok(())
            })
            .unwrap();
        assert_eq!(original.fresh_claim(), Some(&next_claim));
        assert_eq!(original.fresh_registration(), Some(&pending));
        assert_eq!(original.resources, record.resources);
        assert_eq!(
            original.operation_record.configuration_digest,
            record.configuration_digest
        );
        drop(original_lock);
        let recovery_lock = recovered
            .lock_fresh_registration_with(|claim| {
                assert_eq!(claim, &next_claim);
                Ok(())
            })
            .unwrap();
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
    fn compose_build_uses_one_stable_image_per_project() {
        assert_eq!(
            compose_project_image_reference("spacesuit"),
            "spacesuit-project:spacesuit"
        );
        assert_eq!(
            compose_project_image_reference("other-project"),
            "spacesuit-project:other-project"
        );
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

        let error = DockerOperationRecord::new(
            spacesuit_core::environment::EnvironmentInstanceId::default(),
            1,
            Digest::of_text("configuration"),
            Digest::of_text("plan"),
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
                host_architecture: DockerHostArchitecture::Amd64,
                context_id: Id::new("desktop-linux").unwrap(),
                engine_api: "1.52".to_owned(),
                endpoint_kind: DockerEndpointKind::WindowsNamedPipe,
                daemon_mode: DockerDaemonMode::Rootful,
                storage_driver: "overlayfs".to_owned(),
                snapshotter: Some("io.containerd.snapshotter.v1".to_owned()),
                nvidia_gpu_support: true,
            },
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
        unsupported_discovery.runtime.nvidia_gpu_support = false;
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

    #[test]
    #[ignore = "requires the public Git network fixture"]
    fn public_git_context_fetch_resolves_and_selects_exact_content() {
        let declaration = json!({
            "id": "public-readme",
            "kind": "git-files",
            "remoteUrl": "https://github.com/octocat/Hello-World.git",
            "exactRef": {"kind": "branch", "value": "master"},
            "target": {"base": "workspace", "path": ".spacesuit/context"},
            "includes": ["README"],
            "excludes": [],
            "precedence": 10,
            "localOverlays": [],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });
        let checkout = fetch_git_context(
            &declaration,
            declaration["remoteUrl"].as_str().unwrap(),
            None,
        )
        .unwrap();
        let commit = resolve_git_context_commit(&declaration, &checkout, None).unwrap();
        let context = prepare_git_context_checkout(
            &declaration,
            &checkout.repository,
            &checkout.root,
            &commit,
        )
        .unwrap();
        assert_eq!(context.projection_id().as_str(), "public-readme");
        let _ = context.resolution();
    }

    #[test]
    #[ignore = "requires a disposable native SSH Git fixture"]
    fn native_ssh_git_context_fetch_uses_selected_key_and_known_hosts() {
        let remote = std::env::var("SPACESUIT_WP008_SSH_CONTEXT_REMOTE")
            .expect("SPACESUIT_WP008_SSH_CONTEXT_REMOTE is required");
        let branch = std::env::var("SPACESUIT_WP008_SSH_CONTEXT_BRANCH")
            .unwrap_or_else(|_| "main".to_owned());
        let private_key = fs::read(
            std::env::var("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE")
                .expect("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE is required"),
        )
        .unwrap();
        let known_hosts = fs::read(
            std::env::var("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE")
                .expect("SPACESUIT_WP008_SSH_KNOWN_HOSTS_FILE is required"),
        )
        .unwrap();
        let mut wrong_known_hosts = known_hosts.clone();
        let changed = wrong_known_hosts
            .iter_mut()
            .rev()
            .find(|byte| byte.is_ascii_alphanumeric())
            .expect("the fixture known-host key is nonempty");
        *changed = if *changed == b'A' { b'B' } else { b'A' };
        let declaration = json!({
            "id": "ssh-context",
            "kind": "git-files",
            "remoteUrl": remote,
            "exactRef": {"kind": "branch", "value": branch},
            "target": {"base": "workspace", "path": ".spacesuit/context"},
            "includes": ["context.txt"],
            "excludes": [],
            "precedence": 10,
            "localOverlays": [],
            "authoritySource": "host-owner-configuration-only",
            "cacheMode": "immutable-by-commit-and-content-digest",
            "driftPolicy": "fail-closed",
            "refresh": "explicit"
        });
        let authentication = HostGitAuthentication::Ssh {
            host: ssh_remote_authority_text(&remote).unwrap().to_owned(),
            private_key: SecretBytes::new(private_key).unwrap(),
            known_hosts: SecretBytes::new(known_hosts).unwrap(),
        };

        let checkout = fetch_git_context(&declaration, &remote, Some(&authentication)).unwrap();
        let commit = resolve_git_context_commit(&declaration, &checkout, None).unwrap();
        let context = prepare_git_context_checkout(
            &declaration,
            &checkout.repository,
            &checkout.root,
            &commit,
        )
        .unwrap();
        assert_eq!(context.projection_id().as_str(), "ssh-context");
        let _ = context.resolution();

        let rejected = HostGitAuthentication::Ssh {
            host: ssh_remote_authority_text(&remote).unwrap().to_owned(),
            private_key: SecretBytes::new(
                fs::read(
                    std::env::var("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE")
                        .expect("SPACESUIT_WP008_SSH_PRIVATE_KEY_FILE is required"),
                )
                .unwrap(),
            )
            .unwrap(),
            known_hosts: SecretBytes::new(wrong_known_hosts).unwrap(),
        };
        assert!(fetch_git_context(&declaration, &remote, Some(&rejected)).is_err());
    }
    // TC-CON-HOST-CONTROL-002: existing records retain their owned runtime.
    #[test]
    fn retained_native_records_ignore_registration_hints() {
        let (root, store, mut state, original) = registered_native_environment_fixture();
        let hint = |profile_generation, environment_generation| {
            json!({
                "profileId": "profile-1",
                "profileGeneration": profile_generation,
                "environmentGeneration": environment_generation,
                "realizationDigest": Digest::of_text("historical-import")
            })
        };
        for hint in [
            json!({"state": "unregistered"}),
            json!({"state": "registered", "current": hint(29, 7)}),
            json!({"state": "import-pending", "previous": hint(29, 7), "pending": hint(27, 2)}),
        ] {
            let mut value = serde_json::to_value(&original).unwrap();
            value["runtimeController"] = hint;
            let mut record: DockerOperationRecord = serde_json::from_value(value).unwrap();
            record.validate().unwrap();
            assert_eq!(record, original);
            assert_eq!(
                serde_json::to_value(&record).unwrap()["runtimeController"],
                json!({"state": "unregistered"})
            );
            let capability = controller_capability("profile-1", 41, 1);
            reconcile_docker_operation_controller_state(
                &store,
                &mut state,
                &mut record,
                Some(&capability),
                None,
            )
            .unwrap();
            assert_eq!(record, original);
            for field in [
                "projectId",
                "environmentId",
                "runtimeId",
                "environmentGeneration",
                "appServerProcessGeneration",
            ] {
                let mut value = serde_json::to_value(&capability).unwrap();
                value[field] = if field.ends_with("Generation") {
                    serde_json::json!(2)
                } else {
                    serde_json::json!("crossed")
                };
                let crossed = serde_json::from_value(value).unwrap();
                let before = record.clone();
                assert!(
                    record
                        .validate_runtime_controller_capability(Some(&crossed))
                        .is_err()
                );
                assert_eq!(record, before);
            }
        }
        drop(store);
        std::fs::remove_dir_all(root).unwrap();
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
