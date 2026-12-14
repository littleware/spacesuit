use crate::inventory::{EnvironmentSummary, UnfinishedEnvironmentSummary};
use spacesuit_core::backend::{RuntimeDiscovery, normalize_ed25519_public_key};
#[cfg(test)]
use spacesuit_provider_docker::DockerProviderRequest as ProviderRequest;
#[cfg(test)]
use spacesuit_provider_docker::{AppServerRequest, DockerTarget};
#[cfg(test)]
use spacesuit_provider_docker::{
    DockerFoundationRequest, DockerFoundationResponse, DockerProviderResponse as ProviderResponse,
};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{
        ProviderFailure, ProviderOperation, ProviderStatus, RuntimeEffect, RuntimeEffectResponse,
        RuntimeProvider, RuntimeResources, RuntimeTarget,
    },
    configuration::{Digest, ResolvedPlan},
    environment::EnvironmentInstanceId,
    host_control::{
        AdmissionObservation, AdmissionSnapshot, HostControlError, Id, require_exact_ownership,
        require_same_ownership_lineage,
    },
    network_control::{GovernedOrigin, PrivateControlIngress},
    projections::{
        AuthenticationDelivery, AuthenticationSnapshot, SourceVersion,
        configured_authentication_delivery, validate_prepared_projections,
    },
    runtime_control::{
        DeleteClaim, DeleteClaimFence, DeleteHostResult, FreshClaim, FreshClaimFence,
        FreshHostRegistration, FreshReceipt, FreshTemplateCapability,
        RUNTIME_CONTROLLER_CONTRACT_VERSION, RegisteredEnvironmentProfile, RuntimeBackend,
        RuntimeBackendFailure, RuntimeConnectionFacts, RuntimeController,
        RuntimeControllerCapabilitySnapshot, RuntimeControllerControlFailure,
        RuntimeControllerErrorCode, RuntimeControllerOperation, RuntimeControllerOutcome,
        RuntimeControllerQuota, RuntimeControllerReceipt, RuntimeControllerRemoteReceipt,
        RuntimeControllerRemoteRequest, RuntimeControllerRequest, RuntimeEnvironmentObservation,
        RuntimeEnvironmentRecord, RuntimeProjectCapability, RuntimeProjectLaunchMode,
    },
};

use crate::{
    AppServerProcess, DockerResourceSet, PreparedProject, RuntimeSshEndpoint, RuntimeSshReady,
};

pub const DOCKER_RUNTIME_BACKEND_KIND: &str = "docker-v1";
pub const RUNTIME_REALIZATION_VERSION: &str = "1.0.0";

const BACKEND_STATE_VERSION: &str = "2.0.0";
const MAX_BACKEND_STATE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENVIRONMENTS: usize = 4_096;
const MAX_REALIZATIONS: usize = MAX_ENVIRONMENTS;
#[path = "runtime_collaboration.rs"]
mod collaboration;
// Reserved at both public entry points. The journal preserves this identity
// even if the Controller dies before the backend writes its pending record.
const SERVICE_RECOVERY_PREFIX: &str = "service-recovery-";
const COMPUTE_RECOVERY_PREFIX: &str = "compute-recovery-";
const PROTECTION_STOP_PREFIX: &str = "protection-stop-";

/// Exact, non-secret identity of an already provisioned environment.
/// Retains the accepted plan used for physical calls even when the project's
/// definition is refreshed. It authorizes no new provisioning on its own.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeRealization {
    pub contract_version: String,
    pub runtime_id: Id,
    pub project_id: Id,
    pub profile_id: Id,
    pub profile_generation: u64,
    pub target_fingerprint: Digest,
    pub plan_fingerprint: Digest,
    pub plan: ResolvedPlan,
    pub resource_set_fingerprint: Digest,
}

impl RuntimeRealization {
    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(
            &serde_json::to_value(self).map_err(|_| {
                HostControlError::invalid("runtime realization cannot be serialized")
            })?,
        )
        .map_err(|_| HostControlError::invalid("runtime realization is not canonical"))
    }

    pub fn validate_for(
        &self,
        profile: &RegisteredEnvironmentProfile,
        target: &impl RuntimeTarget,
    ) -> Result<(), HostControlError> {
        self.validate()?;
        profile.validate()?;
        let backend_kind = Id::new(target.backend_kind())?;
        if self.profile_id != profile.profile_id
            || self.runtime_id != profile.runtime_id
            || self.project_id != profile.project_id
            || self.profile_generation != profile.generation
            || profile.backend_kind != backend_kind
            || self.target_fingerprint != *target.fingerprint()
            || profile.realization_digest != self.digest()?
        {
            return Err(HostControlError::invalid(
                "runtime realization does not match its registered profile and target",
            ));
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if self.contract_version != RUNTIME_REALIZATION_VERSION
            || self.profile_generation == 0
            || self.plan.fingerprint() != &self.plan_fingerprint
        {
            return Err(HostControlError::invalid(
                "runtime realization is invalid or unsupported",
            ));
        }
        Ok(())
    }

    /// Fingerprint provisioned identity and policy, excluding mutable
    /// observations and the retired storage source's cleanup bookkeeping.
    pub fn fingerprint_imported_resources(
        resources: &impl RuntimeResources,
    ) -> Result<Digest, HostControlError> {
        resources.identity_fingerprint()
    }

    fn accepts_resources(&self, resources: &impl RuntimeResources) -> bool {
        resources.project_id() == &self.project_id
            && resources.target_fingerprint() == &self.target_fingerprint
            && self.plan.binds_environment(
                resources.project_id().as_str(),
                resources.environment_id().as_str(),
            )
            && Self::fingerprint_imported_resources(resources)
                .is_ok_and(|fingerprint| fingerprint == self.resource_set_fingerprint)
    }
}

/// Public, non-secret identities needed to restore one registered
/// environment's exact app-server and SSH readiness. The host private key
/// remains in retained CODEX_HOME and neither process IDs nor commands are
/// recorded here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnvironmentReadinessRegistration {
    pub app_server_instance_id: Id,
    pub app_server_process_generation: u64,
    pub app_server_runtime_digest: Digest,
    pub ssh_endpoint: RuntimeSshEndpoint,
    pub ssh_host_public_key: String,
    pub desktop_authorized_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radio_authorized_public_key: Option<String>,
}

impl EnvironmentReadinessRegistration {
    pub fn new(
        process: &AppServerProcess,
        ssh: &RuntimeSshReady,
        desktop_authorized_public_key: &[u8],
        radio_authorized_public_key: &[u8],
    ) -> Result<Self, HostControlError> {
        Self::for_clients(
            process,
            ssh,
            Some(desktop_authorized_public_key),
            Some(radio_authorized_public_key),
        )
    }

    pub fn for_clients(
        process: &AppServerProcess,
        ssh: &RuntimeSshReady,
        desktop_authorized_public_key: Option<&[u8]>,
        radio_authorized_public_key: Option<&[u8]>,
    ) -> Result<Self, HostControlError> {
        let desktop_authorized_public_key = desktop_authorized_public_key
            .map(|key| {
                normalize_ed25519_public_key(key).ok_or_else(|| {
                    HostControlError::invalid("desktop SSH public key is not an exact Ed25519 key")
                })
            })
            .transpose()?;
        let radio_authorized_public_key = radio_authorized_public_key
            .map(|key| {
                normalize_ed25519_public_key(key).ok_or_else(|| {
                    HostControlError::invalid("Radio SSH public key is not an exact Ed25519 key")
                })
            })
            .transpose()?;
        let registration = Self {
            app_server_instance_id: process.app_server_instance_id.clone(),
            app_server_process_generation: process.process_generation,
            app_server_runtime_digest: process.runtime_digest.clone(),
            ssh_endpoint: ssh.endpoint.clone(),
            ssh_host_public_key: ssh.host_public_key.clone(),
            desktop_authorized_public_key,
            radio_authorized_public_key,
        };
        if !process.running {
            return Err(HostControlError::invalid(
                "readiness registration requires an observed running app-server",
            ));
        }
        registration.validate()?;
        Ok(registration)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        let host_address_is_valid = self
            .ssh_endpoint
            .host_address
            .parse::<std::net::IpAddr>()
            .is_ok()
            || spacesuit_core::network_control::DnsName::new(
                self.ssh_endpoint.host_address.as_str(),
            )
            .is_ok();
        let exact_host_key = normalize_ed25519_public_key(self.ssh_host_public_key.as_bytes())
            .as_deref()
            == Some(self.ssh_host_public_key.as_str());
        let exact_desktop_key = self
            .desktop_authorized_public_key
            .as_ref()
            .is_none_or(|key| {
                normalize_ed25519_public_key(key.as_bytes()).as_deref() == Some(key.as_str())
            });
        let exact_radio_key = self.radio_authorized_public_key.as_ref().is_none_or(|key| {
            normalize_ed25519_public_key(key.as_bytes()).as_deref() == Some(key.as_str())
        });
        if self.app_server_process_generation == 0
            || self.ssh_endpoint.host_port == 0
            || !host_address_is_valid
            || !exact_host_key
            || !exact_desktop_key
            || !exact_radio_key
            || (self.desktop_authorized_public_key.is_none()
                && self.radio_authorized_public_key.is_none())
            || (self.desktop_authorized_public_key.is_some()
                && self.radio_authorized_public_key == self.desktop_authorized_public_key)
            || self.desktop_authorized_public_key.as_ref() == Some(&self.ssh_host_public_key)
            || self.radio_authorized_public_key.as_ref() == Some(&self.ssh_host_public_key)
        {
            return Err(HostControlError::invalid(
                "environment readiness registration is invalid",
            ));
        }
        Ok(())
    }

    fn validate_for_resources(
        &self,
        resources: &impl RuntimeResources,
    ) -> Result<(), HostControlError> {
        self.validate()?;
        let network_topology_is_valid = match &self.radio_authorized_public_key {
            Some(_) => resources.private_control_ingress().is_some_and(|route| {
                PrivateControlIngress::radio_hub_ssh().is_ok_and(|expected| route == &expected)
            }),
            None => resources.private_control_ingress().is_none(),
        };
        // Exact endpoint placement belongs to the physical target. Docker
        // continues to require its loopback publication and owned network.
        if !resources.accepts_ssh_endpoint(&self.ssh_endpoint) || !network_topology_is_valid {
            return Err(HostControlError::invalid(
                "runtime lifecycle readiness does not match the environment network topology",
            ));
        }
        Ok(())
    }

    fn app_server_request<R: RuntimeResources>(
        &self,
        resources: R,
        process_generation: u64,
    ) -> Result<spacesuit_core::backend::AppServerRequest<R>, HostControlError> {
        spacesuit_core::backend::AppServerRequest::new(
            resources,
            self.app_server_instance_id.clone(),
            process_generation,
            self.app_server_runtime_digest.clone(),
        )
    }

    pub(crate) fn matches_process(
        &self,
        resources: &impl RuntimeResources,
        process: &AppServerProcess,
        process_generation: u64,
    ) -> bool {
        process.running && self.matches_process_identity(resources, process, process_generation)
    }

    fn matches_process_identity(
        &self,
        resources: &impl RuntimeResources,
        process: &AppServerProcess,
        process_generation: u64,
    ) -> bool {
        process.app_server_instance_id == self.app_server_instance_id
            && process.process_generation == process_generation
            && process.primary_container_id == resources.primary_ownership().resource_id
            && process.runtime_digest == self.app_server_runtime_digest
    }

    fn restored(
        &self,
        resources: &impl RuntimeResources,
        process_generation: u64,
        ssh: &RuntimeSshReady,
    ) -> Result<Self, HostControlError> {
        if ssh.host_public_key != self.ssh_host_public_key {
            return Err(HostControlError::invalid(
                "restored runtime SSH host identity changed",
            ));
        }
        let mut restored = self.clone();
        restored.app_server_process_generation = process_generation;
        restored.ssh_endpoint = ssh.endpoint.clone();
        restored.validate_for_resources(resources)?;
        Ok(restored)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[serde(bound = "")]
struct RuntimeEnvironmentState<R: RuntimeResources = DockerResourceSet> {
    realization_digest: Digest,
    environment_generation: u64,
    readiness: EnvironmentReadinessRegistration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verified_runtime: Option<crate::CodexRuntimeIdentity>,
    resources: R,
    authentication_source_version: Option<SourceVersion>,
    last_launch_codex_update: Option<crate::codex_update::CodexUpdateResult>,
    #[serde(default)]
    codex_live: crate::codex_live_update::EnvironmentUpdate,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
/// Shared restart progress over the selected provider's exact resource set.
/// The Controller journal remains the logical idempotency record.
#[serde(bound = "")]
struct PendingRuntimeMutation<R: RuntimeResources = DockerResourceSet> {
    request: RuntimeControllerRequest,
    realization_digest: Digest,
    environment_generation: u64,
    target_app_server_process_generation: u64,
    prior: R,
    resources: Option<R>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recovery_only: bool,
    #[serde(default)]
    codex_update: Option<crate::codex_update::PreparedCodexUpdate>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, bound = "")]
struct PhysicalEffectProgress<R: RuntimeResources> {
    operation_id: Id,
    idempotency_key: Id,
    resources: R,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[serde(bound = "")]
struct RuntimeBackendState<R: RuntimeResources = DockerResourceSet> {
    contract_version: String,
    target: R::Target,
    realizations: BTreeMap<Digest, RuntimeRealization>,
    environments: BTreeMap<Id, RuntimeEnvironmentState<R>>,
    pending: Option<PendingRuntimeMutation<R>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    physical_effect: Option<PhysicalEffectProgress<R>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    collaboration: Option<collaboration::DeploymentState>,
    #[serde(default)]
    codex_preparation: crate::codex_preparation::PreparationState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    control_certificates: Option<spacesuit_provider_kubernetes::ControlCertificates>,
}

impl<R: RuntimeResources> RuntimeBackendState<R> {
    fn clear_physical_effect(&mut self, environment: &Id) {
        if self
            .physical_effect
            .as_ref()
            .is_some_and(|progress| progress.resources.environment_id() == environment)
        {
            self.physical_effect = None;
        }
    }
    fn new(target: R::Target) -> Self {
        Self {
            contract_version: BACKEND_STATE_VERSION.to_owned(),
            target,
            realizations: BTreeMap::new(),
            environments: BTreeMap::new(),
            pending: None,
            physical_effect: None,
            collaboration: None,
            codex_preparation: crate::codex_preparation::PreparationState::default(),
            control_certificates: None,
        }
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if let Some(progress) = &self.physical_effect {
            let resources = &progress.resources;
            if resources.target_fingerprint() != self.target.fingerprint()
                || resources.primary_ownership().owner_id != *resources.project_id()
                || spacesuit_core::environment::derive_environment_id(
                    resources.project_id().as_str(),
                    resources.environment_instance_id(),
                )
                .map_err(|_| HostControlError::provider_contract_mismatch())?
                    != resources.environment_id().as_str()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        if self
            .control_certificates
            .as_ref()
            .is_some_and(|certificates| {
                self.target.provider() != spacesuit_core::backend::ProviderKind::Kubernetes
                    || certificates.installation() != self.target.fingerprint()
            })
        {
            return Err(HostControlError::invalid(
                "private control identity belongs to another installation",
            ));
        }
        if let Some(collaboration) = &self.collaboration {
            collaboration.validate()?;
        }
        self.codex_preparation.validate()?;
        if self.contract_version != BACKEND_STATE_VERSION
            || self.realizations.len() > MAX_REALIZATIONS
            || self.environments.len() > MAX_ENVIRONMENTS
        {
            return Err(HostControlError::invalid(
                "runtime backend state is invalid or exceeds its bound",
            ));
        }
        for (digest, realization) in &self.realizations {
            if realization.digest()? != *digest
                || realization.target_fingerprint != *self.target.fingerprint()
            {
                return Err(HostControlError::invalid(
                    "runtime realization registry is inconsistent",
                ));
            }
        }
        for (environment_id, environment) in &self.environments {
            environment.codex_live.validate()?;
            validate_environment_state(self, environment_id, environment)?;
        }
        if let Some(pending) = &self.pending {
            pending
                .request
                .validate()
                .map_err(|_| HostControlError::invalid("pending runtime request is invalid"))?;
            let realization = self.realizations.get(&pending.realization_digest);
            let registered = self.environments.get(&pending.request.environment_id);
            let operation_shape = match pending.request.operation {
                RuntimeControllerOperation::StartEnvironment => {
                    registered.is_some_and(|environment| {
                        environment.environment_generation == pending.environment_generation
                            && pending.request.expected_environment_generation
                                == Some(environment.environment_generation)
                    })
                }
                RuntimeControllerOperation::RestartEnvironment => {
                    registered.is_some_and(|environment| {
                        environment.environment_generation.checked_add(1)
                            == Some(pending.environment_generation)
                            && pending.request.expected_environment_generation
                                == Some(environment.environment_generation)
                    })
                }
                RuntimeControllerOperation::ObserveEnvironment
                | RuntimeControllerOperation::StopEnvironment
                | RuntimeControllerOperation::RefreshAuthentication
                | RuntimeControllerOperation::UpdateCodex
                | RuntimeControllerOperation::SyncGenerated
                | RuntimeControllerOperation::RecreateEnvironment
                | RuntimeControllerOperation::DeleteEnvironment => false,
            };
            let resources_are_valid = |resources: &R| {
                realization.is_some_and(|realization| {
                    resources.environment_id().clone() == pending.request.environment_id
                        && resources.project_id().clone() == realization.project_id
                        && resources.target_fingerprint().clone() == *self.target.fingerprint()
                        && realization.accepts_resources(resources)
                })
            };
            if pending.request.environment_id.as_str().is_empty()
                || pending.environment_generation == 0
                || pending.target_app_server_process_generation == 0
                || registered.is_none_or(|environment| {
                    environment.realization_digest != pending.realization_digest
                        || if pending.request.operation
                            == RuntimeControllerOperation::StartEnvironment
                        {
                            pending.target_app_server_process_generation
                                < environment.readiness.app_server_process_generation
                        } else {
                            environment
                                .readiness
                                .app_server_process_generation
                                .checked_add(1)
                                != Some(pending.target_app_server_process_generation)
                        }
                })
                || realization.is_none_or(|realization| {
                    pending.request.runtime_id != realization.runtime_id
                        || pending.request.project_id.as_ref() != Some(&realization.project_id)
                        || pending.request.profile_generation
                            != Some(realization.profile_generation)
                })
                || !operation_shape
                || pending.recovery_only != is_service_recovery(&pending.request)
                || (pending.recovery_only
                    && pending.resources.as_ref().is_none_or(|resources| {
                        !resources.running() || resources.requires_native_lifecycle()
                    }))
                || pending.resources.as_ref().is_some_and(|resources| {
                    resources.creation_nonce().clone() != pending.prior.creation_nonce().clone()
                        || resources.primary_ownership().clone()
                            != pending.prior.primary_ownership().clone()
                        || !resources_are_valid(resources)
                })
                || !resources_are_valid(&pending.prior)
            {
                return Err(HostControlError::invalid(
                    "pending runtime mutation is inconsistent",
                ));
            }
        }
        Ok(())
    }
}

fn validate_environment_state<R: RuntimeResources>(
    state: &RuntimeBackendState<R>,
    environment_id: &Id,
    environment: &RuntimeEnvironmentState<R>,
) -> Result<(), HostControlError> {
    let resources = &environment.resources;
    let realization = state.realizations.get(&environment.realization_digest);
    environment.readiness.validate_for_resources(resources)?;
    if environment
        .verified_runtime
        .as_ref()
        .is_some_and(|runtime| {
            runtime.primary_container_id != resources.primary_ownership().resource_id
                || runtime.runtime_digest != environment.readiness.app_server_runtime_digest
        })
    {
        return Err(HostControlError::invalid(
            "verified runtime identity does not match its environment",
        ));
    }
    if environment.environment_generation == 0
        || environment_id != resources.environment_id()
        || resources.target_fingerprint().clone() != *state.target.fingerprint()
        || resources.project_id().clone() != resources.primary_ownership().clone().owner_id
        || resources.creation_nonce().clone()
            != resources.primary_ownership().clone().creation_nonce
        || realization.is_none_or(|realization| {
            realization.project_id != resources.project_id().clone()
                || realization.target_fingerprint != resources.target_fingerprint().clone()
                || !realization.accepts_resources(resources)
        })
    {
        Err(HostControlError::invalid(
            "runtime environment record is inconsistent",
        ))
    } else {
        Ok(())
    }
}

// Container-local storage follows the proven compute lineage after transfer;
// independently owned volumes must retain their exact ownership receipts.
fn retained_resource_lineage_matches<R: RuntimeResources>(current: &R, next: &R) -> bool {
    current.lineage_matches(next, None)
}

#[derive(Clone)]
struct RuntimeBackendStore {
    root: PathBuf,
    state_path: PathBuf,
}

impl RuntimeBackendStore {
    fn open<R: RuntimeResources>(
        root: impl Into<PathBuf>,
        target: R::Target,
    ) -> Result<(Self, RuntimeBackendState<R>), HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "runtime backend state root must be absolute",
            ));
        }
        ensure_private_directory(&root)?;
        let state_path = root.join(match target.provider() {
            spacesuit_core::backend::ProviderKind::Docker => "docker-runtime-state.json",
            spacesuit_core::backend::ProviderKind::Kubernetes => "kubernetes-runtime-state.json",
        });
        reject_irregular_file(&state_path)?;
        recover_state_replace(&state_path)?;
        let state = if state_path.exists() {
            read_backend_state(&state_path)?
        } else {
            RuntimeBackendState::new(target.clone())
        };
        state.validate()?;
        if state.target != target {
            return Err(HostControlError::invalid("runtime backend target changed"));
        }
        Ok((Self { root, state_path }, state))
    }

    fn save<R: RuntimeResources>(
        &self,
        state: &RuntimeBackendState<R>,
    ) -> Result<(), HostControlError> {
        self.save_with_directory_sync(state, sync_directory)
    }

    fn save_with_directory_sync<R: RuntimeResources>(
        &self,
        state: &RuntimeBackendState<R>,
        sync: impl FnOnce(&Path) -> Result<(), HostControlError>,
    ) -> Result<(), HostControlError> {
        state.validate()?;
        let bytes =
            zeroize::Zeroizing::new(serde_json::to_vec(state).map_err(|_| {
                HostControlError::invalid("runtime backend state cannot serialize")
            })?);
        if bytes.len() as u64 > MAX_BACKEND_STATE_BYTES {
            return Err(HostControlError::invalid(
                "runtime backend state exceeds its byte bound",
            ));
        }
        recover_state_replace(&self.state_path)?;
        let stage = self.state_path.with_extension("json.new");
        let backup = self.state_path.with_extension("json.previous");
        write_new_file(&stage, &bytes)?;
        if self.state_path.exists() {
            fs::rename(&self.state_path, &backup).map_err(|error| storage_failure(&error))?;
        }
        if let Err(error) = fs::rename(&stage, &self.state_path) {
            if backup.exists() && !self.state_path.exists() {
                let _ = fs::rename(&backup, &self.state_path);
            }
            return Err(storage_failure(&error));
        }
        sync(&self.root)?;
        if backup.exists() {
            fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[serde(bound = "")]
pub struct LaunchedEnvironment<R: RuntimeResources = DockerResourceSet> {
    /// Selected client settings from the applied project, never the caller's CWD.
    /// Native strong imports without retained prepared inputs may omit this view.
    pub native_client_configuration: Option<serde_json::Map<String, serde_json::Value>>,
    pub environment_generation: u64,
    pub resources: R,
    pub runtime: crate::CodexRuntimeIdentity,
    pub process: AppServerProcess,
    pub ssh: RuntimeSshReady,
    pub last_launch_codex_update: Option<crate::codex_update::CodexUpdateResult>,
}

fn native_client_configuration(
    configuration: &spacesuit_core::configuration::ConfigurationDocument,
) -> serde_json::Map<String, serde_json::Value> {
    let mut selected = serde_json::Map::new();
    if let Some(configuration) = configuration.codex_configuration() {
        for key in [
            "model",
            "model_reasoning_effort",
            "model_reasoning_summary",
            "model_verbosity",
            "service_tier",
            "personality",
            "web_search",
            "features",
            "tui",
            "approval_policy",
            "approvals_reviewer",
            "sandbox_mode",
            "sandbox_workspace_write",
            "default_permissions",
            "permissions",
        ] {
            if let Some(value) = configuration.get(key) {
                selected.insert(key.to_owned(), value.clone());
            }
        }
    }
    if let Some(statusline) = configuration.codex_statusline() {
        let items = if statusline.enabled {
            statusline.items
        } else {
            Some(Vec::new())
        };
        if let Some(items) = items {
            // The selected upstream tui object is validated with the configuration.
            if let Some(tui) = selected
                .entry("tui")
                .or_insert_with(|| serde_json::json!({}))
                .as_object_mut()
            {
                tui.insert("status_line".to_owned(), serde_json::json!(items));
            }
        }
    }
    selected
}

/// A transient observation of usable normal-mode storage, not client readiness.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, bound = "")]
pub struct WorkspaceReady<R: RuntimeResources = DockerResourceSet> {
    pub receipt: FreshReceipt,
    pub environment_generation: u64,
    pub resources: R,
}

fn wait_for_services() -> bool {
    true
}

#[allow(clippy::too_many_arguments)] // One existing launch sequence with its captured inputs and retained state.
fn launch_environment<P: RuntimeProvider + ?Sized>(
    owner: &P,
    project: &PreparedProject,
    operation: &RuntimeEffect<'_>,
    input: spacesuit_core::backend::RuntimeWorkspaceRequest<P::ResourceSet>,
    desktop_public_key: Option<&str>,
    prior: Option<&RuntimeEnvironmentState<P::ResourceSet>>,
    applied_inputs: Option<&PreparedProject>,
    cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
    cached: Option<(
        crate::codex_update::OfficialCodexRelease,
        impl FnOnce(&crate::codex_update::OfficialCodexRelease) -> Option<Vec<u8>>,
    )>,
    launch_progress: Option<spacesuit_core::backend::LaunchProgressObserver>,
    workspace_ready: &mut dyn FnMut(u64, &P::ResourceSet),
) -> Result<(LaunchedEnvironment<P::ResourceSet>, Option<String>), HostControlError> {
    use crate::project::prepare_runtime_workspace;
    use spacesuit_core::backend::{LaunchStage, RuntimePhaseTiming, at_step, effect_failure};
    let _launch_timing = RuntimePhaseTiming::new(&operation.operation_id, "runtime.launch");
    // Workspace credentials and source resolution belong to this launch,
    // never to the next project handled by the long-lived Controller.
    let mut provider = owner.fork();
    provider.set_launch_progress_observer(launch_progress.clone());
    let target = provider.target();
    if project.configuration.radio_enabled() {
        LaunchStage::CheckingHub.report(launch_progress.as_ref());
        let _timing = RuntimePhaseTiming::new(&operation.operation_id, "runtime.hub-readiness");
        let status = provider
            .hub_request(
                spacesuit_core::backend::RuntimeHubAccess::Admin,
                "status",
                serde_json::Value::Null,
            )
            .map_err(|error| at_step("check-hub-readiness", error))?;
        if status["ok"] != true
            || status["result"]["kind"] != "status"
            || status["result"]["status"]["enabled"] != true
            || status["result"]["status"]["panicLocked"] != false
        {
            return Err(HostControlError::backend_rejected(
                "Hub is disabled or panic-locked",
            ));
        }
    }
    let (mut resources, pending_inputs) = prepare_runtime_workspace(
        provider.as_mut(),
        operation,
        input,
        applied_inputs,
        launch_progress.as_ref(),
    )?;
    let mut timing = RuntimePhaseTiming::new(&operation.operation_id, "runtime.retained-identity");
    let environment_generation = match prior {
        None => 1,
        Some(prior)
            if require_exact_ownership(
                prior.resources.primary_ownership(),
                resources.primary_ownership(),
            )
            .is_ok() =>
        {
            prior.environment_generation
        }
        Some(prior) if prior.resources.lineage_matches(&resources, cleanup) => prior
            .environment_generation
            .checked_add(1)
            .ok_or_else(HostControlError::provider_contract_mismatch)?,
        Some(_) => {
            return Err(HostControlError::invalid(
                "launched compute changes its retained ownership",
            ));
        }
    };
    let environment_id = resources.environment_id();
    let key = if project.configuration.radio_enabled() {
        LaunchStage::CheckingHub.report(launch_progress.as_ref());
        timing.next("runtime.hub-identity");
        let credential_ref =
            format!("environment-{environment_id}-generation-{environment_generation}");
        let response = provider
            .hub_request(
                spacesuit_core::backend::RuntimeHubAccess::Admin,
                "ensure-environment-credential",
                serde_json::json!({
                    "credentialRef": credential_ref, "retained": false, "knownHost": null,
                }),
            )
            .map_err(|error| at_step("prepare-hub-session-identity", error))?;
        let result = &response["result"];
        if response["ok"] != true
            || result["kind"] != "environment-credential"
            || result["credential_ref"] != credential_ref
        {
            return Err(HostControlError::backend_rejected(
                "Hub session identity is unavailable",
            ));
        }
        let key = result["public_key"]
            .as_str()
            .and_then(|key| normalize_ed25519_public_key(key.as_bytes()))
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        Some(key)
    } else {
        None
    };

    LaunchStage::CheckingCodex.report(launch_progress.as_ref());
    timing.next("runtime.app-server-inspection");
    let instance = Id::new(format!("app-server-{}", resources.environment_id()))?;
    let (mut runtime, mut existing_process) = provider
        .inspect_app_server_runtime(&resources, &instance)
        .map_err(|failure| at_step("inspect-app-server", effect_failure(failure)))?;
    let mut last_launch_codex_update = operation
        .staged_runtime
        .filter(|package| package.release.package_digest == runtime.runtime_digest)
        .map(|package| crate::codex_update::CodexUpdateResult {
            disposition: crate::codex_update::CodexUpdateDisposition::Updated,
            previous_release: package.current.release.clone(),
            release: runtime.release.clone(),
            reason: None,
        });
    if let Some((release, load_archive)) = cached.filter(|_| !resources.defers_runtime_activation())
    {
        timing.next("runtime.update-selection");
        if crate::codex_update::is_newer(&release.release, &runtime.release) == Some(true)
            && release.architecture == runtime.architecture
            && provider
                .runtime_is_quiescent(&resources)
                .map_err(effect_failure)?
        {
            if let Some(archive) = load_archive(&release) {
                LaunchStage::UpdatingCodex.report(launch_progress.as_ref());
                let prepared = crate::codex_update::PreparedCodexUpdate::Package {
                    current: runtime.clone(),
                    release,
                    explicit: false,
                };
                let (updated, result) = crate::codex_update::apply_prepared(
                    provider.as_mut(),
                    &resources,
                    &operation.operation_id,
                    &project.plan,
                    prepared,
                    Some(archive),
                )?;
                runtime = updated;
                last_launch_codex_update = Some(result);
                // Reobserve across the package mutation boundary; ordinary
                // launches retain the combined inspection from the base.
                existing_process = provider
                    .discover_app_server(&resources, &instance, &runtime.runtime_digest)
                    .map_err(|failure| at_step("inspect-app-server", effect_failure(failure)))?;
            }
        } else {
            last_launch_codex_update = Some(crate::codex_update::CodexUpdateResult::retained(&runtime,
                    (crate::codex_update::is_newer(&release.release, &runtime.release) != Some(false))
                        .then(|| "the cached update is deferred: inspect active work, target architecture and release compatibility".to_owned())));
        }
    }
    let authentication_batched = pending_inputs.is_some() && existing_process.is_none();
    if let Some(mut inputs) = pending_inputs {
        LaunchStage::PreparingInputs.report(launch_progress.as_ref());
        timing.next("runtime.input-auth-publication");
        if authentication_batched {
            inputs.authentication_source_changed =
                project.authentication.as_ref().is_some_and(|snapshot| {
                    prior.and_then(|entry| entry.authentication_source_version.as_ref())
                        != Some(snapshot.source_version())
                });
            inputs.authentication = project.authentication.clone();
            provider
                .publish_launch_inputs(&resources, inputs)
                .map_err(|failure| {
                    at_step("materialize-project-inputs", effect_failure(failure))
                })?;
        } else {
            spacesuit_core::backend::materialize_projections(
                provider.as_mut(),
                &resources,
                &inputs.previous,
                inputs.files,
                inputs.context,
                inputs.requirements,
            )
            .map_err(|failure| at_step("materialize-project-inputs", effect_failure(failure)))?;
        }
    }
    LaunchStage::PreparingAuthentication.report(launch_progress.as_ref());
    timing.next("runtime.authentication-check");
    if let Some(mount) = crate::live_auth::view(&project.projections.mounts) {
        provider
            .publish_live_auth_view(&resources, mount)
            .map_err(|failure| at_step("publish-live-auth-file", effect_failure(failure)))?;
        crate::live_auth::install_link(
            provider.as_mut(),
            &resources,
            &project.plan,
            &operation.operation_id,
        )?;
    }
    let next_process_generation = existing_process
        .as_ref()
        .map(|process| process.process_generation)
        .into_iter()
        .chain(prior.map(|entry| entry.readiness.app_server_process_generation))
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if !authentication_batched
        && let Some(snapshot) = project.authentication.clone()
        && (prior.and_then(|entry| entry.authentication_source_version.as_ref())
            != Some(snapshot.source_version())
            || !provider.has_authentication(&resources).map_err(|failure| {
                at_step("inspect-authentication-source", effect_failure(failure))
            })?)
        && !provider
            .authentication_matches(&resources, &snapshot)
            .map_err(|failure| {
                at_step("inspect-container-authentication", effect_failure(failure))
            })?
    {
        timing.next("runtime.authentication-publication");
        // Stop the old process before publication so its cached credentials
        // cannot overwrite the new file. Unchanged sources preserve it.
        if let Some(process) = existing_process.take() {
            if project.configuration.radio_enabled() {
                fence_hub_environment(
                    provider.as_mut(),
                    resources.project_id(),
                    resources.environment_id(),
                    environment_generation,
                    &operation.idempotency_key,
                )?;
            }
            let stop = spacesuit_core::backend::AppServerRequest::new(
                resources.clone(),
                instance.clone(),
                process.process_generation,
                runtime.runtime_digest.clone(),
            )?;
            let effect =
                RuntimeEffect::new(&operation.operation_id, "stop-app-server", operation.plan)?;
            let response = provider
                .stop_app_server(&effect, stop)
                .map_err(effect_failure)?;
            let stopped = accept_effect_result(
                &effect,
                &target,
                &resources,
                ProviderOperation::Reconcile,
                response,
            )
            .map_err(crate::codex_update::backend_failure)?;
            if stopped.running
                || stopped.app_server_instance_id != process.app_server_instance_id
                || stopped.process_generation != process.process_generation
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
        }
        provider
            .publish_authentication(&resources, snapshot)
            .map_err(|failure| at_step("publish-authentication", effect_failure(failure)))?;
    }
    let process = match existing_process {
        Some(process) => process,
        None => {
            LaunchStage::StartingCodex.report(launch_progress.as_ref());
            timing.next("runtime.app-server-start");
            let request = spacesuit_core::backend::AppServerRequest::new(
                resources.clone(),
                instance,
                next_process_generation,
                runtime.runtime_digest.clone(),
            )?;
            let effect =
                RuntimeEffect::new(&operation.operation_id, "start-app-server", operation.plan)?;
            let response = provider
                .start_app_server(&effect, request)
                .map_err(effect_failure)?;
            let observed = resources.with_observation(&response.extension);
            let process = accept_effect_result(
                &effect,
                &target,
                &resources,
                ProviderOperation::Reconcile,
                response,
            )
            .map_err(crate::codex_update::backend_failure)?;
            resources = observed
                .map_err(|_| uncertain_failure())
                .and_then(|observed| retain_start_observation(&resources, observed))
                .map_err(crate::codex_update::backend_failure)?;
            process
        }
    };
    // Protected shell execution requires a started boot. Keep that prerequisite
    // before publication; project/SSH services can finish under the same owner.
    // The admitted project selects policy, and Strong always waits for readiness.
    if !project.configuration.network_control_enabled() {
        workspace_ready(environment_generation, &resources);
    }
    LaunchStage::RegisteringRemoteProject.report(launch_progress.as_ref());
    timing.next("runtime.remote-project-session");
    let label = if resources.environment_instance_id().is_default() {
        resources.project_id().to_string()
    } else {
        format!(
            "{} ({})",
            resources.project_id(),
            resources.environment_instance_id()
        )
    };
    crate::register_remote_project(provider.as_mut(), &resources, &process, &label)
        .map_err(|error| at_step("register-remote-project", error))?;
    LaunchStage::StartingSsh.report(launch_progress.as_ref());
    timing.next("runtime.ssh-readiness");
    let ssh = provider
        .start_environment_ssh(
            &resources,
            &process,
            desktop_public_key.map(str::as_bytes),
            key.as_deref()
                .map(|key| (key.as_bytes(), environment_generation)),
        )
        .map_err(|failure| at_step("start-ssh", effect_failure(failure)))?;
    Ok((
        LaunchedEnvironment {
            native_client_configuration: Some(native_client_configuration(&project.configuration)),
            environment_generation,
            resources,
            runtime,
            process,
            ssh,
            last_launch_codex_update,
        },
        key,
    ))
}

struct RuntimeEnvironmentImport<R: RuntimeResources = DockerResourceSet> {
    realization: RuntimeRealization,
    environment_generation: u64,
    readiness: EnvironmentReadinessRegistration,
    resources: R,
    authentication_source_version: Option<SourceVersion>,
    last_launch_codex_update: Option<crate::codex_update::CodexUpdateResult>,
}

/// The shared lifecycle implementation over one selected physical adapter.
struct SharedRuntimeBackend<R: RuntimeResources = DockerResourceSet> {
    store: RuntimeBackendStore,
    state: RuntimeBackendState<R>,
    provider: Box<dyn RuntimeProvider<ResourceSet = R>>,
}

impl<R: RuntimeResources> SharedRuntimeBackend<R> {
    fn with_physical_progress<T, E>(
        &mut self,
        retained_stop: Option<PhysicalEffectProgress<R>>,
        run: impl FnOnce(&mut dyn RuntimeProvider<ResourceSet = R>) -> Result<T, E>,
    ) -> Result<Result<T, E>, HostControlError> {
        let checkpoint = std::sync::Arc::new(std::sync::Mutex::new(self.state.clone()));
        let recorded = checkpoint.clone();
        let store = self.store.clone();
        self.provider
            .set_progress_recorder(Some(std::sync::Arc::new(move |effect, resources| {
                let mut current = recorded
                    .lock()
                    .map_err(|_| HostControlError::partial_state())?;
                let mut next = current.clone();
                if let Some(stop) = &retained_stop {
                    let environment = next
                        .environments
                        .get_mut(stop.resources.environment_id())
                        .ok_or_else(HostControlError::provider_contract_mismatch)?;
                    if effect.operation_id != stop.operation_id
                        || effect.idempotency_key != stop.idempotency_key
                        || !retained_resource_lineage_matches(&stop.resources, resources)
                        || !retained_resource_lineage_matches(
                            &environment.resources,
                            &stop.resources,
                        )
                        || resources.primary_ownership() != stop.resources.primary_ownership()
                        || environment.resources.primary_ownership()
                            != stop.resources.primary_ownership()
                    {
                        return Err(HostControlError::provider_contract_mismatch());
                    }
                    let realization = next
                        .realizations
                        .get(&environment.realization_digest)
                        .ok_or_else(HostControlError::provider_contract_mismatch)?;
                    if effect.plan.fingerprint() != &realization.plan_fingerprint {
                        return Err(HostControlError::provider_contract_mismatch());
                    }
                    environment.resources = resources.clone();
                }
                next.physical_effect = Some(PhysicalEffectProgress {
                    operation_id: effect.operation_id.clone(),
                    idempotency_key: effect.idempotency_key.clone(),
                    resources: resources.clone(),
                });
                store.save(&next)?;
                *current = next;
                Ok(())
            })));
        let result = run(self.provider.as_mut());
        self.provider.set_progress_recorder(None);
        self.state = checkpoint
            .lock()
            .map_err(|_| HostControlError::partial_state())?
            .clone();
        Ok(result)
    }
    fn environment_plan(&self, resources: &R) -> Result<ResolvedPlan, HostControlError> {
        let environment = self
            .state
            .environments
            .get(resources.environment_id())
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let realization = self
            .state
            .realizations
            .get(&environment.realization_digest)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        if !realization.accepts_resources(resources) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(realization.plan.clone())
    }

    fn prepare_codex_update(
        &mut self,
        resources: &R,
    ) -> Result<crate::codex_update::PreparedCodexUpdate, HostControlError> {
        let plan = self.environment_plan(resources)?;
        let identity = Digest::of_json(&serde_json::json!(resources))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let effect = RuntimeEffect {
            operation_id: Id::new(format!("codex-inspect-{}", &identity.as_str()[7..31]))?,
            idempotency_key: Id::new(format!("codex-inspect-key-{}", &identity.as_str()[7..31]))?,
            plan: &plan,
            staged_runtime: None,
            process_generation: 1,
            preserve_compute_intent: false,
        };
        let response = self
            .provider
            .inspect_runtime(&effect, resources.clone())
            .map_err(spacesuit_core::backend::effect_failure)?;
        let current = accept_effect_result(
            &effect,
            &self.state.target,
            resources,
            ProviderOperation::Inspect,
            response,
        )
        .map_err(crate::codex_update::backend_failure)?;
        Ok(crate::codex_update::PreparedCodexUpdate::Retained {
            result: crate::codex_update::CodexUpdateResult::retained(&current, Some(
                "preparation requested; activation will follow the configured idle or start policy".to_owned())),
            current,
        })
    }

    fn apply_codex_update(
        &mut self,
        resources: &R,
        request: &RuntimeControllerRequest,
        prepared: crate::codex_update::PreparedCodexUpdate,
        archive: Option<Vec<u8>>,
    ) -> Result<
        (
            crate::CodexRuntimeIdentity,
            crate::codex_update::CodexUpdateResult,
        ),
        HostControlError,
    > {
        let plan = self.environment_plan(resources)?;
        crate::codex_update::apply_prepared(
            self.provider.as_mut(),
            resources,
            &request.idempotency_key,
            &plan,
            prepared,
            archive,
        )
    }

    fn prepared_project(
        &self,
        runtime: &Id,
        project_id: &Id,
    ) -> Result<PreparedProject, HostControlError> {
        let root = self.store.root.join("projects");
        ensure_private_directory(&root)?;
        let project: PreparedProject =
            crate::project::read(&root.join(format!("{project_id}.json")))?;
        project.validate(runtime, &self.state.target)?;
        if project.configuration.project_id() != project_id.as_str() {
            return Err(HostControlError::invalid("saved project identity differs"));
        }
        Ok(project)
    }

    fn open_with_provider(
        root: impl Into<PathBuf>,
        target: R::Target,
        provider: Box<dyn RuntimeProvider<ResourceSet = R>>,
    ) -> Result<Self, HostControlError> {
        let (store, state) = RuntimeBackendStore::open::<R>(root, target)?;
        Ok(Self {
            store,
            state,
            provider,
        })
    }

    fn validate_import(
        &self,
        profile: &RegisteredEnvironmentProfile,
        realization: &RuntimeRealization,
        environment_generation: u64,
        readiness: &EnvironmentReadinessRegistration,
        resources: &R,
    ) -> Result<(), HostControlError> {
        realization.validate_for(profile, &self.state.target)?;
        readiness.validate_for_resources(resources)?;
        if environment_generation == 0
            || resources.project_id().clone() != profile.project_id
            || resources.target_fingerprint().clone() != *self.state.target.fingerprint()
            || !realization.accepts_resources(resources)
        {
            return Err(HostControlError::invalid(
                "imported environment is invalid or outside its profile",
            ));
        }
        Ok(())
    }

    pub fn import_environment(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        realization: RuntimeRealization,
        environment_generation: u64,
        readiness: EnvironmentReadinessRegistration,
        resources: R,
        authentication_source_version: Option<SourceVersion>,
    ) -> Result<RuntimeEnvironmentRecord, HostControlError> {
        self.import_with_cleanup(
            profile,
            RuntimeEnvironmentImport {
                realization,
                environment_generation,
                readiness,
                resources,
                authentication_source_version,
                last_launch_codex_update: None,
            },
            None,
        )
        .map(|(environment, _)| environment)
    }

    fn import_with_cleanup(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        import: RuntimeEnvironmentImport<R>,
        cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
    ) -> Result<(RuntimeEnvironmentRecord, Option<AppServerProcess>), HostControlError> {
        let RuntimeEnvironmentImport {
            realization,
            environment_generation,
            readiness,
            resources,
            authentication_source_version,
            last_launch_codex_update,
        } = import;
        self.validate_import(
            profile,
            &realization,
            environment_generation,
            &readiness,
            &resources,
        )?;
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "Docker import cannot race pending mutation",
            ));
        }
        let request = observation_request(profile, resources.environment_id())
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let observed = self
            .inspect_with_plan(&request, &realization.plan, resources)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        if observed.project_id().clone() != profile.project_id
            || observed.target_fingerprint().clone() != *self.state.target.fingerprint()
            || !realization.accepts_resources(&observed)
        {
            return Err(HostControlError::invalid(
                "environment observation does not match its registration",
            ));
        }
        readiness.validate_for_resources(&observed)?;
        let process = if observed.running() {
            Some(
                self.inspect_registered_app_server(
                    &request,
                    &realization.plan,
                    &observed,
                    &readiness,
                    readiness.app_server_process_generation,
                )
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
                .ok_or_else(|| {
                    HostControlError::invalid(
                        "running runtime registration lacks its exact app-server readiness",
                    )
                })?,
            )
        } else {
            None
        };
        self.commit_environment_import(
            profile,
            RuntimeEnvironmentImport {
                realization,
                environment_generation,
                readiness,
                resources: observed,
                authentication_source_version,
                last_launch_codex_update,
            },
            process,
            None,
            cleanup,
        )
    }

    // Only the completed launch in this Controller operation supplies this
    // proof. External imports and recovery continue through fresh inspection.
    fn import_completed_launch(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        import: RuntimeEnvironmentImport<R>,
        launched: &LaunchedEnvironment<R>,
        cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
    ) -> Result<(RuntimeEnvironmentRecord, Option<AppServerProcess>), HostControlError> {
        if import.resources != launched.resources
            || import.environment_generation != launched.environment_generation
            || !import.resources.running()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        self.commit_environment_import(
            profile,
            import,
            Some(launched.process.clone()),
            Some(launched.runtime.clone()),
            cleanup,
        )
    }

    fn commit_environment_import(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        import: RuntimeEnvironmentImport<R>,
        process: Option<AppServerProcess>,
        verified_runtime: Option<crate::CodexRuntimeIdentity>,
        cleanup: Option<&spacesuit_core::operations::DestructivePreview>,
    ) -> Result<(RuntimeEnvironmentRecord, Option<AppServerProcess>), HostControlError> {
        let RuntimeEnvironmentImport {
            realization,
            environment_generation,
            readiness,
            resources: observed,
            authentication_source_version,
            last_launch_codex_update,
        } = import;
        self.validate_import(
            profile,
            &realization,
            environment_generation,
            &readiness,
            &observed,
        )?;
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "environment import cannot race pending mutation",
            ));
        }
        if observed.running() != process.is_some()
            || process.as_ref().is_some_and(|process| {
                !readiness.matches_process(
                    &observed,
                    process,
                    readiness.app_server_process_generation,
                )
            })
            || verified_runtime.as_ref().is_some_and(|runtime| {
                runtime.primary_container_id != observed.primary_ownership().resource_id
                    || runtime.runtime_digest != readiness.app_server_runtime_digest
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let digest = realization.digest()?;
        let app_server_process_generation = readiness.app_server_process_generation;
        if !self.state.realizations.contains_key(&digest)
            && self.state.realizations.len() >= MAX_REALIZATIONS
        {
            return Err(HostControlError::invalid(
                "runtime realization registry is full",
            ));
        }
        if let Some(current) = self.state.environments.get(observed.environment_id()) {
            let exact_environment = current.environment_generation == environment_generation
                && current.readiness == readiness
                && require_exact_ownership(
                    current.resources.primary_ownership(),
                    observed.primary_ownership(),
                )
                .is_ok();
            let same_compute_profile_successor = self
                .state
                .realizations
                .get(&current.realization_digest)
                .is_some_and(|prior_realization| {
                    current.environment_generation <= environment_generation
                        && prior_realization
                            .profile_generation
                            .checked_add(1)
                            .is_some_and(|next| next == realization.profile_generation)
                        && (prior_realization.accepts_resources(&observed) || {
                            // Explicit Radio configuration changes only its fixed
                            // control route and authorized key on retained compute.
                            // Both readiness records bind that route to the key;
                            // every other resource and readiness fact stays exact.
                            let prior_route = observed.with_private_control_ingress(
                                current.resources.private_control_ingress().cloned(),
                            );
                            let mut prior_readiness = readiness.clone();
                            prior_readiness.radio_authorized_public_key =
                                current.readiness.radio_authorized_public_key.clone();
                            current.environment_generation == environment_generation
                                && current.resources.private_control_ingress()
                                    != observed.private_control_ingress()
                                && current.readiness == prior_readiness
                                && prior_realization.accepts_resources(&prior_route)
                        })
                        && current.readiness.app_server_instance_id
                            == readiness.app_server_instance_id
                });
            let successor_environment = self
                .state
                .realizations
                .get(&current.realization_digest)
                .is_some_and(|prior_realization| {
                    current
                        .environment_generation
                        .checked_add(1)
                        .is_some_and(|next| next == environment_generation)
                        && current
                            .readiness
                            .app_server_process_generation
                            .checked_add(1)
                            .is_some_and(|next| next == readiness.app_server_process_generation)
                        && prior_realization
                            .profile_generation
                            .checked_add(1)
                            .is_some_and(|next| next == realization.profile_generation)
                        && current.readiness.app_server_instance_id
                            == readiness.app_server_instance_id
                        && (cleanup.is_some_and(|preview| {
                            preview.selected_scopes.contains(
                                &spacesuit_core::operations::DurabilityScope::CodexSession,
                            )
                        }) || current.readiness.ssh_host_public_key
                            == readiness.ssh_host_public_key)
                        && current.readiness.desktop_authorized_public_key
                            == readiness.desktop_authorized_public_key
                        && current.resources.lineage_matches(&observed, cleanup)
                });
            if !exact_environment && !same_compute_profile_successor && !successor_environment {
                return Err(HostControlError::invalid(
                    "imported environment changes retained ownership",
                ));
            }
        } else if self.state.environments.len() >= MAX_ENVIRONMENTS {
            return Err(HostControlError::invalid(
                "runtime environment registry is full",
            ));
        }
        let mut codex_live = self
            .state
            .environments
            .get(observed.environment_id())
            .filter(|entry| {
                entry.resources.primary_ownership().clone() == observed.primary_ownership().clone()
            })
            .map(|entry| entry.codex_live.clone())
            .unwrap_or_default();
        if let Some(result) = &last_launch_codex_update
            && result.disposition == crate::codex_update::CodexUpdateDisposition::Updated
            && result.previous_release != result.release
            && codex_live.notice.is_none()
        {
            codex_live.notice = Some(crate::codex_live_update::UpdateNotice {
                previous_release: result.previous_release.clone(),
                release: result.release.clone(),
                threads: Vec::new(),
            });
        }
        let environment = RuntimeEnvironmentState {
            realization_digest: digest.clone(),
            environment_generation,
            readiness,
            verified_runtime,
            resources: observed,
            authentication_source_version,
            last_launch_codex_update,
            codex_live,
        };
        let previous_realization = self
            .state
            .environments
            .get(environment.resources.environment_id())
            .map(|current| current.realization_digest.clone());
        let mut next = self.state.clone();
        next.realizations.insert(digest, realization);
        next.environments.insert(
            environment.resources.environment_id().clone(),
            environment.clone(),
        );
        next.clear_physical_effect(environment.resources.environment_id());
        if let Some(previous) = previous_realization
            && !next
                .environments
                .values()
                .any(|current| current.realization_digest == previous)
        {
            next.realizations.remove(&previous);
        }
        self.store.save(&next)?;
        self.state = next;
        self.complete_storage_transfer(environment.resources.environment_id())?;
        let stored = self
            .state
            .environments
            .get(environment.resources.environment_id())
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        require_exact_ownership(
            environment.resources.primary_ownership(),
            stored.resources.primary_ownership(),
        )?;
        stored.readiness.validate_for_resources(&stored.resources)?;
        // Transfer cleanup can update retained resource facts. Reuse readiness
        // only while the final stored compute still binds the verified process.
        let process = process.filter(|process| {
            stored.resources.running()
                && stored.resources.compute_instance_id()
                    == environment.resources.compute_instance_id()
                && stored.readiness.matches_process(
                    &stored.resources,
                    process,
                    app_server_process_generation,
                )
        });
        let restart_supported = !stored.resources.requires_native_lifecycle();
        Ok((
            RuntimeEnvironmentRecord {
                runtime_id: profile.runtime_id.clone(),
                project_id: profile.project_id.clone(),
                environment_id: stored.resources.environment_id().clone(),
                profile_id: profile.profile_id.clone(),
                profile_generation: profile.generation,
                environment_generation,
                app_server_process_generation,
                running: stored.resources.running(),
                restart_supported,
                retained_workspace: true,
                retained_codex_home: true,
                ownership: stored.resources.primary_ownership().clone(),
            },
            process,
        ))
    }

    /// The successor was persisted by import before its retired source may be removed.
    /// The existing provider operation also finishes an interrupted cleanup safely.
    fn complete_storage_transfer(&mut self, environment_id: &Id) -> Result<(), HostControlError> {
        let Some(environment) = self.state.environments.get(environment_id) else {
            return Ok(());
        };
        if !environment.resources.has_pending_storage_transfer() {
            return Ok(());
        }
        let resources = self
            .provider
            .complete_storage_transfer(&environment.resources)
            .map_err(spacesuit_core::backend::effect_failure)?;
        let mut next = self.state.clone();
        next.environments
            .get_mut(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .resources = resources;
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    fn environment_unregistration_fence(
        &self,
        environment_id: &Id,
    ) -> Result<Option<ControllerEnvironmentFence>, HostControlError> {
        let Some(environment) = self.state.environments.get(environment_id) else {
            return Ok(None);
        };
        let realization = self
            .state
            .realizations
            .get(&environment.realization_digest)
            .ok_or_else(|| HostControlError::invalid("environment realization is missing"))?;
        Ok(Some(ControllerEnvironmentFence {
            profile_id: realization.profile_id.clone(),
            profile_generation: realization.profile_generation,
            environment_generation: environment.environment_generation,
        }))
    }

    fn validate_environment_unregistration(
        &self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<(), HostControlError> {
        if profile_generation == 0 || environment_generation == 0 {
            return Err(HostControlError::invalid(
                "environment unregistration generations are invalid",
            ));
        }
        if self.state.pending.is_some() {
            return Err(HostControlError::invalid(
                "a environment cannot be unregistered while a mutation is pending",
            ));
        }
        let Some(environment) = self.state.environments.get(environment_id) else {
            if self
                .state
                .realizations
                .values()
                .any(|realization| realization.profile_id == *profile_id)
            {
                return Err(HostControlError::invalid(
                    "environment unregistration profile is still registered",
                ));
            }
            return Ok(());
        };
        let realization = self
            .state
            .realizations
            .get(&environment.realization_digest)
            .ok_or_else(|| HostControlError::invalid("environment realization is missing"))?;
        if realization.runtime_id != *runtime_id
            || realization.project_id != *project_id
            || realization.profile_id != *profile_id
            || realization.profile_generation != profile_generation
            || environment.environment_generation != environment_generation
            || environment.resources.environment_id().clone() != *environment_id
            || environment.resources.project_id().clone() != *project_id
        {
            return Err(HostControlError::invalid(
                "environment unregistration does not match its registration",
            ));
        }
        Ok(())
    }

    fn unregister_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<bool, HostControlError> {
        self.validate_environment_unregistration(
            runtime_id,
            project_id,
            environment_id,
            profile_id,
            profile_generation,
            environment_generation,
        )?;
        let Some(environment) = self.state.environments.get(environment_id) else {
            return Ok(false);
        };
        let realization_digest = environment.realization_digest.clone();
        let mut next = self.state.clone();
        next.environments.remove(environment_id);
        next.codex_preparation.launches.remove(environment_id);
        if !next
            .environments
            .values()
            .any(|current| current.realization_digest == realization_digest)
        {
            next.realizations.remove(&realization_digest);
        }
        self.store.save(&next)?;
        self.state = next;
        Ok(true)
    }

    fn remove_environment_inputs(&self, name: &str) -> Result<(), HostControlError> {
        let inputs = self.store.root.join("environment-inputs");
        let input = inputs.join(format!("{name}.json"));
        reject_irregular_file(&input)?;
        match fs::remove_file(&input) {
            Ok(()) => sync_directory(&inputs),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(storage_failure(&error)),
        }
    }

    fn realization(
        &self,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<RuntimeRealization, RuntimeBackendFailure> {
        let realization = self
            .state
            .realizations
            .get(&profile.realization_digest)
            .cloned()
            .ok_or_else(definitive_failure)?;
        realization
            .validate_for(profile, &self.state.target)
            .map_err(|_| definitive_failure())?;
        Ok(realization)
    }

    fn save_pending(
        &mut self,
        pending: PendingRuntimeMutation<R>,
    ) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        if let Some(environment) = next.environments.get_mut(&pending.request.environment_id) {
            environment.verified_runtime = None;
        }
        next.pending = Some(pending);
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(())
    }

    fn clear_pending(&mut self) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        next.pending = None;
        next.codex_preparation.working = None;
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(())
    }

    fn finish_pending(
        &mut self,
        resources: R,
        readiness: EnvironmentReadinessRegistration,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
        let environment_generation = match pending.request.operation {
            RuntimeControllerOperation::StartEnvironment
            | RuntimeControllerOperation::RestartEnvironment => pending.environment_generation,
            RuntimeControllerOperation::ObserveEnvironment
            | RuntimeControllerOperation::StopEnvironment
            | RuntimeControllerOperation::RefreshAuthentication
            | RuntimeControllerOperation::UpdateCodex
            | RuntimeControllerOperation::SyncGenerated
            | RuntimeControllerOperation::RecreateEnvironment
            | RuntimeControllerOperation::DeleteEnvironment => return Err(definitive_failure()),
        };
        if readiness.app_server_process_generation != pending.target_app_server_process_generation {
            return Err(definitive_failure());
        }
        let app_server_process_generation = readiness.app_server_process_generation;
        let environment = RuntimeEnvironmentState {
            realization_digest: pending.realization_digest,
            environment_generation,
            readiness,
            verified_runtime: None,
            resources,
            authentication_source_version: self
                .state
                .environments
                .get(&pending.request.environment_id)
                .and_then(|entry| entry.authentication_source_version.clone()),
            last_launch_codex_update: self
                .state
                .environments
                .get(&pending.request.environment_id)
                .and_then(|entry| entry.last_launch_codex_update.clone()),
            codex_live: self
                .state
                .environments
                .get(&pending.request.environment_id)
                .map(|entry| entry.codex_live.clone())
                .unwrap_or_default(),
        };
        let mut next = self.state.clone();
        next.clear_physical_effect(&pending.request.environment_id);
        next.environments
            .insert(pending.request.environment_id, environment.clone());
        next.pending = None;
        next.codex_preparation.working = None;
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(observation(&environment, app_server_process_generation))
    }

    fn inspect(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: R,
    ) -> Result<R, RuntimeBackendFailure> {
        let plan = self
            .environment_plan(&resources)
            .map_err(|_| definitive_failure())?;
        self.inspect_with_plan(request, &plan, resources)
    }

    fn inspect_with_plan(
        &mut self,
        request: &RuntimeControllerRequest,
        plan: &ResolvedPlan,
        resources: R,
    ) -> Result<R, RuntimeBackendFailure> {
        let effect = RuntimeEffect::new(&request.idempotency_key, "inspect", plan)
            .map_err(|_| definitive_failure())?;
        let response = self
            .provider
            .inspect(&effect, resources.clone())
            .map_err(runtime_effect_failure)?;
        accept_resource_effect(
            &effect,
            &self.state.target,
            &resources,
            ProviderOperation::Inspect,
            response,
        )
    }

    fn stop(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: R,
    ) -> Result<R, RuntimeBackendFailure> {
        let plan = self
            .environment_plan(&resources)
            .map_err(|_| definitive_failure())?;
        let effect = RuntimeEffect::new(&request.idempotency_key, "stop", &plan)
            .map_err(|_| definitive_failure())?;
        let response = self
            .with_physical_progress(
                Some(PhysicalEffectProgress {
                    operation_id: effect.operation_id.clone(),
                    idempotency_key: effect.idempotency_key.clone(),
                    resources: resources.clone(),
                }),
                |provider| provider.stop_compute(&effect, resources.clone()),
            )
            .map_err(|_| uncertain_failure())?
            .map_err(runtime_effect_failure)?;
        let resources = accept_resource_effect(
            &effect,
            &self.state.target,
            &resources,
            ProviderOperation::Stop,
            response,
        )?;
        if resources.compute_stopped() {
            Ok(resources)
        } else {
            Err(uncertain_failure())
        }
    }

    fn save_live_environment(
        &mut self,
        environment: &RuntimeEnvironmentState<R>,
    ) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        next.environments.insert(
            environment.resources.environment_id().clone(),
            environment.clone(),
        );
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(())
    }

    fn maintain_live_codex(
        &mut self,
        mut environment: RuntimeEnvironmentState<R>,
        request: &RuntimeControllerRequest,
        activation: &crate::codex_live_update::Activation,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        use crate::codex_update::PreparedCodexUpdate;
        if request.operation != RuntimeControllerOperation::UpdateCodex
            || environment.resources.defers_runtime_activation()
            || activation.package.current.primary_container_id
                != environment
                    .resources
                    .primary_ownership()
                    .clone()
                    .resource_id
            || !activation.package.release.valid()
        {
            return Err(definitive_failure());
        }
        // A backend commit can outlive its Controller receipt. Do not allocate
        // another process generation or notice while reconciling that commit.
        if environment.readiness.app_server_runtime_digest
            == activation.package.release.package_digest
            && environment.readiness.app_server_process_generation
                > activation.process.process_generation
            && environment.codex_live.drain.is_none()
        {
            return Ok(observation(
                &environment,
                environment.readiness.app_server_process_generation,
            ));
        }
        let project = self
            .prepared_project(&request.runtime_id, environment.resources.project_id())
            .map_err(|_| definitive_failure())?;
        let eligible = (project.configuration.codex_auto_update_enabled()
            || environment.codex_live.manual)
            && !project.configuration.codex_update_on_start()
            && live_policy(&project, environment.codex_live.manual)
                .map_err(|_| definitive_failure())?
                == activation.policy;
        if environment.codex_live.drain.is_none() {
            let reason = if !eligible {
                Some("the update policy changed; the serving runtime was retained")
            } else if environment.codex_live.prepared.as_ref() != Some(&activation.package)
                || self.state.codex_preparation.candidate.as_ref()
                    != Some(&activation.package.release)
            {
                Some("the prepared Codex candidate changed; a new idle interval is required")
            } else {
                let current = crate::codex_live_update::observe(
                    self.provider.as_mut(),
                    &environment.resources,
                    &activation.process,
                );
                if current.as_ref().is_ok_and(|current| {
                    current.fingerprint == activation.activity
                        && current.process == activation.process
                        && current.threads == activation.threads
                }) {
                    None
                } else {
                    Some(
                        "Codex activity changed or became unavailable; the idle interval will restart",
                    )
                }
            };
            if let Some(reason) = reason {
                environment.codex_live.reason = Some(reason.to_owned());
                self.save_live_environment(&environment)?;
                return Ok(observation(
                    &environment,
                    environment.readiness.app_server_process_generation,
                ));
            }
            // Persist exact listener/proxy lifetimes before a signal. HUP is
            // repeatable during recovery and never escalates to TERM or KILL.
            environment.codex_live.drain = Some(
                self.provider
                    .capture_codex_drain(&environment.resources, &activation.process)
                    .map_err(|_| definitive_failure())?,
            );
            environment.codex_live.reason =
                Some("waiting for Codex to finish its graceful shutdown".to_owned());
            environment.verified_runtime = None;
            self.save_live_environment(&environment)?;
        }
        if environment.codex_live.restoring.is_none() {
            let PreparedCodexUpdate::Retained { current, .. } = self
                .prepare_codex_update(&environment.resources)
                .map_err(|_| uncertain_failure())?
            else {
                return Err(uncertain_failure());
            };
            let runtime = if current == activation.package.requested() {
                current
            } else {
                if current != activation.package.current {
                    return Err(uncertain_failure());
                }
                if !self
                    .provider
                    .drain_codex(
                        &environment.resources,
                        environment
                            .codex_live
                            .drain
                            .as_ref()
                            .ok_or_else(uncertain_failure)?,
                    )
                    .map_err(|_| uncertain_failure())?
                {
                    return Err(uncertain_failure());
                }
                if eligible {
                    self.provider
                        .activate_prepared_runtime(&environment.resources, &activation.package)
                        .map_err(|_| uncertain_failure())?
                } else {
                    // A changed policy cannot publish a candidate. The already
                    // drained, verified old package is started again unchanged.
                    current
                }
            };
            environment.codex_live.restoring = Some(runtime);
            environment.codex_live.reason =
                Some("restoring Codex and its existing client routes".to_owned());
            self.save_live_environment(&environment)?;
        }
        self.finish_codex_restoration(environment, request, &activation.threads)
    }

    /// Complete only the previously recorded package transition. The same
    /// checks apply when an older Controller lost its maintenance input.
    fn finish_codex_restoration(
        &mut self,
        mut environment: RuntimeEnvironmentState<R>,
        request: &RuntimeControllerRequest,
        threads: &[String],
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        use crate::codex_live_update::UpdateNotice;
        use crate::codex_update::{CodexUpdateDisposition, CodexUpdateResult};
        let package = environment
            .codex_live
            .prepared
            .clone()
            .ok_or_else(uncertain_failure)?;
        let prior = &environment
            .codex_live
            .drain
            .as_ref()
            .ok_or_else(uncertain_failure)?
            .process;
        let runtime = environment
            .codex_live
            .restoring
            .clone()
            .ok_or_else(uncertain_failure)?;
        if !environment.readiness.matches_process(
            &environment.resources,
            prior,
            environment.readiness.app_server_process_generation,
        ) || package.current.primary_container_id != prior.primary_container_id
            || package.current.runtime_digest != prior.runtime_digest
            || (runtime != package.requested() && runtime != package.current)
        {
            return Err(uncertain_failure());
        }
        let generation = prior
            .process_generation
            .checked_add(1)
            .ok_or_else(uncertain_failure)?;
        let (installed, listener) = self
            .provider
            .inspect_app_server_runtime(
                &environment.resources,
                &environment.readiness.app_server_instance_id,
            )
            .map_err(|_| uncertain_failure())?;
        environment.readiness.app_server_runtime_digest = runtime.runtime_digest.clone();
        if installed != runtime
            || listener.as_ref().is_some_and(|process| {
                !environment
                    .readiness
                    .matches_process(&environment.resources, process, generation)
            })
        {
            return Err(uncertain_failure());
        }
        environment.readiness = self
            .restore_registered_readiness(
                request,
                &environment.resources,
                &environment.readiness,
                environment.environment_generation,
                generation,
            )
            .map_err(|_| uncertain_failure())?;
        // Persist the provider's current package/process observation together
        // with readiness, so a later launch or restart cannot reuse the old one.
        environment.resources = self
            .inspect(request, environment.resources.clone())
            .map_err(|_| uncertain_failure())?;
        if environment.readiness.radio_authorized_public_key.is_some() {
            let plan = self
                .environment_plan(&environment.resources)
                .map_err(|_| uncertain_failure())?;
            refresh_hub_environment(
                self.provider.as_mut(),
                &environment.resources,
                environment.environment_generation,
                &environment.readiness,
                plan.fingerprint(),
            )
            .map_err(|_| uncertain_failure())?;
        }
        let updated = runtime == package.requested();
        environment.verified_runtime = Some(runtime.clone());
        environment.last_launch_codex_update = Some(CodexUpdateResult {
            disposition: if updated {
                CodexUpdateDisposition::Updated
            } else {
                CodexUpdateDisposition::Deferred
            },
            previous_release: package.current.release.clone(),
            release: runtime.release.clone(),
            reason: (!updated).then(|| {
                "the update policy changed before publication; the prior package was restored"
                    .to_owned()
            }),
        });
        environment.codex_live.drain = None;
        environment.codex_live.restoring = None;
        environment.codex_live.manual = false;
        environment.codex_live.prepared = None;
        environment.codex_live.reason =
            (!updated).then(|| "the update policy changed before publication".to_owned());
        if updated {
            environment.codex_live.notice = Some(UpdateNotice {
                previous_release: package.current.release,
                release: runtime.release,
                threads: threads.to_vec(),
            });
        }
        self.save_live_environment(&environment)?;
        Ok(observation(&environment, generation))
    }

    fn start(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: R,
    ) -> Result<R, RuntimeBackendFailure> {
        let plan = self
            .environment_plan(&resources)
            .map_err(|_| definitive_failure())?;
        let mut effect = RuntimeEffect::new(&request.idempotency_key, "start", &plan)
            .map_err(|_| definitive_failure())?;
        effect.process_generation = self
            .state
            .pending
            .as_ref()
            .ok_or_else(definitive_failure)?
            .target_app_server_process_generation;
        effect.preserve_compute_intent = is_compute_recovery(request);
        let mut staged = None;
        if resources.defers_runtime_activation() && !resources.requires_native_lifecycle() {
            let mut pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
            if pending.codex_update.is_none() {
                let environment = self
                    .state
                    .environments
                    .get(resources.environment_id())
                    .ok_or_else(definitive_failure)?;
                let project = self
                    .prepared_project(&request.runtime_id, resources.project_id())
                    .map_err(|_| definitive_failure())?;
                if (project.configuration.codex_auto_update_enabled()
                    || environment.codex_live.manual)
                    && let Some(package) = environment.codex_live.prepared.clone()
                {
                    pending.codex_update =
                        Some(crate::codex_update::PreparedCodexUpdate::Package {
                            current: package.current,
                            release: package.release,
                            explicit: environment.codex_live.manual,
                        });
                    self.save_pending(pending.clone())?;
                }
            }
            if let Some(crate::codex_update::PreparedCodexUpdate::Package {
                current,
                release,
                ..
            }) = pending.codex_update
            {
                staged = Some(crate::codex_live_update::PreparedPackage { current, release });
            }
            effect.staged_runtime = staged.as_ref();
        }
        let response = self
            .with_physical_progress(None, |provider| {
                provider.start_compute(&effect, resources.clone())
            })
            .map_err(|_| uncertain_failure())?
            .map_err(runtime_effect_failure)?;
        let resources = accept_resource_effect(
            &effect,
            &self.state.target,
            &resources,
            ProviderOperation::Start,
            response,
        )?;
        if resources.running() || is_compute_recovery(request) && resources.compute_stopped() {
            Ok(resources)
        } else {
            Err(uncertain_failure())
        }
    }

    fn inspect_registered_app_server(
        &mut self,
        request: &RuntimeControllerRequest,
        plan: &ResolvedPlan,
        resources: &R,
        readiness: &EnvironmentReadinessRegistration,
        process_generation: u64,
    ) -> Result<Option<AppServerProcess>, RuntimeBackendFailure> {
        let app_server_request = readiness
            .app_server_request(resources.clone(), process_generation)
            .map_err(|_| definitive_failure())?;
        let effect = RuntimeEffect::new(&request.idempotency_key, "inspect-app-server", plan)
            .map_err(|_| definitive_failure())?;
        let response = self
            .provider
            .inspect_app_server(&effect, app_server_request)
            .map_err(runtime_effect_failure)?;
        let process = accept_effect_result(
            &effect,
            &self.state.target,
            resources,
            ProviderOperation::Inspect,
            response,
        )?;
        if !readiness.matches_process_identity(resources, &process, process_generation) {
            return Err(definitive_failure());
        }
        Ok(process.running.then_some(process))
    }

    fn discover_registered_app_server(
        &mut self,
        resources: &R,
        readiness: &EnvironmentReadinessRegistration,
    ) -> Result<Option<AppServerProcess>, RuntimeBackendFailure> {
        let process = self
            .provider
            .discover_app_server(
                resources,
                &readiness.app_server_instance_id,
                &readiness.app_server_runtime_digest,
            )
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })?;
        if process.as_ref().is_some_and(|process| {
            process.process_generation == 0
                || !readiness.matches_process(resources, process, process.process_generation)
        }) {
            return Err(definitive_failure());
        }
        Ok(process)
    }

    fn restore_registered_readiness(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: &R,
        readiness: &EnvironmentReadinessRegistration,
        environment_generation: u64,
        process_generation: u64,
    ) -> Result<EnvironmentReadinessRegistration, RuntimeBackendFailure> {
        readiness
            .validate_for_resources(resources)
            .map_err(|_| definitive_failure())?;
        let process = match self.inspect_registered_app_server(
            request,
            &self
                .environment_plan(resources)
                .map_err(|_| definitive_failure())?,
            resources,
            readiness,
            process_generation,
        )? {
            Some(process) => process,
            None => {
                let app_server_request = readiness
                    .app_server_request(resources.clone(), process_generation)
                    .map_err(|_| definitive_failure())?;
                let plan = self
                    .environment_plan(resources)
                    .map_err(|_| definitive_failure())?;
                let effect =
                    RuntimeEffect::new(&request.idempotency_key, "start-app-server", &plan)
                        .map_err(|_| definitive_failure())?;
                let response = self
                    .provider
                    .start_app_server(&effect, app_server_request)
                    .map_err(runtime_effect_failure)?;
                let process = accept_effect_result(
                    &effect,
                    &self.state.target,
                    resources,
                    ProviderOperation::Reconcile,
                    response,
                )?;
                if !readiness.matches_process(resources, &process, process_generation) {
                    return Err(uncertain_failure());
                }
                process
            }
        };
        let ssh = self
            .provider
            .restore_environment_ssh(
                resources,
                &process,
                readiness
                    .desktop_authorized_public_key
                    .as_deref()
                    .map(str::as_bytes),
                readiness
                    .radio_authorized_public_key
                    .as_deref()
                    .map(str::as_bytes),
                environment_generation,
                &RuntimeSshReady {
                    endpoint: readiness.ssh_endpoint.clone(),
                    radio_endpoint: None,
                    host_public_key: readiness.ssh_host_public_key.clone(),
                },
            )
            .map_err(|_| uncertain_failure())?;
        readiness
            .restored(resources, process.process_generation, &ssh)
            .map_err(|_| uncertain_failure())
    }

    /// Select and persist an exact cached update only after an admitted start
    /// has made the container available and proved its app-server absent.
    fn prepare_codex_on_start(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: &R,
        mut readiness: EnvironmentReadinessRegistration,
    ) -> Result<EnvironmentReadinessRegistration, RuntimeBackendFailure> {
        use crate::codex_update::{CodexUpdateResult, PreparedCodexUpdate};
        if resources.defers_runtime_activation() && !resources.requires_native_lifecycle() {
            let pending = self.state.pending.as_ref().ok_or_else(definitive_failure)?;
            let Some(PreparedCodexUpdate::Package {
                current, release, ..
            }) = &pending.codex_update
            else {
                return Ok(readiness);
            };
            let (runtime, _) = self
                .provider
                .inspect_app_server_runtime(resources, &readiness.app_server_instance_id)
                .map_err(runtime_effect_failure)?;
            if runtime.release != release.release
                || runtime.runtime_digest != release.package_digest
                || runtime.architecture != release.architecture
            {
                return Err(uncertain_failure());
            }
            readiness.app_server_runtime_digest = runtime.runtime_digest.clone();
            if let Some(environment) = self.state.environments.get_mut(&request.environment_id) {
                environment.verified_runtime = Some(runtime.clone());
                environment.last_launch_codex_update = Some(CodexUpdateResult {
                    disposition: crate::codex_update::CodexUpdateDisposition::Updated,
                    previous_release: current.release.clone(),
                    release: runtime.release.clone(),
                    reason: None,
                });
                environment.codex_live.prepared = None;
                environment.codex_live.manual = false;
                environment.codex_live.reason = None;
                environment.codex_live.notice = Some(crate::codex_live_update::UpdateNotice {
                    previous_release: current.release.clone(),
                    release: runtime.release,
                    threads: Vec::new(),
                });
            }
            return Ok(readiness);
        }
        let policy = self
            .prepared_project(&request.runtime_id, resources.project_id())
            .ok();
        let enabled = policy.as_ref().is_some_and(|project| {
            (project.configuration.codex_auto_update_enabled()
                || self
                    .state
                    .environments
                    .get(&request.environment_id)
                    .is_some_and(|entry| entry.codex_live.manual))
                && project.configuration.codex_update_on_start()
        });
        let mut pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
        if pending.codex_update.is_none() {
            let Some(release) = self
                .state
                .codex_preparation
                .candidate
                .clone()
                .filter(|_| enabled)
            else {
                return Ok(readiness);
            };
            if self
                .discover_registered_app_server(resources, &readiness)?
                .is_some()
            {
                return Ok(readiness);
            }
            let PreparedCodexUpdate::Retained { current, .. } = self
                .prepare_codex_update(resources)
                .map_err(|_| unavailable_failure())?
            else {
                return Err(definitive_failure());
            };
            if crate::codex_update::is_newer(&release.release, &current.release) != Some(true)
                || release.architecture != current.architecture
            {
                if !self.state.codex_preparation.manual_check
                    && !matches!(
                        self.state.codex_preparation.phase,
                        crate::CodexUpdatePhase::Downloading | crate::CodexUpdatePhase::Available
                    )
                    && let Some(environment) =
                        self.state.environments.get_mut(&request.environment_id)
                {
                    environment.codex_live.manual = false;
                }
                return Ok(readiness);
            }
            self.state.codex_preparation.working = Some(release.package_digest.clone());
            pending.codex_update = Some(PreparedCodexUpdate::Package {
                current,
                release,
                explicit: false,
            });
            self.save_pending(pending.clone())?;
        }
        let prepared = pending.codex_update.ok_or_else(definitive_failure)?;
        let PreparedCodexUpdate::Package {
            current, release, ..
        } = &prepared
        else {
            return Err(definitive_failure());
        };
        let archive = if enabled {
            crate::codex_preparation::read_archive(
                &crate::codex_preparation::cache_root(&self.store.root),
                release,
            )
            .ok()
        } else {
            None
        };
        let previous_release = current.release.clone();
        // Even when subsequently disabled, reconcile an already installed exact
        // package. Inspection never grants permission for a new replacement.
        let prepared = if !enabled {
            let PreparedCodexUpdate::Retained {
                current: observed, ..
            } = self
                .prepare_codex_update(resources)
                .map_err(|_| unavailable_failure())?
            else {
                return Err(definitive_failure());
            };
            if observed != *current
                && (observed.release != release.release
                    || observed.runtime_digest != release.package_digest
                    || observed.architecture != release.architecture)
            {
                return Err(uncertain_failure());
            }
            PreparedCodexUpdate::Retained {
                result: CodexUpdateResult::retained(
                    &observed,
                    Some("automatic activation is disabled by the current registration".to_owned()),
                ),
                current: observed,
            }
        } else {
            prepared
        };
        let (runtime, result) = self
            .apply_codex_update(resources, request, prepared, archive)
            .map_err(|_| uncertain_failure())?;
        readiness.app_server_runtime_digest = runtime.runtime_digest.clone();
        if let Some(environment) = self.state.environments.get_mut(&request.environment_id) {
            environment.verified_runtime = Some(runtime.clone());
            if runtime.release != previous_release {
                environment.codex_live.notice = Some(crate::codex_live_update::UpdateNotice {
                    previous_release,
                    release: runtime.release,
                    threads: Vec::new(),
                });
                environment.codex_live.manual = false;
            }
            environment.last_launch_codex_update = Some(result);
        }
        Ok(readiness)
    }

    fn start_or_restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.realization(profile)?;
        if self.state.pending.is_some() {
            return Err(definitive_failure());
        }
        let environment = self
            .state
            .environments
            .get(&request.environment_id)
            .cloned()
            .ok_or_else(definitive_failure)?;
        environment
            .readiness
            .validate_for_resources(&environment.resources)
            .map_err(|_| definitive_failure())?;
        if environment.environment_generation != recorded.environment_generation
            || environment.resources.primary_ownership().clone() != recorded.ownership
            || environment.realization_digest != profile.realization_digest
        {
            return Err(definitive_failure());
        }
        // A retained strong-network environment can restart only after the
        // native host has freshly admitted its policy and services. This
        // closed Controller has no such authority, so reject before stopping
        // or otherwise mutating the registered container.
        if environment.resources.requires_native_lifecycle() {
            return Err(definitive_failure());
        }
        let recovery_only = is_service_recovery(request);
        let compute_recovery = is_compute_recovery(request);
        let starting = request.operation == RuntimeControllerOperation::StartEnvironment;
        let prior = if compute_recovery {
            if self.state.target.provider() != spacesuit_core::backend::ProviderKind::Kubernetes
                || !environment.resources.running()
            {
                return Err(definitive_failure());
            }
            environment.resources.clone()
        } else if recovery_only || starting {
            let resources = self.inspect(request, environment.resources.clone())?;
            if recovery_only
                && (!resources.running()
                    || self
                        .inspect_registered_app_server(
                            request,
                            &self
                                .environment_plan(&resources)
                                .map_err(|_| definitive_failure())?,
                            &resources,
                            &environment.readiness,
                            environment.readiness.app_server_process_generation,
                        )?
                        .is_some())
            {
                return Err(definitive_failure());
            }
            resources
        } else {
            environment.resources
        };
        let current_process = if starting && prior.running() && !compute_recovery {
            self.discover_registered_app_server(&prior, &environment.readiness)?
        } else {
            None
        };
        let target_app_server_process_generation = match current_process {
            Some(process) => process.process_generation,
            None => environment
                .readiness
                .app_server_process_generation
                .checked_add(1)
                .ok_or_else(definitive_failure)?,
        };
        let target_environment_generation = if starting {
            environment.environment_generation
        } else {
            environment
                .environment_generation
                .checked_add(1)
                .ok_or_else(definitive_failure)?
        };
        self.save_pending(PendingRuntimeMutation {
            request: request.clone(),
            realization_digest: profile.realization_digest.clone(),
            environment_generation: target_environment_generation,
            target_app_server_process_generation,
            resources: (recovery_only || starting).then(|| prior.clone()),
            prior,
            recovery_only,
            codex_update: None,
        })?;
        match self.reconcile_pending_restart(profile) {
            Ok(observation) => Ok(observation),
            Err(mut failure) if compute_recovery => {
                // This admitted recovery keeps its original journal identity
                // through an outage, including a failure before its first effect.
                failure.may_have_mutated = true;
                Err(failure)
            }
            Err(failure) if !failure.may_have_mutated => {
                self.clear_pending()?;
                Err(failure)
            }
            Err(failure) => Err(failure),
        }
    }

    fn reconcile_pending_restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
        let compute_recovery = is_compute_recovery(&pending.request);
        let realization = self.realization(profile)?;
        let mut readiness = self
            .state
            .environments
            .get(&pending.request.environment_id)
            .map(|environment| environment.readiness.clone())
            .ok_or_else(definitive_failure)?;
        let start_effect =
            spacesuit_core::backend::effect_identity(&pending.request.idempotency_key, "start")
                .map_err(|_| definitive_failure())?;
        let interrupted = self
            .state
            .physical_effect
            .as_ref()
            .filter(|progress| {
                (
                    progress.operation_id.clone(),
                    progress.idempotency_key.clone(),
                ) == start_effect
                    && progress.resources.environment_id() == &pending.request.environment_id
            })
            .map(|progress| progress.resources.clone());
        let resources = if let Some(resources) = interrupted {
            self.start(&pending.request, resources)
                .map_err(|_| uncertain_failure())?
        } else if compute_recovery {
            self.start(
                &pending.request,
                pending
                    .resources
                    .clone()
                    .unwrap_or_else(|| pending.prior.clone()),
            )
            .map_err(|_| uncertain_failure())?
        } else if let Some(resources) = pending.resources {
            self.inspect(&pending.request, resources)?
        } else {
            if pending.recovery_only {
                return Err(definitive_failure());
            }
            let prior = pending.prior.clone();
            let mut resources = self.inspect(&pending.request, prior)?;
            if resources.environment_id().clone() != pending.request.environment_id
                || resources.project_id().clone() != realization.project_id
                || resources.creation_nonce().clone() != pending.prior.creation_nonce().clone()
                || !realization.accepts_resources(&resources)
            {
                return Err(definitive_failure());
            }
            if resources.running()
                && pending.request.operation == RuntimeControllerOperation::RestartEnvironment
            {
                resources = self.stop(&pending.request, resources)?;
            }
            let mut updated = pending.clone();
            updated.resources = Some(resources.clone());
            self.save_pending(updated)
                .map_err(|_| uncertain_failure())?;
            resources
        };
        let resources = if resources.running() || compute_recovery {
            resources
        } else {
            if pending.recovery_only {
                return Err(definitive_failure());
            }
            self.start(&pending.request, resources)
                .map_err(|_| uncertain_failure())?
        };
        if compute_recovery {
            let same_boot = resources.compute_instance_id() == pending.prior.compute_instance_id();
            let mut updated = self.state.pending.clone().ok_or_else(definitive_failure)?;
            if same_boot || resources.compute_stopped() {
                updated.target_app_server_process_generation =
                    readiness.app_server_process_generation;
                updated.codex_update = None;
            }
            updated.resources = Some(resources.clone());
            self.save_pending(updated)?;
            if resources.compute_stopped() {
                return self.finish_pending(resources, readiness);
            }
        }
        if self
            .state
            .pending
            .as_ref()
            .and_then(|pending| pending.resources.as_ref())
            != Some(&resources)
        {
            let mut updated = self.state.pending.clone().ok_or_else(definitive_failure)?;
            updated.resources = Some(resources.clone());
            self.save_pending(updated)
                .map_err(|_| uncertain_failure())?;
        }
        readiness = self.prepare_codex_on_start(&pending.request, &resources, readiness)?;
        let readiness = self
            .restore_registered_readiness(
                &pending.request,
                &resources,
                &readiness,
                pending.environment_generation,
                self.state
                    .pending
                    .as_ref()
                    .ok_or_else(definitive_failure)?
                    .target_app_server_process_generation,
            )
            .map_err(|_| uncertain_failure())?;
        if pending.recovery_only && readiness.radio_authorized_public_key.is_some() {
            refresh_hub_environment(
                self.provider.as_mut(),
                &resources,
                pending.environment_generation,
                &readiness,
                &realization.plan_fingerprint,
            )
            .map_err(|_| uncertain_failure())?;
        }
        self.finish_pending(resources, readiness)
    }
}

impl<R: RuntimeResources> RuntimeBackend for SharedRuntimeBackend<R> {
    fn registered_project(
        &self,
        runtime: &Id,
        project_id: &Id,
    ) -> Result<RuntimeProjectCapability, HostControlError> {
        self.prepared_project(runtime, project_id)?
            .runtime_capability(&self.state.target)
    }

    fn registered_resource_set_fingerprint(
        &self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
    ) -> Result<Digest, RuntimeBackendFailure> {
        let realization = self.realization(profile)?;
        let environment = self
            .state
            .environments
            .get(&recorded.environment_id)
            .ok_or_else(definitive_failure)?;
        if environment.environment_generation != recorded.environment_generation
            || environment.realization_digest != profile.realization_digest
            || !realization.accepts_resources(&environment.resources)
        {
            return Err(definitive_failure());
        }
        Ok(realization.resource_set_fingerprint)
    }

    fn observe(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        environment_id: &Id,
        recorded: Option<&RuntimeEnvironmentRecord>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.realization(profile)?;
        if self
            .state
            .pending
            .as_ref()
            .is_some_and(|pending| pending.request.environment_id == *environment_id)
        {
            return match self.reconcile_pending_restart(profile) {
                Ok(observation) => Ok(observation),
                Err(failure) if !failure.may_have_mutated => {
                    self.clear_pending()?;
                    Ok(RuntimeEnvironmentObservation::Absent)
                }
                Err(failure) => Err(failure),
            };
        }
        let Some(environment) = self.state.environments.get(environment_id).cloned() else {
            return if recorded.is_none() {
                Ok(RuntimeEnvironmentObservation::Absent)
            } else {
                Err(definitive_failure())
            };
        };
        let request = observation_request(profile, environment_id)?;
        let resources = match self.inspect(&request, environment.resources.clone()) {
            Ok(resources) => resources,
            Err(failure) if !failure.may_have_mutated => {
                // An incomplete retained realization cannot promise retained
                // state. Fresh exact removal observations may still prove no
                // running owned compute for exact removal.
                let remaining = self
                    .provider
                    .observe_cleanup_resources(&environment.resources)
                    .map_err(|failure| RuntimeBackendFailure {
                        retryable: failure.retryable,
                        may_have_mutated: failure.may_have_mutated,
                    })?;
                if remaining.compute_stopped() {
                    return Ok(RuntimeEnvironmentObservation::Absent);
                }
                return Err(failure);
            }
            Err(failure) => return Err(failure),
        };
        let process = if resources.running() {
            self.discover_registered_app_server(&resources, &environment.readiness)?
        } else {
            None
        };
        let app_server_process_generation = process.map_or(
            environment.readiness.app_server_process_generation,
            |process| process.process_generation,
        );
        let mut next = self.state.clone();
        let updated = next
            .environments
            .get_mut(environment_id)
            .ok_or_else(definitive_failure)?;
        updated.resources = resources;
        let observation = observation(updated, app_server_process_generation);
        updated.readiness.app_server_process_generation = app_server_process_generation;
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(observation)
    }

    fn requires_native_delete(
        &self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
    ) -> Result<bool, RuntimeBackendFailure> {
        self.registered_resource_set_fingerprint(profile, recorded)?;
        Ok(self.state.environments[&recorded.environment_id]
            .resources
            .requires_native_lifecycle())
    }

    fn remove_creation(
        &mut self,
        request: &RuntimeControllerRequest,
        instance: &spacesuit_core::environment::EnvironmentInstanceId,
        attempts: &[spacesuit_core::runtime_control::CreateFreshRequest],
    ) -> Result<(), RuntimeBackendFailure> {
        let project = request.project_id.as_ref().ok_or_else(definitive_failure)?;
        if request.creation_idempotency_key.is_none()
            || attempts.is_empty()
            || spacesuit_core::environment::derive_environment_id(project.as_str(), instance)
                .map_err(|_| definitive_failure())?
                != request.environment_id.as_str()
            || self.state.pending.is_some()
        {
            return Err(definitive_failure());
        }
        let effects = attempts
            .iter()
            .map(|attempt| {
                if attempt.project_id != *project || attempt.runtime_id != request.runtime_id {
                    return Err(definitive_failure());
                }
                spacesuit_core::backend::launch_operation_id(attempt)
                    .and_then(|operation| {
                        spacesuit_core::backend::effect_identity(&operation, "ensure-workspace")
                    })
                    .map_err(|_| definitive_failure())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let environment = self
            .state
            .environments
            .get(&request.environment_id)
            .cloned();
        let realization = environment
            .as_ref()
            .map(|environment| {
                let realization = self
                    .state
                    .realizations
                    .get(&environment.realization_digest)
                    .cloned()
                    .ok_or_else(definitive_failure)?;
                if environment.resources.requires_native_lifecycle()
                    || environment.resources.environment_instance_id().clone() != *instance
                {
                    return Err(definitive_failure());
                }
                self.validate_environment_unregistration(
                    &request.runtime_id,
                    project,
                    &request.environment_id,
                    &realization.profile_id,
                    realization.profile_generation,
                    environment.environment_generation,
                )
                .map_err(|_| definitive_failure())?;
                Ok(realization)
            })
            .transpose()?;
        if let Some(environment) = &environment
            && environment.readiness.radio_authorized_public_key.is_some()
        {
            fence_hub_environment(
                self.provider.as_mut(),
                project,
                &request.environment_id,
                environment.environment_generation,
                &request.idempotency_key,
            )
            .map_err(|_| unavailable_failure())?;
        }
        let progress = self.state.physical_effect.as_ref().filter(|progress| {
            effects.iter().any(|(operation, key)| {
                operation == &progress.operation_id && key == &progress.idempotency_key
            }) && progress.resources.environment_id() == &request.environment_id
        });
        self.provider
            .remove_creation_resources(
                project,
                instance,
                &effects,
                progress.map(|progress| &progress.resources),
            )
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })?;
        let mut next = self.state.clone();
        next.clear_physical_effect(&request.environment_id);
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        if let Some(environment) = &environment
            && environment.readiness.radio_authorized_public_key.is_some()
        {
            remove_hub_environment(
                self.provider.as_mut(),
                project,
                &request.environment_id,
                environment.environment_generation,
            )
            .map_err(|_| uncertain_failure())?;
        }
        self.remove_environment_inputs(request.environment_id.as_str())
            .map_err(|_| uncertain_failure())?;
        for attempt in attempts {
            let digest = Digest::of_text(attempt.idempotency_key.as_str());
            self.remove_environment_inputs(&format!("pending-{}", &digest.as_str()[7..]))
                .map_err(|_| uncertain_failure())?;
        }
        if let (Some(environment), Some(realization)) = (environment, realization) {
            self.unregister_environment(
                &request.runtime_id,
                project,
                &request.environment_id,
                &realization.profile_id,
                realization.profile_generation,
                environment.environment_generation,
            )
            .map_err(|_| uncertain_failure())?;
        }
        Ok(())
    }

    fn remove(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        selection: Option<&spacesuit_core::operations::DestructivePreview>,
    ) -> Result<Option<RuntimeEnvironmentRecord>, RuntimeBackendFailure> {
        use spacesuit_core::operations::DurabilityScope;

        self.complete_storage_transfer(&recorded.environment_id)
            .map_err(|_| uncertain_failure())?;
        let environment = self
            .state
            .environments
            .get(&recorded.environment_id)
            .cloned();
        if let Some(environment) = environment {
            if self.requires_native_delete(profile, recorded)?
                || environment.resources.primary_ownership().clone() != recorded.ownership
                || self.state.pending.is_some()
            {
                return Err(definitive_failure());
            }
            let components = selection
                .map(|preview| preview.selected_scopes.clone())
                .unwrap_or_else(|| {
                    vec![
                        DurabilityScope::Compute,
                        DurabilityScope::Workspace,
                        DurabilityScope::CodexSession,
                        DurabilityScope::Engine,
                    ]
                });
            let realization = self.realization(profile)?;
            let preview = spacesuit_core::backend::removal_preview(
                selection.map_or(
                    spacesuit_core::operations::DestructiveOperation::Remove,
                    |preview| preview.operation,
                ),
                &environment.resources,
                &realization.plan_fingerprint,
                components.clone(),
            )
            .map_err(|_| definitive_failure())?;
            if selection.is_some_and(|selected| selected != &preview)
                || preview.candidates.iter().any(|candidate| {
                    preview
                        .selected_scopes
                        .contains(&candidate.durability.scope)
                        && !candidate.selected
                })
            {
                return Err(definitive_failure());
            }
            if preview.selected_candidates().next().is_none() {
                return Ok(Some(recorded.clone()));
            }
            environment
                .resources
                .validate_removal(&preview)
                .map_err(|_| definitive_failure())?;
            if environment.readiness.radio_authorized_public_key.is_some() {
                fence_hub_environment(
                    self.provider.as_mut(),
                    &recorded.project_id,
                    &recorded.environment_id,
                    recorded.environment_generation,
                    &request.idempotency_key,
                )
                .map_err(|_| unavailable_failure())?;
            }
            let mut resources = self
                .provider
                .observe_cleanup_resources(&environment.resources)
                .map_err(|_| uncertain_failure())?;
            if !resources.compute_stopped() {
                resources = self
                    .stop(request, resources)
                    .map_err(|_| uncertain_failure())?;
            }
            let effect = RuntimeEffect::new(&request.idempotency_key, "remove", &realization.plan)
                .map_err(|_| definitive_failure())?;
            let response = self
                .provider
                .remove_resources(
                    &effect,
                    resources.clone(),
                    &preview,
                    request.idempotency_key.clone(),
                )
                .map_err(runtime_effect_failure)?;
            let deletions = accept_effect_result(
                &effect,
                &self.state.target,
                &resources,
                ProviderOperation::Remove,
                response,
            )?;
            if deletions.len() != preview.selected_candidates().count()
                || preview.selected_candidates().any(|candidate| {
                    !deletions.iter().any(|deleted| {
                        matches!(
                            deleted.outcome,
                            spacesuit_core::backend::DeletionOutcome::Absent
                                | spacesuit_core::backend::DeletionOutcome::Deleted
                        ) && require_exact_ownership(&candidate.ownership, &deleted.ownership)
                            .is_ok()
                    })
                })
            {
                return Err(uncertain_failure());
            }
            if selection.is_some() {
                let remaining = self
                    .provider
                    .remaining_resources(&environment.resources)
                    .map_err(|_| uncertain_failure())?;
                if preview.selected_candidates().any(|candidate| {
                    remaining
                        .iter()
                        .any(|resource| resource.recorded_ownership == candidate.ownership)
                }) {
                    return Err(uncertain_failure());
                }
                let mut next = self.state.clone();
                let retained = next
                    .environments
                    .get_mut(&recorded.environment_id)
                    .ok_or_else(uncertain_failure)?;
                retained.resources.record_stopped();
                self.store.save(&next).map_err(|_| uncertain_failure())?;
                self.state = next;
                let mut retained = recorded.clone();
                retained.running = false;
                retained.retained_workspace &= !preview.selected_candidates().any(|candidate| {
                    candidate.durability.scope == DurabilityScope::Workspace
                        || candidate
                            .contained_scopes
                            .contains(&DurabilityScope::Workspace)
                });
                retained.retained_codex_home &= !preview.selected_candidates().any(|candidate| {
                    candidate.durability.scope == DurabilityScope::CodexSession
                        || candidate
                            .contained_scopes
                            .contains(&DurabilityScope::CodexSession)
                });
                return Ok(Some(retained));
            }
            if !self
                .provider
                .fresh_resources_absent(&recorded.project_id, &recorded.environment_id)
                .map_err(|_| uncertain_failure())?
            {
                return Err(uncertain_failure());
            }
            if environment.readiness.radio_authorized_public_key.is_some() {
                remove_hub_environment(
                    self.provider.as_mut(),
                    &recorded.project_id,
                    &recorded.environment_id,
                    recorded.environment_generation,
                )
                .map_err(|_| uncertain_failure())?;
            }
            self.remove_environment_inputs(recorded.environment_id.as_str())
                .map_err(|_| uncertain_failure())?;
            self.unregister_environment(
                &recorded.runtime_id,
                &recorded.project_id,
                &recorded.environment_id,
                &recorded.profile_id,
                recorded.profile_generation,
                recorded.environment_generation,
            )
            .map_err(|_| uncertain_failure())?;
        } else if selection.is_some()
            || self
                .state
                .realizations
                .values()
                .any(|realization| realization.profile_id == profile.profile_id)
            || !self
                .provider
                .fresh_resources_absent(&recorded.project_id, &recorded.environment_id)
                .map_err(|_| uncertain_failure())?
        {
            return Err(uncertain_failure());
        }
        // Absence of the provider record is written only after Docker, Hub and
        // selected private inputs are gone. The core journal can now settle.
        Ok(None)
    }

    fn stop_retained(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.realization(profile)?;
        let environment = self
            .state
            .environments
            .get(&request.environment_id)
            .cloned()
            .ok_or_else(definitive_failure)?;
        if environment.environment_generation != recorded.environment_generation
            || environment.resources.primary_ownership().clone() != recorded.ownership
        {
            return Err(definitive_failure());
        }
        let protection_stop = environment.resources.protection_requires_stop()
            || request
                .idempotency_key
                .as_str()
                .starts_with(PROTECTION_STOP_PREFIX);
        if !protection_stop && environment.readiness.radio_authorized_public_key.is_some() {
            fence_hub_environment(
                self.provider.as_mut(),
                &recorded.project_id,
                &recorded.environment_id,
                recorded.environment_generation,
                &request.idempotency_key,
            )
            .map_err(|_| unavailable_failure())?;
        }
        let resources = self.stop(request, environment.resources)?;
        if protection_stop && environment.readiness.radio_authorized_public_key.is_some() {
            fence_hub_environment(
                self.provider.as_mut(),
                &recorded.project_id,
                &recorded.environment_id,
                recorded.environment_generation,
                &request.idempotency_key,
            )
            .map_err(|_| uncertain_failure())?;
        }
        let mut next = self.state.clone();
        next.clear_physical_effect(&request.environment_id);
        let updated = next
            .environments
            .get_mut(&request.environment_id)
            .ok_or_else(definitive_failure)?;
        updated.resources = resources;
        let app_server_process_generation = updated.readiness.app_server_process_generation;
        let observation = observation(updated, app_server_process_generation);
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(observation)
    }

    fn start(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.start_or_restart(profile, recorded, request)
    }

    fn restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.start_or_restart(profile, recorded, request)
    }
    fn maintain(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        prepared_input_digest: Option<&Digest>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let realization = self.realization(profile)?;
        let mut environment = self
            .state
            .environments
            .get(&recorded.environment_id)
            .cloned()
            .ok_or_else(definitive_failure)?;
        if self.state.pending.is_some()
            || environment.environment_generation != recorded.environment_generation
            || environment.realization_digest != profile.realization_digest
            || environment.resources.primary_ownership().clone() != recorded.ownership
            || environment.resources.requires_native_lifecycle()
        {
            return Err(definitive_failure());
        }
        let input: Option<MaintenanceInput> = if let Some(digest) = prepared_input_digest {
            let input = crate::project::read(&maintenance_input_path(
                &self.store.root,
                &request.idempotency_key,
            ))
            .map_err(|_| definitive_failure())?;
            if &maintenance_input_digest(&input).map_err(|_| definitive_failure())? != digest {
                return Err(definitive_failure());
            }
            Some(input)
        } else {
            None
        };
        if let Some(input) = input
            .as_ref()
            .filter(|input| input.live_request().is_some())
        {
            if input.live_request() != Some(request)
                || request.operation != RuntimeControllerOperation::UpdateCodex
            {
                return Err(definitive_failure());
            }
            let interrupted = environment.codex_live.drain.is_some();
            let resources = self
                .inspect(request, environment.resources.clone())
                .map_err(|mut failure| {
                    failure.may_have_mutated |= interrupted;
                    failure
                })?;
            if !resources.running() || !realization.accepts_resources(&resources) {
                return Err(if interrupted {
                    uncertain_failure()
                } else {
                    definitive_failure()
                });
            }
            if let MaintenanceInput::CodexLiveUpdate(input) = input {
                let result = self.maintain_live_codex(environment, request, &input.activation);
                return result.map_err(|mut failure| {
                    failure.may_have_mutated |= self.state.environments[&request.environment_id]
                        .codex_live
                        .drain
                        .is_some();
                    failure
                });
            }
            let MaintenanceInput::CodexRestore {
                runtime,
                process_generation,
                ..
            } = input
            else {
                unreachable!()
            };
            if !interrupted
                && environment.verified_runtime.as_ref() == Some(runtime)
                && environment.readiness.app_server_process_generation == *process_generation
                && environment.readiness.app_server_runtime_digest == runtime.runtime_digest
            {
                return Ok(observation(&environment, *process_generation));
            }
            if environment.codex_live.restoring.as_ref() != Some(runtime)
                || environment
                    .readiness
                    .app_server_process_generation
                    .checked_add(1)
                    != Some(*process_generation)
            {
                return Err(uncertain_failure());
            }
            return self.finish_codex_restoration(environment, request, &[]);
        }
        let path = self
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", recorded.environment_id));
        let mut applied: crate::PreparedLaunch =
            crate::project::read(&path).map_err(|_| definitive_failure())?;
        applied
            .validate(&request.runtime_id, &self.state.target)
            .map_err(|_| definitive_failure())?;
        if applied.project.configuration.project_id() != recorded.project_id.as_str()
            || applied.environment_instance
                != environment.resources.environment_instance_id().clone()
        {
            return Err(definitive_failure());
        }
        let input = input.unwrap_or_else(|| {
            MaintenanceInput::Authentication(applied.project.authentication.clone())
        });
        if let MaintenanceInput::CodexUpdate(prepared) = &input {
            if request.operation != RuntimeControllerOperation::UpdateCodex {
                return Err(definitive_failure());
            }
            let resources = self.inspect(request, environment.resources.clone())?;
            if !resources.running() || !realization.accepts_resources(&resources) {
                return Err(definitive_failure());
            }
            let (runtime, result) = self
                .apply_codex_update(&resources, request, prepared.clone(), None)
                .map_err(|error| RuntimeBackendFailure {
                    retryable: error.retryable,
                    may_have_mutated: error.code
                        == spacesuit_core::host_control::HostControlErrorCode::PartialState,
                })?;
            if runtime.runtime_digest != environment.readiness.app_server_runtime_digest {
                environment.readiness.app_server_runtime_digest = runtime.runtime_digest.clone();
                let generation = recorded
                    .app_server_process_generation
                    .checked_add(1)
                    .ok_or_else(definitive_failure)?;
                environment.readiness = self
                    .restore_registered_readiness(
                        request,
                        &resources,
                        &environment.readiness,
                        recorded.environment_generation,
                        generation,
                    )
                    .map_err(|_| uncertain_failure())?;
                if environment.readiness.radio_authorized_public_key.is_some() {
                    refresh_hub_environment(
                        self.provider.as_mut(),
                        &resources,
                        recorded.environment_generation,
                        &environment.readiness,
                        &realization.plan_fingerprint,
                    )
                    .map_err(|_| uncertain_failure())?;
                }
            }
            environment.verified_runtime = Some(runtime);
            environment.last_launch_codex_update = Some(result);
            let observation = observation(
                &environment,
                environment.readiness.app_server_process_generation,
            );
            let mut next = self.state.clone();
            next.environments
                .insert(recorded.environment_id.clone(), environment);
            self.store.save(&next).map_err(|_| uncertain_failure())?;
            self.state = next;
            return Ok(observation);
        }
        if let MaintenanceInput::Generated {
            configuration_digest,
            files,
        } = &input
        {
            if request.operation != RuntimeControllerOperation::SyncGenerated
                || configuration_digest != applied.project.configuration.configuration_digest()
                || applied.project.plan_fingerprint != realization.plan_fingerprint
            {
                return Err(definitive_failure());
            }
            let manifest = spacesuit_core::projections::compile_recorded_projection_manifest(
                &applied.project.configuration,
                applied.project.plan_fingerprint.clone(),
                configuration_digest,
            )
            .map_err(|_| definitive_failure())?;
            let expected = manifest
                .descriptors()
                .iter()
                .filter(|descriptor| {
                    descriptor.mechanism()
                        == spacesuit_core::projections::ProjectionTargetMechanism::Generate
                })
                .map(|descriptor| descriptor.id())
                .collect::<std::collections::BTreeSet<_>>();
            let actual = files
                .iter()
                .map(|file| file.projection_id().as_str())
                .collect::<std::collections::BTreeSet<_>>();
            if expected != actual
                || files.len() != actual.len()
                || files.iter().any(|file| {
                    !applied.project.projections.files.iter().any(|prior| {
                        prior.projection_id() == file.projection_id()
                            && prior.target_path() == file.target_path()
                            && prior.permissions() == file.permissions()
                    })
                })
            {
                return Err(definitive_failure());
            }
            for prior in &mut applied.project.projections.files {
                if let Some(file) = files
                    .iter()
                    .find(|file| file.projection_id() == prior.projection_id())
                {
                    *prior = file.clone();
                }
            }
            validate_prepared_projections(
                &applied.project.configuration,
                &applied.project.projections,
                &applied.project.plan_fingerprint,
                applied.project.authentication.as_ref(),
            )
            .map_err(|_| definitive_failure())?;
            let resources = self.inspect(request, environment.resources.clone())?;
            if !resources.running() || !realization.accepts_resources(&resources) {
                return Err(definitive_failure());
            }
            self.provider
                .publish_generated(&resources, files.clone())
                .map_err(|failure| RuntimeBackendFailure {
                    retryable: failure.retryable,
                    may_have_mutated: true,
                })?;
            crate::project::write(&path, &applied).map_err(|_| uncertain_failure())?;
            return Ok(observation(
                &environment,
                recorded.app_server_process_generation,
            ));
        }
        if request.operation != RuntimeControllerOperation::RefreshAuthentication {
            return Err(definitive_failure());
        }
        let (snapshot, follow) = match input {
            MaintenanceInput::Authentication(snapshot) => (snapshot, None),
            MaintenanceInput::FollowLiveAuthentication {
                request: admitted,
                process_generation,
                idle_activity,
            } if &admitted == request
                && process_generation == recorded.app_server_process_generation =>
            {
                (None, Some(idle_activity))
            }
            _ => return Err(definitive_failure()),
        };
        let delivery = configured_authentication_delivery(&applied.project.configuration)
            .map_err(|_| definitive_failure())?
            .ok_or_else(definitive_failure)?;
        if (delivery == AuthenticationDelivery::Copy) != snapshot.is_some() {
            return Err(definitive_failure());
        }
        validate_prepared_projections(
            &applied.project.configuration,
            &applied.project.projections,
            &applied.project.plan_fingerprint,
            snapshot.as_ref(),
        )
        .map_err(|_| definitive_failure())?;
        let resources = self.inspect(request, environment.resources.clone())?;
        if !resources.running() || !realization.accepts_resources(&resources) {
            return Err(definitive_failure());
        }
        // This may be replay of an admitted transition after a lost response.
        // A transient process observation cannot prove that it made no change.
        let process = self
            .discover_registered_app_server(&resources, &environment.readiness)
            .map_err(|failure| {
                if follow.is_some() {
                    uncertain_failure()
                } else {
                    failure
                }
            })?;
        let target_generation = recorded
            .app_server_process_generation
            .checked_add(1)
            .ok_or_else(definitive_failure)?;
        if process
            .as_ref()
            .is_some_and(|process| process.process_generation > target_generation)
        {
            return Err(definitive_failure());
        }
        // A process at the target generation proves that publication and restart
        // already completed under this serialized journal intent.
        let resumed = process
            .as_ref()
            .is_some_and(|process| process.process_generation == target_generation);
        if let (Some(expected_activity), Some(current)) = (&follow, &process)
            && !resumed
        {
            let current_selection = crate::live_auth::matches(
                self.provider.as_mut(),
                &resources,
                current,
                &applied.project.plan,
                &self.state.target,
                &request.idempotency_key,
                crate::live_auth::view(&applied.project.projections.mounts).is_some(),
            );
            if current_selection != Some(false)
                || crate::codex_live_update::observe(self.provider.as_mut(), &resources, current)
                    .ok()
                    .is_none_or(|activity| activity.fingerprint != *expected_activity)
            {
                return Ok(observation(&environment, current.process_generation));
            }
        }
        let unchanged = !resumed
            && if let Some(snapshot) = &snapshot {
                self.provider
                    .authentication_matches(&resources, snapshot)
                    .map_err(|_| definitive_failure())?
            } else {
                false
            };
        let generation = if unchanged {
            process
                .as_ref()
                .map(|process| process.process_generation)
                .unwrap_or(target_generation)
        } else {
            target_generation
        };
        if !resumed && !unchanged {
            if environment.readiness.radio_authorized_public_key.is_some() {
                fence_hub_environment(
                    self.provider.as_mut(),
                    &recorded.project_id,
                    &recorded.environment_id,
                    recorded.environment_generation,
                    &request.idempotency_key,
                )
                .map_err(|_| unavailable_failure())?;
            }
            if let Some(process) = process {
                let stop = environment
                    .readiness
                    .app_server_request(resources.clone(), process.process_generation)
                    .map_err(|_| definitive_failure())?;
                let plan = self
                    .environment_plan(&resources)
                    .map_err(|_| definitive_failure())?;
                let effect = RuntimeEffect::new(&request.idempotency_key, "stop-app-server", &plan)
                    .map_err(|_| definitive_failure())?;
                let response = self
                    .provider
                    .stop_app_server(&effect, stop)
                    .map_err(runtime_effect_failure)?;
                let stopped = accept_effect_result(
                    &effect,
                    &self.state.target,
                    &resources,
                    ProviderOperation::Reconcile,
                    response,
                )?;
                if stopped.running
                    || !environment.readiness.matches_process_identity(
                        &resources,
                        &stopped,
                        process.process_generation,
                    )
                {
                    return Err(uncertain_failure());
                }
            }
            if let Some(snapshot) = snapshot.clone() {
                self.provider
                    .publish_authentication(&resources, snapshot)
                    .map_err(|_| uncertain_failure())?;
            }
        }
        let readiness = self
            .restore_registered_readiness(
                request,
                &resources,
                &environment.readiness,
                recorded.environment_generation,
                generation,
            )
            .map_err(|_| uncertain_failure())?;
        if readiness.radio_authorized_public_key.is_some() {
            refresh_hub_environment(
                self.provider.as_mut(),
                &resources,
                recorded.environment_generation,
                &readiness,
                &realization.plan_fingerprint,
            )
            .map_err(|_| uncertain_failure())?;
        }
        // Readiness verifies the owned successor and its client connections.
        // Commit that physical generation even when the source changes again
        // during startup. The independent survey compares the serving account
        // with the latest complete file before deciding on another activation.
        if let Some(snapshot) = snapshot {
            environment.authentication_source_version = Some(snapshot.source_version().clone());
            applied.project.authentication = Some(snapshot);
            crate::project::write(&path, &applied).map_err(|_| uncertain_failure())?;
        }
        environment.resources = resources;
        environment.readiness = readiness;
        let result = observation(&environment, generation);
        let mut next = self.state.clone();
        next.environments
            .insert(recorded.environment_id.clone(), environment);
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(result)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(
    tag = "kind",
    content = "input",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
enum MaintenanceInput {
    CodexUpdate(crate::codex_update::PreparedCodexUpdate),
    CodexLiveUpdate(Box<CodexLiveMaintenance>),
    CodexRestore {
        request: RuntimeControllerRequest,
        runtime: crate::CodexRuntimeIdentity,
        process_generation: u64,
    },
    Authentication(Option<AuthenticationSnapshot>),
    FollowLiveAuthentication {
        request: RuntimeControllerRequest,
        process_generation: u64,
        idle_activity: Digest,
    },
    Generated {
        configuration_digest: Digest,
        files: Vec<spacesuit_core::projections::ProjectionFile>,
    },
}

impl MaintenanceInput {
    fn resumable_request(&self) -> Option<&RuntimeControllerRequest> {
        match self {
            Self::FollowLiveAuthentication { request, .. } => Some(request),
            _ => self.live_request(),
        }
    }

    fn live_request(&self) -> Option<&RuntimeControllerRequest> {
        match self {
            Self::CodexLiveUpdate(input) => Some(&input.request),
            Self::CodexRestore { request, .. } => Some(request),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CodexLiveMaintenance {
    request: RuntimeControllerRequest,
    activation: crate::codex_live_update::Activation,
}

fn live_policy(project: &PreparedProject, manual: bool) -> Result<Digest, HostControlError> {
    Digest::of_json(&serde_json::json!({
        "configuration":project.configuration.configuration_digest(), "manual":manual,
    }))
    .map_err(|_| HostControlError::provider_contract_mismatch())
}

fn maintenance_input_path(root: &Path, key: &Id) -> PathBuf {
    let digest = Digest::of_text(key.as_str());
    root.join(format!("maintenance-{}.json", &digest.as_str()[7..39]))
}

fn maintenance_input_digest(input: &MaintenanceInput) -> Result<Digest, HostControlError> {
    let bytes = zeroize::Zeroizing::new(
        serde_json::to_vec(input).map_err(|_| HostControlError::provider_contract_mismatch())?,
    );
    Ok(Digest::of_bytes(&bytes))
}

fn hub_admin<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    action: &str,
    body: &serde_json::Value,
) -> Result<serde_json::Value, HostControlError> {
    provider.hub_request(
        spacesuit_core::backend::RuntimeHubAccess::Reconcile,
        action,
        body.clone(),
    )
}

/// Select the exact Hub route owned by this Controller environment. A route
/// may lag a completed compute replacement, but cannot describe a future one.
fn owned_hub_route<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    project: &Id,
    environment: &Id,
    generation: u64,
) -> Result<Option<serde_json::Value>, HostControlError> {
    let result = hub_admin(
        provider,
        "get-environment",
        &serde_json::json!({"environmentId": environment}),
    )?;
    if result["ok"] != true || result["result"]["kind"] != "environment-route" {
        return Err(HostControlError::backend_rejected(
            "Hub route observation failed",
        ));
    }
    let route = result["result"]
        .get("route")
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if route.is_null() {
        return Ok(None);
    }
    if route["projectId"].as_str() != Some(project.as_str())
        || route["environmentId"].as_str() != Some(environment.as_str())
        || !route["environmentGeneration"]
            .as_u64()
            .is_some_and(|observed| observed > 0 && observed <= generation)
    {
        return Err(HostControlError::backend_rejected(
            "Hub route does not match the selected environment",
        ));
    }
    Ok(Some(route.clone()))
}

/// Release route I/O before stopping compute; agent completion is irrelevant.
fn fence_hub_environment<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    project: &Id,
    environment: &Id,
    generation: u64,
    request_key: &Id,
) -> Result<(), HostControlError> {
    let Some(route) = owned_hub_route(provider, project, environment, generation)? else {
        return Ok(());
    };
    let route_generation = route["routeGeneration"]
        .as_u64()
        .filter(|generation| *generation > 0)
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let body = serde_json::json!({
        "projectId": project, "environmentId": environment,
        "expectedRouteGeneration": route_generation,
        "expectedEnvironmentGeneration": route["environmentGeneration"],
        "runtimeRequestId": request_key,
    });
    // Same bounded route-I/O grace period as the existing native stop path.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(150);
    let mut delay = std::time::Duration::from_millis(25);
    loop {
        let result = hub_admin(provider, "mark-environment-unavailable", &body)?;
        if result["ok"] == true
            && result["result"]["kind"] == "accepted"
            && result["result"]["action"] == "mark-environment-unavailable"
        {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        if result["error"]["code"] != "HUB_BUSY" || remaining.is_zero() {
            return Err(HostControlError::backend_rejected(
                "Hub route I/O could not be released",
            ));
        }
        std::thread::sleep(delay.min(remaining));
        delay = delay
            .saturating_mul(2)
            .min(std::time::Duration::from_secs(1));
    }
}

fn remove_hub_environment<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    project: &Id,
    environment: &Id,
    generation: u64,
) -> Result<(), HostControlError> {
    // Missing route also means its credential cleanup has completed.
    let Some(route) = owned_hub_route(provider, project, environment, generation)? else {
        return Ok(());
    };
    let credential = Id::new(
        route["session"]["credentialRef"]
            .as_str()
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .to_owned(),
    )?;
    let route_generation = route["routeGeneration"]
        .as_u64()
        .filter(|value| *value > 0)
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let result = hub_admin(
        provider,
        "unregister-environment",
        &serde_json::json!({
            "projectId": project, "environmentId": environment,
            "expectedRouteGeneration": route_generation,
            "expectedEnvironmentGeneration": route["environmentGeneration"],
            "expectedCredentialRef": credential,
        }),
    )?;
    if result["ok"] != true
        || result["result"]["kind"] != "accepted"
        || result["result"]["action"] != "unregister-environment"
    {
        return Err(HostControlError::backend_rejected(
            "Hub environment cleanup did not complete",
        ));
    }
    Ok(())
}

/// Read the same project, plan, session and private endpoint before comparing
/// generations. Only verified owner work may publish the returned route.
fn retained_hub_route<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    generation: u64,
    readiness: &EnvironmentReadinessRegistration,
    plan: &Digest,
) -> Result<(serde_json::Value, bool), HostControlError> {
    let route = owned_hub_route(
        provider,
        resources.project_id(),
        resources.environment_id(),
        generation,
    )?
    .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let endpoint = resources.radio_ssh_endpoint()?;
    if route["appServerInstanceId"].as_str() != Some(readiness.app_server_instance_id.as_str())
        || route["planFingerprint"].as_str() != Some(plan.as_str())
        || route["session"]["host"].as_str() != Some(endpoint.host.as_str())
        || route["session"]["port"].as_u64() != Some(u64::from(endpoint.port))
        || route["session"]["user"].as_str() != Some(endpoint.runtime_user.as_str())
        || route["sessionName"]
            .as_str()
            .is_some_and(|name| name != resources.environment_instance_id().as_str())
        || route["routeGeneration"]
            .as_u64()
            .is_none_or(|value| value == 0)
    {
        return Err(HostControlError::provider_contract_mismatch());
    }
    let process = route["appServerProcessGeneration"]
        .as_u64()
        .filter(|value| *value > 0 && *value <= readiness.app_server_process_generation)
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    let stale = route["environmentGeneration"].as_u64() != Some(generation)
        || process != readiness.app_server_process_generation
        || route["sessionName"].is_null();
    Ok((route, stale))
}

fn refresh_hub_environment<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    generation: u64,
    readiness: &EnvironmentReadinessRegistration,
    plan: &Digest,
) -> Result<(), HostControlError> {
    let (mut route, stale) = retained_hub_route(provider, resources, generation, readiness, plan)?;
    let previous = route["routeGeneration"]
        .as_u64()
        .ok_or_else(HostControlError::provider_contract_mismatch)?;
    if stale {
        route["routeGeneration"] = previous
            .checked_add(1)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .into();
        route["environmentGeneration"] = generation.into();
        route["appServerProcessGeneration"] = readiness.app_server_process_generation.into();
    }
    route["sessionName"] = serde_json::json!(resources.environment_instance_id());
    let result = hub_admin(
        provider,
        "register-environment",
        &serde_json::json!({"expectedRouteGeneration": previous, "route": route}),
    )?;
    if result["ok"] != true
        || result["result"]["kind"] != "accepted"
        || result["result"]["action"] != "register-environment"
    {
        return Err(HostControlError::backend_rejected(
            "Hub route registration did not complete",
        ));
    }
    Ok(())
}

fn register_launch_in_hub<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    receipt: &FreshReceipt,
    session_name: &EnvironmentInstanceId,
) -> Result<(), HostControlError> {
    let mut requests = vec![(
        "register-environment",
        serde_json::json!({"receipt": receipt, "sessionName": session_name}),
    )];
    if session_name.is_default() {
        requests.push((
            "set-default-environment",
            serde_json::json!({
                "projectId": receipt.project_id, "environmentId": receipt.environment_id,
            }),
        ));
    }
    for (action, body) in requests {
        let result = hub_admin(provider, action, &body)?;
        if result["ok"] != true
            || result["result"]["kind"] != "accepted"
            || result["result"]["action"] != action
        {
            return Err(HostControlError::backend_rejected(
                "Hub environment attachment did not complete",
            ));
        }
    }
    Ok(())
}

/// One lifecycle service used by the Controller executable for either provider.
pub struct RuntimeControllerService<R: RuntimeResources = DockerResourceSet> {
    controller: RuntimeController,
    backend: SharedRuntimeBackend<R>,
    // Derived public metadata only. Keep credential-bearing project files out
    // of frequent health publication reads.
    projects: BTreeMap<Id, RuntimeProjectCapability>,
    package_worker: crate::codex_preparation::PackageWorker,
    live_worker: crate::codex_live_update::Worker<R>,
    recovery_worker: Option<std::sync::mpsc::Receiver<RecoverySurvey<R>>>,
    protection_worker: Option<std::sync::mpsc::Receiver<EnvironmentRecoveryResult<R>>>,
}

struct RecoveryEnvironment<R: RuntimeResources> {
    target: R::Target,
    plan: Digest,
    profile: RegisteredEnvironmentProfile,
    recorded: RuntimeEnvironmentRecord,
    environment: RuntimeEnvironmentState<R>,
    request: RuntimeControllerRequest,
}

fn idle_changed_account<R: RuntimeResources>(
    provider: &mut dyn RuntimeProvider<ResourceSet = R>,
    captured: &RecoveryEnvironment<R>,
    plan: &ResolvedPlan,
    mount: Option<&spacesuit_core::projections::ProjectionMount>,
) -> Option<Digest> {
    let resources = &captured.environment.resources;
    let readiness = &captured.environment.readiness;
    if let Some(mount) = mount {
        provider.publish_live_auth_view(resources, mount).ok()?;
        crate::live_auth::install_link(
            provider,
            resources,
            plan,
            &captured.request.idempotency_key,
        )
        .ok()?;
    }
    let process = provider
        .discover_app_server(
            resources,
            &readiness.app_server_instance_id,
            &readiness.app_server_runtime_digest,
        )
        .ok()??;
    if !readiness.matches_process(
        resources,
        &process,
        captured.recorded.app_server_process_generation,
    ) || crate::live_auth::matches(
        provider,
        resources,
        &process,
        plan,
        &captured.target,
        &captured.request.idempotency_key,
        mount.is_some(),
    ) != Some(false)
    {
        return None;
    }
    crate::codex_live_update::observe(provider, resources, &process)
        .ok()
        .map(|activity| activity.fingerprint)
}

type EnvironmentRecoveryResult<R> = (
    RecoveryEnvironment<R>,
    Result<spacesuit_core::backend::RuntimeRecoveryObservation<R>, ProviderFailure>,
);
type CompletedRuntimeLaunch<R> = (FreshReceipt, Option<LaunchedEnvironment<R>>);

enum RecoveryStage<R: RuntimeResources> {
    LiveAccountChanged(RecoveryEnvironment<R>, Digest),
    Detection(RecoveryEnvironment<R>, Result<bool, ProviderFailure>),
    Validation(EnvironmentRecoveryResult<R>),
}

struct RecoverySurvey<R: RuntimeResources> {
    environment: Option<RecoveryStage<R>>,
    collaboration: Option<(
        collaboration::RecoveryCheck,
        Result<serde_json::Value, HostControlError>,
    )>,
}

impl<R: RuntimeResources> RuntimeControllerService<R> {
    /// The worker can discover and download, but only this owner publishes a
    /// candidate. It has no handle to a serving environment or lifecycle lock.
    pub fn tick_codex_preparation(&mut self, now: u64) -> Result<(), HostControlError> {
        use crate::codex_preparation::{self, CodexUpdatePhase, PreparationEvent};
        let root = codex_preparation::cache_root(&self.backend.store.root);
        if let Some(retired) = self.backend.state.codex_preparation.retired.clone() {
            codex_preparation::remove_archive(&root, &retired)?;
            self.backend.state.codex_preparation.retired = None;
            self.backend.store.save(&self.backend.state)?;
        }
        if let Some(event) = self.package_worker.poll() {
            match event {
                PreparationEvent::Available(release) => {
                    self.backend.state.codex_preparation.available = Some(release);
                    self.backend.state.codex_preparation.phase = CodexUpdatePhase::Available;
                }
                PreparationEvent::Downloading => {
                    self.backend.state.codex_preparation.phase = CodexUpdatePhase::Downloading;
                }
                PreparationEvent::Ready {
                    release,
                    downloaded,
                } => {
                    let discarded = match self.backend.state.codex_preparation.reserve(&release) {
                        Ok(discarded) => discarded,
                        Err(_) => {
                            codex_preparation::remove_partial(&root)?;
                            self.backend.state.codex_preparation.phase = CodexUpdatePhase::Deferred;
                            self.backend.state.codex_preparation.reason = Some("package retention capacity is full while admitted work still requires both retained packages".to_owned());
                            self.backend.store.save(&self.backend.state)?;
                            return Ok(());
                        }
                    };
                    self.backend.store.save(&self.backend.state)?;
                    if let Some(discarded) = discarded {
                        codex_preparation::remove_archive(&root, &discarded)?;
                        self.backend.state.codex_preparation.retired = None;
                    }
                    if downloaded {
                        codex_preparation::publish_archive(&root, &release)?;
                    }
                    self.backend.state.codex_preparation.staged(release);
                }
                PreparationEvent::Failed(reason) => {
                    codex_preparation::remove_partial(&root)?;
                    self.backend.state.codex_preparation.fail(reason);
                }
            }
            self.backend.store.save(&self.backend.state)?;
        }
        if !self.package_worker.busy()
            && self
                .backend
                .state
                .codex_preparation
                .due(now, self.package_worker.interval())
        {
            self.backend.state.codex_preparation.begin(now);
            for environment in self.backend.state.environments.values_mut() {
                environment.codex_live.attempted = None;
            }
            self.backend.store.save(&self.backend.state)?;
            let started = (|| {
                ensure_private_directory(&root)?;
                codex_preparation::remove_partial(&root)?;
                self.package_worker.start(
                    root.clone(),
                    self.backend.provider.fork(),
                    self.backend.state.codex_preparation.retained.clone(),
                )
            })();
            if started.is_err() {
                self.backend.state.codex_preparation.fail(
                    "package preparation could not start; inspect the engine and available storage",
                );
                self.backend.store.save(&self.backend.state)?;
            }
        }
        self.tick_codex_images(&root)?;
        self.tick_codex_environments(&root, std::time::Instant::now())?;
        Ok(())
    }

    fn live_reason(&mut self, id: &Id, reason: Option<&str>) -> Result<(), HostControlError> {
        let Some(environment) = self.backend.state.environments.get_mut(id) else {
            return Ok(());
        };
        if environment.codex_live.reason.as_deref() != reason {
            environment.codex_live.reason = reason.map(str::to_owned);
            self.backend.store.save(&self.backend.state)?;
        }
        Ok(())
    }

    fn finish_manual_codex_check(&mut self, id: &Id) -> Result<(), HostControlError> {
        if !self.package_worker.busy()
            && !self.backend.state.codex_preparation.manual_check
            && let Some(environment) = self.backend.state.environments.get_mut(id)
            && environment.codex_live.manual
        {
            environment.codex_live.manual = false;
            self.backend.store.save(&self.backend.state)?;
        }
        Ok(())
    }

    fn accept_live_event(
        &mut self,
        event: crate::codex_live_update::Event<R>,
        now: std::time::Instant,
    ) -> Result<(), HostControlError> {
        use crate::codex_live_update::{Activation, WorkKind, WorkResult};
        let id = event.work.resources.environment_id();
        let Some(environment) = self.backend.state.environments.get(id).cloned() else {
            return Ok(());
        };
        if environment.codex_live.drain.is_some() {
            self.live_worker.reset(id);
            return Ok(());
        }
        let project = self.prepared_project(environment.resources.project_id())?;
        if environment.resources.primary_ownership().clone()
            != event.work.resources.primary_ownership().clone()
            || environment.resources.compute_instance_id()
                != event.work.resources.compute_instance_id()
            || live_policy(&project, environment.codex_live.manual)? != event.work.policy
            || environment.readiness != event.work.readiness
            || matches!(&event.work.kind, WorkKind::Stage(release, _)
                if self.backend.state.codex_preparation.candidate.as_ref() != Some(release))
        {
            self.live_worker.reset(id);
            return Ok(());
        }
        if event.candidate_checked
            && let WorkKind::Stage(release, _) = &event.work.kind
        {
            // A failed observation remains retryable. Once the exact serving
            // runtime has been checked, bound preparation to one attempt per
            // candidate until the next scheduled or manual check.
            self.backend
                .state
                .environments
                .get_mut(id)
                .expect("observed environment")
                .codex_live
                .attempted = Some(release.package_digest.clone());
            self.backend.store.save(&self.backend.state)?;
        }
        match event.result {
            Err(reason) => {
                self.live_worker.reset(id);
                self.live_reason(id, Some(reason))?;
            }
            Ok(WorkResult::Ineligible) => {
                self.live_worker.reset(id);
                self.live_reason(id, None)?;
                self.finish_manual_codex_check(id)?;
            }
            Ok(WorkResult::Staged(package)) => {
                self.live_worker.reset(id);
                let entry = self
                    .backend
                    .state
                    .environments
                    .get_mut(id)
                    .expect("observed environment");
                entry.codex_live.prepared = Some(package);
                entry.codex_live.reason = Some(if entry.resources.defers_runtime_activation() {
                    "verified package staged; activation is deferred until the next admitted start"
                } else {
                    "package prepared; waiting for the configured idle interval"
                }.to_owned());
                self.backend.store.save(&self.backend.state)?;
            }
            Ok(WorkResult::Notified(remaining)) => {
                if let Some(remaining) = remaining {
                    let entry = self
                        .backend
                        .state
                        .environments
                        .get_mut(id)
                        .expect("observed environment");
                    if remaining.is_empty() {
                        entry.codex_live.notice = None;
                        entry.codex_live.reason = None;
                    } else if let Some(notice) = &mut entry.codex_live.notice {
                        notice.threads = remaining;
                    }
                    self.backend.store.save(&self.backend.state)?;
                }
            }
            Ok(WorkResult::Observed(activity)) => {
                if now.saturating_duration_since(event.started) > std::time::Duration::from_secs(15)
                    || self.backend.state.pending.is_some()
                    || self.controller.pending_maintenance_input().is_some()
                {
                    self.live_worker.reset(id);
                    self.live_reason(
                        id,
                        Some(
                            "activity observation was interrupted; the idle interval will restart",
                        ),
                    )?;
                    return Ok(());
                }
                let elapsed =
                    self.live_worker
                        .idle_for(id, &event.work.policy, activity.clone(), now);
                if elapsed.as_secs() < project.configuration.codex_update_idle_seconds() {
                    self.live_reason(id, Some("waiting for the configured idle interval"))?;
                    return Ok(());
                }
                let Some(package) = environment.codex_live.prepared else {
                    self.live_worker.reset(id);
                    return Ok(());
                };
                let capability = self.controller.capability_snapshot()?;
                let Some(selected) = capability.environments.iter().find(|entry| {
                    &entry.environment_id == id && entry.running && entry.restart_supported
                }) else {
                    self.live_worker.reset(id);
                    return Ok(());
                };
                let mut nonce = [0_u8; 16];
                getrandom::getrandom(&mut nonce)
                    .map_err(|_| HostControlError::backend_failure(true))?;
                let key = Digest::of_bytes(&nonce);
                let request = RuntimeControllerRequest {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    operation: RuntimeControllerOperation::UpdateCodex,
                    runtime_id: capability.runtime_id,
                    project_id: Some(selected.project_id.clone()),
                    environment_id: id.clone(),
                    profile_generation: Some(selected.profile_generation),
                    expected_environment_generation: Some(selected.environment_generation),
                    creation_idempotency_key: None,
                    idempotency_key: Id::new(format!("codex-idle-{}", &key.as_str()[7..39]))?,
                    retain_state: None,
                };
                let activation = Activation {
                    package,
                    process: activity.process,
                    activity: activity.fingerprint,
                    threads: activity.threads,
                    policy: event.work.policy,
                };
                self.live_worker.reset(id);
                self.maintain_with_input(
                    request.clone(),
                    MaintenanceInput::CodexLiveUpdate(Box::new(CodexLiveMaintenance {
                        request,
                        activation,
                    })),
                )?;
            }
        }
        Ok(())
    }

    fn tick_codex_environments(
        &mut self,
        root: &Path,
        now: std::time::Instant,
    ) -> Result<(), HostControlError> {
        use crate::codex_live_update::{POLL_INTERVAL, Work, WorkKind};
        self.live_worker
            .retain_environments(|id| self.backend.state.environments.contains_key(id));
        if let Some(event) = self.live_worker.poll()? {
            self.accept_live_event(event, now)?;
        }
        // Resume the original durable maintenance request before generic service
        // recovery can mistake a gracefully drained listener for a crash.
        if let Some(key) = self.controller.pending_maintenance_input().cloned() {
            let input: MaintenanceInput =
                crate::project::read(&maintenance_input_path(&self.backend.store.root, &key))?;
            if let Some(request) = input.resumable_request().cloned() {
                let digest = maintenance_input_digest(&input)?;
                self.controller
                    .maintain(request, digest, &mut self.backend)?;
                self.cleanup_maintenance_inputs()?;
            }
            return Ok(());
        }
        if self.live_worker.busy()
            || self.backend.state.pending.is_some()
            || self.live_worker.next_poll.is_some_and(|next| now < next)
        {
            return Ok(());
        }
        let Some(id) = self
            .live_worker
            .next_environment(self.backend.state.environments.keys())
        else {
            return Ok(());
        };
        self.live_worker.cursor = Some(id.clone());
        self.live_worker.next_poll = Some(now + POLL_INTERVAL);
        let environment = self
            .backend
            .state
            .environments
            .get(&id)
            .cloned()
            .expect("selected environment");
        if !environment.resources.running()
            || environment.resources.defers_runtime_activation()
                && environment.resources.requires_native_lifecycle()
        {
            self.live_worker.reset(&id);
            return Ok(());
        }
        if let Some(runtime) = &environment.codex_live.restoring
            && environment.codex_live.drain.is_some()
        {
            // Older builds could close the journal after starting the new listener.
            // Reconcile the recorded physical result under its own idempotent request.
            let registered = self
                .controller
                .environment(&id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let generation = environment
                .readiness
                .app_server_process_generation
                .checked_add(1)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let binding = Digest::of_json(&serde_json::json!([
                &id,
                registered.environment_generation,
                &environment.realization_digest,
                environment.resources.compute_instance_id(),
                runtime,
                generation
            ]))
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
            let request = RuntimeControllerRequest {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                operation: RuntimeControllerOperation::UpdateCodex,
                runtime_id: registered.runtime_id.clone(),
                project_id: Some(registered.project_id.clone()),
                environment_id: id,
                profile_generation: Some(registered.profile_generation),
                expected_environment_generation: Some(registered.environment_generation),
                creation_idempotency_key: None,
                idempotency_key: Id::new(format!("codex-restore-{}", &binding.as_str()[7..39]))?,
                retain_state: None,
            };
            self.maintain_with_input(
                request.clone(),
                MaintenanceInput::CodexRestore {
                    request,
                    runtime: runtime.clone(),
                    process_generation: generation,
                },
            )?;
            return Ok(());
        }
        let project = match self.prepared_project(environment.resources.project_id()) {
            Ok(project) => project,
            Err(_) => {
                self.live_worker.reset(&id);
                return Ok(());
            }
        };
        let policy = live_policy(&project, environment.codex_live.manual)?;
        let enabled =
            project.configuration.codex_auto_update_enabled() || environment.codex_live.manual;
        if environment.codex_live.notice.is_none()
            && (!enabled
                || project.configuration.codex_update_on_start()
                    && !environment.resources.defers_runtime_activation())
        {
            self.live_worker.reset(&id);
            return Ok(());
        }
        let kind = if let Some(notice) = environment.codex_live.notice {
            self.live_worker.reset(&id);
            WorkKind::Notice(notice)
        } else {
            let Some(release) = self.backend.state.codex_preparation.candidate.clone() else {
                self.live_worker.reset(&id);
                return Ok(());
            };
            if environment.readiness.app_server_runtime_digest == release.package_digest {
                self.live_worker.reset(&id);
                self.finish_manual_codex_check(&id)?;
                return Ok(());
            }
            if environment
                .codex_live
                .prepared
                .as_ref()
                .is_some_and(|prepared| {
                    prepared.release == release
                        && prepared.current.runtime_digest
                            == environment.readiness.app_server_runtime_digest
                })
            {
                if environment.resources.defers_runtime_activation() {
                    self.live_worker.reset(&id);
                    return self.live_reason(&id, Some("verified package staged; activation is deferred until the next admitted start"));
                }
                WorkKind::Observe
            } else {
                self.live_worker.reset(&id);
                if environment.codex_live.attempted.as_ref() == Some(&release.package_digest) {
                    return Ok(());
                }
                WorkKind::Stage(release, root.to_owned())
            }
        };
        self.live_worker.start(
            self.backend.provider.fork(),
            Work {
                resources: environment.resources,
                readiness: environment.readiness,
                policy,
                kind,
            },
        )
    }

    fn tick_codex_images(&mut self, root: &Path) -> Result<(), HostControlError> {
        use crate::codex_image_job::CodexImageJob;
        if let Some(event) = self.package_worker.poll_image() {
            match event.result {
                Ok(Some(result))
                    if self.backend.state.codex_preparation.image_pending.as_ref()
                        == Some(&result.input) =>
                {
                    self.backend.state.codex_preparation.images.push(result);
                    self.backend.state.codex_preparation.image_reason = None;
                }
                Ok(None) if self.backend.state.codex_preparation.image_cleanup.is_some() => {
                    let removed = self
                        .backend
                        .state
                        .codex_preparation
                        .image_cleanup
                        .as_ref()
                        .expect("checked cleanup");
                    let image = removed.image.clone();
                    self.backend
                        .state
                        .codex_preparation
                        .images
                        .retain(|result| result.image != image);
                    self.backend.state.codex_preparation.image_reason = None;
                }
                Ok(_) => {
                    self.backend.state.codex_preparation.image_reason =
                        Some("optional builder returned a different input identity".to_owned())
                }
                Err(reason) => {
                    self.backend.state.codex_preparation.image_reason = Some(reason.to_owned())
                }
            }
            if event.cleanup_complete {
                self.backend.state.codex_preparation.image_pending = None;
                self.backend.state.codex_preparation.image_cleanup = None;
            }
            self.backend.store.save(&self.backend.state)?;
        }
        // A lost engine response keeps its lease. Retry recovery at most once
        // per admitted check, including a manual check, even if builds are disabled.
        if !self.package_worker.image_busy() {
            if let Some(pending) = self.backend.state.codex_preparation.image_pending.clone() {
                let identity = pending.identity()?;
                let state = &mut self.backend.state.codex_preparation;
                if state.image_attempts.len() < 128 && state.image_attempts.insert(identity) {
                    self.backend.store.save(&self.backend.state)?;
                    self.package_worker.recover_image(pending)?;
                }
            } else if let Some(cleanup) = self.backend.state.codex_preparation.image_cleanup.clone()
            {
                let state = &mut self.backend.state.codex_preparation;
                if state.image_cleanup_attempts.len() < 128
                    && state.image_cleanup_attempts.insert(cleanup.image.clone())
                {
                    self.backend.store.save(&self.backend.state)?;
                    self.package_worker.cleanup_image(cleanup)?;
                }
            }
        }
        if self.package_worker.builder.is_none()
            || self.package_worker.image_busy()
            || self.package_worker.busy()
            || self.backend.state.codex_preparation.image_pending.is_some()
            || self.backend.state.codex_preparation.image_cleanup.is_some()
            || self.package_worker.policies.is_empty()
        {
            return Ok(());
        }
        let Some(release) = self.backend.state.codex_preparation.candidate.clone() else {
            return Ok(());
        };
        let state = &self.backend.state.codex_preparation;
        let mut selected = None;
        for parent in self.package_worker.image_parents.values() {
            let request = CodexImageJob {
                parent: parent.digest(),
                release: release.release.clone(),
                architecture: release.architecture,
                package_digest: release.package_digest.clone(),
                recipe_version: 1,
            };
            if !state.image_attempts.contains(&request.identity()?)
                && !state.images.iter().any(|result| result.input == request)
            {
                selected = Some(request);
                break;
            }
        }
        if let Some(request) =
            selected.filter(|_| state.images.len() < 128 && state.image_attempts.len() < 128)
        {
            self.backend
                .state
                .codex_preparation
                .image_attempts
                .insert(request.identity()?);
            self.backend.state.codex_preparation.image_pending = Some(request.clone());
            self.backend.store.save(&self.backend.state)?;
            if self
                .package_worker
                .start_image(root.to_path_buf(), release, request)
                .is_err()
            {
                self.backend.state.codex_preparation.image_pending = None;
                self.backend.state.codex_preparation.image_reason =
                    Some("optional image preparation could not start".to_owned());
                self.backend.store.save(&self.backend.state)?;
            }
        } else {
            let protected = self
                .package_worker
                .baselines
                .values()
                .cloned()
                .chain(
                    self.backend
                        .state
                        .environments
                        .values()
                        .map(|environment| environment.resources.image().clone().digest()),
                )
                .chain(
                    state
                        .launches
                        .values()
                        .map(|selected| selected.image.digest()),
                )
                .collect::<std::collections::BTreeSet<_>>();
            let obsolete = state
                .images
                .iter()
                .find(|result| {
                    let needed_for_creation = self
                        .package_worker
                        .baselines
                        .values()
                        .any(|parent| parent == &result.input.parent)
                        && result.input.package_digest == release.package_digest;
                    !protected.contains(&result.image)
                        && !state.image_cleanup_attempts.contains(&result.image)
                        && !needed_for_creation
                })
                .cloned();
            if let Some(obsolete) = obsolete.filter(|_| state.image_cleanup_attempts.len() < 128) {
                self.backend
                    .state
                    .codex_preparation
                    .image_cleanup_attempts
                    .insert(obsolete.image.clone());
                self.backend.state.codex_preparation.image_cleanup = Some(obsolete.clone());
                self.backend.store.save(&self.backend.state)?;
                if self.package_worker.cleanup_image(obsolete).is_err() {
                    self.backend.state.codex_preparation.image_cleanup = None;
                    self.backend.state.codex_preparation.image_reason =
                        Some("optional image cleanup could not start".to_owned());
                    self.backend.store.save(&self.backend.state)?;
                }
            }
        }
        Ok(())
    }

    pub fn codex_update_status(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<crate::CodexUpdateStatus, HostControlError> {
        use crate::codex_preparation::CodexUpdatePhase;
        let project = self.prepared_project(project_id)?;
        let current_release = self
            .environment_connection(project_id, environment_id)
            .ok()
            .map(|environment| environment.runtime.release)
            .or_else(|| {
                self.backend
                    .state
                    .environments
                    .get(environment_id)
                    .filter(|entry| entry.resources.project_id() == project_id)
                    .and_then(|entry| {
                        entry
                            .last_launch_codex_update
                            .as_ref()
                            .map(|result| result.release.clone())
                    })
            });
        let state = &self.backend.state.codex_preparation;
        let enabled = project.configuration.codex_auto_update_enabled();
        let staged = state.candidate.is_some()
            && matches!(
                state.phase,
                CodexUpdatePhase::Staged | CodexUpdatePhase::Deferred
            );
        let current = current_release
            .as_ref()
            .zip(state.available.as_ref().or(state.candidate.as_ref()))
            .is_some_and(|(current, candidate)| {
                crate::codex_update::is_newer(&candidate.release, current) == Some(false)
            });
        let applied = current
            && self
                .backend
                .state
                .environments
                .get(environment_id)
                .filter(|entry| entry.resources.project_id() == project_id)
                .and_then(|entry| entry.last_launch_codex_update.as_ref())
                .is_some_and(|result| {
                    result.disposition == crate::codex_update::CodexUpdateDisposition::Updated
                        && Some(&result.release) == current_release.as_ref()
                });
        let manual = self
            .backend
            .state
            .environments
            .get(environment_id)
            .filter(|entry| entry.resources.project_id() == project_id)
            .is_some_and(|entry| entry.codex_live.manual);
        let reason = if staged && !current && !enabled && !manual {
            Some("automatic updates are disabled for this project".to_owned())
        } else if state.reason.is_some() {
            state.reason.clone()
        } else if staged
            && !current
            && self
                .backend
                .state
                .environments
                .get(environment_id)
                .is_some_and(|entry| entry.resources.defers_runtime_activation())
        {
            Some(
                if self.backend.state.environments[environment_id]
                    .resources
                    .requires_native_lifecycle()
                {
                    "Codex activation requires native network admission"
                } else {
                    "Codex activation is deferred until the next admitted start"
                }
                .to_owned(),
            )
        } else if staged && current {
            self.backend.state.environments.get(environment_id)
                .and_then(|entry| entry.codex_live.notice.as_ref().map(|_| {
                    entry.codex_live.reason.clone().unwrap_or_else(|| "Codex was updated; its completion notice is awaiting an idle conversation".to_owned())
                }))
        } else if staged && project.configuration.codex_update_on_start() {
            Some("a verified package is staged for the next admitted start".to_owned())
        } else if staged {
            self.backend
                .state
                .environments
                .get(environment_id)
                .and_then(|entry| entry.codex_live.reason.clone())
                .or_else(|| Some("preparing for the configured idle interval".to_owned()))
        } else {
            state.reason.clone()
        };
        Ok(crate::CodexUpdateStatus {
            phase: if staged && applied {
                CodexUpdatePhase::Applied
            } else if staged && current {
                CodexUpdatePhase::Current
            } else if staged {
                CodexUpdatePhase::Deferred
            } else {
                state.phase
            },
            current_release,
            available_release: state
                .available
                .as_ref()
                .or(state.candidate.as_ref())
                .map(|release| release.release.clone()),
            reason,
            next_check_unix: if enabled {
                state.last_check.map(|last| {
                    last.saturating_add(
                        self.package_worker
                            .interval()
                            .unwrap_or_else(|| project.configuration.codex_update_interval_hours())
                            * 3600,
                    )
                })
            } else {
                None
            },
            image: if self.package_worker.builder.is_none() {
                "optional builder is not configured".to_owned()
            } else if !enabled {
                "automatic image refresh is disabled for this project".to_owned()
            } else if !project.codex_image_refresh_allowed {
                "the configured image is fixed; automatic image refresh is not eligible".to_owned()
            } else if let Some(reason) = &state.image_reason {
                reason.clone()
            } else if state.image_pending.is_some() {
                "preparing an immutable image".to_owned()
            } else if state.image_cleanup.is_some() {
                "removing an unused owned image".to_owned()
            } else if state.images.len() >= 128 {
                "image retention capacity is full; unused owned images require cleanup".to_owned()
            } else {
                format!("{} verified image variants available", state.images.len())
            },
        })
    }

    pub fn check_project_name(
        &self,
        project_id: &Id,
        identity: &crate::DevContainerAttachIdentity,
    ) -> Result<(), HostControlError> {
        crate::DevContainerAttachIdentity::from_label_values(
            identity.local_folder().to_owned(),
            identity.config_file().to_owned(),
        )?;
        let path = self
            .backend
            .store
            .root
            .join("projects")
            .join(format!("{project_id}.json"));
        if path.try_exists().map_err(|error| storage_failure(&error))?
            && self
                .prepared_project(project_id)?
                .dev_container_attach
                .local_folder()
                != identity.local_folder()
        {
            return Err(project_name_conflict());
        }
        Ok(())
    }

    fn check_image_cleanup(&self, image: &crate::ContainerImage) -> Result<(), HostControlError> {
        if self
            .backend
            .state
            .codex_preparation
            .image_cleanup
            .as_ref()
            .is_some_and(|cleanup| cleanup.image == image.digest())
        {
            return Err(HostControlError::backend_rejected(
                "that unused image is being removed; resolve the project image again before retrying",
            ));
        }
        Ok(())
    }

    /// Registration owns a single complete definition. Replacing it never
    /// mutates an existing environment or its retained prepared inputs.
    pub fn register_project(
        &mut self,
        project: PreparedProject,
    ) -> Result<FreshTemplateCapability, HostControlError> {
        let runtime = self.controller.capability_snapshot()?.runtime_id;
        project.validate(&runtime, &self.backend.state.target)?;
        self.check_image_cleanup(&project.image)?;
        self.check_project_name(
            &Id::new(project.configuration.project_id())?,
            &project.dev_container_attach,
        )?;
        let quota = self.installation_quota();
        if project.project_quota.max_environments > quota.max_environments
            || project.project_quota.max_running_environments > quota.max_running_environments
        {
            return Err(HostControlError::invalid(
                "project quota exceeds installation quota",
            ));
        }
        let capability = project.capability()?;
        let root = self.backend.store.root.join("projects");
        ensure_private_directory(&root)?;
        let path = root.join(format!("{}.json", capability.project_id));
        if !path.exists() && self.registered_projects()?.len() >= 64 {
            return Err(HostControlError::invalid(
                "registered project capacity is full",
            ));
        }
        crate::project::write(&path, &project)?;
        self.package_worker.register(&project)?;
        self.projects.insert(
            capability.project_id.clone(),
            project.runtime_capability(&self.backend.state.target)?,
        );
        Ok(capability)
    }

    pub fn prepared_project(&self, project_id: &Id) -> Result<PreparedProject, HostControlError> {
        self.backend.prepared_project(
            &self.controller.capability_snapshot()?.runtime_id,
            project_id,
        )
    }

    fn saved_prepared_project(
        &self,
        project_id: &Id,
    ) -> Result<Option<PreparedProject>, HostControlError> {
        let path = self
            .backend
            .store
            .root
            .join("projects")
            .join(format!("{project_id}.json"));
        path.try_exists()
            .map_err(|error| storage_failure(&error))?
            .then(|| self.prepared_project(project_id))
            .transpose()
    }

    fn applied_project(
        &self,
        project_id: &Id,
        instance: &EnvironmentInstanceId,
    ) -> Result<Option<PreparedProject>, HostControlError> {
        let environment_id =
            spacesuit_core::environment::derive_environment_id(project_id.as_str(), instance)
                .map_err(|error| HostControlError::invalid(error.to_string()))?;
        let path = self
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{environment_id}.json"));
        if !path.try_exists().map_err(|error| storage_failure(&error))? {
            return Ok(None);
        }
        let applied: crate::PreparedLaunch = crate::project::read(&path)?;
        applied.validate(
            &self.controller.capability_snapshot()?.runtime_id,
            &self.backend.state.target,
        )?;
        if applied.environment_instance != *instance
            || applied.project.configuration.project_id() != project_id.as_str()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(Some(applied.project))
    }

    /// Resolve only existing accepted inputs; the reference grants no effects.
    pub fn registered_launch_project(
        &self,
        project_id: &Id,
        instance: &EnvironmentInstanceId,
        reference: Option<&Id>,
    ) -> Result<PreparedProject, HostControlError> {
        let Some(reference) = reference else {
            return self.prepared_project(project_id);
        };
        let saved = self.saved_prepared_project(project_id)?;
        if let Some(saved) = &saved
            && saved.prepared_input_reference.as_ref() == Some(reference)
        {
            return Ok(saved.clone());
        }
        let applied = self
            .applied_project(project_id, instance)?
            .filter(|applied| {
                applied.prepared_input_reference.as_ref() == Some(reference)
                    && !applied.configuration.project_registration_auto_update()
            })
            .ok_or_else(|| HostControlError::invalid("accepted prepared inputs are unavailable"))?;
        if saved
            .as_ref()
            .is_some_and(|saved| applied.dev_container_attach != saved.dev_container_attach)
        {
            return Err(project_name_conflict());
        }
        Ok(applied)
    }

    #[allow(clippy::too_many_arguments)] // One closed private comparison request.
    pub fn compare_prepared_inputs(
        &mut self,
        runtime_id: Id,
        project_id: Id,
        instance: EnvironmentInstanceId,
        identity: crate::DevContainerAttachIdentity,
        auto_update: bool,
        desktop_public_key: Option<String>,
        _prepared_input_reference: Option<Id>,
        current: spacesuit_core::projections::CurrentProjectionInputs,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        self.validate_input_selection_context(&runtime_id, desktop_public_key.as_deref())?;
        let compared =
            self.compare_current_inputs(&project_id, &instance, &identity, auto_update, &current)?;
        let CurrentInputComparison::Equal {
            selected,
            applied_matches,
        } = compared
        else {
            return Ok(ControllerAdminResponse::PreparedInputsCompared {
                outcome: match compared {
                    CurrentInputComparison::Changed => PreparedInputComparisonOutcome::Changed,
                    _ => PreparedInputComparisonOutcome::Unavailable,
                },
                prepared_input_reference: None,
                connection: None,
                collaboration_configuration_required: true,
            });
        };
        let environment_id = Id::new(
            spacesuit_core::environment::derive_environment_id(project_id.as_str(), &instance)
                .map_err(|error| HostControlError::invalid(error.to_string()))?,
        )?;
        let connection = if applied_matches {
            self.launch_connection_if_available(
                &selected,
                &environment_id,
                desktop_public_key.as_deref(),
            )?
        } else {
            None
        };
        let collaboration_configuration_required = connection.is_none()
            || selected.configuration.collaboration().enabled
            || self.backend.state.collaboration.is_some();
        Ok(ControllerAdminResponse::PreparedInputsCompared {
            outcome: PreparedInputComparisonOutcome::Equal,
            prepared_input_reference: selected.prepared_input_reference,
            connection: connection.map(Box::new),
            collaboration_configuration_required,
        })
    }

    fn validate_input_selection_context(
        &self,
        runtime_id: &Id,
        desktop_public_key: Option<&str>,
    ) -> Result<(), HostControlError> {
        if runtime_id != &self.controller.capability_snapshot()?.runtime_id {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if desktop_public_key
            .is_some_and(|key| normalize_ed25519_public_key(key.as_bytes()).as_deref() != Some(key))
        {
            return Err(HostControlError::invalid(
                "desktop SSH public key is invalid",
            ));
        }
        Ok(())
    }

    fn accepted_project_inputs(
        &self,
        project_id: &Id,
        instance: &EnvironmentInstanceId,
        identity: Option<&crate::DevContainerAttachIdentity>,
    ) -> Result<(Option<PreparedProject>, Option<PreparedProject>), HostControlError> {
        if let Some(identity) = identity {
            self.check_project_name(project_id, identity)?;
        }
        let saved = self.saved_prepared_project(project_id)?;
        let applied = self.applied_project(project_id, instance)?;
        if let Some(identity) = identity
            && saved
                .iter()
                .chain(applied.iter())
                .any(|project| &project.dev_container_attach != identity)
        {
            return Err(project_name_conflict());
        }
        Ok((saved, applied))
    }

    fn compare_current_inputs(
        &self,
        project_id: &Id,
        instance: &EnvironmentInstanceId,
        identity: &crate::DevContainerAttachIdentity,
        auto_update: bool,
        current: &spacesuit_core::projections::CurrentProjectionInputs,
    ) -> Result<CurrentInputComparison, HostControlError> {
        current
            .validate()
            .map_err(|_| HostControlError::invalid("private input comparison digest is invalid"))?;
        let (saved, mut applied) =
            self.accepted_project_inputs(project_id, instance, Some(identity))?;
        let selected = if auto_update { saved } else { applied.take() };
        let Some(selected) = selected else {
            return Ok(CurrentInputComparison::Unavailable);
        };
        if selected.configuration.project_registration_auto_update() != auto_update {
            return Ok(CurrentInputComparison::Changed);
        }
        if selected.prepared_input_reference.is_none() {
            return Ok(CurrentInputComparison::Unavailable);
        }
        let selected_inputs = selected.current_inputs()?;
        let applied_inputs = if auto_update {
            applied
                .as_ref()
                .map(PreparedProject::current_inputs)
                .transpose()?
        } else {
            None
        };
        if selected_inputs.nonsecret_input_fingerprint != current.nonsecret_input_fingerprint
            || applied_inputs.as_ref().is_some_and(|inputs| {
                inputs.nonsecret_input_fingerprint != current.nonsecret_input_fingerprint
            })
        {
            return Ok(CurrentInputComparison::Changed);
        }
        if !selected_inputs
            .matches(current)
            .map_err(|_| HostControlError::invalid("prepared input comparison is invalid"))?
        {
            return Ok(CurrentInputComparison::Changed);
        }
        if let Some(applied_inputs) = &applied_inputs
            && !applied_inputs
                .matches(current)
                .map_err(|_| HostControlError::invalid("prepared input comparison is invalid"))?
        {
            return Ok(CurrentInputComparison::Changed);
        }
        let applied_matches = !auto_update
            || applied
                .as_ref()
                .map(|applied| selected.inputs_match(applied))
                .transpose()?
                .unwrap_or(false);
        Ok(CurrentInputComparison::Equal {
            selected: Box::new(selected),
            applied_matches,
        })
    }

    /// Return a direct execution expectation using owner records only.
    pub fn open_exec(
        &self,
        runtime_id: Id,
        project_id: Id,
        instance: EnvironmentInstanceId,
        desktop_public_key: Option<String>,
        selection: ExecInputSelection,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        self.validate_input_selection_context(&runtime_id, desktop_public_key.as_deref())?;
        let not_ready = |prepared_input_reference| ControllerAdminResponse::ExecNotReady {
            prepared_input_reference,
        };
        let (selected, applied_matches) = match selection {
            ExecInputSelection::CurrentInputs {
                identity,
                auto_update,
                nonsecret_input_fingerprint,
                private_input_digest,
            } => {
                match self.compare_current_inputs(
                    &project_id,
                    &instance,
                    &identity,
                    auto_update,
                    &spacesuit_core::projections::CurrentProjectionInputs {
                        nonsecret_input_fingerprint,
                        private_input_digest,
                    },
                )? {
                    CurrentInputComparison::Equal {
                        selected,
                        applied_matches,
                    } => (*selected, applied_matches),
                    CurrentInputComparison::Changed => {
                        return Ok(ControllerAdminResponse::ExecConfigurationMismatch {});
                    }
                    CurrentInputComparison::Unavailable => return Ok(not_ready(None)),
                }
            }
            ExecInputSelection::Saved {} => {
                let (saved, applied) =
                    self.accepted_project_inputs(&project_id, &instance, None)?;
                let Some(saved) = saved else {
                    return Ok(not_ready(None));
                };
                let matches = applied
                    .as_ref()
                    .map(|applied| saved.inputs_match(applied))
                    .transpose()?
                    .unwrap_or(false);
                (saved, matches)
            }
            ExecInputSelection::Applied { identity } => {
                let (_, applied) =
                    self.accepted_project_inputs(&project_id, &instance, identity.as_ref())?;
                let Some(applied) = applied else {
                    return Ok(not_ready(None));
                };
                (applied, true)
            }
        };
        let Some(reference) = selected.prepared_input_reference else {
            return Ok(not_ready(None));
        };
        if !applied_matches {
            return Ok(not_ready(Some(reference)));
        }
        let environment_id = Id::new(
            spacesuit_core::environment::derive_environment_id(project_id.as_str(), &instance)
                .map_err(|error| HostControlError::invalid(error.to_string()))?,
        )?;
        let Some(environment) = self.selected_running_environment(
            &project_id,
            &environment_id,
            desktop_public_key.as_deref(),
        )?
        else {
            return Ok(not_ready(Some(reference)));
        };
        if environment.verified_runtime.is_none()
            || self.collaboration_environment_pending(
                &project_id,
                &environment_id,
                environment.environment_generation,
            )
        {
            return Ok(not_ready(Some(reference)));
        }
        let target = environment.readiness.app_server_request(
            environment.resources,
            environment.readiness.app_server_process_generation,
        )?;
        Ok(ControllerAdminResponse::ExecHandoff {
            target: Box::new(target),
            prepared_input_reference: reference,
            collaboration_configuration_required: selected.configuration.collaboration().enabled
                || self.backend.state.collaboration.is_some(),
        })
    }

    pub fn launch_prepared(
        &mut self,
        launch: crate::PreparedLaunch,
    ) -> Result<FreshReceipt, HostControlError> {
        if launch.cleanup.is_some() {
            return Err(HostControlError::destructive_refused());
        }
        self.admit_prepared_launch(launch, true, None)
    }

    pub fn launch_registered(
        &mut self,
        project_id: Id,
        environment_instance: EnvironmentInstanceId,
        idempotency_key: Id,
        desktop_public_key: Option<String>,
        prepared_input_reference: Option<Id>,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        let project = self.registered_launch_project(
            &project_id,
            &environment_instance,
            prepared_input_reference.as_ref(),
        )?;
        if let Some(applied) = self.applied_project(&project_id, &environment_instance)?
            && project.inputs_match(&applied)?
        {
            let environment_id = Id::new(
                spacesuit_core::environment::derive_environment_id(
                    project_id.as_str(),
                    &environment_instance,
                )
                .map_err(|error| HostControlError::invalid(error.to_string()))?,
            )?;
            if let Some(connection) = self.launch_connection_if_available(
                &project,
                &environment_id,
                desktop_public_key.as_deref(),
            )? {
                return Ok(ControllerAdminResponse::EnvironmentConnection {
                    connection: Box::new(connection),
                });
            }
        }
        let receipt = self.admit_prepared_launch(
            crate::PreparedLaunch {
                project,
                environment_instance,
                idempotency_key,
                rebuild: false,
                cleanup: None,
                desktop_public_key,
                source_ref: None,
            },
            false,
            None,
        )?;
        Ok(ControllerAdminResponse::Launch {
            receipt,
            connection: None,
        })
    }

    fn admit_prepared_launch(
        &mut self,
        launch: crate::PreparedLaunch,
        update_registration: bool,
        recreate_request: Option<RuntimeControllerRequest>,
    ) -> Result<FreshReceipt, HostControlError> {
        let runtime = self.controller.capability_snapshot()?.runtime_id;
        launch.validate(&runtime, &self.backend.state.target)?;
        self.check_image_cleanup(&launch.project.image)?;
        self.check_project_name(
            &Id::new(launch.project.configuration.project_id())?,
            &launch.project.dev_container_attach,
        )?;
        let request = launch.request()?;
        let digest = launch.digest()?;
        let known = self
            .controller
            .fresh_receipt(&launch.idempotency_key)
            .is_ok();
        if !known
            && update_registration
            && launch
                .project
                .configuration
                .project_registration_auto_update()
        {
            self.register_project(launch.project.clone())?;
        }
        // Stage before admission under this request's identity. An ordinary
        // retry must not overwrite the uncertain operation's retained inputs
        // until the Controller atomically transfers its reservation.
        let inputs = self.backend.store.root.join("environment-inputs");
        ensure_private_directory(&inputs)?;
        if !known {
            crate::project::write(&self.launch_input_path(&launch.idempotency_key), &launch)?;
        }
        let receipt = self.controller.handle_prepared_launch(
            request,
            launch.environment_instance.clone(),
            digest,
            recreate_request,
            launch
                .project
                .runtime_capability(&self.backend.state.target)?,
            &mut self.backend,
        );
        // Admission can reject without effects. If saving admission failed
        // partway through, leave the bytes for recovery rather than guessing.
        if receipt.is_ok() && !known {
            self.discard_unadmitted_launch_inputs()?;
        }
        let RuntimeControllerRemoteReceipt::Fresh(receipt) = receipt? else {
            return Err(HostControlError::provider_contract_mismatch());
        };
        Ok(*receipt)
    }

    pub fn recreate_environment(
        &mut self,
        request: RuntimeControllerRequest,
        preview: spacesuit_core::operations::DestructivePreview,
        configuration_digest: Digest,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        reject_service_recovery_key(&request.idempotency_key)?;
        if request.operation != RuntimeControllerOperation::DeleteEnvironment
            || preview.operation != spacesuit_core::operations::DestructiveOperation::Recreate
        {
            return Err(HostControlError::destructive_refused());
        }
        let digest = request.digest()?;
        let key = Id::new(format!("recreate-launch-{}", &digest.as_str()[7..39]))?;
        let pending_path = self.launch_input_path(&key);
        let applied_path = self
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", request.environment_id));
        let mut launch: crate::PreparedLaunch = crate::project::read(if pending_path.exists() {
            &pending_path
        } else {
            &applied_path
        })?;
        launch.validate(&request.runtime_id, &self.backend.state.target)?;
        if Some(launch.project.configuration.project_id())
            != request.project_id.as_ref().map(Id::as_str)
            || launch.project.configuration.configuration_digest() != &configuration_digest
            || spacesuit_core::environment::derive_environment_id(
                launch.project.configuration.project_id(),
                &launch.environment_instance,
            )
            .map_err(|_| HostControlError::destructive_refused())?
                != request.environment_id.as_str()
            || preview.plan_fingerprint.as_ref() != Some(&launch.project.plan_fingerprint)
        {
            return Err(HostControlError::destructive_refused());
        }
        // Cleanup uses its existing durable receipt. A repeated request cannot
        // delete the replacement after launch has begun or completed.
        let receipt = self.controller.remove_components(
            request.clone(),
            preview.clone(),
            &mut self.backend,
        )?;
        receipt.validate_for_component_removal(&request)?;
        if receipt.outcome != RuntimeControllerOutcome::Observed {
            return Err(HostControlError::backend_rejected(format!(
                "Recreate cleanup did not complete ({:?}); launch again or remove the environment",
                receipt.error_code,
            )));
        }
        if self.controller.fresh_receipt(&key).is_ok() {
            return self.query_launch(&key);
        }
        launch.idempotency_key = key;
        launch.rebuild = false;
        launch.cleanup = Some(preview);
        let receipt = self.admit_prepared_launch(launch, false, None)?;
        Ok(ControllerAdminResponse::Launch {
            receipt,
            connection: None,
        })
    }

    fn launch_input_path(&self, key: &Id) -> PathBuf {
        let digest = Digest::of_text(key.as_str());
        self.backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("pending-{}.json", &digest.as_str()[7..]))
    }

    fn discard_unadmitted_launch_inputs(&self) -> Result<(), HostControlError> {
        let inputs = self.backend.store.root.join("environment-inputs");
        ensure_private_directory(&inputs)?;
        let retained = self
            .controller
            .pending_launch_receipt()
            .map(|receipt| self.launch_input_path(&receipt.idempotency_key));
        let mut removed = false;
        for entry in fs::read_dir(&inputs).map_err(|error| storage_failure(&error))? {
            let path = entry.map_err(|error| storage_failure(&error))?.path();
            // This reserved prefix owns only pending inputs and their atomic
            // write stages. Applied environment inputs use environment IDs.
            if path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("pending-")
                        && (name.ends_with(".json") || name.ends_with(".new"))
                })
                && retained.as_ref() != Some(&path)
            {
                fs::remove_file(&path).map_err(|error| storage_failure(&error))?;
                removed = true;
            }
        }
        if removed {
            sync_directory(&inputs)?;
        }
        Ok(())
    }

    pub fn pending_launch_receipt(&self) -> Option<FreshReceipt> {
        self.controller.pending_launch_receipt().cloned()
    }

    pub fn query_launch(
        &mut self,
        key: &Id,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        let receipt = self.controller.fresh_receipt(key)?.clone();
        let connection =
            if receipt.outcome == spacesuit_core::runtime_control::FreshOutcome::Created {
                let environment = receipt
                    .environment_id
                    .as_ref()
                    .ok_or_else(HostControlError::provider_contract_mismatch)?;
                Some(Box::new(
                    self.environment_connection(&receipt.project_id, environment)?,
                ))
            } else {
                None
            };
        Ok(ControllerAdminResponse::Launch {
            receipt,
            connection,
        })
    }

    pub fn environment_connection(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<LaunchedEnvironment<R>, HostControlError> {
        self.running_connection_if_available(project_id, environment_id, None)?
            .ok_or_else(|| {
                HostControlError::invalid("selected environment is not ready; run spacesuit launch")
            })
    }

    /// Launch readiness includes Radio's exact route. A retained restart can
    /// leave that route behind even though the new process is already running.
    /// Let the existing journalled launch repair it before reporting ready.
    fn launch_connection_if_available(
        &mut self,
        project: &PreparedProject,
        environment_id: &Id,
        desktop_public_key: Option<&str>,
    ) -> Result<Option<LaunchedEnvironment<R>>, HostControlError> {
        let project_id = Id::new(project.configuration.project_id())?;
        let Some(connection) =
            self.running_connection_if_available(&project_id, environment_id, desktop_public_key)?
        else {
            return Ok(None);
        };
        if project.configuration.radio_enabled() {
            let Some(route) = owned_hub_route(
                self.backend.provider.as_mut(),
                &project_id,
                environment_id,
                connection.environment_generation,
            )?
            else {
                return Ok(None);
            };
            let Some(endpoint) = &connection.ssh.radio_endpoint else {
                return Ok(None);
            };
            if route["environmentGeneration"].as_u64() != Some(connection.environment_generation)
                || route["appServerInstanceId"].as_str()
                    != Some(connection.process.app_server_instance_id.as_str())
                || route["appServerProcessGeneration"].as_u64()
                    != Some(connection.process.process_generation)
                || route["planFingerprint"].as_str() != Some(project.plan_fingerprint.as_str())
                || route["sessionName"].as_str()
                    != Some(connection.resources.environment_instance_id().as_str())
                || route["session"]["host"].as_str() != Some(endpoint.host.as_str())
                || route["session"]["port"].as_u64() != Some(u64::from(endpoint.port))
                || route["session"]["user"].as_str() != Some(endpoint.runtime_user.as_str())
            {
                return Ok(None);
            }
            // The exact route can still be fenced unavailable after Hub recovery.
            // Revalidate only after proving this current process and endpoint;
            // the Hub retains its lifecycle and cleanup admission checks.
            let route_generation = route["routeGeneration"]
                .as_u64()
                .filter(|generation| *generation > 0)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let result = hub_admin(
                self.backend.provider.as_mut(),
                "register-environment",
                &serde_json::json!({
                    "expectedRouteGeneration": route_generation,
                    "route": route,
                }),
            )?;
            if result["ok"] != true
                || result["result"]["kind"] != "accepted"
                || result["result"]["action"] != "register-environment"
            {
                return Err(HostControlError::backend_rejected(
                    "Hub route revalidation did not complete",
                ));
            }
        }
        Ok(Some(connection))
    }

    pub fn running_connection_if_available(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
        desktop_public_key: Option<&str>,
    ) -> Result<Option<LaunchedEnvironment<R>>, HostControlError> {
        let Some(environment) =
            self.selected_running_environment(project_id, environment_id, desktop_public_key)?
        else {
            return Ok(None);
        };
        self.connection_for_environment(environment_id, environment)
    }

    /// Shared owner-state selection. A selected record is an expectation only;
    /// its consumer still validates the current physical process before use.
    fn selected_running_environment(
        &self,
        project_id: &Id,
        environment_id: &Id,
        desktop_public_key: Option<&str>,
    ) -> Result<Option<RuntimeEnvironmentState<R>>, HostControlError> {
        let Some(environment) = self
            .backend
            .state
            .environments
            .get(environment_id)
            .filter(|environment| environment.resources.project_id() == project_id)
            .cloned()
        else {
            return Ok(None);
        };
        validate_environment_state(&self.backend.state, environment_id, &environment)?;
        if self
            .controller
            .environment_has_pending_operation(environment_id)
            || self
                .backend
                .state
                .pending
                .as_ref()
                .is_some_and(|pending| pending.request.environment_id == *environment_id)
            || self
                .backend
                .state
                .physical_effect
                .as_ref()
                .is_some_and(|effect| effect.resources.environment_id() == environment_id)
            || environment.codex_live.drain.is_some()
            || environment.resources.has_pending_storage_transfer()
        {
            return Err(HostControlError::invalid(
                "selected environment has an unfinished mutation",
            ));
        }
        let resources = &environment.resources;
        if !resources.running() {
            return Ok(None);
        }
        if resources.admission_snapshot().is_some_and(|snapshot| {
            !snapshot
                .observation
                .allows(spacesuit_core::host_control::WorkloadGate::AttachOrExec)
                || snapshot.quiescence.is_some()
        }) {
            return Err(HostControlError::invalid(
                "selected environment does not permit attachment",
            ));
        }
        let readiness = &environment.readiness;
        if let Some(key) = desktop_public_key {
            let key = normalize_ed25519_public_key(key.as_bytes())
                .ok_or_else(|| HostControlError::invalid("desktop public key is invalid"))?;
            if readiness.desktop_authorized_public_key.as_ref() != Some(&key) {
                return Ok(None);
            }
        }
        Ok(Some(environment))
    }

    fn connection_for_environment(
        &mut self,
        environment_id: &Id,
        environment: RuntimeEnvironmentState<R>,
    ) -> Result<Option<LaunchedEnvironment<R>>, HostControlError> {
        let resources = environment.resources;
        let readiness = environment.readiness;
        let (runtime, process, newly_verified) = if let Some(runtime) = environment.verified_runtime
        {
            let process = self
                .backend
                .provider
                .observe_running_app_server(
                    &resources,
                    &readiness.app_server_instance_id,
                    &readiness.app_server_runtime_digest,
                    readiness.app_server_process_generation,
                )
                .map_err(spacesuit_core::backend::effect_failure)?;
            (runtime, process, false)
        } else {
            // Records written before runtime identity was retained receive one
            // full verification. Subsequent requests still inspect the boot and
            // process, without rerunning package validation.
            let (runtime, process) = self
                .backend
                .provider
                .inspect_app_server_runtime(&resources, &readiness.app_server_instance_id)
                .map_err(spacesuit_core::backend::effect_failure)?;
            (runtime, process, true)
        };
        let Some(process) = process else {
            return Ok(None);
        };
        if !readiness.matches_process(
            &resources,
            &process,
            readiness.app_server_process_generation,
        ) || runtime.primary_container_id != resources.primary_ownership().resource_id
            || runtime.runtime_digest != readiness.app_server_runtime_digest
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if newly_verified {
            let mut next = self.backend.state.clone();
            next.environments
                .get_mut(environment_id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?
                .verified_runtime = Some(runtime.clone());
            self.backend.store.save(&next)?;
            self.backend.state = next;
        }
        let radio_endpoint = readiness
            .radio_authorized_public_key
            .as_ref()
            .map(|_| resources.radio_ssh_endpoint())
            .transpose()?;
        let native_client_configuration = self
            .applied_project(resources.project_id(), resources.environment_instance_id())?
            .map(|project| native_client_configuration(&project.configuration));
        Ok(Some(LaunchedEnvironment {
            native_client_configuration,
            environment_generation: environment.environment_generation,
            last_launch_codex_update: environment.last_launch_codex_update.clone(),
            resources,
            runtime,
            process,
            ssh: RuntimeSshReady {
                endpoint: readiness.ssh_endpoint,
                radio_endpoint,
                host_public_key: readiness.ssh_host_public_key,
            },
        }))
    }

    pub fn registered_projects(&self) -> Result<Vec<RuntimeProjectCapability>, HostControlError> {
        let mut projects = self.projects.values().cloned().collect::<Vec<_>>();
        for project in &mut projects {
            if project.launch_mode == RuntimeProjectLaunchMode::NativeStrong {
                project.available = self
                    .controller
                    .project_native_host_available(&project.project_id);
            }
        }
        Ok(projects)
    }

    fn load_project_capabilities(&mut self) -> Result<(), HostControlError> {
        let root = self.backend.store.root.join("projects");
        ensure_private_directory(&root)?;
        for entry in fs::read_dir(root).map_err(|error| storage_failure(&error))? {
            let path = entry.map_err(|error| storage_failure(&error))?.path();
            if path.extension().and_then(|value| value.to_str()) != Some("json") {
                continue;
            }
            let id = Id::new(
                path.file_stem()
                    .and_then(|value| value.to_str())
                    .ok_or_else(|| HostControlError::invalid("saved project name is invalid"))?,
            )?;
            if self.projects.len() >= 64 {
                return Err(HostControlError::invalid(
                    "registered project capacity is full",
                ));
            }
            let project = self.prepared_project(&id)?;
            self.package_worker.register(&project)?;
            self.projects.insert(
                id.clone(),
                project.runtime_capability(&self.backend.state.target)?,
            );
        }
        Ok(())
    }

    pub fn unregister_project(&mut self, project_id: &Id) -> Result<(), HostControlError> {
        let root = self.backend.store.root.join("projects");
        ensure_private_directory(&root)?;
        let path = root.join(format!("{project_id}.json"));
        if path.exists() {
            self.prepared_project(project_id)?;
            fs::remove_file(&path).map_err(|error| storage_failure(&error))?;
            sync_directory(&root)?;
        }
        self.projects.remove(project_id);
        self.package_worker.policies.remove(project_id);
        self.package_worker.image_parents.remove(project_id);
        self.package_worker.baselines.remove(project_id);
        Ok(())
    }

    pub fn open(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        quota: RuntimeControllerQuota,
        provider: Box<dyn RuntimeProvider<ResourceSet = R>>,
    ) -> Result<Self, HostControlError> {
        let target = provider.target();
        let root = root.into();
        ensure_private_directory(&root)?;
        let mut service = Self {
            controller: RuntimeController::open(root.join("controller"), runtime_id, quota)?,
            backend: SharedRuntimeBackend::open_with_provider(
                root.join(match target.provider() {
                    spacesuit_core::backend::ProviderKind::Docker => "docker",
                    spacesuit_core::backend::ProviderKind::Kubernetes => "kubernetes",
                }),
                target,
                provider,
            )?,
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
        };
        service.load_project_capabilities()?;
        service.package_worker.builder = if service.backend.state.target.provider()
            == spacesuit_core::backend::ProviderKind::Docker
        {
            std::env::var(crate::codex_preparation::BUILDER_IMAGE_ENV)
                .ok()
                .filter(|value| !value.is_empty())
                .map(crate::ContainerImage::new)
                .transpose()?
        } else {
            None
        };
        service.discard_unadmitted_launch_inputs()?;
        service.cleanup_maintenance_inputs()?;
        let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
        match ensure_private_directory(&cache)
            .and_then(|()| service.backend.state.codex_preparation.recover(&cache))
        {
            Ok(false) => {}
            Ok(true) => service.backend.store.save(&service.backend.state)?,
            Err(_) => {
                service.backend.state.codex_preparation.fail("package preparation storage is unavailable or unsafe; serving remains unchanged");
                service.backend.store.save(&service.backend.state)?;
            }
        }
        if let Some(pending) = service
            .backend
            .state
            .codex_preparation
            .image_pending
            .clone()
        {
            if service.package_worker.recover_image(pending).is_err() {
                service.backend.state.codex_preparation.image_reason =
                    Some("optional image job cleanup could not start".to_owned());
            }
        } else if let Some(cleanup) = service
            .backend
            .state
            .codex_preparation
            .image_cleanup
            .clone()
            && service.package_worker.cleanup_image(cleanup).is_err()
        {
            service.backend.state.codex_preparation.image_reason =
                Some("optional image cleanup could not resume".to_owned());
        }
        Ok(service)
    }

    /// Reconcile locally owned runtime facts. Only this state owner allocates
    /// profile revisions; callers need no synchronized registration record.
    pub fn reconcile_environment(
        &mut self,
        plan: ResolvedPlan,
        project_quota: RuntimeControllerQuota,
        environment_generation: u64,
        readiness: EnvironmentReadinessRegistration,
        resources: R,
    ) -> Result<RegisteredEnvironmentProfile, HostControlError> {
        let (profile, realization, environment_generation) = self.environment_registration(
            plan,
            project_quota,
            environment_generation,
            &readiness,
            &resources,
            None,
        )?;
        self.import_environment(
            profile.clone(),
            realization,
            environment_generation,
            readiness,
            resources,
        )?;
        Ok(profile)
    }

    fn environment_registration(
        &mut self,
        plan: ResolvedPlan,
        project_quota: RuntimeControllerQuota,
        mut environment_generation: u64,
        readiness: &EnvironmentReadinessRegistration,
        resources: &R,
        launch_key: Option<&Id>,
    ) -> Result<(RegisteredEnvironmentProfile, RuntimeRealization, u64), HostControlError> {
        let runtime_id = self.controller.capability_snapshot()?.runtime_id;
        let identity = Digest::of_text(&format!(
            "spacesuit-runtime-profile/v1:{}:{}",
            resources.project_id().clone(),
            resources.environment_id().clone(),
        ));
        let profile_id = self
            .controller
            .environment(resources.environment_id())
            .map(|environment| environment.profile_id.clone())
            .or_else(|| {
                self.backend
                    .state
                    .environments
                    .get(resources.environment_id())
                    .and_then(|environment| {
                        self.backend
                            .state
                            .realizations
                            .get(&environment.realization_digest)
                    })
                    .map(|realization| realization.profile_id.clone())
            })
            .unwrap_or(Id::new(format!(
                "runtime-profile-{}",
                &identity.as_str()[7..31]
            ))?);
        let initial_generation = if self.controller.profile(&profile_id).is_some()
            || self
                .backend
                .state
                .environments
                .contains_key(resources.environment_id())
        {
            1 // Existing or interrupted imports select their retained revision below.
        } else {
            self.controller.next_profile_generation()?
        };
        let mut realization = RuntimeRealization {
            contract_version: RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: runtime_id.clone(),
            project_id: resources.project_id().clone(),
            profile_id: profile_id.clone(),
            profile_generation: initial_generation,
            target_fingerprint: resources.target_fingerprint().clone(),
            plan_fingerprint: plan.fingerprint().clone(),
            plan,
            resource_set_fingerprint: RuntimeRealization::fingerprint_imported_resources(
                resources,
            )?,
        };
        let mut profile = RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id,
            runtime_id,
            project_id: resources.project_id().clone(),
            generation: initial_generation,
            backend_kind: Id::new(self.backend.state.target.backend_kind())?,
            realization_digest: realization.digest()?,
            project_quota,
        };
        profile.validate()?;
        self.backend.validate_import(
            &profile,
            &realization,
            environment_generation,
            readiness,
            resources,
        )?;

        // Import persists provider facts before the core inventory. Complete an
        // interrupted write using those exact validated facts, not new input.
        if let Some(retained) = self
            .backend
            .state
            .environments
            .get(resources.environment_id())
            .cloned()
        {
            let retained_realization = self
                .backend
                .state
                .realizations
                .get(&retained.realization_digest)
                .ok_or_else(HostControlError::provider_contract_mismatch)?
                .clone();
            if retained_realization.runtime_id != profile.runtime_id
                || retained_realization.project_id != profile.project_id
                || retained_realization.profile_id != profile.profile_id
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            let current = self.controller.profile(&profile.profile_id);
            if current
                .is_none_or(|current| current.realization_digest != retained.realization_digest)
            {
                let recovered = RegisteredEnvironmentProfile {
                    generation: retained_realization.profile_generation,
                    realization_digest: retained.realization_digest.clone(),
                    project_quota: current.map_or(project_quota, |current| current.project_quota),
                    ..profile.clone()
                };
                // These facts passed provider observation before the backend's
                // durable write. Finish that write, even if the process has
                // since changed; the new input is observed separately below.
                let environment = imported_environment_record(
                    &recovered,
                    retained.environment_generation,
                    &retained.readiness,
                    &retained.resources,
                );
                if let Some(key) = launch_key {
                    self.controller.reconcile_runtime_launch_registration(
                        key,
                        recovered,
                        environment,
                    )?;
                } else {
                    self.controller
                        .register_imported_environment(recovered, environment)?;
                }
            }
        }
        if let Some(retained) = self
            .backend
            .state
            .environments
            .get(resources.environment_id())
            && environment_generation < retained.environment_generation
            && require_exact_ownership(
                retained.resources.primary_ownership(),
                resources.primary_ownership(),
            )
            .is_ok()
        {
            environment_generation = retained.environment_generation;
        }
        if let Some(current) = self.controller.profile(&profile.profile_id) {
            realization.profile_generation = current.generation;
            profile.generation = current.generation;
            profile.contract_version = current.contract_version.clone();
            profile.realization_digest = realization.digest()?;
            let same_readiness = self
                .backend
                .state
                .environments
                .get(resources.environment_id())
                .is_some_and(|retained| {
                    retained.environment_generation == environment_generation
                        && &retained.readiness == readiness
                });
            if profile != *current || !same_readiness {
                profile.generation = current
                    .generation
                    .checked_add(1)
                    .ok_or_else(HostControlError::provider_contract_mismatch)?;
                realization.profile_generation = profile.generation;
                profile.realization_digest = realization.digest()?;
            }
        }
        Ok((profile, realization, environment_generation))
    }

    pub fn import_environment(
        &mut self,
        mut profile: RegisteredEnvironmentProfile,
        realization: RuntimeRealization,
        environment_generation: u64,
        readiness: EnvironmentReadinessRegistration,
        resources: R,
    ) -> Result<(), HostControlError> {
        if self
            .controller
            .environment(resources.environment_id())
            .is_none()
        {
            match self
                .backend
                .state
                .environments
                .get(resources.environment_id())
            {
                Some(retained) if retained.realization_digest != profile.realization_digest => {
                    return Err(HostControlError::invalid(
                        "interrupted import must finish its retained revision",
                    ));
                }
                None if profile.generation <= self.controller.retired_profile_generation() => {
                    return Err(HostControlError::invalid(
                        "runtime import cannot reuse a retired revision",
                    ));
                }
                _ => {}
            }
        }
        if let Some(current) = self.controller.profile(&profile.profile_id)
            && current.generation == profile.generation
        {
            let mut comparable = profile.clone();
            comparable.contract_version = current.contract_version.clone();
            if comparable == *current {
                profile = comparable;
            }
        }
        let registration =
            imported_environment_record(&profile, environment_generation, &readiness, &resources);
        self.controller
            .validate_imported_environment_registration(&profile, &registration)?;
        let environment = self.backend.import_environment(
            &profile,
            realization,
            environment_generation,
            readiness,
            resources,
            None,
        )?;
        if environment != registration {
            return Err(HostControlError::invalid(
                "environment registration changed during import",
            ));
        }
        self.controller
            .register_imported_environment(profile, environment)
    }

    pub fn release_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        environment_generation: u64,
        resources: &R,
    ) -> Result<bool, HostControlError> {
        if environment_generation == 0
            || self.controller.capability_snapshot()?.runtime_id != *runtime_id
            || resources.project_id().clone() != *project_id
            || resources.environment_id().clone() != *environment_id
            || resources.target_fingerprint().clone() != *self.backend.state.target.fingerprint()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let core = self.controller.environment(environment_id);
        let backend = self.backend.state.environments.get(environment_id);
        let resource_fingerprint = RuntimeRealization::fingerprint_imported_resources(resources)?;
        if core.is_some_and(|environment| {
            environment.project_id != *project_id
                || !(environment.environment_generation == environment_generation
                    && require_exact_ownership(
                        &environment.ownership,
                        resources.primary_ownership(),
                    )
                    .is_ok()
                    || environment.environment_generation.checked_add(1)
                        == Some(environment_generation)
                        && require_same_ownership_lineage(
                            &environment.ownership,
                            resources.primary_ownership(),
                        )
                        .is_ok())
        }) || backend.is_some_and(|environment| {
            !(environment.environment_generation == environment_generation
                && RuntimeRealization::fingerprint_imported_resources(&environment.resources)
                    .as_ref()
                    == Ok(&resource_fingerprint)
                || environment.environment_generation.checked_add(1)
                    == Some(environment_generation)
                    && retained_resource_lineage_matches(&environment.resources, resources))
        }) {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let core_fence = core.map(|environment| ControllerEnvironmentFence {
            profile_id: environment.profile_id.clone(),
            profile_generation: environment.profile_generation,
            environment_generation: environment.environment_generation,
        });
        let backend_fence = self
            .backend
            .environment_unregistration_fence(environment_id)?;
        let Some(current) = backend_fence.or_else(|| core_fence.clone()) else {
            return Ok(false);
        };
        let previous = core_fence.filter(|fence| fence != &current);
        self.unregister_environment(
            runtime_id,
            project_id,
            environment_id,
            &ControllerUnregistrationFences { previous, current },
        )
    }

    pub fn unregister_environment(
        &mut self,
        runtime_id: &Id,
        project_id: &Id,
        environment_id: &Id,
        fences: &ControllerUnregistrationFences,
    ) -> Result<bool, HostControlError> {
        fences.validate()?;
        let controller_fence = self
            .controller
            .environment(environment_id)
            .map(|environment| {
                fences.select(
                    &environment.profile_id,
                    environment.profile_generation,
                    environment.environment_generation,
                )
            })
            .transpose()?
            .unwrap_or(&fences.current);
        let observed_backend_fence = self
            .backend
            .environment_unregistration_fence(environment_id)?;
        let backend_fence = observed_backend_fence
            .as_ref()
            .map(|observed| {
                fences.select(
                    &observed.profile_id,
                    observed.profile_generation,
                    observed.environment_generation,
                )
            })
            .transpose()?
            .cloned()
            .unwrap_or_else(|| fences.current.clone());
        self.controller
            .validate_imported_environment_unregistration(
                runtime_id,
                project_id,
                environment_id,
                &controller_fence.profile_id,
                controller_fence.profile_generation,
                controller_fence.environment_generation,
            )?;
        self.backend.validate_environment_unregistration(
            runtime_id,
            project_id,
            environment_id,
            &backend_fence.profile_id,
            backend_fence.profile_generation,
            backend_fence.environment_generation,
        )?;
        if self
            .controller
            .claimed_delete_for_environment(environment_id)
            .is_some()
            && !self
                .backend
                .provider
                .fresh_resources_absent(project_id, environment_id)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
        {
            return Err(HostControlError::invalid(
                "Delete resources remain registered in Docker",
            ));
        }
        let backend_removed = self.backend.unregister_environment(
            runtime_id,
            project_id,
            environment_id,
            &backend_fence.profile_id,
            backend_fence.profile_generation,
            backend_fence.environment_generation,
        )?;
        let controller_removed = self.controller.unregister_imported_environment(
            runtime_id,
            project_id,
            environment_id,
            &controller_fence.profile_id,
            controller_fence.profile_generation,
            controller_fence.environment_generation,
        )?;
        Ok(backend_removed || controller_removed)
    }

    #[must_use]
    pub fn installation_quota(&self) -> RuntimeControllerQuota {
        self.controller.installation_quota()
    }

    /// Keep private control trust in the same durable Controller state as its
    /// other installation authority. Failure closes only this endpoint.
    pub fn maintain_control_tls(
        &mut self,
        deployment: &spacesuit_provider_kubernetes::Deployment,
        client: &spacesuit_provider_kubernetes::KubernetesClient,
        acceptor: &spacesuit_core::runtime_control::private_tls::ControlTlsAcceptor,
        now: std::time::SystemTime,
    ) -> Result<bool, HostControlError> {
        let maintain = (|| {
            if self.backend.state.target.provider()
                != spacesuit_core::backend::ProviderKind::Kubernetes
                || self.backend.state.target.fingerprint()
                    != &deployment
                        .target_fingerprint()
                        .map_err(HostControlError::from)?
                || deployment.control_tls.is_none()
            {
                return Err(HostControlError::invalid(
                    "private control requires the selected Kubernetes installation",
                ));
            }
            if self
                .backend
                .state
                .control_certificates
                .as_ref()
                .is_none_or(|certificates| certificates.renewal_due(now))
            {
                let certificates =
                    spacesuit_provider_kubernetes::ControlCertificates::issue(deployment, now)
                        .map_err(HostControlError::from)?;
                let mut next = self.backend.state.clone();
                next.control_certificates = Some(certificates);
                // No certificate is published before its signing material and
                // complete generation are durable. Recovery reuses these bytes.
                self.backend.store.save(&next)?;
                self.backend.state = next;
            }
            let certificates = self
                .backend
                .state
                .control_certificates
                .as_ref()
                .expect("issued above");
            let generation = certificates.generation();
            let io_error = |_| {
                HostControlError::backend_rejected("private control TLS generation is unavailable")
            };
            if acceptor.generation().map_err(io_error)?.as_ref() != Some(&generation) {
                acceptor.close().map_err(io_error)?;
                client
                    .publish_control_certificates(deployment, certificates)
                    .map_err(HostControlError::from)?;
            }
            // Local validation checks expiry even while the API is unavailable;
            // a healthy installed generation needs no API round trip to continue.
            acceptor
                .install(
                    &certificates
                        .controller_material()
                        .map_err(HostControlError::from)?,
                    &certificates.identity(),
                    spacesuit_core::runtime_control::private_tls::ControlTlsRole::Controller,
                )
                .map_err(io_error)?;
            if acceptor.confirmed_generation().map_err(io_error)?.as_ref() != Some(&generation) {
                return Ok(false);
            }
            // Both projected service identities and both accepting endpoints
            // must have retired the old generation before renewal is complete.
            // A stopped Hub or a lagging projection leaves renewal pending.
            let Ok(projected) =
                spacesuit_core::runtime_control::private_tls::ControlTlsMaterial::load_projected(
                    std::path::Path::new(spacesuit_provider_kubernetes::CONTROL_TLS_DIRECTORY),
                )
            else {
                return Ok(false);
            };
            if projected.generation() != generation {
                return Ok(false);
            }
            let hub = spacesuit_provider_kubernetes::HubControlClient::new(deployment)
                .map_err(HostControlError::from)?;
            Ok(hub.health(&projected).is_ok())
        })();
        if maintain.is_err() && acceptor.close().is_err() {
            return Err(HostControlError::backend_rejected(
                "private control retirement is uncertain; endpoint remains closed",
            ));
        }
        maintain
    }

    pub fn capability_snapshot(
        &self,
    ) -> Result<RuntimeControllerCapabilitySnapshot, HostControlError> {
        let mut snapshot = self.controller.capability_snapshot()?;
        snapshot.projects = self.registered_projects()?;
        for environment in &mut snapshot.environments {
            if self
                .backend
                .state
                .environments
                .get(&environment.environment_id)
                .is_some_and(|stored| !stored.resources.requires_native_lifecycle())
            {
                environment.delete_supported = true;
            }
        }
        snapshot.validate()?;
        Ok(snapshot)
    }

    /// Build the same exact-resource preview used by the native strong path.
    /// Activity is projected after the requested stop; deletion rechecks ownership.
    pub fn removal_preview(
        &mut self,
        operation: spacesuit_core::operations::DestructiveOperation,
        project_id: &Id,
        environment_id: &Id,
        components: Vec<spacesuit_core::operations::DurabilityScope>,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        if let Some(environment) = self.unfinished_environment().filter(|environment| {
            &environment.launch.project_id == project_id
                && environment.launch.environment_id.as_ref() == Some(environment_id)
        }) {
            use spacesuit_core::operations::{DestructiveOperation, DurabilityScope};
            if operation != DestructiveOperation::Remove
                || components.len() != 4
                || [
                    DurabilityScope::Compute,
                    DurabilityScope::Workspace,
                    DurabilityScope::CodexSession,
                    DurabilityScope::Engine,
                ]
                .iter()
                .any(|scope| !components.contains(scope))
            {
                return Err(HostControlError::destructive_refused());
            }
            let effects = self
                .controller
                .runtime_launch_attempts(project_id, &environment.environment_instance)
                .iter()
                .map(|attempt| {
                    spacesuit_core::backend::launch_operation_id(attempt).and_then(|operation| {
                        spacesuit_core::backend::effect_identity(&operation, "ensure-workspace")
                    })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let resources = self
                .backend
                .provider
                .preview_creation_resources(project_id, &environment.environment_instance, &effects)
                .map_err(spacesuit_core::backend::effect_failure)?;
            return Ok(ControllerAdminResponse::UnfinishedRemovalPreview {
                environment,
                resources,
            });
        }
        let environment = self
            .capability_snapshot()?
            .environments
            .into_iter()
            .find(|environment| {
                &environment.project_id == project_id
                    && &environment.environment_id == environment_id
            })
            .ok_or_else(|| {
                HostControlError::invalid("selected environment is not in the Controller inventory")
            })?;
        let registered = self
            .backend
            .state
            .environments
            .get(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let realization = self
            .backend
            .state
            .realizations
            .get(&registered.realization_digest)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let preview = spacesuit_core::backend::removal_preview(
            operation,
            &registered.resources,
            &realization.plan_fingerprint,
            components,
        )?;
        Ok(ControllerAdminResponse::RemovalPreview {
            environment: EnvironmentSummary {
                provider_observation: registered.resources.inventory_observation(),
                plan_fingerprint: self.environment_plan(&environment.profile_id)?,
                authentication_source_version: self
                    .backend
                    .state
                    .environments
                    .get(&environment.environment_id)
                    .and_then(|entry| entry.authentication_source_version.clone()),
                environment,
                environment_instance: registered.resources.environment_instance_id().clone(),
            },
            preview,
        })
    }

    /// Read the Controller inventory, adding only the provider's session name.
    /// No host catalog or live project input is needed to list environments.
    fn environment_plan(&self, profile_id: &Id) -> Result<Digest, HostControlError> {
        let profile = self
            .controller
            .profile(profile_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let realization = self
            .backend
            .state
            .realizations
            .get(&profile.realization_digest)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        Ok(realization.plan_fingerprint.clone())
    }

    fn unfinished_environment(&self) -> Option<UnfinishedEnvironmentSummary> {
        self.controller
            .unfinished_runtime_launch()
            .map(
                |(launch, environment_instance)| UnfinishedEnvironmentSummary {
                    launch,
                    environment_instance,
                    removal: self.controller.pending_creation_removal().cloned(),
                },
            )
    }

    fn retain_protection_observation(
        &mut self,
        environment_id: &Id,
        resources: &R,
    ) -> Result<(), HostControlError> {
        let mut next = self.backend.state.clone();
        let environment = next
            .environments
            .get_mut(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        if environment.resources == *resources {
            return Ok(());
        }
        environment.resources = resources.clone();
        self.backend.store.save(&next)?;
        self.backend.state = next;
        Ok(())
    }

    /// Publish committed status facts without provider access or durable writes.
    pub fn environment_statuses(
        &self,
    ) -> Result<Vec<ControllerAdminResponse<R>>, HostControlError> {
        use spacesuit_core::operations::{
            EnvironmentStatusReport, EnvironmentStatusVerification, LifecycleState,
        };

        let mut statuses = Vec::new();
        for capability in self.controller.capability_snapshot()?.environments {
            let environment = self
                .backend
                .state
                .environments
                .get(&capability.environment_id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            if environment.resources.project_id() != &capability.project_id
                || environment.environment_generation != capability.environment_generation
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            let mut report =
                EnvironmentStatusReport::absent(capability.project_id, capability.environment_id);
            report.plan_fingerprint = Some(self.environment_plan(&capability.profile_id)?);
            report.recorded_lifecycle = if capability.running {
                LifecycleState::Ready
            } else {
                LifecycleState::Stopped
            };
            report.environment_generation = Some(environment.environment_generation);
            report.last_verification = environment
                .resources
                .admission_snapshot()
                .map(EnvironmentStatusVerification::from);
            report.validate()?;
            let target = spacesuit_core::backend::AppServerRequest::new(
                environment.resources.clone(),
                environment.readiness.app_server_instance_id.clone(),
                environment.readiness.app_server_process_generation,
                environment.readiness.app_server_runtime_digest.clone(),
            )?;
            statuses.push(ControllerAdminResponse::EnvironmentStatus {
                report: Box::new(report),
                target: Some(Box::new(target)),
            });
        }
        let pending_launch = self
            .controller
            .pending_launch_receipt()
            .cloned()
            .or_else(|| {
                self.unfinished_environment()
                    .map(|unfinished| unfinished.launch)
            });
        if let Some(launch) = pending_launch
            && let Some(environment_id) = launch.environment_id
        {
            statuses.retain(|status| {
                !matches!(status, ControllerAdminResponse::EnvironmentStatus { report, .. }
                    if report.environment_id == environment_id)
            });
            let mut report = EnvironmentStatusReport::absent(launch.project_id, environment_id);
            report.recorded_lifecycle = if self.controller.pending_creation_removal().is_some() {
                LifecycleState::Removing
            } else if launch.outcome == spacesuit_core::runtime_control::FreshOutcome::Pending {
                LifecycleState::Creating
            } else {
                LifecycleState::Unknown
            };
            statuses.push(ControllerAdminResponse::EnvironmentStatus {
                report: Box::new(report),
                target: None,
            });
        }
        Ok(statuses)
    }

    /// Observe Controller-owned resources for explicit deep status/diagnostics.
    /// Retain admission observations with the lifecycle owner.
    pub fn inspect_environment(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        use spacesuit_core::operations::{
            ContractRecordReference, EnvironmentStateRecord, LifecycleState,
            ResolvedSchemaVersions, current_timestamp,
        };
        let response =
            |state, resources: Option<&R>| ControllerAdminResponse::EnvironmentInspection {
                state: Box::new(state),
                admission: resources
                    .and_then(RuntimeResources::admission_snapshot)
                    .cloned()
                    .map(Box::new),
                governed_origins: resources
                    .map(RuntimeResources::admission_origins)
                    .unwrap_or_default(),
            };
        let unfinished = self.unfinished_environment().filter(|entry| {
            &entry.launch.project_id == project_id
                && entry.launch.environment_id.as_ref() == Some(environment_id)
        });
        let mut state = EnvironmentStateRecord::new(
            project_id.clone(),
            environment_id.clone(),
            LifecycleState::Absent,
            None,
            ResolvedSchemaVersions::current(),
            None,
            None,
            None,
            None,
            Vec::new(),
            current_timestamp(),
        )?;
        if let Some(entry) = unfinished {
            state.lifecycle = if entry.removal.is_some() {
                LifecycleState::Removing
            } else if entry.launch.outcome == spacesuit_core::runtime_control::FreshOutcome::Pending
            {
                LifecycleState::Creating
            } else {
                LifecycleState::Unknown
            };
            return Ok(response(state, None));
        }
        let capability = self
            .capability_snapshot()?
            .environments
            .into_iter()
            .find(|entry| {
                &entry.project_id == project_id && &entry.environment_id == environment_id
            });
        let Some(capability) = capability else {
            return Ok(response(state, None));
        };
        let profile = self
            .controller
            .profile(&capability.profile_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .clone();
        let registered = self
            .backend
            .state
            .environments
            .get(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .clone();
        if registered.resources.project_id() != project_id {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let resources = if registered.resources.admission_snapshot().is_some()
            || self.backend.state.target.provider()
                == spacesuit_core::backend::ProviderKind::Kubernetes
        {
            let resources = self
                .backend
                .provider
                .observe_protection(&registered.resources)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
            self.retain_protection_observation(environment_id, &resources)?;
            let admission = resources.admission_snapshot();
            if admission.is_none_or(|admission| {
                matches!(
                    admission.observation,
                    AdmissionObservation::Degraded(_) | AdmissionObservation::Revoked
                )
            }) {
                state.lifecycle = if admission.is_none() && resources.compute_stopped() {
                    LifecycleState::Stopped
                } else {
                    LifecycleState::Unknown
                };
                state.plan_fingerprint = Some(self.environment_plan(&capability.profile_id)?);
                state.updated_at = admission
                    .map(|admission| admission.observed_at.clone())
                    .unwrap_or_else(current_timestamp);
                state.validate()?;
                return Ok(response(state, Some(&resources)));
            }
            resources
        } else {
            let request = observation_request(&profile, environment_id)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
            self.backend
                .inspect(&request, registered.resources.clone())
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
        };
        let engine = self
            .backend
            .provider
            .discover()
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let evidence = ContractRecordReference::new(
            self.backend.state.target.provider().contract_id(),
            self.backend.state.target.provider().contract_version(),
            "runtime-resource-inspection",
            environment_id.as_str(),
            Digest::of_json(
                &serde_json::to_value(&resources)
                    .map_err(|_| HostControlError::provider_contract_mismatch())?,
            )
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
        )?;
        let mut state = engine.environment_state(
            &resources,
            self.environment_plan(&capability.profile_id)?,
            evidence,
            current_timestamp(),
        )?;
        state.lifecycle = if resources.running() {
            LifecycleState::Ready
        } else {
            LifecycleState::Stopped
        };
        state.validate()?;
        Ok(response(state, Some(&resources)))
    }

    /// Resolve the read-only source for a host-local archive. The destination
    /// and its file-operation journal remain with the requesting host adapter.
    pub fn export_source(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        if self
            .unfinished_environment()
            .is_some_and(|entry| entry.launch.environment_id.as_ref() == Some(environment_id))
        {
            return Err(HostControlError::invalid(
                "selected environment launch is unfinished",
            ));
        }
        let capability = self
            .capability_snapshot()?
            .environments
            .into_iter()
            .find(|entry| {
                &entry.project_id == project_id && &entry.environment_id == environment_id
            })
            .ok_or_else(|| HostControlError::invalid("selected environment is not registered"))?;
        let profile = self
            .controller
            .profile(&capability.profile_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .clone();
        let resources = self
            .backend
            .state
            .environments
            .get(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .resources
            .clone();
        if resources.project_id() != project_id {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let request = observation_request(&profile, environment_id)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let resources = self
            .backend
            .inspect(&request, resources)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        Ok(ControllerAdminResponse::ExportSource {
            target: self.backend.state.target.clone(),
            resources: Box::new(resources),
            plan_fingerprint: self.environment_plan(&capability.profile_id)?,
        })
    }

    pub fn inspect_policy(
        &mut self,
        project_id: &Id,
        environment_id: &Id,
    ) -> Result<PolicyObservation, HostControlError> {
        let capability = self
            .capability_snapshot()?
            .environments
            .into_iter()
            .find(|entry| {
                &entry.project_id == project_id && &entry.environment_id == environment_id
            })
            .ok_or_else(|| HostControlError::invalid("selected environment is not registered"))?;
        if self
            .unfinished_environment()
            .is_some_and(|entry| entry.launch.environment_id.as_ref() == Some(environment_id))
        {
            return Err(HostControlError::invalid(
                "selected environment launch is unfinished",
            ));
        }
        let profile = self
            .controller
            .profile(&capability.profile_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .clone();
        let registered = self
            .backend
            .state
            .environments
            .get(environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?
            .clone();
        let applied: crate::PreparedLaunch = crate::project::read(
            &self
                .backend
                .store
                .root
                .join("environment-inputs")
                .join(format!("{environment_id}.json")),
        )?;
        applied.validate(&capability.runtime_id, &self.backend.state.target)?;
        if registered.resources.project_id() != project_id
            || applied.project.configuration.project_id() != project_id.as_str()
            || applied.environment_instance
                != registered.resources.environment_instance_id().clone()
            || applied.project.plan_fingerprint != self.environment_plan(&capability.profile_id)?
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let request = observation_request(&profile, environment_id)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        self.backend
            .inspect(&request, registered.resources)
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        let engine = self
            .backend
            .provider
            .discover()
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        if engine.target() != &self.backend.state.target {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let observed_at = jiff::Timestamp::now();
        let backend = engine
            .capabilities(
                &applied.project.configuration,
                &observed_at.to_string(),
                &(observed_at + jiff::SignedDuration::from_mins(5)).to_string(),
            )
            .map_err(|error| HostControlError::invalid(error.to_string()))?;
        Ok(PolicyObservation {
            project_id: project_id.clone(),
            environment_id: environment_id.clone(),
            configuration_digest: applied.project.configuration.configuration_digest().clone(),
            provider_binding: applied.project.plan.provider_binding().cloned(),
            backend,
        })
    }

    pub fn inventory(&self) -> Result<ControllerAdminResponse<R>, HostControlError> {
        let snapshot = self.capability_snapshot()?;
        let unfinished_environment = self.unfinished_environment();
        let environments = snapshot
            .environments
            .into_iter()
            .filter(|environment| {
                unfinished_environment.as_ref().is_none_or(|unfinished| {
                    unfinished.launch.environment_id.as_ref() != Some(&environment.environment_id)
                })
            })
            .map(|environment| {
                let resources = &self
                    .backend
                    .state
                    .environments
                    .get(&environment.environment_id)
                    .ok_or_else(HostControlError::provider_contract_mismatch)?
                    .resources;
                if resources.project_id().clone() != environment.project_id {
                    return Err(HostControlError::provider_contract_mismatch());
                }
                Ok(EnvironmentSummary {
                    provider_observation: resources.inventory_observation(),
                    plan_fingerprint: self.environment_plan(&environment.profile_id)?,
                    authentication_source_version: self
                        .backend
                        .state
                        .environments
                        .get(&environment.environment_id)
                        .and_then(|entry| entry.authentication_source_version.clone()),
                    environment,
                    environment_instance: resources.environment_instance_id().clone(),
                })
            })
            .collect::<Result<Vec<_>, HostControlError>>()?;
        Ok(ControllerAdminResponse::Inventory {
            projects: snapshot.projects,
            environments,
            unfinished_environment,
        })
    }

    pub fn native_host_available(&self, runtime: &Id, host: &Id, generation: u64) -> bool {
        self.controller
            .native_host_available(runtime, host, generation)
    }

    pub fn native_environment_ids(&self) -> std::collections::BTreeSet<Id> {
        self.backend
            .state
            .environments
            .iter()
            .filter(|(_, environment)| environment.resources.requires_native_lifecycle())
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn handle(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if request.operation == RuntimeControllerOperation::UpdateCodex {
            return match self.update_codex(request)? {
                ControllerAdminResponse::CodexUpdate { receipt, .. } => Ok(receipt),
                _ => Err(HostControlError::provider_contract_mismatch()),
            };
        }
        reject_service_recovery_key(&request.idempotency_key)?;
        let had_input = self.controller.pending_maintenance_input().is_some();
        let result = self.controller.handle(request, &mut self.backend);
        if had_input {
            self.cleanup_maintenance_inputs()?;
        }
        result
    }

    pub fn update_codex(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        if request.operation != RuntimeControllerOperation::UpdateCodex {
            return Err(HostControlError::provider_contract_mismatch());
        }
        reject_service_recovery_key(&request.idempotency_key)?;
        request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if let Some(receipt) = self.controller.completed_codex_update(&request)? {
            return Ok(ControllerAdminResponse::CodexUpdate {
                receipt,
                result: None,
            });
        }
        let path = maintenance_input_path(&self.backend.store.root, &request.idempotency_key);
        let input = if path.exists() {
            crate::project::read(&path)?
        } else {
            let capability = self.capability_snapshot()?;
            let selected = capability
                .environments
                .iter()
                .find(|environment| {
                    environment.environment_id == request.environment_id
                        && environment.runtime_id == request.runtime_id
                        && Some(&environment.project_id) == request.project_id.as_ref()
                        && Some(environment.profile_generation) == request.profile_generation
                        && Some(environment.environment_generation)
                            == request.expected_environment_generation
                        && environment.running
                        && environment.restart_supported
                })
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let environment = self
                .backend
                .state
                .environments
                .get(&selected.environment_id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            let resources = environment.resources.clone();
            let live = &mut self
                .backend
                .state
                .environments
                .get_mut(&selected.environment_id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?
                .codex_live;
            live.manual = true;
            live.attempted = None;
            self.backend.state.codex_preparation.manual_check = !self.package_worker.busy();
            self.backend.store.save(&self.backend.state)?;
            MaintenanceInput::CodexUpdate(self.backend.prepare_codex_update(&resources)?)
        };
        let environment_id = request.environment_id.clone();
        let receipt = self.maintain_with_input(request, input)?;
        let result = if receipt.outcome == RuntimeControllerOutcome::Observed {
            self.backend
                .state
                .environments
                .get(&environment_id)
                .and_then(|entry| entry.last_launch_codex_update.clone())
        } else {
            None
        };
        Ok(ControllerAdminResponse::CodexUpdate { receipt, result })
    }

    pub fn refresh_authentication(
        &mut self,
        request: RuntimeControllerRequest,
        authentication: Option<AuthenticationSnapshot>,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        if request.operation != RuntimeControllerOperation::RefreshAuthentication {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let receipt =
            self.maintain_with_input(request, MaintenanceInput::Authentication(authentication))?;
        Ok(ControllerAdminResponse::AuthenticationRefresh { receipt })
    }

    pub fn sync_generated(
        &mut self,
        request: RuntimeControllerRequest,
        configuration_digest: Digest,
        files: Vec<spacesuit_core::projections::ProjectionFile>,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        if request.operation != RuntimeControllerOperation::SyncGenerated {
            return Err(HostControlError::provider_contract_mismatch());
        }
        let count = files.len();
        let receipt = self.maintain_with_input(
            request,
            MaintenanceInput::Generated {
                configuration_digest,
                files,
            },
        )?;
        let synchronized = (receipt.outcome == RuntimeControllerOutcome::Observed).then_some(count);
        Ok(ControllerAdminResponse::Synchronized {
            receipt,
            synchronized,
        })
    }

    fn maintain_with_input(
        &mut self,
        request: RuntimeControllerRequest,
        input: MaintenanceInput,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        reject_service_recovery_key(&request.idempotency_key)?;
        request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        let digest = maintenance_input_digest(&input)?;
        let path = maintenance_input_path(&self.backend.store.root, &request.idempotency_key);
        if path.exists() {
            let current = crate::project::read(&path)?;
            if maintenance_input_digest(&current)? != digest {
                return Err(HostControlError::invalid(
                    "maintenance request identity has different input",
                ));
            }
        } else {
            crate::project::write(&path, &input)?;
        }
        let result = self.controller.maintain(request, digest, &mut self.backend);
        self.cleanup_maintenance_inputs()?;
        result
    }

    fn cleanup_maintenance_inputs(&self) -> Result<(), HostControlError> {
        let pending = self
            .controller
            .pending_maintenance_input()
            .map(|key| maintenance_input_path(&self.backend.store.root, key));
        let mut removed = false;
        for entry in
            fs::read_dir(&self.backend.store.root).map_err(|error| storage_failure(&error))?
        {
            let entry = entry.map_err(|error| storage_failure(&error))?;
            let name = entry.file_name();
            let Some(digest) = name
                .to_str()
                .and_then(|name| name.strip_prefix("maintenance-"))
                .and_then(|name| name.strip_suffix(".json"))
            else {
                continue;
            };
            if digest.len() != 32 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                continue;
            }
            let path = entry.path();
            if pending.as_ref() == Some(&path) {
                continue;
            }
            reject_irregular_file(&path)?;
            fs::remove_file(path).map_err(|error| storage_failure(&error))?;
            removed = true;
        }
        if removed {
            sync_directory(&self.backend.store.root)?;
        }
        Ok(())
    }

    pub fn remove_components(
        &mut self,
        request: RuntimeControllerRequest,
        preview: spacesuit_core::operations::DestructivePreview,
    ) -> Result<ControllerAdminResponse<R>, HostControlError> {
        reject_service_recovery_key(&request.idempotency_key)?;
        let had_input = self.controller.pending_maintenance_input().is_some();
        let result = self
            .controller
            .remove_components(request, preview, &mut self.backend);
        if had_input {
            self.cleanup_maintenance_inputs()?;
        }
        let receipt = result?;
        let remaining_resources = if receipt.outcome == RuntimeControllerOutcome::Observed {
            let resources = &self
                .backend
                .state
                .environments
                .get(&receipt.environment_id)
                .ok_or_else(HostControlError::provider_contract_mismatch)?
                .resources;
            self.backend
                .provider
                .remaining_resources(resources)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
        } else {
            Vec::new()
        };
        Ok(ControllerAdminResponse::ComponentRemoval {
            receipt,
            remaining_resources,
        })
    }

    pub fn handle_remote(
        &mut self,
        request: RuntimeControllerRemoteRequest,
    ) -> Result<RuntimeControllerRemoteReceipt, HostControlError> {
        reject_service_recovery_key(request.idempotency_key())?;
        if let RuntimeControllerRemoteRequest::Retained(request) = &request
            && request.operation == RuntimeControllerOperation::RecreateEnvironment
        {
            return self
                .recreate_remote(request.clone())
                .map(RuntimeControllerRemoteReceipt::Retained);
        }
        if let RuntimeControllerRemoteRequest::Retained(request) = &request
            && request.operation == RuntimeControllerOperation::UpdateCodex
        {
            return self
                .handle(request.clone())
                .map(RuntimeControllerRemoteReceipt::Retained);
        }
        let had_input = self.controller.pending_maintenance_input().is_some();
        let result = self.controller.handle_remote(request, &mut self.backend);
        if had_input {
            self.cleanup_maintenance_inputs()?;
        }
        result
    }

    fn recreate_remote(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        request
            .validate()
            .map_err(|_| HostControlError::provider_contract_mismatch())?;
        if let Some(receipt) = self.controller.recreation_receipt(&request)? {
            return Ok(receipt);
        }
        let path = self
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", request.environment_id));
        let mut launch: crate::PreparedLaunch = crate::project::read(&path)?;
        launch.validate(&request.runtime_id, &self.backend.state.target)?;
        if Some(launch.project.configuration.project_id())
            != request.project_id.as_ref().map(Id::as_str)
            || spacesuit_core::environment::derive_environment_id(
                launch.project.configuration.project_id(),
                &launch.environment_instance,
            )
            .map_err(|_| HostControlError::provider_contract_mismatch())?
                != request.environment_id.as_str()
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        launch.idempotency_key = request.idempotency_key.clone();
        // Remote recreation replaces compute under its existing storage policy.
        // Explicit scope destruction remains the confirmed private cleanup operation.
        launch.rebuild = true;
        launch.cleanup = None;
        let receipt = self.admit_prepared_launch(launch, false, Some(request.clone()))?;
        receipt.for_recreation(&request)
    }

    /// Run the admitted default-allow creation on the existing serial owner.
    /// A crash leaves the core journal intent; another launch is never allocated
    /// by this executor. Prepared inputs are retained with their environment.
    pub fn execute_pending_runtime_launch(
        &mut self,
    ) -> Result<Option<CompletedRuntimeLaunch<R>>, HostControlError> {
        self.execute_pending_runtime_launch_with_workspace(&mut |_, _| {})
    }

    pub fn execute_pending_runtime_launch_with_workspace(
        &mut self,
        workspace_ready: &mut dyn FnMut(WorkspaceReady<R>, bool),
    ) -> Result<Option<CompletedRuntimeLaunch<R>>, HostControlError> {
        self.execute_pending_runtime_launch_with_progress(workspace_ready, None)
    }

    pub fn execute_pending_runtime_launch_with_progress(
        &mut self,
        workspace_ready: &mut dyn FnMut(WorkspaceReady<R>, bool),
        launch_progress: Option<spacesuit_core::backend::LaunchProgressObserver>,
    ) -> Result<Option<CompletedRuntimeLaunch<R>>, HostControlError> {
        use spacesuit_core::backend::RuntimePhaseTiming;
        let Some((request, instance, input_digest)) = self.controller.pending_runtime_launch()?
        else {
            return Ok(None);
        };
        let _pending_timing =
            RuntimePhaseTiming::new(&request.idempotency_key, "runtime.pending-launch");
        let environment_id = Id::new(
            spacesuit_core::environment::derive_environment_id(
                request.project_id.as_str(),
                &instance,
            )
            .map_err(|_| HostControlError::provider_contract_mismatch())?,
        )?;
        let result = self.launch_registered_project(
            &request,
            &instance,
            &environment_id,
            input_digest.as_ref(),
            launch_progress,
            workspace_ready,
        );
        let mut timing =
            RuntimePhaseTiming::new(&request.idempotency_key, "runtime.launch-outcome");
        let (receipt, connection) = match result {
            Ok((receipt, connection)) => Ok((receipt, Some(connection))),
            Err(error) => {
                // Failure to inspect is uncertainty, not permission to release
                // quota or allocate different resources.
                let absent = self
                    .backend
                    .provider
                    .fresh_resources_absent(&request.project_id, &environment_id)
                    .unwrap_or(false);
                eprintln!(
                    "Environment launch {environment_id} failed ({}).",
                    error.code
                );
                self.controller
                    .finish_runtime_launch_failure(
                        &request.idempotency_key,
                        RuntimeControllerErrorCode::Runtime,
                        !absent,
                        Some(
                            format!("{error}")
                                .chars()
                                .map(|character| {
                                    if character.is_ascii_graphic() || character == ' ' {
                                        character
                                    } else {
                                        ' '
                                    }
                                })
                                .take(512)
                                .collect(),
                        ),
                    )
                    .map(|receipt| (receipt, None))
            }
        }?;
        timing.next("runtime.launch-input-retirement");
        self.discard_unadmitted_launch_inputs()?;
        if matches!(
            receipt.outcome,
            spacesuit_core::runtime_control::FreshOutcome::Created
                | spacesuit_core::runtime_control::FreshOutcome::Failed
        ) {
            timing.next("runtime.launch-state-publication");
            if let Some(selection) = self
                .backend
                .state
                .codex_preparation
                .launches
                .get_mut(&environment_id)
            {
                selection.package = None;
            }
            self.backend.state.codex_preparation.working = None;
            if receipt.outcome == spacesuit_core::runtime_control::FreshOutcome::Failed {
                self.backend
                    .state
                    .codex_preparation
                    .launches
                    .remove(&environment_id);
            }
            self.backend.store.save(&self.backend.state)?;
        }
        Ok(Some((receipt, connection)))
    }

    /// An ordinary retry has its own public receipt, but cannot replace the
    /// physical identity of an unfinished, journalled workspace operation.
    fn workspace_launch_request(
        &self,
        request: &spacesuit_core::runtime_control::CreateFreshRequest,
        instance: &EnvironmentInstanceId,
        environment: &Id,
        rebuild: bool,
    ) -> Result<spacesuit_core::runtime_control::CreateFreshRequest, HostControlError> {
        let Some(progress) = self
            .backend
            .state
            .physical_effect
            .as_ref()
            .filter(|progress| progress.resources.environment_id() == environment)
        else {
            return Ok(request.clone());
        };
        for original in self
            .controller
            .runtime_launch_attempts(&request.project_id, instance)
        {
            let effect = spacesuit_core::backend::effect_identity(
                &spacesuit_core::backend::launch_operation_id(&original)?,
                "ensure-workspace",
            )?;
            if effect
                != (
                    progress.operation_id.clone(),
                    progress.idempotency_key.clone(),
                )
            {
                continue;
            }
            let outcome = self
                .controller
                .fresh_receipt(&original.idempotency_key)?
                .outcome;
            if !matches!(
                outcome,
                spacesuit_core::runtime_control::FreshOutcome::Pending
                    | spacesuit_core::runtime_control::FreshOutcome::Uncertain
            ) {
                continue;
            }
            let mut selected = request.clone();
            selected.idempotency_key = original.idempotency_key.clone();
            if selected != original
                || (rebuild && original.idempotency_key != request.idempotency_key)
            {
                return Err(HostControlError::invalid(
                    "unfinished workspace operation must be recovered with its original launch inputs before changing them",
                ));
            }
            return Ok(original);
        }
        Ok(request.clone())
    }

    fn launch_registered_project(
        &mut self,
        request: &spacesuit_core::runtime_control::CreateFreshRequest,
        instance: &spacesuit_core::environment::EnvironmentInstanceId,
        environment_id: &Id,
        input_digest: Option<&Digest>,
        launch_progress: Option<spacesuit_core::backend::LaunchProgressObserver>,
        workspace_ready: &mut dyn FnMut(WorkspaceReady<R>, bool),
    ) -> Result<(FreshReceipt, LaunchedEnvironment<R>), HostControlError> {
        use spacesuit_core::backend::RuntimePhaseTiming;
        spacesuit_core::backend::LaunchStage::PreparingInputs.report(launch_progress.as_ref());
        let mut timing =
            RuntimePhaseTiming::new(&request.idempotency_key, "runtime.launch-input-selection");
        let inputs = self.backend.store.root.join("environment-inputs");
        ensure_private_directory(&inputs)?;
        let input_path = self.launch_input_path(&request.idempotency_key);
        let applied_path = inputs.join(format!("{environment_id}.json"));
        let applied: Option<crate::PreparedLaunch> = if applied_path.exists() {
            let applied: crate::PreparedLaunch = crate::project::read(&applied_path)?;
            applied.validate(&request.runtime_id, &self.backend.state.target)?;
            if applied.environment_instance != *instance
                || applied.project.configuration.project_id() != request.project_id.as_str()
            {
                return Err(HostControlError::provider_contract_mismatch());
            }
            Some(applied)
        } else {
            None
        };
        let staged: Option<crate::PreparedLaunch> = if input_path.exists() {
            Some(crate::project::read(&input_path)?)
        } else {
            None
        };
        // An interrupted pre-admission write has no authority over a later
        // remote Fresh request. Only matching admitted inputs may be reused.
        let staged = staged.filter(|launch| launch.idempotency_key == request.idempotency_key);
        let launch: crate::PreparedLaunch = if let Some(launch) = staged {
            launch
        } else if let Some(applied) = &applied {
            applied.clone()
        } else if input_digest.is_none() {
            crate::PreparedLaunch {
                project: self.prepared_project(&request.project_id)?,
                environment_instance: instance.clone(),
                idempotency_key: request.idempotency_key.clone(),
                rebuild: false,
                cleanup: None,
                desktop_public_key: None,
                source_ref: request.source_ref.clone(),
            }
        } else {
            return Err(HostControlError::invalid(
                "selected prepared launch inputs are unavailable",
            ));
        };
        launch.validate(&request.runtime_id, &self.backend.state.target)?;
        let actual_digest = launch.digest()?;
        let selected_request = spacesuit_core::runtime_control::CreateFreshRequest {
            session_name: request.session_name.clone(),
            ..launch.request()?
        };
        if selected_request != *request
            || launch.environment_instance != *instance
            || input_digest.is_some_and(|expected| expected != &actual_digest)
        {
            return Err(HostControlError::invalid(
                "selected launch inputs differ from the admitted operation",
            ));
        }
        crate::project::write(&input_path, &launch)?;
        let project = &launch.project;
        timing.next("runtime.launch-update-selection");
        let saved = self.saved_prepared_project(&request.project_id)?;
        let saved_inputs = saved.as_ref().is_some_and(|saved| {
            project.prepared_input_reference.is_some()
                && project.prepared_input_reference == saved.prepared_input_reference
        });
        let latest_policy = match saved {
            Some(saved) => saved,
            None if !project.configuration.project_registration_auto_update() => project.clone(),
            None => {
                return Err(HostControlError::invalid(
                    "saved project definition is unavailable",
                ));
            }
        };
        let automatic = latest_policy.configuration.codex_auto_update_enabled();
        let existing = self
            .backend
            .state
            .codex_preparation
            .launches
            .get(environment_id)
            .cloned();
        let mut selection = if let Some(selected) = existing.filter(|selected| {
            selected.parent == project.image.digest()
                && (selected.operation == request.idempotency_key || !launch.rebuild)
        }) {
            selected
        } else {
            let image = if automatic && project.codex_image_refresh_allowed {
                self.backend
                    .state
                    .codex_preparation
                    .matching_image(&project.image.digest())
                    .unwrap_or_else(|| project.image.clone())
            } else {
                project.image.clone()
            };
            crate::codex_preparation::LaunchSelection {
                operation: request.idempotency_key.clone(),
                parent: project.image.digest(),
                image,
                package: (automatic && latest_policy.configuration.codex_update_on_start())
                    .then(|| self.backend.state.codex_preparation.candidate.clone())
                    .flatten(),
            }
        };
        if !launch.rebuild
            && let Some(prior) = self.backend.state.environments.get(environment_id)
            && (prior.resources.image().clone() == project.image
                || applied
                    .as_ref()
                    .is_some_and(|applied| applied.project.image == project.image))
        {
            selection.image = prior.resources.image().clone();
            if selection.operation != request.idempotency_key {
                selection.package = (automatic
                    && latest_policy.configuration.codex_update_on_start())
                .then(|| self.backend.state.codex_preparation.candidate.clone())
                .flatten();
                selection.operation = request.idempotency_key.clone();
            }
        }
        // A changed policy cannot authorize a new automatic effect on replay.
        // Uncertain creations retain their exact image until explicitly reconciled.
        if !automatic
            && selection.image != project.image
            && !self.backend.state.environments.contains_key(environment_id)
        {
            return Err(HostControlError::invalid(
                "automatic image selection was disabled during an admitted creation; reconcile that creation before retrying",
            ));
        }
        self.backend
            .state
            .codex_preparation
            .launches
            .insert(environment_id.clone(), selection.clone());
        self.backend.state.codex_preparation.working = selection
            .package
            .as_ref()
            .map(|release| release.package_digest.clone());
        if let Some(environment) = self.backend.state.environments.get_mut(environment_id) {
            environment.verified_runtime = None;
        }
        self.backend.store.save(&self.backend.state)?;
        let cache_root = crate::codex_preparation::cache_root(&self.backend.store.root);
        let mut cache_unavailable = false;
        let load_archive = |release: &crate::codex_update::OfficialCodexRelease| {
            let archive = crate::codex_preparation::read_archive(&cache_root, release);
            cache_unavailable = archive.is_err();
            archive.ok()
        };
        let cached = if automatic && latest_policy.configuration.codex_update_on_start() {
            selection
                .package
                .clone()
                .map(|release| (release, load_archive))
        } else {
            None
        };
        timing.next("runtime.launch-workspace-request");
        let retained_prior = self.backend.state.environments.get(environment_id).cloned();
        let prior = retained_prior.as_ref();
        if launch.rebuild
            && let Some(prior) = prior
            && prior.readiness.radio_authorized_public_key.is_some()
        {
            fence_hub_environment(
                self.backend.provider.as_mut(),
                &request.project_id,
                environment_id,
                prior.environment_generation,
                &request.idempotency_key,
            )?;
        }
        let mut ensure = project.workspace_request(
            &self.backend.state.target,
            instance,
            request.source_ref.as_ref(),
            prior.map(|entry| &entry.resources),
            launch.rebuild,
        )?;
        ensure.cleanup = launch.cleanup.clone();
        ensure.image = if !launch.rebuild
            && prior.is_some_and(|prior| {
                prior.resources.image().clone() == selection.image
                    && selection.parent == project.image.digest()
            }) {
            prior.expect("prior was checked").resources.image().clone()
        } else {
            selection.image
        };
        let workspace_request =
            self.workspace_launch_request(request, instance, environment_id, launch.rebuild)?;
        let ensure_effect = spacesuit_core::backend::effect_identity(
            &spacesuit_core::backend::launch_operation_id(&workspace_request)?,
            "ensure-workspace",
        )?;
        if let Some(progress) = self
            .backend
            .state
            .physical_effect
            .as_ref()
            .filter(|progress| {
                (
                    progress.operation_id.clone(),
                    progress.idempotency_key.clone(),
                ) == ensure_effect
                    && progress.resources.environment_id() == environment_id
            })
        {
            ensure.prior = Some(progress.resources.clone());
        }
        let operation = RuntimeEffect {
            operation_id: spacesuit_core::backend::launch_operation_id(&workspace_request)?,
            idempotency_key: workspace_request.idempotency_key.clone(),
            plan: &project.plan,
            staged_runtime: prior
                .filter(|entry| {
                    !launch.rebuild
                        && entry.resources.defers_runtime_activation()
                        && (automatic || entry.codex_live.manual)
                })
                .and_then(|entry| entry.codex_live.prepared.as_ref()),
            process_generation: prior
                .map_or(Some(1), |entry| {
                    entry.readiness.app_server_process_generation.checked_add(1)
                })
                .ok_or_else(HostControlError::provider_contract_mismatch)?,
            preserve_compute_intent: false,
        };
        RuntimePhaseTiming::link(&request.idempotency_key, &operation.operation_id);
        let authentication_source_version = project
            .authentication
            .as_ref()
            .map(|snapshot| snapshot.source_version().clone())
            .or_else(|| prior.and_then(|entry| entry.authentication_source_version.clone()));
        timing.next("runtime.launch-effects");
        let pending = self
            .pending_launch_receipt()
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        let launched = self.backend.with_physical_progress(None, |provider| {
            launch_environment(
                provider,
                project,
                &operation,
                ensure,
                launch.desktop_public_key.as_deref(),
                prior,
                applied.as_ref().map(|applied| &applied.project),
                launch.cleanup.as_ref(),
                cached,
                launch_progress,
                &mut |environment_generation, resources| {
                    workspace_ready(
                        WorkspaceReady {
                            receipt: pending.clone(),
                            environment_generation,
                            resources: resources.clone(),
                        },
                        saved_inputs,
                    );
                },
            )
        });
        if cache_unavailable {
            self.backend.state.codex_preparation.phase = crate::CodexUpdatePhase::Deferred;
            self.backend.state.codex_preparation.reason = Some(
                "the verified package cache is unavailable; request preparation again".to_owned(),
            );
            self.backend.store.save(&self.backend.state)?;
        }
        let (mut launched, key) = launched??;
        timing.next("runtime.environment-publication");
        let readiness = EnvironmentReadinessRegistration::for_clients(
            &launched.process,
            &launched.ssh,
            launch.desktop_public_key.as_deref().map(str::as_bytes),
            key.as_deref().map(str::as_bytes),
        )?;
        let (profile, realization, environment_generation) = self.environment_registration(
            project.plan.clone(),
            project.project_quota,
            launched.environment_generation,
            &readiness,
            &launched.resources,
            Some(&request.idempotency_key),
        )?;
        let (ssh_host, ssh_port, ssh_user) = if key.is_none() {
            (
                launched.ssh.endpoint.host_address.clone(),
                launched.ssh.endpoint.host_port,
                launched.ssh.endpoint.runtime_user.clone(),
            )
        } else {
            let endpoint = launched
                .ssh
                .radio_endpoint
                .as_ref()
                .ok_or_else(HostControlError::provider_contract_mismatch)?;
            (
                endpoint.host.clone(),
                endpoint.port,
                endpoint.runtime_user.clone(),
            )
        };
        let connection = RuntimeConnectionFacts {
            ssh_host,
            ssh_port,
            ssh_user,
            ssh_host_public_key: launched.ssh.host_public_key.clone(),
            session_public_key: key,
            plan_fingerprint: project.plan_fingerprint.clone(),
            architecture: match launched.runtime.architecture {
                crate::TargetArchitecture::Amd64 => {
                    spacesuit_core::operations::TargetArchitecture::Amd64
                }
                crate::TargetArchitecture::Arm64 => {
                    spacesuit_core::operations::TargetArchitecture::Arm64
                }
            },
            codex_release: launched.runtime.release.clone(),
            codex_digest: launched.runtime.runtime_digest.clone(),
        };
        let (environment, process) = self.backend.import_completed_launch(
            &profile,
            RuntimeEnvironmentImport {
                realization,
                environment_generation,
                readiness,
                resources: launched.resources.clone(),
                authentication_source_version,
                last_launch_codex_update: launched.last_launch_codex_update.clone(),
            },
            &launched,
            launch.cleanup.as_ref(),
        )?;
        let process = process
            .ok_or_else(|| HostControlError::invalid("launched app-server is no longer ready"))?;
        fs::rename(&input_path, &applied_path).map_err(|error| storage_failure(&error))?;
        sync_directory(&inputs)?;
        if !project.configuration.network_control_enabled()
            && !project.configuration.collaboration().enabled
        {
            self.configure_collaboration(
                &request.project_id,
                project.configuration.configuration_digest(),
                &project.configuration.collaboration(),
                None,
            )?;
        }
        if project.configuration.radio_enabled() {
            timing.next("runtime.hub-registration");
            let receipt = self.controller.runtime_launch_receipt(
                &request.idempotency_key,
                &profile,
                &environment,
                connection.clone(),
            )?;
            register_launch_in_hub(self.backend.provider.as_mut(), &receipt, instance).map_err(
                |error| spacesuit_core::backend::at_step("register-hub-environment", error),
            )?;
            self.reconcile_collaboration_environment(&environment.environment_id)?;
        }
        let stored = self
            .backend
            .state
            .environments
            .get(&environment.environment_id)
            .ok_or_else(HostControlError::provider_contract_mismatch)?;
        require_exact_ownership(&environment.ownership, stored.resources.primary_ownership())?;
        if !stored.resources.running()
            || stored.resources.target_fingerprint() != self.backend.state.target.fingerprint()
            || stored.resources.compute_instance_id() != launched.resources.compute_instance_id()
            || stored.environment_generation != environment.environment_generation
            || launched.runtime.primary_container_id != process.primary_container_id
            || launched.runtime.runtime_digest != process.runtime_digest
            || !stored.readiness.matches_process(
                &stored.resources,
                &process,
                environment.app_server_process_generation,
            )
        {
            return Err(HostControlError::invalid(
                "launched environment changed before completion",
            ));
        }
        // Hub registration and collaboration publication do not change this
        // process. Use its final verified observation and the persisted resources.
        launched.environment_generation = stored.environment_generation;
        launched.process = process;
        launched.resources = stored.resources.clone();
        launched.last_launch_codex_update = stored.last_launch_codex_update.clone();
        timing.next("runtime.launch-receipt");
        let receipt = self.controller.finish_runtime_launch(
            &request.idempotency_key,
            profile,
            environment,
            connection,
        )?;
        Ok((receipt, launched))
    }

    /// Start one read-only survey after the caller's quiet interval. Journaled
    /// repair remains on this owner; the worker receives no store or journal.
    pub fn start_service_recovery(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if self.recovery_worker.is_some() {
            return Ok(None);
        }
        let collaboration = self.prepare_collaboration_recovery(true).ok().flatten();
        let (environment, immediate) = match self.prepare_environment_recovery(after) {
            Ok((environment, receipt)) => (environment, Ok(receipt)),
            Err(error) => (None, Err(error)),
        };
        if environment.is_none() && collaboration.is_none() {
            return immediate;
        }
        self.spawn_recovery_survey(move |provider| {
            let collaboration = collaboration.map(|check| {
                let result = provider.collaboration_hub(
                    "get-collaboration",
                    serde_json::json!({"projectId": check.project}),
                );
                (check, result)
            });
            let environment = environment.map(|captured| {
                let result = captured
                    .environment
                    .readiness
                    .app_server_request(
                        captured.environment.resources.clone(),
                        captured.environment.readiness.app_server_process_generation,
                    )
                    .map_err(|_| ProviderFailure {
                        diagnostic: None,
                        retryable: false,
                        may_have_mutated: false,
                    })
                    .and_then(|request| {
                        if provider.retained_services_need_recovery(request)? {
                            return Ok(true);
                        }
                        if captured
                            .environment
                            .readiness
                            .radio_authorized_public_key
                            .is_none()
                            || !captured.recorded.running
                            || captured.environment.resources.requires_native_lifecycle()
                        {
                            return Ok(false);
                        }
                        retained_hub_route(
                            provider,
                            &captured.environment.resources,
                            captured.environment.environment_generation,
                            &captured.environment.readiness,
                            &captured.plan,
                        )
                        .map(|(_, stale)| stale)
                        .map_err(|failure| ProviderFailure {
                            diagnostic: None,
                            retryable: failure.retryable,
                            may_have_mutated: false,
                        })
                    });
                RecoveryStage::Detection(captured, result)
            });
            RecoverySurvey {
                environment,
                collaboration,
            }
        })?;
        immediate
    }

    /// Use the same finite survey worker as service recovery. The independent
    /// cursor lets a busy project keep working while other live logins converge.
    pub fn start_live_auth_observation(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if self.recovery_worker.is_some() {
            return Ok(None);
        }
        let (environment, immediate) = self.prepare_environment_recovery(after)?;
        let Some(captured) = environment.filter(|captured| {
            captured.recorded.running && !captured.environment.resources.requires_native_lifecycle()
        }) else {
            return Ok(immediate);
        };
        let resources = &captured.environment.resources;
        let Some(project) =
            self.applied_project(resources.project_id(), resources.environment_instance_id())?
        else {
            return Ok(immediate);
        };
        if !matches!(
            configured_authentication_delivery(&project.configuration),
            Ok(Some(AuthenticationDelivery::Live))
        ) {
            return Ok(immediate);
        }
        let mount = crate::live_auth::view(&project.projections.mounts).cloned();
        let plan = project.plan;
        self.spawn_recovery_survey(move |provider| {
            let environment = idle_changed_account(provider, &captured, &plan, mount.as_ref())
                .map(|activity| RecoveryStage::LiveAccountChanged(captured, activity));
            RecoverySurvey {
                environment,
                collaboration: None,
            }
        })?;
        Ok(immediate)
    }

    fn spawn_recovery_survey(
        &mut self,
        observe: impl FnOnce(&mut dyn RuntimeProvider<ResourceSet = R>) -> RecoverySurvey<R>
        + Send
        + 'static,
    ) -> Result<(), HostControlError> {
        let mut provider = self.backend.provider.fork();
        provider.set_progress_recorder(None);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("service-recovery".to_owned())
            .spawn(move || {
                let _ = send.send(observe(provider.as_mut()));
            })
            .map_err(|_| HostControlError::backend_failure(true))?;
        self.recovery_worker = Some(receive);
        Ok(())
    }

    fn prepare_environment_recovery(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<
        (
            Option<RecoveryEnvironment<R>>,
            Option<RuntimeControllerReceipt>,
        ),
        HostControlError,
    > {
        if let Some(key) = self.controller.pending_maintenance_input() {
            let input: MaintenanceInput =
                crate::project::read(&maintenance_input_path(&self.backend.store.root, key))?;
            if input.resumable_request().is_some() {
                return Ok((None, None));
            }
        }
        if let Some(pending) = self.controller.pending_stop().cloned() {
            return self
                .controller
                .handle(pending, &mut self.backend)
                .map(|receipt| (None, Some(receipt)));
        }
        if let Some(pending) = &self.backend.state.pending {
            return if pending.recovery_only || is_compute_recovery(&pending.request) {
                self.controller
                    .handle(pending.request.clone(), &mut self.backend)
                    .map(|receipt| (None, Some(receipt)))
            } else {
                Ok((None, None))
            };
        }
        let snapshot = self.controller.capability_snapshot()?;
        let selected = snapshot
            .environments
            .iter()
            .find(|environment| {
                after
                    .as_ref()
                    .is_none_or(|after| environment.environment_id > *after)
            })
            .or_else(|| snapshot.environments.first());
        *after = selected.map(|environment| environment.environment_id.clone());
        let environment = if let Some(capability) = selected.filter(|value| value.restart_supported)
        {
            self.backend
                .complete_storage_transfer(&capability.environment_id)?;
            let profile = self
                .controller
                .profile(&capability.profile_id)
                .cloned()
                .ok_or_else(|| HostControlError::backend_failure(false))?;
            let plan = self
                .backend
                .realization(&profile)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?
                .plan_fingerprint;
            let environment = self
                .backend
                .state
                .environments
                .get(&capability.environment_id)
                .cloned()
                .ok_or_else(|| HostControlError::backend_failure(false))?;
            let recorded = self
                .controller
                .environment(&capability.environment_id)
                .cloned()
                .ok_or_else(|| HostControlError::backend_failure(false))?;
            let request = observation_request(&profile, &capability.environment_id)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
            let captured = RecoveryEnvironment {
                target: self.backend.state.target.clone(),
                plan,
                profile,
                recorded,
                environment,
                request,
            };
            self.recovery_is_current(&captured).then_some(captured)
        } else {
            None
        };
        Ok((environment, None))
    }

    pub fn service_recovery_pending(&self) -> bool {
        self.recovery_worker.is_some()
    }

    /// Security observations and already admitted repairs keep their own quiet
    /// cadence, even while a service hint or full validation is blocked.
    pub fn start_protection_observation(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if self.protection_worker.is_some() {
            return Ok(None);
        }
        let (environment, immediate) = self.prepare_environment_recovery(after)?;
        let Some(captured) = environment else {
            return Ok(immediate);
        };
        let mut provider = self.backend.provider.fork();
        provider.set_progress_recorder(None);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("retained-protection".to_owned())
            .spawn(move || {
                let result = provider
                    .observe_protection(&captured.environment.resources)
                    .map(
                        |resources| spacesuit_core::backend::RuntimeRecoveryObservation {
                            resources,
                            services: None,
                            hub_attachment_required: false,
                        },
                    );
                let _ = send.send((captured, result));
            })
            .map_err(|_| HostControlError::backend_failure(true))?;
        self.protection_worker = Some(receive);
        Ok(immediate)
    }

    pub fn protection_observation_pending(&self) -> bool {
        self.protection_worker.is_some()
    }

    pub fn poll_protection_observation(
        &mut self,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(worker) = &self.protection_worker else {
            return Ok(None);
        };
        let result = match worker.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.protection_worker = None;
                return Err(HostControlError::backend_failure(true));
            }
        };
        self.protection_worker = None;
        let (captured, result) = result;
        if !self.recovery_is_current(&captured) {
            return Ok(None);
        }
        self.accept_environment_recovery(captured, result)
    }

    /// Poll without blocking owner work. Dropping the owner drops this receiver;
    /// shutdown never waits for a provider survey.
    pub fn poll_service_recovery(
        &mut self,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let Some(worker) = &self.recovery_worker else {
            return Ok(None);
        };
        let result = match worker.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return Ok(None),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.recovery_worker = None;
                return Err(HostControlError::backend_failure(true));
            }
        };
        self.recovery_worker = None;
        self.accept_recovery_survey(result)
    }

    fn recovery_is_current(&self, captured: &RecoveryEnvironment<R>) -> bool {
        let id = &captured.recorded.environment_id;
        let Some(current) = self.backend.state.environments.get(id) else {
            return false;
        };
        // Independent protection reads may refresh observation timestamps. They
        // cannot invalidate an otherwise identical in-flight service binding,
        // nor can a changed admission, resource identity or boot be ignored.
        let before = &captured.environment.resources;
        let after = &current.resources;
        let same_admission = match (before.admission_snapshot(), after.admission_snapshot()) {
            (Some(before), Some(after)) => {
                before.context == after.context
                    && before.binding == after.binding
                    && before.observation == after.observation
                    && before.quiescence == after.quiescence
            }
            (None, None) => true,
            _ => false,
        };
        let same_resources = before == after
            || (same_admission
                && before
                    .identity_fingerprint()
                    .ok()
                    .zip(after.identity_fingerprint().ok())
                    .is_some_and(|(before, after)| before == after)
                && before.primary_ownership() == after.primary_ownership()
                && before.compute_instance_id() == after.compute_instance_id()
                && before.running() == after.running()
                && before.compute_stopped() == after.compute_stopped()
                && before.has_pending_storage_transfer() == after.has_pending_storage_transfer());
        let mut expected = captured.environment.clone();
        expected.resources = current.resources.clone();
        self.backend.state.target == captured.target
            && self.controller.profile(&captured.profile.profile_id) == Some(&captured.profile)
            && self.controller.environment(id) == Some(&captured.recorded)
            && same_resources
            && current == &expected
            && !self.controller.environment_has_pending_operation(id)
            && self.backend.state.pending.is_none()
            && self.backend.state.physical_effect.is_none()
            && captured.environment.codex_live.drain.is_none()
            && !captured
                .environment
                .resources
                .has_pending_storage_transfer()
    }

    fn accept_recovery_survey(
        &mut self,
        result: RecoverySurvey<R>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        if let Some((check, status)) = result.collaboration {
            let _ = self.accept_collaboration_recovery(check, status);
        }
        match result.environment {
            Some(RecoveryStage::LiveAccountChanged(captured, idle_activity))
                if self.recovery_is_current(&captured) =>
            {
                let mut nonce = [0_u8; 16];
                getrandom::getrandom(&mut nonce)
                    .map_err(|_| HostControlError::backend_failure(true))?;
                let key = Digest::of_bytes(&nonce);
                let request = RuntimeControllerRequest {
                    operation: RuntimeControllerOperation::RefreshAuthentication,
                    project_id: Some(captured.recorded.project_id.clone()),
                    profile_generation: Some(captured.recorded.profile_generation),
                    expected_environment_generation: Some(captured.recorded.environment_generation),
                    idempotency_key: Id::new(format!("auth-follow-{}", &key.as_str()[7..39]))?,
                    ..captured.request
                };
                let input = MaintenanceInput::FollowLiveAuthentication {
                    request: request.clone(),
                    process_generation: captured.recorded.app_server_process_generation,
                    idle_activity,
                };
                self.maintain_with_input(request, input).map(Some)
            }
            Some(RecoveryStage::Detection(captured, result))
                if self.recovery_is_current(&captured) =>
            {
                match result {
                    Ok(false) => Ok(None),
                    Ok(true) => self.start_recovery_validation(captured).map(|()| None),
                    Err(failure) => Err(HostControlError::backend_failure(failure.retryable)),
                }
            }
            Some(RecoveryStage::Validation((captured, result)))
                if self.recovery_is_current(&captured) =>
            {
                // Failure is uncertainty, never an implicit repair request.
                let observation = result
                    .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
                self.accept_environment_recovery(captured, Ok(observation))
            }
            _ => Ok(None),
        }
    }

    fn start_recovery_validation(
        &mut self,
        captured: RecoveryEnvironment<R>,
    ) -> Result<(), HostControlError> {
        let request = captured.environment.readiness.app_server_request(
            captured.environment.resources.clone(),
            captured.environment.readiness.app_server_process_generation,
        )?;
        let mut provider = self.backend.provider.fork();
        provider.set_progress_recorder(None);
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("service-validation".to_owned())
            .spawn(move || {
                let result = provider.observe_recovery(request);
                let _ = send.send(RecoverySurvey {
                    environment: Some(RecoveryStage::Validation((captured, result))),
                    collaboration: None,
                });
            })
            .map_err(|_| HostControlError::backend_failure(true))?;
        self.recovery_worker = Some(receive);
        Ok(())
    }

    fn accept_environment_recovery(
        &mut self,
        captured: RecoveryEnvironment<R>,
        result: Result<spacesuit_core::backend::RuntimeRecoveryObservation<R>, ProviderFailure>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let RecoveryEnvironment {
            profile,
            plan,
            recorded,
            mut environment,
            request,
            ..
        } = captured;
        let survey = match result {
            Ok(survey) => survey,
            Err(failure)
                if !failure.retryable
                    && self.backend.state.target.provider()
                        == spacesuit_core::backend::ProviderKind::Kubernetes
                    && environment.resources.running() =>
            {
                let mut nonce = [0u8; 16];
                getrandom::getrandom(&mut nonce)
                    .map_err(|_| HostControlError::backend_failure(true))?;
                let digest = Digest::of_bytes(&nonce);
                return self
                    .controller
                    .handle(
                        RuntimeControllerRequest {
                            operation: RuntimeControllerOperation::StartEnvironment,
                            project_id: Some(profile.project_id),
                            profile_generation: Some(profile.generation),
                            expected_environment_generation: Some(recorded.environment_generation),
                            creation_idempotency_key: None,
                            idempotency_key: Id::new(format!(
                                "{COMPUTE_RECOVERY_PREFIX}{}",
                                &digest.as_str()[7..39]
                            ))?,
                            ..request
                        },
                        &mut self.backend,
                    )
                    .map(Some);
            }
            Err(failure) => return Err(HostControlError::backend_failure(failure.retryable)),
        };
        let resources = survey.resources;
        // Protection survives a failed service query, and historical process
        // facts in a degraded/revoked resource set are never service evidence.
        self.retain_protection_observation(&recorded.environment_id, &resources)?;
        if resources.protection_requires_stop() {
            let digest = Digest::of_json(&serde_json::json!({
                "environment": recorded.environment_id,
                "generation": recorded.environment_generation,
                "boot": resources.compute_instance_id(),
            }))
            .map_err(|_| HostControlError::backend_failure(false))?;
            return self
                .controller
                .handle(
                    RuntimeControllerRequest {
                        operation: RuntimeControllerOperation::StopEnvironment,
                        project_id: Some(profile.project_id),
                        profile_generation: Some(profile.generation),
                        expected_environment_generation: Some(recorded.environment_generation),
                        creation_idempotency_key: None,
                        retain_state: Some(true),
                        idempotency_key: Id::new(format!(
                            "{PROTECTION_STOP_PREFIX}{}",
                            &digest.as_str()[7..39]
                        ))?,
                        ..request
                    },
                    &mut self.backend,
                )
                .map(Some);
        }
        if matches!(
            resources
                .admission_snapshot()
                .map(|value| value.observation),
            Some(AdmissionObservation::Degraded(_))
        ) {
            return Ok(None);
        }
        let process = survey
            .services
            .transpose()
            .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        if process
            .as_ref()
            .and_then(Option::as_ref)
            .is_some_and(|process| {
                process.process_generation == 0
                    || !environment.readiness.matches_process(
                        &resources,
                        process,
                        process.process_generation,
                    )
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        if survey.hub_attachment_required {
            self.backend
                .provider
                .restore_hub_attachment(&resources)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
        }
        let generation = process.as_ref().and_then(Option::as_ref).map_or(
            environment.readiness.app_server_process_generation,
            |process| process.process_generation,
        );
        environment.resources = resources;
        environment.readiness.app_server_process_generation = generation;
        let changed = environment.environment_generation != recorded.environment_generation
            || environment.resources.running() != recorded.running
            || generation != recorded.app_server_process_generation;
        let observed = if changed {
            self.backend
                .save_live_environment(&environment)
                .map_err(|failure| HostControlError::backend_failure(failure.retryable))?;
            Some(
                self.controller
                    .accept_observation(&request, observation(&environment, generation))?,
            )
        } else {
            None
        };
        if environment.readiness.radio_authorized_public_key.is_some()
            && process.as_ref().is_some_and(Option::is_some)
        {
            // Radio may have fenced the unreachable route before this recovery
            // restored the Hub's network attachment. The current native process
            // was verified above; restore the exact route without restarting it.
            refresh_hub_environment(
                self.backend.provider.as_mut(),
                &environment.resources,
                environment.environment_generation,
                &environment.readiness,
                &plan,
            )?;
        }
        if !environment.resources.running()
            || environment.resources.requires_native_lifecycle()
            || process != Some(None)
        {
            return Ok(observed);
        }
        let digest = Digest::of_json(&serde_json::json!({
            "profile": profile.realization_digest,
            "environmentId": recorded.environment_id,
            "environmentGeneration": recorded.environment_generation,
            "processGeneration": recorded.app_server_process_generation,
            "computeInstanceId": environment.resources.compute_instance_id(),
        }))
        .map_err(|_| HostControlError::invalid("service recovery identity is invalid"))?;
        let request = RuntimeControllerRequest {
            operation: RuntimeControllerOperation::RestartEnvironment,
            project_id: Some(profile.project_id),
            profile_generation: Some(profile.generation),
            expected_environment_generation: Some(recorded.environment_generation),
            creation_idempotency_key: None,
            idempotency_key: Id::new(format!(
                "{SERVICE_RECOVERY_PREFIX}{}",
                &digest.as_str()[7..39]
            ))?,
            ..request
        };
        let had_input = self.controller.pending_maintenance_input().is_some();
        let result = self.controller.handle(request, &mut self.backend).map(Some);
        if had_input {
            self.cleanup_maintenance_inputs()?;
        }
        result
    }

    #[cfg(test)]
    fn recover_next_environment(
        &mut self,
        after: &mut Option<Id>,
    ) -> Result<Option<RuntimeControllerReceipt>, HostControlError> {
        let immediate = self.start_service_recovery(after)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while self.service_recovery_pending() {
            let result = self.poll_service_recovery()?;
            if !self.service_recovery_pending() {
                return Ok(result.or(immediate));
            }
            assert!(
                std::time::Instant::now() < deadline,
                "recovery worker timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Ok(immediate)
    }

    pub fn register_fresh_host(
        &mut self,
        registration: FreshHostRegistration,
    ) -> Result<(), HostControlError> {
        if registration.target_fingerprint != *self.backend.state.target.fingerprint() {
            return Err(HostControlError::invalid(
                "Fresh host target differs from the controller target",
            ));
        }
        self.controller.register_fresh_host(registration)
    }

    pub fn revoke_fresh_host(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<(), HostControlError> {
        self.controller.revoke_fresh_host(runtime, host, generation)
    }

    pub fn begin_fresh_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<spacesuit_core::runtime_control::FreshWaitLease, HostControlError> {
        self.controller.begin_fresh_wait(runtime, host, generation)
    }

    pub fn begin_host_wait(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<spacesuit_core::runtime_control::FreshWaitLease, HostControlError> {
        self.controller.begin_host_wait(runtime, host, generation)
    }

    pub fn claim_delete(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<DeleteClaim>, HostControlError> {
        self.controller.claim_delete(runtime, host, generation)
    }

    pub fn complete_delete(
        &mut self,
        fence: &DeleteClaimFence,
        result: DeleteHostResult,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        if result == DeleteHostResult::Deleted
            && let Some(claim) = self.controller.pending_delete_claim(fence)
            && (self
                .backend
                .state
                .environments
                .contains_key(&claim.request.environment_id)
                || self
                    .backend
                    .state
                    .realizations
                    .values()
                    .any(|realization| realization.profile_id == claim.profile_id)
                || !self
                    .backend
                    .provider
                    .fresh_resources_absent(
                        claim
                            .request
                            .project_id
                            .as_ref()
                            .expect("validated Delete project"),
                        &claim.request.environment_id,
                    )
                    .map_err(|failure| HostControlError::backend_failure(failure.retryable))?)
        {
            return Err(HostControlError::invalid(
                "Delete completion still has a runtime registration",
            ));
        }
        self.controller.complete_delete(fence, result)
    }

    pub fn end_fresh_wait(&mut self) {
        self.controller.end_fresh_wait();
    }

    pub fn claim_fresh_launch(
        &mut self,
        runtime: &Id,
        host: &Id,
        generation: u64,
    ) -> Result<Option<FreshClaim>, HostControlError> {
        self.controller
            .claim_fresh_launch(runtime, host, generation)
    }

    pub fn complete_fresh_launch(
        &mut self,
        fence: FreshClaimFence,
        result: FreshHostResult<R>,
    ) -> Result<FreshReceipt, HostControlError> {
        let claim = self.controller.fresh_claim_for_completion(&fence)?;
        match result {
            FreshHostResult::Created { import } => {
                let FreshEnvironmentImport {
                    profile,
                    realization,
                    environment_generation,
                    readiness,
                    resources,
                    connection,
                } = *import;
                if resources.environment_instance_id().clone() != claim.environment_instance_id {
                    return Err(HostControlError::invalid(
                        "Fresh import instance differs from its claim",
                    ));
                }
                self.backend.validate_import(
                    &profile,
                    &realization,
                    environment_generation,
                    &readiness,
                    &resources,
                )?;
                let registration = imported_environment_record(
                    &profile,
                    environment_generation,
                    &readiness,
                    resources.as_ref(),
                );
                if let Some(receipt) =
                    self.controller
                        .validate_fresh_import(&fence, &profile, &registration)?
                {
                    return Ok(receipt);
                }
                let environment = self.backend.import_environment(
                    &profile,
                    realization,
                    environment_generation,
                    readiness,
                    *resources,
                    None,
                )?;
                if environment != registration {
                    return Err(HostControlError::invalid(
                        "Fresh runtime registration changed during import",
                    ));
                }
                self.controller
                    .finish_fresh_created(&fence, profile, environment, connection)
            }
            FreshHostResult::NoEffect { error_code } => {
                if error_code == RuntimeControllerErrorCode::Uncertain {
                    return Err(HostControlError::invalid(
                        "Fresh no-effect cannot assert uncertainty",
                    ));
                }
                if let Some(receipt) = self.controller.prepare_fresh_completion(&fence)? {
                    return Ok(receipt);
                }
                // Host failures alone cannot release a reservation. Check the selected
                // engine independently, including partial volumes and networks.
                let absent = !self
                    .backend
                    .state
                    .environments
                    .contains_key(&claim.environment_id)
                    && self
                        .backend
                        .provider
                        .fresh_resources_absent(&claim.project_id, &claim.environment_id)
                        .unwrap_or(false);
                if absent {
                    self.controller.finish_fresh_no_effect(&fence, error_code)
                } else {
                    self.controller.finish_fresh_uncertain(&fence)
                }
            }
            FreshHostResult::Uncertain => self.controller.finish_fresh_uncertain(&fence),
        }
    }
}

fn imported_environment_record<R: RuntimeResources>(
    profile: &RegisteredEnvironmentProfile,
    environment_generation: u64,
    readiness: &EnvironmentReadinessRegistration,
    resources: &R,
) -> RuntimeEnvironmentRecord {
    RuntimeEnvironmentRecord {
        runtime_id: profile.runtime_id.clone(),
        project_id: profile.project_id.clone(),
        environment_id: resources.environment_id().clone(),
        profile_id: profile.profile_id.clone(),
        profile_generation: profile.generation,
        environment_generation,
        app_server_process_generation: readiness.app_server_process_generation,
        running: resources.running(),
        restart_supported: !resources.requires_native_lifecycle(),
        retained_workspace: true,
        retained_codex_home: true,
        ownership: resources.primary_ownership().clone(),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[serde(bound = "")]
pub struct FreshEnvironmentImport<R: RuntimeResources = DockerResourceSet> {
    pub profile: RegisteredEnvironmentProfile,
    pub realization: RuntimeRealization,
    pub environment_generation: u64,
    pub readiness: EnvironmentReadinessRegistration,
    pub connection: RuntimeConnectionFacts,
    pub resources: Box<R>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[serde(bound = "")]
pub enum FreshHostResult<R: RuntimeResources = DockerResourceSet> {
    Created {
        import: Box<FreshEnvironmentImport<R>>,
    },
    NoEffect {
        #[serde(
            rename = "errorCode",
            deserialize_with = "deserialize_fresh_no_effect_code"
        )]
        error_code: RuntimeControllerErrorCode,
    },
    Uncertain,
}

fn deserialize_fresh_no_effect_code<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<RuntimeControllerErrorCode, D::Error> {
    let code = RuntimeControllerErrorCode::deserialize(deserializer)?;
    if code == RuntimeControllerErrorCode::Uncertain {
        return Err(serde::de::Error::custom("no-effect excludes uncertainty"));
    }
    Ok(code)
}

/// Exact-resource inspection and safe policy facts, without provider handles or host inputs.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PolicyObservation {
    pub project_id: Id,
    pub environment_id: Id,
    pub configuration_digest: Digest,
    pub backend: spacesuit_core::configuration::BackendCapabilityInput,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_binding: Option<spacesuit_core::configuration::KubernetesProviderBinding>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[allow(clippy::large_enum_variant)] // One bounded admin frame; preserve the existing import API.
#[serde(bound = "")]
pub enum ControllerAdminRequest<R: RuntimeResources = DockerResourceSet> {
    ConfigureCollaboration {
        project_id: Id,
        configuration_digest: Digest,
        configuration: spacesuit_collaboration_protocol::Configuration,
        bundle: Option<Box<spacesuit_collaboration_protocol::payload::Bundle>>,
    },
    CodexUpdateStatus {
        project_id: Id,
        environment_id: Id,
    },
    UpdateCodex {
        request: RuntimeControllerRequest,
    },
    Inventory,
    ExportSource {
        project_id: Id,
        environment_id: Id,
    },
    InspectPolicy {
        project_id: Id,
        environment_id: Id,
    },
    SyncGenerated {
        request: RuntimeControllerRequest,
        configuration_digest: Digest,
        files: Vec<spacesuit_core::projections::ProjectionFile>,
    },
    InspectEnvironment {
        project_id: Id,
        environment_id: Id,
    },
    EnvironmentStatus {
        project_id: Id,
        environment_id: Id,
    },
    RefreshAuthentication {
        request: RuntimeControllerRequest,
        authentication: Option<AuthenticationSnapshot>,
    },
    PreviewRemoval {
        operation: spacesuit_core::operations::DestructiveOperation,
        project_id: Id,
        environment_id: Id,
        components: Vec<spacesuit_core::operations::DurabilityScope>,
    },
    RemoveComponents {
        request: RuntimeControllerRequest,
        preview: spacesuit_core::operations::DestructivePreview,
    },
    RecreateEnvironment {
        request: RuntimeControllerRequest,
        preview: spacesuit_core::operations::DestructivePreview,
        configuration_digest: Digest,
    },
    LaunchPrepared {
        launch: Box<crate::PreparedLaunch>,
        #[serde(default = "wait_for_services", rename = "waitForServices")]
        wait_for_services: bool,
        #[serde(default, rename = "observeProgress")]
        observe_progress: bool,
    },
    #[serde(rename_all = "camelCase")]
    ComparePreparedInputs {
        runtime_id: Id,
        project_id: Id,
        environment_instance: EnvironmentInstanceId,
        identity: crate::DevContainerAttachIdentity,
        auto_update: bool,
        desktop_public_key: Option<String>,
        prepared_input_reference: Option<Id>,
        nonsecret_input_fingerprint: Digest,
        #[serde(with = "spacesuit_core::projections::private_bytes")]
        private_input_digest: spacesuit_core::projections::SecretBytes,
    },
    #[serde(rename_all = "camelCase")]
    OpenExec {
        runtime_id: Id,
        project_id: Id,
        environment_instance: EnvironmentInstanceId,
        desktop_public_key: Option<String>,
        selection: ExecInputSelection,
    },
    LaunchRegistered {
        #[serde(default = "wait_for_services", rename = "waitForServices")]
        wait_for_services: bool,
        #[serde(default, rename = "observeProgress")]
        observe_progress: bool,
        project_id: Id,
        environment_instance: EnvironmentInstanceId,
        idempotency_key: Id,
        desktop_public_key: Option<String>,
        #[serde(default, rename = "preparedInputReference")]
        prepared_input_reference: Option<Id>,
    },
    QueryLaunch {
        idempotency_key: Id,
        #[serde(default, rename = "observeProgress")]
        observe_progress: bool,
    },
    PendingWorkspace {
        project_id: Id,
        environment_instance: EnvironmentInstanceId,
    },
    EnvironmentConnection {
        project_id: Id,
        environment_id: Id,
    },
    CheckProjectName {
        project_id: Id,
        identity: crate::DevContainerAttachIdentity,
    },
    RegisterProject {
        project: Box<PreparedProject>,
    },
    ListProjects,
    UnregisterProject {
        project_id: Id,
    },
    RegisterFreshHost {
        registration: FreshHostRegistration,
    },
    RevokeFreshHost {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    WaitAndClaimFreshLaunch {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    WaitAndClaimHostOperation {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    CompleteDeleteEnvironment {
        fence: DeleteClaimFence,
        result: DeleteHostResult,
    },
    CompleteFreshLaunch {
        fence: FreshClaimFence,
        result: FreshHostResult<R>,
    },
    QueryInstallationQuota,
    ReconcileEnvironment {
        plan_fingerprint: Digest,
        plan: ResolvedPlan,
        project_quota: RuntimeControllerQuota,
        environment_generation: u64,
        readiness: EnvironmentReadinessRegistration,
        resources: Box<R>,
    },
    ReleaseEnvironment {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        environment_generation: u64,
        resources: Box<R>,
    },
    ImportEnvironment {
        profile: RegisteredEnvironmentProfile,
        realization: RuntimeRealization,
        environment_generation: u64,
        readiness: EnvironmentReadinessRegistration,
        resources: Box<R>,
    },
    UnregisterEnvironment {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        fences: ControllerUnregistrationFences,
    },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControllerEnvironmentFence {
    pub profile_id: Id,
    pub profile_generation: u64,
    pub environment_generation: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ControllerUnregistrationFences {
    pub previous: Option<ControllerEnvironmentFence>,
    pub current: ControllerEnvironmentFence,
}

impl ControllerUnregistrationFences {
    fn validate(&self) -> Result<(), HostControlError> {
        if self.current.profile_generation == 0 || self.current.environment_generation == 0 {
            return Err(HostControlError::invalid(
                "Runtime Controller unregistration fence is invalid",
            ));
        }
        if let Some(previous) = &self.previous
            && (previous.profile_generation == 0
                || previous.environment_generation == 0
                || previous.profile_id != self.current.profile_id
                || previous.profile_generation > self.current.profile_generation
                || previous.environment_generation > self.current.environment_generation)
        {
            return Err(HostControlError::invalid(
                "Runtime Controller unregistration fences are crossed",
            ));
        }
        Ok(())
    }

    fn select(
        &self,
        profile_id: &Id,
        profile_generation: u64,
        environment_generation: u64,
    ) -> Result<&ControllerEnvironmentFence, HostControlError> {
        self.validate()?;
        let matches = |fence: &ControllerEnvironmentFence| {
            fence.profile_id == *profile_id
                && fence.profile_generation == profile_generation
                && fence.environment_generation == environment_generation
        };
        if matches(&self.current) {
            Ok(&self.current)
        } else if let Some(previous) = &self.previous
            && matches(previous)
        {
            Ok(previous)
        } else {
            Err(HostControlError::invalid(
                "Runtime Controller unregistration does not match its recorded fences",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PreparedInputComparisonOutcome {
    Equal,
    Changed,
    Unavailable,
}

enum CurrentInputComparison {
    Equal {
        selected: Box<PreparedProject>,
        applied_matches: bool,
    },
    Changed,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ExecInputSelection {
    #[serde(rename_all = "camelCase")]
    CurrentInputs {
        identity: crate::DevContainerAttachIdentity,
        auto_update: bool,
        nonsecret_input_fingerprint: Digest,
        #[serde(with = "spacesuit_core::projections::private_bytes")]
        private_input_digest: spacesuit_core::projections::SecretBytes,
    },
    Saved {},
    Applied {
        identity: Option<crate::DevContainerAttachIdentity>,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
#[serde(bound = "")]
pub enum ControllerAdminResponse<R: RuntimeResources = DockerResourceSet> {
    LaunchProgress {
        receipt: FreshReceipt,
        progress: Option<spacesuit_core::backend::LaunchProgressEvent>,
    },
    WorkspaceReady {
        workspace: Box<WorkspaceReady<R>>,
    },
    NoPendingWorkspace,
    #[serde(rename = "handoff", rename_all = "camelCase")]
    ExecHandoff {
        target: Box<spacesuit_core::backend::AppServerRequest<R>>,
        prepared_input_reference: Id,
        collaboration_configuration_required: bool,
    },
    #[serde(rename = "configuration-mismatch")]
    ExecConfigurationMismatch {},
    #[serde(rename = "not-ready", rename_all = "camelCase")]
    ExecNotReady {
        prepared_input_reference: Option<Id>,
    },
    #[serde(rename_all = "camelCase")]
    PreparedInputsCompared {
        outcome: PreparedInputComparisonOutcome,
        prepared_input_reference: Option<Id>,
        connection: Option<Box<LaunchedEnvironment<R>>>,
        collaboration_configuration_required: bool,
    },
    CollaborationConfigured {
        enabled: bool,
        generation: u64,
        ready_environments: usize,
        cleanup_pending: usize,
    },
    CodexUpdateStatus {
        status: crate::CodexUpdateStatus,
    },
    CodexUpdate {
        receipt: RuntimeControllerReceipt,
        result: Option<crate::codex_update::CodexUpdateResult>,
    },
    ExportSource {
        target: R::Target,
        resources: Box<R>,
        plan_fingerprint: Digest,
    },
    PolicyObservation {
        observation: Box<PolicyObservation>,
    },
    Synchronized {
        receipt: RuntimeControllerReceipt,
        synchronized: Option<usize>,
    },
    EnvironmentInspection {
        state: Box<spacesuit_core::operations::EnvironmentStateRecord>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        admission: Option<Box<AdmissionSnapshot>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        governed_origins: Vec<GovernedOrigin>,
    },
    EnvironmentStatus {
        report: Box<spacesuit_core::operations::EnvironmentStatusReport>,
        target: Option<Box<spacesuit_core::backend::AppServerRequest<R>>>,
    },
    AuthenticationRefresh {
        receipt: RuntimeControllerReceipt,
    },
    ComponentRemoval {
        receipt: RuntimeControllerReceipt,
        remaining_resources: Vec<spacesuit_core::operations::ResourceObservation>,
    },
    RemovalPreview {
        environment: EnvironmentSummary<R::InventoryObservation>,
        preview: spacesuit_core::operations::DestructivePreview,
    },
    Inventory {
        projects: Vec<RuntimeProjectCapability>,
        environments: Vec<EnvironmentSummary<R::InventoryObservation>>,
        unfinished_environment: Option<UnfinishedEnvironmentSummary>,
    },
    UnfinishedRemovalPreview {
        environment: UnfinishedEnvironmentSummary,
        resources: Vec<spacesuit_core::host_control::OwnershipProof>,
    },
    EnvironmentConnection {
        connection: Box<LaunchedEnvironment<R>>,
    },
    Launch {
        receipt: FreshReceipt,
        connection: Option<Box<LaunchedEnvironment<R>>>,
    },
    ProjectNameAvailable,
    ProjectNameConflict,
    ProjectRegistered {
        project: FreshTemplateCapability,
    },
    Projects {
        projects: Vec<RuntimeProjectCapability>,
    },
    ProjectUnregistered {
        project_id: Id,
    },
    Released {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        environment_generation: u64,
    },
    FreshHostRegistered {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    FreshHostRevoked {
        #[serde(rename = "runtimeId")]
        runtime_id: Id,
        #[serde(rename = "hostId")]
        host_id: Id,
        #[serde(rename = "hostGeneration")]
        host_generation: u64,
    },
    FreshClaim {
        claim: Box<FreshClaim>,
    },
    DeleteClaim {
        claim: Box<DeleteClaim>,
    },
    DeleteCompleted {
        receipt: RuntimeControllerReceipt,
    },
    FreshEmpty,
    FreshCompleted {
        receipt: FreshReceipt,
    },
    InstallationQuota {
        quota: RuntimeControllerQuota,
    },
    Registered {
        profile_id: Id,
        profile_generation: u64,
        app_server_process_generation: u64,
    },
    Unregistered {
        runtime_id: Id,
        project_id: Id,
        environment_id: Id,
        fences: ControllerUnregistrationFences,
        removed: bool,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
}

pub(crate) fn project_name_conflict() -> HostControlError {
    HostControlError {
        code: spacesuit_core::host_control::HostControlErrorCode::Conflict,
        category: spacesuit_core::host_control::ErrorCategory::Configuration,
        message: "Project name is already registered to another project root; choose a different project.name.".to_owned(),
        retryable: false,
    }
}

fn observation<R: RuntimeResources>(
    environment: &RuntimeEnvironmentState<R>,
    app_server_process_generation: u64,
) -> RuntimeEnvironmentObservation {
    RuntimeEnvironmentObservation::Present {
        environment_generation: environment.environment_generation,
        app_server_process_generation,
        running: environment.resources.running(),
        retained_workspace: true,
        retained_codex_home: true,
        ownership: Box::new(environment.resources.primary_ownership().clone()),
    }
}

fn is_service_recovery(request: &RuntimeControllerRequest) -> bool {
    request
        .idempotency_key
        .as_str()
        .starts_with(SERVICE_RECOVERY_PREFIX)
}

fn is_compute_recovery(request: &RuntimeControllerRequest) -> bool {
    request
        .idempotency_key
        .as_str()
        .starts_with(COMPUTE_RECOVERY_PREFIX)
}

fn reject_service_recovery_key(key: &Id) -> Result<(), HostControlError> {
    if key.as_str().starts_with(SERVICE_RECOVERY_PREFIX)
        || key.as_str().starts_with(COMPUTE_RECOVERY_PREFIX)
        || key.as_str().starts_with(PROTECTION_STOP_PREFIX)
    {
        return Err(HostControlError::invalid(
            "recovery identity is reserved for local reconciliation",
        ));
    }
    Ok(())
}

fn observation_request(
    profile: &RegisteredEnvironmentProfile,
    environment_id: &Id,
) -> Result<RuntimeControllerRequest, RuntimeBackendFailure> {
    let digest = Digest::of_json(&serde_json::json!({
        "runtimeId": profile.runtime_id,
        "environmentId": environment_id,
        "operation": "observe"
    }))
    .map_err(|_| definitive_failure())?;
    Ok(RuntimeControllerRequest {
        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        operation: RuntimeControllerOperation::ObserveEnvironment,
        runtime_id: profile.runtime_id.clone(),
        project_id: None,
        environment_id: environment_id.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        creation_idempotency_key: None,
        idempotency_key: Id::new(format!(
            "observe-{}",
            &digest.as_str().trim_start_matches("sha256:")[..24]
        ))
        .map_err(|_| definitive_failure())?,
        retain_state: None,
    })
}

const fn definitive_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: false,
        may_have_mutated: false,
    }
}

fn runtime_effect_failure(failure: ProviderFailure) -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: failure.retryable,
        may_have_mutated: failure.may_have_mutated,
    }
}

#[allow(clippy::too_many_arguments)] // Exact fields of the accepted operation and physical reply.
pub(crate) fn validate_effect_metadata<T: RuntimeTarget, E: serde::Serialize>(
    effect: &RuntimeEffect<'_>,
    target: &T,
    project: &Id,
    environment: &Id,
    kind: ProviderOperation,
    envelope: &spacesuit_core::backend::ProviderResponseEnvelope,
    extension: &E,
) -> Result<(), RuntimeBackendFailure> {
    envelope
        .validate_integrity(extension)
        .map_err(|_| uncertain_failure())?;
    if envelope.operation_id != effect.operation_id
        || envelope.idempotency_key != effect.idempotency_key
        || envelope.plan_fingerprint.as_ref() != Some(effect.plan.fingerprint())
        || envelope.provider != target.provider()
        || &envelope.target_fingerprint != target.fingerprint()
        || &envelope.project_id != project
        || &envelope.environment_id != environment
        || envelope.kind != kind
    {
        return Err(uncertain_failure());
    }
    Ok(())
}

pub(crate) fn validate_effect_response<R: RuntimeResources, T>(
    effect: &RuntimeEffect<'_>,
    target: &R::Target,
    prior: &R,
    kind: ProviderOperation,
    response: &RuntimeEffectResponse<R, T>,
) -> Result<(), RuntimeBackendFailure> {
    validate_effect_metadata(
        effect,
        target,
        prior.project_id(),
        prior.environment_id(),
        kind,
        &response.envelope,
        &response.extension,
    )
}

pub(crate) fn accept_effect_result<R: RuntimeResources, T>(
    effect: &RuntimeEffect<'_>,
    target: &R::Target,
    prior: &R,
    kind: ProviderOperation,
    response: RuntimeEffectResponse<R, T>,
) -> Result<T, RuntimeBackendFailure> {
    validate_effect_response(effect, target, prior, kind, &response)?;
    let envelope = &response.envelope;
    match envelope.status {
        ProviderStatus::Partial => return Err(uncertain_failure()),
        ProviderStatus::Failed | ProviderStatus::Unsupported => return Err(definitive_failure()),
        ProviderStatus::Succeeded => {}
    }
    response.payload.ok_or_else(uncertain_failure)
}

pub(crate) fn accept_resource_effect<R: RuntimeResources>(
    effect: &RuntimeEffect<'_>,
    target: &R::Target,
    prior: &R,
    kind: ProviderOperation,
    response: RuntimeEffectResponse<R, R>,
) -> Result<R, RuntimeBackendFailure> {
    let resources = accept_effect_result(effect, target, prior, kind, response)?;
    if resources
        .identity_fingerprint()
        .map_err(|_| uncertain_failure())?
        != prior
            .identity_fingerprint()
            .map_err(|_| uncertain_failure())?
    {
        return Err(uncertain_failure());
    }
    Ok(resources)
}

fn retain_start_observation<R: RuntimeResources>(
    prior: &R,
    observed: R,
) -> Result<R, RuntimeBackendFailure> {
    if observed
        .identity_fingerprint()
        .map_err(|_| uncertain_failure())?
        != prior
            .identity_fingerprint()
            .map_err(|_| uncertain_failure())?
        || require_exact_ownership(prior.primary_ownership(), observed.primary_ownership()).is_err()
        || prior.compute_instance_id() != observed.compute_instance_id()
    {
        return Err(uncertain_failure());
    }
    Ok(observed)
}

const fn unavailable_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: true,
        may_have_mutated: false,
    }
}

const fn uncertain_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: true,
        may_have_mutated: true,
    }
}

fn ensure_private_directory(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => Err(
            HostControlError::invalid("runtime controller path is not a regular directory"),
        ),
        Ok(_) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))
                    .map_err(|error| storage_failure(&error))?;
            }
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(path).map_err(|error| storage_failure(&error))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))
                    .map_err(|error| storage_failure(&error))?;
            }
            Ok(())
        }
        Err(error) => Err(storage_failure(&error)),
    }
}

fn reject_irregular_file(path: &Path) -> Result<(), HostControlError> {
    match fs::symlink_metadata(path) {
        Ok(metadata)
            if metadata.file_type().is_symlink()
                || !metadata.is_file()
                || metadata.len() > MAX_BACKEND_STATE_BYTES =>
        {
            Err(HostControlError::invalid(
                "runtime state is not a bounded regular file",
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(storage_failure(&error)),
    }
}

fn read_backend_state<R: RuntimeResources>(
    path: &Path,
) -> Result<RuntimeBackendState<R>, HostControlError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| storage_failure(&error))?;
    let mut file = File::open(path).map_err(|error| storage_failure(&error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.read_to_end(&mut bytes)
        .map_err(|error| storage_failure(&error))?;
    if bytes.len() as u64 != metadata.len() {
        return Err(HostControlError::invalid(
            "runtime state changed while being read",
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("runtime state is corrupt"))
}

pub(crate) fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .map_err(|error| storage_failure(&error))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|error| storage_failure(&error))
}

fn recover_state_replace(path: &Path) -> Result<(), HostControlError> {
    let stage = path.with_extension("json.new");
    let backup = path.with_extension("json.previous");
    reject_irregular_file(path)?;
    reject_irregular_file(&stage)?;
    reject_irregular_file(&backup)?;
    if path.exists() {
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
        }
        if backup.exists() {
            sync_directory(
                path.parent()
                    .ok_or_else(|| HostControlError::invalid("runtime state has no parent"))?,
            )?;
            fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path).map_err(|error| storage_failure(&error))?;
        sync_directory(
            path.parent()
                .ok_or_else(|| HostControlError::invalid("runtime state has no parent"))?,
        )?;
        if stage.exists() {
            fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
        }
    } else if stage.exists() {
        fs::remove_file(&stage).map_err(|error| storage_failure(&error))?;
    }
    Ok(())
}

fn storage_failure(error: &std::io::Error) -> HostControlError {
    HostControlError::backend_failure(matches!(
        error.kind(),
        std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock
    ))
}

#[cfg(unix)]
pub(crate) fn sync_directory(path: &Path) -> Result<(), HostControlError> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|error| storage_failure(&error))
}

#[cfg(not(unix))]
pub(crate) fn sync_directory(_path: &Path) -> Result<(), HostControlError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    type ControllerAdminRequest = super::ControllerAdminRequest<DockerResourceSet>;
    type ControllerAdminResponse = super::ControllerAdminResponse<DockerResourceSet>;

    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::{Arc, Mutex},
    };

    use base64::{Engine as _, engine::general_purpose};
    use spacesuit_core::{
        environment::ResourceLimits,
        host_control::OwnershipProof,
        runtime_control::{RuntimeControllerOutcome, RuntimeControllerQuota},
    };

    use super::*;
    use spacesuit_provider_docker::{
        ContainerImage, DockerEngineAuthorityRequest, DockerGpuFunction, DockerGpuIntent,
        DockerGpuSelection, DockerGpuVendor, DockerNetworkAccess, DockerProduct,
        DockerProjectionMountRecord, DockerRuntimeSecurityIntent,
    };

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "default").unwrap()
    }

    fn realization(target: &DockerTarget, resources: &DockerResourceSet) -> RuntimeRealization {
        let plan = test_plan("resolved-project-plan-1");
        RuntimeRealization {
            contract_version: RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            profile_id: Id::new("profile-1").unwrap(),
            profile_generation: 1,
            target_fingerprint: target.fingerprint().clone(),
            plan_fingerprint: plan.fingerprint().clone(),
            plan,
            resource_set_fingerprint: RuntimeRealization::fingerprint_imported_resources(resources)
                .unwrap(),
        }
    }

    fn profile(
        target: &DockerTarget,
        resources: &DockerResourceSet,
    ) -> RegisteredEnvironmentProfile {
        let realization = realization(target, resources);
        RegisteredEnvironmentProfile {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            profile_id: realization.profile_id.clone(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            generation: 1,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND).unwrap(),
            realization_digest: realization.digest().unwrap(),
            project_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
        }
    }

    fn unregistration_fences(
        profile_id: &str,
        profile_generation: u64,
        environment_generation: u64,
    ) -> ControllerUnregistrationFences {
        ControllerUnregistrationFences {
            previous: None,
            current: ControllerEnvironmentFence {
                profile_id: Id::new(profile_id).unwrap(),
                profile_generation,
                environment_generation,
            },
        }
    }

    #[test]
    fn realization_is_exactly_bound_to_profile_target_and_resources() {
        let target = target();
        let resources = fake_resources(&target, false);
        let profile = profile(&target, &resources);
        assert!(
            realization(&target, &resources)
                .validate_for(&profile, &target)
                .is_ok()
        );

        let mut changed = realization(&target, &resources);
        changed.resource_set_fingerprint = Digest::of_text("other-resources");
        assert!(changed.validate_for(&profile, &target).is_err());
    }

    // TC-CON-HOST-CONTROL-001: both providers use the same published list contract.
    #[test]
    fn shared_inventory_conforms_to_the_published_list_contract() {
        let (root, service, fake) = recovery_fixture(false);
        let ControllerAdminResponse::Inventory {
            projects,
            environments,
            unfinished_environment,
        } = service.inventory().unwrap()
        else {
            panic!("inventory required")
        };
        assert!(fake.lock().unwrap().calls.is_empty()); // Inventory cannot improve its facts through provider I/O.
        let interfaces = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/system/interfaces");
        let mut schema: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(interfaces.join("host-control/schema.json")).unwrap(),
        )
        .unwrap();
        schema.as_object_mut().unwrap().remove("oneOf");
        schema["$ref"] = serde_json::json!("#/$defs/ListReport");
        let dependencies: Vec<serde_json::Value> = [
            "host-control/runtime-controller.schema.json",
            "backend-kubernetes/schema.json",
            "network-control/schema.json",
        ]
        .into_iter()
        .map(|path| {
            serde_json::from_str(&fs::read_to_string(interfaces.join(path)).unwrap()).unwrap()
        })
        .collect();
        let mut registry = jsonschema::Registry::new()
            .add(schema["$id"].as_str().unwrap(), &schema)
            .unwrap();
        for dependency in &dependencies {
            registry = registry
                .add(dependency["$id"].as_str().unwrap(), dependency)
                .unwrap();
        }
        let registry = registry.prepare().unwrap();
        let validator = jsonschema::options()
            .with_registry(&registry)
            .should_validate_formats(true)
            .build(&schema)
            .unwrap();
        let mut empty_project = projects[0].clone();
        empty_project.project_id = Id::new("project-empty").unwrap();
        let mut projects = projects;
        projects.push(empty_project);
        let mut report = serde_json::to_value(
            crate::ListReport::from_inventory(
                projects.clone(),
                environments.clone(),
                unfinished_environment.clone(),
                None,
            )
            .unwrap(),
        )
        .unwrap();
        validator.validate(&report).unwrap();
        assert_eq!(report["schema"], "spacesuit.list/v3");
        assert_eq!(report["projects"].as_array().unwrap().len(), 2);
        assert_eq!(report["projects"][1]["environments"], serde_json::json!([]));
        assert_eq!(
            report["projects"][0]["environments"][0]["environment"]["running"],
            false
        );
        assert!(
            report["projects"][0]["environments"][0]
                .get("providerObservation")
                .is_none()
        );
        report["projects"][0]["environments"][0]["providerObservation"] = serde_json::Value::Null;
        validator.validate(&report).unwrap();
        let selected = crate::ListReport::from_inventory(
            projects.clone(),
            environments.clone(),
            unfinished_environment.clone(),
            Some(Id::new("project-empty").unwrap()),
        )
        .unwrap();
        let selected = serde_json::to_value(selected).unwrap();
        validator.validate(&selected).unwrap();
        assert_eq!(selected["scope"], "project");
        assert_eq!(selected["projects"].as_array().unwrap().len(), 1);
        assert!(
            crate::ListReport::from_inventory(
                projects,
                environments,
                unfinished_environment,
                Some(Id::new("unknown-project").unwrap())
            )
            .is_err()
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn controller_admin_quota_query_has_a_closed_typed_wire_contract() {
        assert_eq!(
            serde_json::to_value(ControllerAdminRequest::QueryInstallationQuota).unwrap(),
            serde_json::json!({"kind": "query-installation-quota"})
        );
        let quota = RuntimeControllerQuota {
            max_environments: 9,
            max_running_environments: 5,
        };
        let encoded =
            serde_json::to_value(ControllerAdminResponse::InstallationQuota { quota }).unwrap();
        assert_eq!(
            encoded,
            serde_json::json!({
                "kind": "installation-quota",
                "quota": {
                    "maxEnvironments": 9,
                    "maxRunningEnvironments": 5
                }
            })
        );
        let decoded: ControllerAdminResponse = serde_json::from_value(encoded).unwrap();
        assert!(matches!(
            decoded,
            ControllerAdminResponse::InstallationQuota { quota: decoded } if decoded == quota
        ));
    }

    #[test]
    fn retained_readiness_refreshes_only_a_verified_loopback_ssh_endpoint() {
        let target = target();
        let resources = fake_resources(&target, true);
        let original = readiness(&resources, 4);
        let mut ssh = RuntimeSshReady {
            endpoint: original.ssh_endpoint.clone(),
            radio_endpoint: None,
            host_public_key: original.ssh_host_public_key.clone(),
        };
        ssh.endpoint.host_port = original.ssh_endpoint.host_port + 1;

        let restored = original.restored(&resources, 5, &ssh).unwrap();
        assert_eq!(restored.app_server_process_generation, 5);
        assert_eq!(restored.ssh_endpoint, ssh.endpoint);
        assert_eq!(restored.ssh_host_public_key, original.ssh_host_public_key);

        let mut widened = ssh.clone();
        widened.endpoint.host_address = "0.0.0.0".to_owned();
        assert!(original.restored(&resources, 5, &widened).is_err());

        let mut changed_identity = ssh;
        changed_identity.host_public_key = public_key(9);
        assert!(original.restored(&resources, 5, &changed_identity).is_err());
    }

    #[test]
    fn imported_resource_fingerprint_ignores_only_primary_lifecycle_observations() {
        let target = target();
        let resources = fake_resources(&target, false);
        let fingerprint = RuntimeRealization::fingerprint_imported_resources(&resources).unwrap();

        let mut lifecycle_changed = resources.clone();
        lifecycle_changed.running = true;
        lifecycle_changed.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        assert_eq!(
            RuntimeRealization::fingerprint_imported_resources(&lifecycle_changed).unwrap(),
            fingerprint
        );

        let mut policy_changed = resources.clone();
        policy_changed.network_access = DockerNetworkAccess::Isolated;
        assert_ne!(
            RuntimeRealization::fingerprint_imported_resources(&policy_changed).unwrap(),
            fingerprint
        );
        let mut ownership_changed = resources;
        ownership_changed.container_ownership.resource_id =
            Id::new("different-owned-container").unwrap();
        assert_ne!(
            RuntimeRealization::fingerprint_imported_resources(&ownership_changed).unwrap(),
            fingerprint
        );
    }

    #[test]
    fn app_start_observation_cannot_replace_compute_with_the_same_resource_fingerprint() {
        let resources = fake_resources(&target(), true);
        assert_eq!(
            retain_start_observation(&resources, resources.clone()).unwrap(),
            resources
        );
        let mut replaced = resources.clone();
        replaced.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        assert_eq!(
            replaced.identity_fingerprint().unwrap(),
            resources.identity_fingerprint().unwrap()
        );
        let failure = retain_start_observation(&resources, replaced).unwrap_err();
        assert!(failure.retryable && failure.may_have_mutated);
    }

    #[test]
    fn realization_accepts_the_exact_provisioned_security_mount_and_gpu_configuration() {
        let target = target();
        let mut resources = fake_resources(&target, false);
        resources.network_access = DockerNetworkAccess::Isolated;
        resources.gpus.push(DockerGpuIntent {
            grant_id: Id::new("project-gpu-1").unwrap(),
            vendor: DockerGpuVendor::Nvidia,
            selection: DockerGpuSelection::All,
            functions: BTreeSet::from([DockerGpuFunction::Compute]),
        });
        resources
            .projection_mounts
            .push(DockerProjectionMountRecord {
                projection_id: Id::new("project-context-1").unwrap(),
                target_claim_id_digest: Digest::of_text("context-target"),
                source_path_digest: Digest::of_text("context-source"),
                target_path: "/workspace/.spacesuit-context-unique.md".to_owned(),
                writable: false,
                follow_symlink: false,
            });
        let realization = realization(&target, &resources);
        let profile = profile(&target, &resources);
        assert!(realization.validate_for(&profile, &target).is_ok());
        assert!(realization.accepts_resources(&resources));

        let mut changed_after_registration = resources;
        changed_after_registration.gpus[0]
            .functions
            .insert(DockerGpuFunction::Utility);
        assert!(!realization.accepts_resources(&changed_after_registration));
    }

    #[test]
    fn runtime_request_cannot_smuggle_provider_options() {
        let request = serde_json::json!({
            "kind": "runtime",
            "request": {
                "contractVersion": "1.0.0",
                "operation": "observe-environment",
                "runtimeId": "runtime-1",
                "environmentId": "env-project-1",
                "idempotencyKey": "observe-1",
                "image": "arbitrary:latest"
            }
        });
        assert!(
            serde_json::from_value::<
                spacesuit_core::runtime_control::RuntimeControllerControlRequest,
            >(request,)
            .is_err()
        );
    }

    #[test]
    fn system_stack_isolates_engine_authority_in_the_optional_controller() {
        let compose: serde_yaml_ng::Value = serde_yaml_ng::from_str(include_str!(
            "../../../images/system/spacesuit-system.compose.yaml"
        ))
        .unwrap();
        let services = compose["services"].as_mapping().unwrap();
        let hub = &services["radio-hub"];
        let controller = &services["runtime-controller"];

        assert_eq!(controller["profiles"][0].as_str(), Some("remote-lifecycle"));
        assert_eq!(controller["network_mode"].as_str(), Some("bridge"));
        assert!(controller["ports"].is_null());
        let controller_volumes = serde_json::to_string(&controller["volumes"]).unwrap();
        let hub_volumes = serde_json::to_string(&hub["volumes"]).unwrap();
        assert!(controller_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(!hub_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(hub_volumes.contains("runtime-controller-control"));
    }

    #[derive(Default)]
    struct FakeDockerState {
        progress: Option<spacesuit_core::backend::RuntimeProgressRecorder<DockerResourceSet>>,
        record_start_progress: bool,
        record_stop_progress: bool,
        collaboration: CollaborationFake,
        hub_attachment_missing: bool,
        hub_route: Option<serde_json::Value>,
        hub_unavailable: bool,
        reject_hub_registration: bool,
        calls: Vec<&'static str>,
        workspace_effects: Vec<(Id, Id)>,
        environments: BTreeMap<Id, DockerResourceSet>,
        app_servers: BTreeMap<Id, AppServerProcess>,
        fail_next_inspect: bool,
        fail_engine_observation: bool,
        fail_next_ssh: bool,
        ssh_failures_remaining: usize,
        uncertain_before_next_start: bool,
        uncertain_after_next_start: bool,
        fail_stop_reply: bool,
        fresh_absence_error: bool,
        fresh_partial_resources: BTreeSet<&'static str>,
        fresh_absence_requests: Vec<(Id, Id)>,
        storage_transfer_result: Option<DockerResourceSet>,
        authentication_source_version: Option<SourceVersion>,
        fail_authentication_publication: bool,
        batch_launch_inputs: bool,
        codex_runtime: Option<crate::CodexRuntimeIdentity>,
        runtime_inspections: usize,
        codex_inspection_threads: Vec<std::thread::ThreadId>,
        fail_codex_before_publish: bool,
        fail_codex_after_publish: bool,
        codex_activity: Option<crate::codex_live_update::Activity>,
        codex_drain_ticks: usize,
        recovery_gate: Option<RecoveryGate>,
        validation_gate: Option<RecoveryGate>,
        collaboration_gate: Option<RecoveryGate>,
        recovery_threads: Vec<std::thread::ThreadId>,
        recovery_service_failure: bool,
        recovery_validation_failure: bool,
    }

    #[derive(Clone)]
    struct RecoveryGate {
        entered: std::sync::mpsc::SyncSender<()>,
        release: Arc<Mutex<std::sync::mpsc::Receiver<()>>>,
    }

    struct FakeDockerLifecycle {
        state: Arc<Mutex<FakeDockerState>>,
    }

    struct CollaborationFake {
        configuration: Option<spacesuit_collaboration_protocol::Configuration>,
        generation: u64,
        release: Option<String>,
        failure: Option<&'static str>,
        agent_available: bool,
        worker_running: bool,
        payloads: Vec<(Option<Id>, bool, u64)>,
        registered: BTreeMap<Id, serde_json::Value>,
    }
    impl Default for CollaborationFake {
        fn default() -> Self {
            Self {
                configuration: None,
                generation: 0,
                release: None,
                failure: None,
                agent_available: true,
                worker_running: false,
                payloads: Vec::new(),
                registered: BTreeMap::new(),
            }
        }
    }
    impl CollaborationFake {
        fn payload(
            &mut self,
            resources: Option<&DockerResourceSet>,
            bundle: &spacesuit_collaboration_protocol::payload::Bundle,
            configuration: &spacesuit_collaboration_protocol::Configuration,
            generation: u64,
        ) -> Result<spacesuit_collaboration_protocol::payload::Descriptor, ProviderFailure>
        {
            use spacesuit_collaboration_protocol::payload::Architecture;
            self.payloads.push((
                resources.map(|r| r.environment_id.clone()),
                configuration.enabled,
                generation,
            ));
            if resources.is_some() && !self.agent_available
                || resources.is_none() && self.failure == Some("hub-stage")
            {
                self.failure = None;
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            Ok(bundle
                .descriptor(if resources.is_some() {
                    Architecture::Aarch64
                } else {
                    Architecture::X86_64
                })
                .unwrap())
        }

        fn hub(
            &mut self,
            action: &str,
            body: serde_json::Value,
        ) -> Result<serde_json::Value, HostControlError> {
            match action {
                "set-collaboration-payload" => {
                    if self.release.as_deref() != body["release"].as_str() {
                        self.registered.clear();
                    }
                    self.release = body["release"].as_str().map(str::to_owned);
                }
                "configure-collaboration" => {
                    let configuration =
                        serde_json::from_value(body["configuration"].clone()).unwrap();
                    if self.configuration.as_ref() != Some(&configuration) {
                        self.generation += 1;
                        self.registered.clear();
                    }
                    self.configuration = Some(configuration);
                    // The Hub committed but its acknowledgement was lost.
                    if self.failure == Some(action) {
                        self.failure = None;
                        return Err(HostControlError::backend_failure(true));
                    }
                }
                "register-collaboration-environment" => {
                    assert_eq!(body["configurationGeneration"], self.generation);
                    assert_eq!(
                        body["descriptor"]["release"].as_str(),
                        self.release.as_deref()
                    );
                    self.registered.insert(
                        Id::new(body["environmentId"].as_str().unwrap()).unwrap(),
                        body,
                    );
                }
                "get-collaboration" => {}
                _ => panic!("unexpected collaboration operation"),
            }
            Ok(
                serde_json::to_value(spacesuit_radio::HubAdminResult::Collaboration {
                    generation: self.generation,
                    enabled: self.configuration.as_ref().is_some_and(|c| c.enabled),
                    radio_enabled: true,
                    ready_environments: self
                        .registered
                        .values()
                        .filter(|v| v["ready"] == true)
                        .count(),
                    cleanup_pending: 0,
                    pending_files: 0,
                    binding_ready: true,
                    setup_phase: None,
                    reconciliation_pending: false,
                    reconciliation_pages: 0,
                    failure: None,
                    unsupported_retained_state: false,
                    worker_running: self.worker_running,
                })
                .unwrap(),
            )
        }
    }

    fn collaboration_bundle(marker: &str) -> spacesuit_collaboration_protocol::payload::Bundle {
        use spacesuit_collaboration_protocol::{self as wire, payload::*};
        let mut bundle = Bundle {
            manifest: Manifest {
                version: VERSION,
                release_version: env!("CARGO_PKG_VERSION").into(),
                targets: Vec::new(),
            },
            files: Vec::new(),
        };
        for architecture in [Architecture::X86_64, Architecture::Aarch64] {
            // Minimal static ELF headers are data fixtures only; the fake
            // provider never executes or installs these bytes.
            let mut elf = vec![0; 120];
            elf[..6].copy_from_slice(b"\x7fELF\x02\x01");
            elf[16] = 2;
            elf[18] = if architecture == Architecture::X86_64 {
                62
            } else {
                183
            };
            elf[32] = 64;
            elf[54] = 56;
            elf[56] = 1;
            elf[64] = 1;
            let mut target = Target {
                architecture,
                artifacts: Vec::new(),
            };
            for (name, mode, bytes) in [
                (WORKER_NAME, 0o500, elf.as_slice()),
                (COMMAND_NAME, 0o555, elf.as_slice()),
                (SKILL_NAME, 0o444, marker.as_bytes()),
            ] {
                target.artifacts.push(Artifact {
                    name: name.into(),
                    mode,
                    bytes: bytes.len() as u64,
                    sha256: wire::digest(bytes),
                });
                bundle.files.push(File {
                    architecture,
                    name: name.into(),
                    data: general_purpose::STANDARD.encode(bytes),
                });
            }
            bundle.manifest.targets.push(target);
        }
        bundle.validate().unwrap();
        bundle
    }

    fn deployment(service: &RuntimeControllerService) -> serde_json::Value {
        serde_json::to_value(&service.backend.state.collaboration).unwrap()
    }

    #[test]
    fn unsupported_collaboration_data_survives_restart_and_blocks_only_optional_activation() {
        use spacesuit_collaboration_protocol::Configuration;
        let (root, mut service, fake) = recovery_fixture(true);
        let retained =
            serde_json::json!({"version":91,"projects":{"project-1":{"privateFixture":"retain"}}});
        let environments = serde_json::to_value(&service.backend.state.environments).unwrap();
        service.backend.state.collaboration =
            Some(serde_json::from_value(retained.clone()).unwrap());
        service.backend.store.save(&service.backend.state).unwrap();
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        service.reconcile_collaboration().unwrap();
        assert_eq!(service.collaboration_cleanup_wait_bound(0), None);
        let project = Id::new("project-1").unwrap();
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("disabled"),
                &Configuration::default(),
                None,
            )
            .unwrap();
        assert_eq!(deployment(&service), retained);
        assert!(
            service
                .configure_collaboration(
                    &project,
                    &Digest::of_text("enabled"),
                    &Configuration {
                        enabled: true,
                        ..Configuration::default()
                    },
                    Some(&collaboration_bundle("current"))
                )
                .is_err()
        );
        assert_eq!(deployment(&service), retained);
        assert_eq!(
            serde_json::to_value(&service.backend.state.environments).unwrap(),
            environments
        );
        assert_eq!(fake.lock().unwrap().collaboration.generation, 0);
        assert!(!root.join("docker/collaboration").exists());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-RADIO-004 D1-A11: the durable intent recovers both interrupted
    // transfer and lost Hub acknowledgement through the real Controller store.
    #[test]
    fn collaboration_activation_intent_survives_controller_restart() {
        use spacesuit_collaboration_protocol::Configuration;
        for failure in ["hub-stage", "configure-collaboration"] {
            let (root, mut service, fake) = recovery_fixture(true);
            let original = serde_json::to_value(&service.backend.state.environments).unwrap();
            let project = Id::new("project-1").unwrap();
            let config = Configuration {
                enabled: true,
                ..Default::default()
            };
            fake.lock().unwrap().collaboration.failure = Some(failure);
            assert!(
                service
                    .configure_collaboration(
                        &project,
                        &Digest::of_text("config"),
                        &config,
                        Some(&collaboration_bundle("first"))
                    )
                    .is_err()
            );
            assert!(deployment(&service)["pendingRelease"].is_string());
            assert!(deployment(&service)["release"].is_null());
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            service.reconcile_collaboration().unwrap();
            assert!(deployment(&service)["pendingRelease"].is_null());
            assert_eq!(
                deployment(&service)["projects"]["project-1"]["generation"],
                1
            );
            assert_eq!(
                serde_json::to_value(&service.backend.state.environments).unwrap(),
                original
            );
            let state = fake.lock().unwrap();
            assert_eq!(state.collaboration.generation, 1);
            assert_eq!(state.collaboration.registered.len(), 1);
            assert_eq!(
                state.collaboration.registered.values().next().unwrap()["descriptor"]["target"]["architecture"],
                "aarch64"
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    // TC-CON-RADIO-004 D1-A14 / TC-ACC-RADIO-004 D1-A16: a release switch can
    // commit before acknowledgement, while one exact environment remains pending.
    #[test]
    fn collaboration_replacement_recovers_without_false_environment_readiness() {
        use spacesuit_collaboration_protocol::{Configuration, payload::Architecture};
        let (root, mut service, fake) = recovery_fixture(true);
        let project = Id::new("project-1").unwrap();
        let config = Configuration {
            enabled: true,
            ..Default::default()
        };
        let first = collaboration_bundle("first");
        let second = collaboration_bundle("second");
        let old_release = first.descriptor(Architecture::X86_64).unwrap().release;
        let new_release = second.descriptor(Architecture::X86_64).unwrap().release;
        service
            .configure_collaboration(&project, &Digest::of_text("config"), &config, Some(&first))
            .unwrap();
        {
            let mut state = fake.lock().unwrap();
            state.collaboration.failure = Some("configure-collaboration");
            state.collaboration.agent_available = false;
        }
        assert!(
            service
                .configure_collaboration(
                    &project,
                    &Digest::of_text("config"),
                    &config,
                    Some(&second)
                )
                .is_err()
        );
        assert_eq!(deployment(&service)["release"], old_release);
        assert_eq!(deployment(&service)["pendingRelease"], new_release);
        assert_eq!(
            fs::read_dir(root.join("docker/collaboration"))
                .unwrap()
                .count(),
            2
        );
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        service.reconcile_collaboration().unwrap();
        assert_eq!(deployment(&service)["release"], new_release);
        assert!(
            deployment(&service)["projects"]["project-1"]["environments"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            fs::read_dir(root.join("docker/collaboration"))
                .unwrap()
                .count(),
            1
        );
        assert!(
            !root
                .join(format!("docker/collaboration/{old_release}.json"))
                .exists()
        );
        assert!(matches!(
            service
                .configure_collaboration(&project, &Digest::of_text("config"), &config, None)
                .unwrap(),
            ControllerAdminResponse::CollaborationConfigured {
                ready_environments: 0,
                cleanup_pending: 1,
                ..
            }
        ));
        fake.lock().unwrap().collaboration.agent_available = true;
        let environment = service
            .backend
            .state
            .environments
            .keys()
            .next()
            .unwrap()
            .clone();
        service
            .reconcile_collaboration_environment(&environment)
            .unwrap();
        let state = fake.lock().unwrap();
        assert_eq!(
            state.collaboration.registered[&environment]["environmentGeneration"],
            1
        );
        assert_eq!(
            state.collaboration.registered[&environment]["configurationGeneration"],
            1
        );
        assert_eq!(
            state.collaboration.registered[&environment]["descriptor"]["release"],
            new_release
        );
        drop(state);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-RADIO-004 D1-A05: explicit revocation must not inherit the
    // enabled deployment's idle retry deadline before local collection.
    #[test]
    fn collaboration_disable_collects_settled_payload_without_idle_backoff() {
        use spacesuit_collaboration_protocol::Configuration;
        let (root, mut service, fake) = recovery_fixture(true);
        let project = Id::new("project-1").unwrap();
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("enabled"),
                &Configuration {
                    enabled: true,
                    ..Default::default()
                },
                Some(&collaboration_bundle("first")),
            )
            .unwrap();
        service.reconcile_collaboration().unwrap();
        assert_eq!(service.collaboration_cleanup_wait_bound(0), None);
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("disabled"),
                &Configuration::default(),
                None,
            )
            .unwrap();
        assert_eq!(
            service.collaboration_cleanup_wait_bound(0),
            Some(std::time::Duration::ZERO)
        );
        service.recover_collaboration_cleanup(0).unwrap();
        assert!(service.backend.state.collaboration.is_none());
        assert_eq!(service.collaboration_cleanup_wait_bound(0), None);
        assert!(!root.join("docker/collaboration").exists());
        assert_eq!(service.backend.state.environments.len(), 1);
        assert!(
            !fake
                .lock()
                .unwrap()
                .collaboration
                .configuration
                .as_ref()
                .unwrap()
                .enabled
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // A reachable worker may need its termination grace. Keep its bytes until
    // the Hub confirms reaping, then use a short cleanup deadline across restart.
    #[test]
    fn collaboration_cleanup_waits_for_reaping_without_an_idle_delay() {
        use spacesuit_collaboration_protocol::Configuration;
        let (root, mut service, fake) = recovery_fixture(true);
        let project = Id::new("project-1").unwrap();
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("enabled"),
                &Configuration {
                    enabled: true,
                    ..Default::default()
                },
                Some(&collaboration_bundle("first")),
            )
            .unwrap();
        fake.lock().unwrap().collaboration.worker_running = true;
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("disabled"),
                &Configuration::default(),
                None,
            )
            .unwrap();
        service.recover_collaboration_cleanup(0).unwrap();
        assert!(root.join("docker/collaboration").exists());
        assert_eq!(deployment(&service)["hubRemoved"], false);
        let deadline = deployment(&service)["retryAt"].as_u64().unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(deadline <= now + 1);
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        assert_eq!(deployment(&service)["retryAt"], deadline);
        fake.lock().unwrap().collaboration.worker_running = false;
        // An explicit refresh can immediately retry the newly settled state.
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("disabled"),
                &Configuration::default(),
                None,
            )
            .unwrap();
        service.recover_collaboration_cleanup(0).unwrap();
        assert!(!root.join("docker/collaboration").exists());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn collaboration_final_removal_preserves_pending_unavailable_environment() {
        use spacesuit_collaboration_protocol::Configuration;
        let (root, mut service, fake) = recovery_fixture(true);
        let project = Id::new("project-1").unwrap();
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("config"),
                &Configuration {
                    enabled: true,
                    ..Default::default()
                },
                Some(&collaboration_bundle("first")),
            )
            .unwrap();
        fake.lock().unwrap().collaboration.agent_available = false;
        assert!(matches!(
            service
                .configure_collaboration(
                    &project,
                    &Digest::of_text("disabled"),
                    &Configuration::default(),
                    None
                )
                .unwrap(),
            ControllerAdminResponse::CollaborationConfigured {
                enabled: false,
                cleanup_pending: 1,
                ..
            }
        ));
        assert!(service.reconcile_collaboration().is_err());
        assert_eq!(deployment(&service)["hubRemoved"], true);
        assert!(root.join("docker/collaboration").exists());
        let retry = deployment(&service)["retryAt"].as_u64().unwrap();
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        assert_eq!(deployment(&service)["retryAt"], retry);
        fake.lock().unwrap().collaboration.agent_available = true;
        // The Hub payload was already removed and that fact survived restart.
        // Losing Hub access must not block the remaining local cache cleanup.
        fake.lock().unwrap().collaboration.failure = Some("hub-stage");
        let environment = service
            .backend
            .state
            .environments
            .keys()
            .next()
            .unwrap()
            .clone();
        service
            .reconcile_collaboration_environment(&environment)
            .unwrap();
        assert_eq!(
            fake.lock().unwrap().collaboration.registered[&environment]["ready"],
            false
        );
        // Positive cleanup progress releases the failure backoff immediately.
        assert_eq!(
            service.collaboration_cleanup_wait_bound(0),
            Some(std::time::Duration::ZERO)
        );
        service.recover_collaboration_cleanup(0).unwrap();
        assert!(service.backend.state.collaboration.is_none());
        assert!(!root.join("docker/collaboration").exists());
        assert_eq!(
            fake.lock().unwrap().collaboration.failure,
            Some("hub-stage")
        );
        assert_eq!(service.backend.state.environments.len(), 1);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    struct ActivityConnection {
        stream: std::net::TcpStream,
        worker: Option<std::thread::JoinHandle<()>>,
    }
    impl ActivityConnection {
        fn new(threads: Vec<String>) -> Self {
            use serde_json::json;
            let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let stream = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let worker = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                    .unwrap();
                let mut socket = tungstenite::accept(stream).unwrap();
                let mut project_listed = false;
                while let Ok(frame) = socket.read() {
                    let tungstenite::Message::Text(text) = frame else {
                        continue;
                    };
                    let request: serde_json::Value = serde_json::from_str(&text).unwrap();
                    let Some(id) = request.get("id") else {
                        continue;
                    };
                    let result = match request["method"].as_str().unwrap() {
                        "initialize" => json!({}),
                        "thread/loaded/list" => json!({"data":threads, "nextCursor":null}),
                        "thread/read" => {
                            assert!(threads.iter().any(|thread| Some(thread.as_str())
                                == request["params"]["threadId"].as_str()));
                            json!({"thread":{"status":{"type":"idle"},"updatedAt":1}})
                        }
                        "thread/backgroundTerminals/list" => json!({"data":[],"nextCursor":null}),
                        "project/list" => {
                            assert!(!project_listed);
                            project_listed = true;
                            json!({"data":[], "nextCursor":null})
                        }
                        "project/create" => {
                            assert!(
                                project_listed,
                                "creation must reuse the discovery connection"
                            );
                            assert_eq!(request["params"]["roots"], json!([{"path":"/workspace"}]));
                            json!({"project":{"id":"workspace-project","roots":[{"path":"/workspace"}]}})
                        }
                        method => panic!("unexpected activity request: {method}"),
                    };
                    if socket
                        .send(tungstenite::Message::Text(
                            json!({"id":id,"result":result}).to_string().into(),
                        ))
                        .is_err()
                    {
                        break;
                    }
                }
            });
            Self {
                stream,
                worker: Some(worker),
            }
        }
    }
    impl spacesuit_core::backend::RuntimeConnection for ActivityConnection {
        fn take_stdin(&mut self) -> Option<Box<dyn std::io::Write + Send>> {
            Some(Box::new(self.stream.try_clone().unwrap()))
        }
        fn take_stdout(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
            Some(Box::new(self.stream.try_clone().unwrap()))
        }
        fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>> {
            Some(Box::new(std::io::empty()))
        }
        fn try_wait(&mut self) -> std::io::Result<Option<spacesuit_core::backend::RuntimeExit>> {
            Ok(self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.is_finished())
                .then_some(spacesuit_core::backend::RuntimeExit { exit_code: Some(0) }))
        }
        fn terminate(&mut self) {
            let _ = self.stream.shutdown(std::net::Shutdown::Both);
            if let Some(worker) = self.worker.take() {
                worker.join().unwrap();
            }
        }
    }
    impl Drop for ActivityConnection {
        fn drop(&mut self) {
            spacesuit_core::backend::RuntimeConnection::terminate(self);
        }
    }

    impl RuntimeProvider for FakeDockerLifecycle {
        type ResourceSet = DockerResourceSet;

        fn set_progress_recorder(
            &mut self,
            recorder: Option<spacesuit_core::backend::RuntimeProgressRecorder<DockerResourceSet>>,
        ) {
            self.state.lock().unwrap().progress = recorder;
        }
        fn target(&self) -> DockerTarget {
            target()
        }
        fn confirm_runtime(
            &mut self,
            _: &DockerResourceSet,
            expected: &crate::CodexRuntimeIdentity,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            let matches = state.codex_runtime.as_ref() == Some(expected);
            if matches && state.fail_codex_after_publish {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            if matches {
                state.calls.push("confirm-codex");
            }
            Ok(matches)
        }
        fn runtime_is_quiescent(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<bool, ProviderFailure> {
            Ok(!self
                .state
                .lock()
                .unwrap()
                .app_servers
                .contains_key(&resources.environment_id))
        }

        fn collaboration_payload(
            &mut self,
            resources: Option<&DockerResourceSet>,
            bundle: &spacesuit_collaboration_protocol::payload::Bundle,
            configuration: &spacesuit_collaboration_protocol::Configuration,
            generation: u64,
        ) -> Result<spacesuit_collaboration_protocol::payload::Descriptor, ProviderFailure>
        {
            self.state.lock().unwrap().collaboration.payload(
                resources,
                bundle,
                configuration,
                generation,
            )
        }

        fn collaboration_hub(
            &mut self,
            action: &str,
            body: serde_json::Value,
        ) -> Result<serde_json::Value, HostControlError> {
            let mut state = self.state.lock().unwrap();
            let result = state.collaboration.hub(action, body);
            let gate = (action == "get-collaboration")
                .then(|| state.collaboration_gate.clone())
                .flatten();
            drop(state);
            if let Some(gate) = gate {
                gate.entered.send(()).unwrap();
                gate.release.lock().unwrap().recv().unwrap();
            }
            result
        }

        fn restore_hub_attachment(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<(), ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            match state.environments.get(&resources.environment_id) {
                None => return Ok(()),
                Some(observed)
                    if {
                        let mut expected = resources.clone();
                        expected.running = observed.running;
                        &expected == observed
                    } => {}
                Some(_) => {
                    return Err(ProviderFailure {
                        diagnostic: None,
                        retryable: false,
                        may_have_mutated: false,
                    });
                }
            }
            state.calls.push("restore-hub");
            state.hub_attachment_missing = false;
            Ok(())
        }
        fn hub_request(
            &mut self,
            _: spacesuit_core::backend::RuntimeHubAccess,
            action: &str,
            body: serde_json::Value,
        ) -> Result<serde_json::Value, HostControlError> {
            match action {
                "get-environment" => {
                    let mut state = self.state.lock().unwrap();
                    state.calls.push("get-hub-route");
                    let route = state.hub_route.clone().unwrap_or_else(|| serde_json::json!({
                        "projectId":"project-1", "environmentId":body["environmentId"], "environmentGeneration":1, "routeGeneration":1
                    }));
                    Ok(
                        serde_json::json!({"ok":true,"result":{"kind":"environment-route","route":route}}),
                    )
                }
                "mark-environment-unavailable" => {
                    let mut state = self.state.lock().unwrap();
                    state.calls.push("fence-hub");
                    state.hub_unavailable = true;
                    Ok(serde_json::json!({"ok":true,"result":{"kind":"accepted","action":action}}))
                }
                "register-environment" => {
                    let mut state = self.state.lock().unwrap();
                    state.calls.push("register-hub-route");
                    let route = state.hub_route.as_ref().unwrap();
                    assert_eq!(body["expectedRouteGeneration"], route["routeGeneration"]);
                    if state.reject_hub_registration {
                        return Ok(serde_json::json!({"ok":false}));
                    }
                    if &body["route"] != route {
                        assert_eq!(
                            body["route"]["routeGeneration"].as_u64(),
                            route["routeGeneration"]
                                .as_u64()
                                .and_then(|previous| previous.checked_add(1))
                        );
                    }
                    state.hub_route = Some(body["route"].clone());
                    state.hub_unavailable = false;
                    Ok(serde_json::json!({"ok":true,"result":{"kind":"accepted","action":action}}))
                }
                _ => panic!("unexpected Hub action: {action}"),
            }
        }
        fn restore_environment_ssh(
            &mut self,
            resources: &DockerResourceSet,
            process: &AppServerProcess,
            _desktop_key: Option<&[u8]>,
            _radio_key: Option<&[u8]>,
            _environment_generation: u64,
            expected: &RuntimeSshReady,
        ) -> Result<RuntimeSshReady, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("restore-ssh");
            assert_eq!(
                state.environments.get(&resources.environment_id),
                Some(resources)
            );
            assert_eq!(
                state.app_servers.get(&resources.environment_id),
                Some(process)
            );
            if state.fail_next_ssh || state.ssh_failures_remaining > 0 {
                state.fail_next_ssh = false;
                state.ssh_failures_remaining = state.ssh_failures_remaining.saturating_sub(1);
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            Ok(RuntimeSshReady {
                endpoint: expected.endpoint.clone(),
                radio_endpoint: None,
                host_public_key: expected.host_public_key.clone(),
            })
        }
        fn open_transport(
            &mut self,
            resources: &DockerResourceSet,
            process: &AppServerProcess,
            _: spacesuit_core::backend::RuntimeTransportAccess,
        ) -> Result<Box<dyn spacesuit_core::backend::RuntimeConnection>, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("observe-codex-activity");
            assert_eq!(
                state.app_servers.get(&resources.environment_id),
                Some(process)
            );
            let activity = state.codex_activity.clone().ok_or(ProviderFailure {
                diagnostic: None,
                retryable: true,
                may_have_mutated: false,
            })?;
            Ok(Box::new(ActivityConnection::new(activity.threads)))
        }
        fn validate_transport(
            &mut self,
            _: &DockerResourceSet,
            _: &AppServerProcess,
        ) -> Result<(), ProviderFailure> {
            panic!("unexpected protocol connection validation")
        }
        fn retained_transport_matches(&self, _: &DockerResourceSet, _: &AppServerProcess) -> bool {
            panic!("unexpected retained protocol connection")
        }
        fn authentication_matches(
            &mut self,
            _: &DockerResourceSet,
            snapshot: &AuthenticationSnapshot,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("inspect-authentication");
            Ok(state.authentication_source_version.as_ref() == Some(snapshot.source_version()))
        }
        fn publish_generated(
            &mut self,
            _: &DockerResourceSet,
            _: Vec<spacesuit_core::projections::ProjectionFile>,
        ) -> Result<(), ProviderFailure> {
            panic!("unexpected generated-file publication")
        }
        fn publish_authentication(
            &mut self,
            resources: &DockerResourceSet,
            snapshot: AuthenticationSnapshot,
        ) -> Result<(), ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            assert!(!state.app_servers.contains_key(&resources.environment_id));
            state.calls.push("publish-authentication");
            if state.fail_authentication_publication {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            state.authentication_source_version = Some(snapshot.source_version().clone());
            Ok(())
        }
        fn supports_launch_input_batch(&self, _: &DockerResourceSet) -> bool {
            self.state.lock().unwrap().batch_launch_inputs
        }
        fn publish_launch_inputs(
            &mut self,
            resources: &DockerResourceSet,
            inputs: spacesuit_core::projections::materialize::LaunchInputs,
        ) -> Result<(), ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            assert!(!state.app_servers.contains_key(&resources.environment_id));
            state.calls.push("publish-input-batch");
            if state.fail_authentication_publication {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: true,
                });
            }
            let snapshot = inputs.authentication.unwrap();
            assert!(inputs.authentication_source_changed);
            state.authentication_source_version = Some(snapshot.source_version().clone());
            Ok(())
        }
        fn discover_app_server(
            &mut self,
            resources: &DockerResourceSet,
            instance_id: &Id,
            runtime_digest: &Digest,
        ) -> Result<Option<AppServerProcess>, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("inspect-app");
            let process = state.app_servers.get(&resources.environment_id).cloned();
            if process.as_ref().is_some_and(|process| {
                process.primary_container_id != resources.container_ownership.resource_id
                    || process.app_server_instance_id != *instance_id
                    || process.runtime_digest != *runtime_digest
            }) {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                });
            }
            Ok(process.filter(|process| process.running))
        }
        fn inspect_app_server_runtime(
            &mut self,
            resources: &DockerResourceSet,
            instance_id: &Id,
        ) -> Result<(crate::CodexRuntimeIdentity, Option<AppServerProcess>), ProviderFailure>
        {
            let mut state = self.state.lock().unwrap();
            state
                .codex_inspection_threads
                .push(std::thread::current().id());
            let runtime = state
                .codex_runtime
                .clone()
                .or_else(|| {
                    state
                        .app_servers
                        .get(&resources.environment_id)
                        .map(|process| crate::CodexRuntimeIdentity {
                            primary_container_id: resources.container_ownership.resource_id.clone(),
                            installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
                            release: "0.153.2".to_owned(),
                            architecture: crate::TargetArchitecture::Arm64,
                            runtime_digest: process.runtime_digest.clone(),
                        })
                })
                .ok_or(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                })?;
            drop(state);
            let process =
                self.discover_app_server(resources, instance_id, &runtime.runtime_digest)?;
            Ok((runtime, process))
        }
        fn fork(&self) -> Box<dyn RuntimeProvider<ResourceSet = DockerResourceSet>> {
            Box::new(Self {
                state: std::sync::Arc::clone(&self.state),
            })
        }
        fn realize(
            &mut self,
            effect: &RuntimeEffect<'_>,
            input: spacesuit_core::backend::RuntimeWorkspaceRequest<DockerResourceSet>,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure>
        {
            let environment = Id::new(
                spacesuit_core::environment::derive_environment_id(
                    input.configuration.project_id(),
                    &input.environment_instance,
                )
                .unwrap(),
            )
            .unwrap();
            let mut state = self.state.lock().unwrap();
            let resources = state
                .environments
                .get(&environment)
                .expect("seeded launch resources")
                .clone();
            assert_eq!(resources.image, input.image);
            assert_eq!(
                resources.network_access == DockerNetworkAccess::Isolated,
                input.configuration.network_control_enabled()
            );
            state.calls.push("realize");
            state
                .workspace_effects
                .push((effect.operation_id.clone(), effect.idempotency_key.clone()));
            let envelope = spacesuit_core::backend::ProviderRequestEnvelope::new(
                spacesuit_core::backend::ProviderKind::Docker,
                if input.prior.is_some() {
                    ProviderOperation::Reconcile
                } else {
                    ProviderOperation::Create
                },
                effect.operation_id.clone(),
                effect.idempotency_key.clone(),
                resources.owner_id.clone(),
                environment,
                target().fingerprint().clone(),
                Some(effect.plan),
                None,
            )
            .unwrap();
            let response = DockerFoundationResponse::Workspace(Box::new(resources.clone()))
                .bind(
                    &envelope,
                    &target(),
                    input.prior.as_ref(),
                    ProviderStatus::Succeeded,
                )
                .unwrap();
            Ok(spacesuit_core::backend::ProviderResponse {
                envelope: response.envelope,
                extension: response.extension,
                payload: Some(resources),
            })
        }
        fn reconcile_projection_files(
            &mut self,
            _: &DockerResourceSet,
            previous: &[spacesuit_core::projections::ProjectionFileRecord],
            files: Vec<spacesuit_core::projections::ProjectionFile>,
        ) -> Result<Vec<spacesuit_core::projections::ProjectionFileRecord>, ProviderFailure>
        {
            assert!(previous.is_empty() && files.is_empty());
            Ok(Vec::new())
        }
        fn publish_context_injection(
            &mut self,
            _: &DockerResourceSet,
            files: Vec<spacesuit_core::projections::ContextInjectionFile>,
        ) -> Result<(), ProviderFailure> {
            assert!(files.is_empty());
            Ok(())
        }
        fn reconcile_codex_managed_requirements(
            &mut self,
            _: &DockerResourceSet,
            requirements: Option<spacesuit_core::projections::PreparedManagedCodexRequirements>,
        ) -> Result<(), ProviderFailure> {
            assert!(requirements.is_none());
            Ok(())
        }
        fn has_authentication(&mut self, _: &DockerResourceSet) -> Result<bool, ProviderFailure> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .authentication_source_version
                .is_some())
        }
        fn start_environment_ssh(
            &mut self,
            _: &DockerResourceSet,
            _: &AppServerProcess,
            _: Option<&[u8]>,
            _: Option<(&[u8], u64)>,
        ) -> Result<RuntimeSshReady, ProviderFailure> {
            panic!("unexpected SSH start")
        }
        fn discover(
            &mut self,
        ) -> Result<spacesuit_provider_docker::DockerEngineObservation, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("observe-engine");
            if state.fail_engine_observation {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: false,
                });
            }
            Ok(spacesuit_provider_docker::DockerEngineObservation {
                target: target(),
                version: "29.8.1".into(),
                architecture: crate::TargetArchitecture::Arm64,
                engine_api: "1.54".into(),
                daemon_mode: crate::DockerDaemonMode::Rootful,
                storage_driver: "overlayfs".into(),
                snapshotter: Some("io.containerd.snapshotter.v1".into()),
                nvidia_gpu_support: false,
            })
        }
        fn complete_storage_transfer(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<DockerResourceSet, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            assert_eq!(
                state.environments.get(&resources.environment_id),
                Some(resources)
            );
            state.calls.push("complete-storage-transfer");
            let mut completed = state
                .storage_transfer_result
                .take()
                .unwrap_or_else(|| resources.clone());
            completed.pending_storage_predecessor = None;
            state
                .environments
                .insert(resources.environment_id.clone(), completed.clone());
            Ok(completed)
        }
        fn observe_cleanup_resources(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<DockerResourceSet, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("cleanup-observe");
            if state.fresh_absence_error {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: false,
                });
            }
            match state.environments.get(&resources.environment_id) {
                Some(observed)
                    if RuntimeRealization::fingerprint_imported_resources(observed).unwrap()
                        == RuntimeRealization::fingerprint_imported_resources(resources)
                            .unwrap() =>
                {
                    Ok(observed.clone())
                }
                Some(_) => Err(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                }),
                None => {
                    let mut absent = resources.clone();
                    absent.running = false;
                    Ok(absent)
                }
            }
        }
        fn retained_services_need_recovery(
            &mut self,
            request: AppServerRequest,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("service-detect");
            state.recovery_threads.push(std::thread::current().id());
            let process = state
                .app_servers
                .get(&request.resources.environment_id)
                .filter(|process| process.running);
            let result = if state.recovery_service_failure {
                Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: false,
                })
            } else if process.is_some_and(|process| {
                process.process_generation != request.process_generation
                    || process.app_server_instance_id != request.instance_id
                    || process.runtime_digest != request.runtime_digest
            }) {
                Err(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                })
            } else {
                Ok(state.hub_attachment_missing || process.is_none())
            };
            let gate = state.recovery_gate.clone();
            drop(state);
            if let Some(gate) = gate {
                gate.entered.send(()).unwrap();
                gate.release.lock().unwrap().recv().unwrap();
            }
            result
        }
        fn observe_protection(
            &mut self,
            resources: &DockerResourceSet,
        ) -> Result<DockerResourceSet, ProviderFailure> {
            self.state.lock().unwrap().calls.push("protection-observe");
            self.observe_cleanup_resources(resources)
        }
        fn observe_recovery(
            &mut self,
            request: AppServerRequest,
        ) -> Result<
            spacesuit_core::backend::RuntimeRecoveryObservation<DockerResourceSet>,
            ProviderFailure,
        > {
            let failure = || ProviderFailure {
                diagnostic: None,
                retryable: false,
                may_have_mutated: false,
            };
            let mut state = self.state.lock().unwrap();
            state.calls.push("recovery-observe");
            let resources = match state.environments.get(&request.resources.environment_id) {
                Some(resources)
                    if RuntimeRealization::fingerprint_imported_resources(resources).unwrap()
                        == RuntimeRealization::fingerprint_imported_resources(
                            &request.resources,
                        )
                        .unwrap() =>
                {
                    resources.clone()
                }
                Some(_) => return Err(failure()),
                None => {
                    let mut resources = request.resources.clone();
                    resources.running = false;
                    resources
                }
            };
            let services =
                (resources.running() && !resources.requires_native_lifecycle()).then(|| {
                    if state.recovery_validation_failure {
                        Err(failure())
                    } else {
                        Ok(state
                            .app_servers
                            .get(&resources.environment_id)
                            .filter(|process| process.running)
                            .cloned())
                    }
                });
            let result = spacesuit_core::backend::RuntimeRecoveryObservation {
                hub_attachment_required: resources.private_control_ingress.is_some()
                    && !resources.requires_native_lifecycle()
                    && state.hub_attachment_missing,
                resources,
                services,
            };
            let gate = state.validation_gate.clone();
            drop(state);
            if let Some(gate) = gate {
                gate.entered.send(()).unwrap();
                gate.release.lock().unwrap().recv().unwrap();
            }
            Ok(result)
        }
        fn remaining_resources(
            &mut self,
            _: &DockerResourceSet,
        ) -> Result<Vec<spacesuit_core::operations::ResourceObservation>, ProviderFailure> {
            panic!("unexpected component removal")
        }
        fn preview_creation_resources(
            &mut self,
            _: &Id,
            _: &spacesuit_core::environment::EnvironmentInstanceId,
            _: &[(Id, Id)],
        ) -> Result<Vec<spacesuit_core::host_control::OwnershipProof>, ProviderFailure> {
            panic!("unexpected unfinished-creation preview")
        }
        fn remove_creation_resources(
            &mut self,
            _: &Id,
            _: &spacesuit_core::environment::EnvironmentInstanceId,
            _: &[(Id, Id)],
            _: Option<&DockerResourceSet>,
        ) -> Result<(), ProviderFailure> {
            panic!("unexpected unfinished-creation removal")
        }
        fn fresh_resources_absent(
            &mut self,
            project: &Id,
            environment: &Id,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("fresh-absence");
            state
                .fresh_absence_requests
                .push((project.clone(), environment.clone()));
            if state.fresh_absence_error {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: false,
                });
            }
            Ok(!state.environments.contains_key(environment)
                && state.fresh_partial_resources.is_empty())
        }
        fn capture_codex_drain(
            &mut self,
            resources: &DockerResourceSet,
            process: &AppServerProcess,
        ) -> Result<spacesuit_core::codex::DrainIdentity, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.runtime_inspections += 1;
            assert_eq!(
                state.app_servers.get(&resources.environment_id),
                Some(process)
            );
            Ok(spacesuit_core::codex::DrainIdentity {
                process: process.clone(),
                listener: spacesuit_core::codex::ProcessLifetime {
                    pid: process.pid.unwrap(),
                    start_time: 100,
                },
                proxies: Vec::new(),
            })
        }
        fn drain_codex(
            &mut self,
            resources: &DockerResourceSet,
            _: &spacesuit_core::codex::DrainIdentity,
        ) -> Result<bool, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            state.calls.push("hup-codex");
            if state.codex_drain_ticks > 0 {
                state.codex_drain_ticks -= 1;
                return Ok(false);
            }
            state.app_servers.remove(&resources.environment_id);
            Ok(true)
        }
        fn activate_prepared_runtime(
            &mut self,
            resources: &DockerResourceSet,
            package: &crate::codex_live_update::PreparedPackage,
        ) -> Result<crate::CodexRuntimeIdentity, ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            assert!(!state.app_servers.contains_key(&resources.environment_id));
            assert_eq!(state.codex_runtime.as_ref(), Some(&package.current));
            if state.fail_codex_before_publish {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            state.calls.push("publish-prepared-codex");
            let updated = package.requested();
            state.codex_runtime = Some(updated.clone());
            if state.fail_codex_after_publish {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: true,
                    may_have_mutated: true,
                });
            }
            Ok(updated)
        }
        fn process_lifetime(
            &mut self,
            _: &DockerResourceSet,
            process: &AppServerProcess,
        ) -> Result<spacesuit_core::codex::ProcessLifetime, ProviderFailure> {
            Ok(spacesuit_core::codex::ProcessLifetime {
                pid: process.pid.unwrap(),
                start_time: 100,
            })
        }
        fn prepare_runtime_package(
            &mut self,
            resources: &DockerResourceSet,
            package: &spacesuit_core::codex::PreparedPackage,
            archive: Vec<u8>,
        ) -> Result<(), ProviderFailure> {
            let mut state = self.state.lock().unwrap();
            assert_eq!(
                state.environments.get(&resources.environment_id),
                Some(resources)
            );
            assert_eq!(state.codex_runtime.as_ref(), Some(&package.current));
            assert_eq!(Digest::of_bytes(&archive), package.release.package_digest);
            state.calls.push("prepare-codex");
            Ok(())
        }
        fn inspect(
            &mut self,
            effect: &RuntimeEffect<'_>,
            resources: DockerResourceSet,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure>
        {
            self.resource_effect(effect, DockerFoundationRequest::Inspect(resources))
        }
        fn start_compute(
            &mut self,
            effect: &RuntimeEffect<'_>,
            resources: DockerResourceSet,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure>
        {
            let recorder = {
                let state = self.state.lock().unwrap();
                state
                    .record_start_progress
                    .then(|| state.progress.clone())
                    .flatten()
            };
            if let Some(record) = recorder {
                record(effect, &resources).map_err(|_| ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                })?;
            }
            self.resource_effect(effect, DockerFoundationRequest::Start(resources))
        }
        fn stop_compute(
            &mut self,
            effect: &RuntimeEffect<'_>,
            resources: DockerResourceSet,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure>
        {
            let recorder = {
                let state = self.state.lock().unwrap();
                state
                    .record_stop_progress
                    .then(|| state.progress.clone())
                    .flatten()
            };
            if let Some(record) = &recorder {
                record(effect, &resources).map_err(|_| ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: false,
                })?;
            }
            let response =
                self.resource_effect(effect, DockerFoundationRequest::Stop(resources))?;
            if let Some(record) = recorder {
                record(effect, response.payload.as_ref().unwrap()).map_err(|_| {
                    ProviderFailure {
                        diagnostic: None,
                        retryable: false,
                        may_have_mutated: true,
                    }
                })?;
            }
            if self.state.lock().unwrap().fail_stop_reply {
                return Err(ProviderFailure {
                    diagnostic: None,
                    retryable: false,
                    may_have_mutated: true,
                });
            }
            Ok(response)
        }
        fn inspect_runtime(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: DockerResourceSet,
        ) -> Result<
            RuntimeEffectResponse<DockerResourceSet, crate::CodexRuntimeIdentity>,
            ProviderFailure,
        > {
            self.typed_effect(
                effect,
                DockerFoundationRequest::InspectCodex(request),
                |payload| match payload {
                    DockerFoundationResponse::CodexRuntime(result) => Some(result),
                    _ => None,
                },
            )
        }

        fn inspect_app_server(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: AppServerRequest,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, AppServerProcess>, ProviderFailure>
        {
            self.typed_effect(
                effect,
                DockerFoundationRequest::InspectAppServer(request),
                |payload| match payload {
                    DockerFoundationResponse::AppServer(result) => Some(result),
                    _ => None,
                },
            )
        }

        fn start_app_server(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: AppServerRequest,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, AppServerProcess>, ProviderFailure>
        {
            self.typed_effect(
                effect,
                DockerFoundationRequest::StartAppServer(request),
                |payload| match payload {
                    DockerFoundationResponse::AppServer(result) => Some(result),
                    _ => None,
                },
            )
        }

        fn stop_app_server(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: AppServerRequest,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, AppServerProcess>, ProviderFailure>
        {
            self.typed_effect(
                effect,
                DockerFoundationRequest::StopAppServer(request),
                |payload| match payload {
                    DockerFoundationResponse::AppServer(result) => Some(result),
                    _ => None,
                },
            )
        }

        fn exec(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: crate::CapturedExecRequest,
        ) -> Result<
            RuntimeEffectResponse<DockerResourceSet, spacesuit_core::backend::CapturedExecResult>,
            ProviderFailure,
        > {
            self.typed_effect(effect, DockerFoundationRequest::Exec(request), |payload| {
                match payload {
                    DockerFoundationResponse::Exec(result) => Some(result),
                    _ => None,
                }
            })
        }

        fn activate_runtime_package(
            &mut self,
            effect: &RuntimeEffect<'_>,
            request: crate::CodexUpdateRequest,
        ) -> Result<
            RuntimeEffectResponse<
                DockerResourceSet,
                spacesuit_core::backend::RuntimePackageActivation,
            >,
            ProviderFailure,
        > {
            self.typed_effect(
                effect,
                DockerFoundationRequest::UpdateCodex(Box::new(request)),
                |payload| match payload {
                    DockerFoundationResponse::CodexRuntime(result) => Some(
                        spacesuit_core::backend::RuntimePackageActivation::Active(result),
                    ),
                    _ => None,
                },
            )
        }

        fn remove_resources(
            &mut self,
            effect: &RuntimeEffect<'_>,
            resources: DockerResourceSet,
            preview: &spacesuit_core::operations::DestructivePreview,
            authorization: Id,
        ) -> Result<
            RuntimeEffectResponse<
                DockerResourceSet,
                Vec<spacesuit_core::backend::DeletionObservation>,
            >,
            ProviderFailure,
        > {
            let cleanup = crate::RemoveWorkspaceRequest::new(
                resources,
                authorization,
                spacesuit_provider_docker::lifecycle::docker_cleanup_scopes(preview).unwrap(),
            )
            .unwrap();
            let response = self.typed_effect(
                effect,
                DockerFoundationRequest::Remove(cleanup),
                |payload| match payload {
                    DockerFoundationResponse::Cleanup(receipt) => Some(receipt.removed_resources),
                    _ => None,
                },
            )?;
            let observed_at = response.envelope.observed_at.clone();
            Ok(spacesuit_core::backend::ProviderResponse {
                envelope: response.envelope,
                extension: response.extension,
                payload: response.payload.map(|removed| {
                    removed
                        .into_iter()
                        .map(|ownership| spacesuit_core::backend::DeletionObservation {
                            ownership,
                            outcome: spacesuit_core::backend::DeletionOutcome::Absent,
                            observed_at: observed_at.clone(),
                        })
                        .collect()
                }),
            })
        }
    }

    impl FakeDockerLifecycle {
        fn invoke(
            &mut self,
            request: ProviderRequest<DockerFoundationRequest>,
        ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure> {
            request.validate().unwrap();
            let prior = request.payload.resources().cloned();
            let ProviderRequest {
                envelope,
                extension,
                payload,
                ..
            } = request;
            let mut state = self.state.lock().unwrap();
            let mut status = ProviderStatus::Succeeded;
            let payload = match payload {
                DockerFoundationRequest::Inspect(recorded) => {
                    state.calls.push("inspect");
                    if state.hub_attachment_missing && recorded.private_control_ingress.is_some() {
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: false,
                        });
                    }
                    let observed = state
                        .environments
                        .get(&recorded.environment_id)
                        .cloned()
                        .unwrap_or_else(|| {
                            status = ProviderStatus::Failed;
                            recorded.clone()
                        });
                    let mut normalized_recorded = recorded;
                    normalized_recorded.compute_instance_id = observed.compute_instance_id.clone();
                    normalized_recorded.running = observed.running;
                    if let (Some(recorded), Some(observed)) = (
                        normalized_recorded.private_engine.as_mut(),
                        observed.private_engine.as_ref(),
                    ) {
                        recorded.running = observed.running;
                    }
                    if observed != normalized_recorded || state.fail_next_inspect {
                        state.fail_next_inspect = false;
                        status = ProviderStatus::Failed;
                    }
                    DockerFoundationResponse::Workspace(Box::new(observed))
                }
                DockerFoundationRequest::Start(mut recorded) => {
                    state.calls.push("start");
                    assert_eq!(
                        state.environments.get(&recorded.environment_id),
                        Some(&recorded)
                    );
                    if state.uncertain_before_next_start {
                        state.uncertain_before_next_start = false;
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    recorded.running = true;
                    state
                        .environments
                        .insert(recorded.environment_id.clone(), recorded.clone());
                    if state.uncertain_after_next_start {
                        state.uncertain_after_next_start = false;
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                DockerFoundationRequest::Stop(mut recorded) => {
                    state.calls.push("stop");
                    assert_eq!(
                        state.environments.get(&recorded.environment_id),
                        Some(&recorded)
                    );
                    recorded.running = false;
                    state
                        .environments
                        .insert(recorded.environment_id.clone(), recorded.clone());
                    state.app_servers.remove(&recorded.environment_id);
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                DockerFoundationRequest::InspectAppServer(request) => {
                    state.calls.push("inspect-app");
                    if let Some(process) = state.app_servers.get(&request.resources.environment_id)
                    {
                        DockerFoundationResponse::AppServer(process.clone())
                    } else {
                        DockerFoundationResponse::AppServer(fake_app_server(&request, false))
                    }
                }
                DockerFoundationRequest::StartAppServer(request) => {
                    state.calls.push("start-app");
                    assert_eq!(
                        state.environments.get(&request.resources.environment_id),
                        Some(&request.resources)
                    );
                    let process = fake_app_server(&request, true);
                    state
                        .app_servers
                        .insert(request.resources.environment_id.clone(), process.clone());
                    DockerFoundationResponse::AppServer(process)
                }
                DockerFoundationRequest::StopAppServer(request) => {
                    state.calls.push("stop-app");
                    let mut process = state
                        .app_servers
                        .remove(&request.resources.environment_id)
                        .unwrap();
                    assert_eq!(process, fake_app_server(&request, true));
                    process.running = false;
                    DockerFoundationResponse::AppServer(process)
                }
                DockerFoundationRequest::InspectCodex(_) => {
                    state.calls.push("inspect-codex");
                    let current = state.codex_runtime.clone().expect("explicit Codex fixture");
                    if state.fail_codex_after_publish && current.release != "1.0.0" {
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    DockerFoundationResponse::CodexRuntime(current)
                }
                DockerFoundationRequest::UpdateCodex(request) => {
                    assert!(
                        !state
                            .app_servers
                            .contains_key(&request.resources.environment_id)
                    );
                    assert_eq!(state.codex_runtime.as_ref(), Some(&request.previous));
                    if state.fail_codex_before_publish {
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    assert_eq!(Digest::of_bytes(&request.archive), request.package_digest);
                    state.calls.push("publish-codex");
                    let updated = crate::CodexRuntimeIdentity {
                        release: request.release,
                        runtime_digest: request.package_digest,
                        architecture: request.architecture,
                        ..request.previous
                    };
                    state.codex_runtime = Some(updated.clone());
                    if state.fail_codex_after_publish {
                        return Err(ProviderFailure {
                            diagnostic: None,
                            retryable: true,
                            may_have_mutated: true,
                        });
                    }
                    DockerFoundationResponse::CodexRuntime(updated)
                }
                _ => panic!("runtime backend emitted an unapproved Docker operation"),
            };
            let payload = if status == ProviderStatus::Failed {
                DockerFoundationResponse::Rejected(crate::FoundationRejection {
                    code: crate::FoundationRejectionCode::DkrOwnershipMismatch,
                    message: "recorded resources could not be observed".to_owned(),
                })
            } else {
                payload
            };
            Ok(payload
                .bind(&envelope, &extension.target, prior.as_ref(), status)
                .unwrap())
        }

        fn typed_effect<T>(
            &mut self,
            effect: &RuntimeEffect<'_>,
            payload: DockerFoundationRequest,
            select: impl FnOnce(DockerFoundationResponse) -> Option<T>,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, T>, ProviderFailure> {
            let request = payload
                .bind(
                    &target(),
                    effect.plan,
                    effect.operation_id.clone(),
                    effect.idempotency_key.clone(),
                )
                .unwrap();
            let response = self.invoke(request)?;
            let payload = match response.payload {
                DockerFoundationResponse::Rejected(_) => None,
                payload => Some(select(payload).expect("unexpected physical-effect response")),
            };
            Ok(spacesuit_core::backend::ProviderResponse {
                envelope: response.envelope,
                extension: response.extension,
                payload,
            })
        }
        fn resource_effect(
            &mut self,
            effect: &RuntimeEffect<'_>,
            payload: DockerFoundationRequest,
        ) -> Result<RuntimeEffectResponse<DockerResourceSet, DockerResourceSet>, ProviderFailure>
        {
            self.typed_effect(effect, payload, |payload| match payload {
                DockerFoundationResponse::Workspace(resources) => Some(*resources),
                _ => None,
            })
        }
    }

    mod plan_fixture {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/support/plan.rs"
        ));
    }

    fn test_plan(evidence: &str) -> ResolvedPlan {
        let configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1}\nworkspace: {mode: local-only}\ncontainer: {engine: {host: deny}}\n",
        ).unwrap();
        plan_fixture::compile_with_evidence(&configuration, evidence)
    }

    fn register_native_project(
        service: &mut RuntimeControllerService,
        root: &Path,
    ) -> spacesuit_core::runtime_control::FreshTemplateCapability {
        service
            .register_project(native_project(root, service.installation_quota()))
            .unwrap()
    }

    fn native_project(root: &Path, project_quota: RuntimeControllerQuota) -> PreparedProject {
        let configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: \"1\"\nproject:\n  name: project-1\nworkspace:\n  mode: local-only\ncontainer:\n  engine:\n    host: deny\nnetwork:\n  mode: default-deny\n"
        ).unwrap();
        let plan = plan_fixture::compile(&configuration);
        PreparedProject {
            prepared_input_reference: Some(PreparedProject::new_input_reference().unwrap()),
            codex_image_refresh_allowed: false,
            runtime_id: Id::new("runtime-1").unwrap(),
            target_fingerprint: target().fingerprint().clone(), configuration,
            plan_fingerprint: plan.fingerprint().clone(), plan,
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            image_root_layout: None,
            workspace: serde_json::from_value(serde_json::json!({
                "kind": "local", "workspace": {"workspaceId":"workspace-1", "runtimePath":"/workspace",
                "creation":{"mode":"local-only","initialBranch":"main"},
                "durability":"durable", "pushPolicy":"disabled-until-user-configures"}
            })).unwrap(),
            projections: spacesuit_core::projections::PreparedProjectionSet {
                mounts: vec![], environment: vec![], files: vec![], context_injection: vec![],
                forwarded_secrets: vec![], authentication: None, managed_codex_requirements: None,
            },
            codex_egress: None,
            authentication: None,
            dev_container_attach: crate::DevContainerAttachIdentity::for_project_root(root).unwrap(),
            project_quota,
        }
    }

    #[test]
    fn project_preparation_requires_captured_endpoint_for_strong_kubernetes() {
        // TC-SEC-BACKEND-KUBERNETES-001 / K17: omission cannot defer a mandatory
        // registration refusal until after provider effects.
        use spacesuit_core::{
            backend::ProviderKind::{Docker, Kubernetes},
            configuration::ConfigurationDocument,
        };
        for (provider, strong, captured, accepted) in [
            (Docker, false, false, true),
            (Docker, true, false, true),
            (Kubernetes, false, false, true),
            (Kubernetes, true, false, false),
            (Kubernetes, true, true, true),
        ] {
            let mode = if strong {
                "default-deny"
            } else {
                "default-allow"
            };
            let configuration = ConfigurationDocument::from_yaml_bytes(
                format!("schema_version: '1'\nproject: {{name: preparation}}\nworkspace: {{mode: local-only}}\nnetwork: {{mode: {mode}}}\n").as_bytes(),
            ).unwrap();
            let egress = captured.then(|| {
                spacesuit_core::network_control::resolve_active_codex_egress(
                    &configuration,
                    spacesuit_core::projections::CodexAuthenticationMode::ApiKey,
                )
                .unwrap()
            });
            let result =
                crate::project::validate_codex_egress(&configuration, provider, egress.as_ref());
            assert_eq!(result.is_ok(), accepted, "{provider:?}, strong={strong}");
            if !accepted {
                let error = result.unwrap_err();
                assert_eq!(error.code.as_str(), "OPS_INVALID_REQUEST");
                assert_eq!(
                    error.message,
                    "strong network registration is missing its captured Codex endpoint"
                );
            }
        }
    }

    #[test]
    fn prepared_input_comparison_validates_digest_and_current_selection() {
        let (root, mut service, fake) = recovery_fixture(false);
        let project = native_project(&root, service.installation_quota());
        service.register_project(project.clone()).unwrap();
        let mut inputs = project.current_inputs().unwrap();
        let selected_fingerprint = inputs.nonsecret_input_fingerprint.clone();
        inputs.nonsecret_input_fingerprint = Digest::of_text("changed selected sources");
        inputs.private_input_digest =
            spacesuit_core::projections::SecretBytes::new(vec![0; 32]).unwrap();
        fake.lock().unwrap().calls.clear();
        let compare = |service: &mut RuntimeControllerService, inputs| {
            service.compare_prepared_inputs(
                project.runtime_id.clone(),
                Id::new("project-1").unwrap(),
                EnvironmentInstanceId::default(),
                project.dev_container_attach.clone(),
                true,
                None,
                None,
                inputs,
            )
        };
        assert!(matches!(
            compare(&mut service, inputs.clone()).unwrap(),
            ControllerAdminResponse::PreparedInputsCompared {
                outcome: PreparedInputComparisonOutcome::Changed,
                prepared_input_reference: None,
                connection: None,
                collaboration_configuration_required: true,
            }
        ));
        inputs.nonsecret_input_fingerprint = selected_fingerprint;
        assert!(matches!(
            compare(&mut service, inputs.clone()).unwrap(),
            ControllerAdminResponse::PreparedInputsCompared {
                outcome: PreparedInputComparisonOutcome::Changed,
                prepared_input_reference: None,
                connection: None,
                collaboration_configuration_required: true,
            }
        ));
        for length in [31, 33] {
            inputs.nonsecret_input_fingerprint = Digest::of_text("changed selected sources");
            inputs.private_input_digest =
                spacesuit_core::projections::SecretBytes::new(vec![0; length]).unwrap();
            assert!(compare(&mut service, inputs.clone()).is_err());
        }
        assert!(fake.lock().unwrap().calls.is_empty());
        let response = compare(&mut service, project.current_inputs().unwrap()).unwrap();
        let encoded = serde_json::to_value(&response).unwrap();
        for required in [None, Some(serde_json::json!("false"))] {
            let mut malformed = encoded.clone();
            let fields = malformed.as_object_mut().unwrap();
            fields.remove("collaborationConfigurationRequired");
            if let Some(required) = required {
                fields.insert("collaborationConfigurationRequired".to_owned(), required);
            }
            assert!(serde_json::from_value::<ControllerAdminResponse>(malformed).is_err());
        }
        assert!(
            matches!(response, ControllerAdminResponse::PreparedInputsCompared {
            outcome: PreparedInputComparisonOutcome::Equal,
            prepared_input_reference: Some(reference), connection: None,
            collaboration_configuration_required: true,
        } if Some(&reference) == project.prepared_input_reference.as_ref())
        );
        fs::remove_file(service.backend.store.root.join("projects/project-1.json")).unwrap();
        assert!(matches!(
            compare(&mut service, project.current_inputs().unwrap()).unwrap(),
            ControllerAdminResponse::PreparedInputsCompared {
                outcome: PreparedInputComparisonOutcome::Unavailable,
                collaboration_configuration_required: true,
                ..
            }
        ));
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prepared_input_comparison_skips_only_absent_disabled_collaboration() {
        for (enabled, retained, required) in [
            (false, false, false),
            (true, false, true),
            (false, true, true),
        ] {
            let mut fixture = FreshFixture::new();
            let import = fixture.imported_resources();
            fixture.finish(import).unwrap();
            let project_id = fixture.claim.project_id.clone();
            // Imported environments retain runtime identity on first observation.
            fixture
                .service
                .environment_connection(&project_id, &fixture.claim.environment_id)
                .unwrap();
            let instance = fixture.claim.environment_instance_id.clone();
            let mut project = fixture.service.prepared_project(&project_id).unwrap();
            project.configuration =
                spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                    &serde_json::to_vec(&serde_json::json!({
                        "schema_version":"1", "project":{"name":"project-1"},
                        "workspace":{"mode":"local-only"}, "network":{"mode":"default-allow"},
                        "radio":{"enabled":true,"collaboration":{"enabled":enabled},
                            "slack":{"app_token":"env://SPACESUIT_TEST_APP_TOKEN",
                                "bot_token":"env://SPACESUIT_TEST_BOT_TOKEN"}}
                    }))
                    .unwrap(),
                )
                .unwrap();
            project.plan = plan_fixture::compile(&project.configuration);
            project.plan_fingerprint = project.plan.fingerprint().clone();
            fixture.service.register_project(project.clone()).unwrap();
            let connection = fixture
                .service
                .environment_connection(&project_id, &fixture.claim.environment_id)
                .unwrap();
            fixture.fake.lock().unwrap().hub_route = Some(current_hub_route(&project, &connection));
            let applied_path = fixture
                .service
                .backend
                .store
                .root
                .join("environment-inputs")
                .join(format!("{}.json", fixture.claim.environment_id));
            ensure_private_directory(applied_path.parent().unwrap()).unwrap();
            crate::project::write(
                &applied_path,
                &crate::PreparedLaunch {
                    project: project.clone(),
                    environment_instance: instance.clone(),
                    idempotency_key: Id::new("accepted-comparison").unwrap(),
                    rebuild: false,
                    cleanup: None,
                    desktop_public_key: Some(public_key(2)),
                    source_ref: None,
                },
            )
            .unwrap();
            if retained {
                fixture.service.backend.state.collaboration =
                    Some(collaboration::DeploymentState::default());
                fixture
                    .service
                    .backend
                    .store
                    .save(&fixture.service.backend.state)
                    .unwrap();
            }
            let before = fs::read(&fixture.service.backend.store.state_path).unwrap();
            let compare = |service: &mut RuntimeControllerService| {
                service
                    .compare_prepared_inputs(
                        project.runtime_id.clone(),
                        project_id.clone(),
                        instance.clone(),
                        project.dev_container_attach.clone(),
                        true,
                        None,
                        None,
                        project.current_inputs().unwrap(),
                    )
                    .unwrap()
            };
            assert!(matches!(compare(&mut fixture.service),
                ControllerAdminResponse::PreparedInputsCompared {
                    outcome: PreparedInputComparisonOutcome::Equal, connection: Some(_),
                    collaboration_configuration_required, ..
                } if collaboration_configuration_required == required
            ));
            assert_eq!(
                fs::read(&fixture.service.backend.store.state_path).unwrap(),
                before
            );
            if !required {
                fixture
                    .fake
                    .lock()
                    .unwrap()
                    .app_servers
                    .remove(&fixture.claim.environment_id);
                assert!(matches!(
                    compare(&mut fixture.service),
                    ControllerAdminResponse::PreparedInputsCompared {
                        outcome: PreparedInputComparisonOutcome::Equal,
                        connection: None,
                        collaboration_configuration_required: true,
                        ..
                    }
                ));
            }
        }
    }

    fn exec_fixture() -> (FreshFixture, PreparedProject) {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import).unwrap();
        fixture
            .service
            .environment_connection(&fixture.claim.project_id, &fixture.claim.environment_id)
            .unwrap();
        let mut project = fixture
            .service
            .prepared_project(&fixture.claim.project_id)
            .unwrap();
        project.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1}\nworkspace: {mode: local-only}\ncontainer: {engine: {host: deny}}\nnetwork: {mode: default-allow}\n"
        ).unwrap();
        project.plan = plan_fixture::compile(&project.configuration);
        project.plan_fingerprint = project.plan.fingerprint().clone();
        fixture.service.register_project(project.clone()).unwrap();
        let path = fixture
            .service
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", fixture.claim.environment_id));
        ensure_private_directory(path.parent().unwrap()).unwrap();
        let launch = crate::PreparedLaunch {
            project: project.clone(),
            environment_instance: fixture.claim.environment_instance_id.clone(),
            idempotency_key: Id::new("accepted-exec").unwrap(),
            rebuild: false,
            cleanup: None,
            desktop_public_key: Some(public_key(2)),
            source_ref: None,
        };
        launch.validate(&project.runtime_id, &target()).unwrap();
        crate::project::write(&path, &launch).unwrap();
        fixture.fake.lock().unwrap().calls.clear();
        (fixture, project)
    }

    fn open_fixture_exec(
        fixture: &FreshFixture,
        selection: ExecInputSelection,
    ) -> Result<ControllerAdminResponse, HostControlError> {
        fixture.service.open_exec(
            fixture.claim.runtime_id.clone(),
            fixture.claim.project_id.clone(),
            fixture.claim.environment_instance_id.clone(),
            None,
            selection,
        )
    }

    fn current_exec_selection(project: &PreparedProject) -> ExecInputSelection {
        let inputs = project.current_inputs().unwrap();
        ExecInputSelection::CurrentInputs {
            identity: project.dev_container_attach.clone(),
            auto_update: project.configuration.project_registration_auto_update(),
            nonsecret_input_fingerprint: inputs.nonsecret_input_fingerprint,
            private_input_digest: inputs.private_input_digest,
        }
    }

    #[test]
    fn open_exec_handoff_uses_owner_records_without_queries_or_writes() {
        let (mut fixture, project) = exec_fixture();
        let state_before = fs::read(&fixture.service.backend.store.state_path).unwrap();
        let saved_before = serde_json::to_vec(
            &fixture
                .service
                .prepared_project(&fixture.claim.project_id)
                .unwrap(),
        )
        .unwrap();
        for selection in [
            current_exec_selection(&project),
            ExecInputSelection::Saved {},
            ExecInputSelection::Applied {
                identity: Some(project.dev_container_attach.clone()),
            },
            ExecInputSelection::Applied { identity: None },
        ] {
            let ControllerAdminResponse::ExecHandoff {
                target,
                prepared_input_reference,
                collaboration_configuration_required,
            } = open_fixture_exec(&fixture, selection).unwrap()
            else {
                panic!("expected direct handoff");
            };
            let retained =
                &fixture.service.backend.state.environments[&fixture.claim.environment_id];
            assert_eq!(target.resources, retained.resources);
            assert_eq!(
                target.instance_id,
                retained.readiness.app_server_instance_id
            );
            assert_eq!(
                target.process_generation,
                retained.readiness.app_server_process_generation
            );
            assert_eq!(
                target.runtime_digest,
                retained.readiness.app_server_runtime_digest
            );
            assert_eq!(
                Some(prepared_input_reference),
                project.prepared_input_reference
            );
            assert!(!collaboration_configuration_required);
        }
        let baseline = fixture.service.backend.state.clone();
        for change in [
            "stopped",
            "unverified",
            "storage",
            "physical-effect",
            "runtime-drift",
            "drain",
        ] {
            fixture.service.backend.state = baseline.clone();
            let environment = fixture
                .service
                .backend
                .state
                .environments
                .get_mut(&fixture.claim.environment_id)
                .unwrap();
            match change {
                "stopped" => environment.resources.running = false,
                "unverified" => environment.verified_runtime = None,
                "storage" => {
                    environment.resources.pending_storage_predecessor =
                        Some(Box::new(environment.resources.clone()))
                }
                "runtime-drift" => {
                    environment
                        .verified_runtime
                        .as_mut()
                        .unwrap()
                        .runtime_digest = Digest::of_text("other runtime")
                }
                "drain" => {
                    environment.codex_live.drain = Some(spacesuit_core::codex::DrainIdentity {
                        process: fixture.fake.lock().unwrap().app_servers
                            [&fixture.claim.environment_id]
                            .clone(),
                        listener: spacesuit_core::codex::ProcessLifetime {
                            pid: 100,
                            start_time: 1,
                        },
                        proxies: Vec::new(),
                    })
                }
                "physical-effect" => {
                    fixture.service.backend.state.physical_effect = Some(PhysicalEffectProgress {
                        operation_id: Id::new("pending-exec-effect").unwrap(),
                        idempotency_key: Id::new("pending-exec").unwrap(),
                        resources: environment.resources.clone(),
                    })
                }
                _ => unreachable!(),
            }
            let result =
                open_fixture_exec(&fixture, ExecInputSelection::Applied { identity: None });
            if matches!(change, "stopped" | "unverified") {
                assert!(
                    matches!(result.unwrap(), ControllerAdminResponse::ExecNotReady { prepared_input_reference: Some(reference) }
                    if Some(&reference) == project.prepared_input_reference.as_ref()),
                    "{change}"
                );
            } else {
                assert!(result.is_err(), "{change}");
            }
        }
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        assert_eq!(
            fs::read(&fixture.service.backend.store.state_path).unwrap(),
            state_before
        );
        assert_eq!(
            serde_json::to_vec(
                &fixture
                    .service
                    .prepared_project(&fixture.claim.project_id)
                    .unwrap()
            )
            .unwrap(),
            saved_before
        );
    }

    #[test]
    fn connection_client_settings_follow_applied_inputs_not_registration() {
        let (mut fixture, mut saved) = exec_fixture();
        let path = fixture
            .service
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", fixture.claim.environment_id));
        let mut applied: crate::PreparedLaunch = crate::project::read(&path).unwrap();
        applied.project.configuration =
            spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                br#"schema_version: '1'
project: {name: project-1}
workspace: {mode: local-only}
network: {mode: default-allow}
agents:
  codex:
    statusline: {enabled: false}
    configuration:
      sandbox_mode: workspace-write
      approval_policy: on-request
      sandbox_workspace_write: {network_access: false}
      model: selected-model
      mcp_servers: {private: {command: private-helper}}
      model_providers: {private: {base_url: 'https://private.invalid'}}
"#,
            )
            .unwrap();
        applied.project.plan = plan_fixture::compile(&applied.project.configuration);
        applied.project.plan_fingerprint = applied.project.plan.fingerprint().clone();
        crate::project::write(&path, &applied).unwrap();
        saved.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1}\nworkspace: {mode: local-only}\nnetwork: {mode: default-allow}\nagents: {codex: {configuration: {sandbox_mode: danger-full-access}}}\n"
        ).unwrap();
        saved.plan = plan_fixture::compile(&saved.configuration);
        saved.plan_fingerprint = saved.plan.fingerprint().clone();
        fixture.service.register_project(saved).unwrap();
        let connection = fixture
            .service
            .environment_connection(&fixture.claim.project_id, &fixture.claim.environment_id)
            .unwrap();
        assert_eq!(
            connection.native_client_configuration.unwrap(),
            serde_json::json!({
                "features": applied.project.configuration.codex_configuration().unwrap()["features"],
                "sandbox_mode": "workspace-write", "approval_policy": "on-request",
                "sandbox_workspace_write": {"network_access": false},
                "model": "selected-model", "tui": {"status_line": []}
            })
            .as_object()
            .unwrap()
            .clone()
        );
        fs::remove_file(&path).unwrap();
        assert!(
            fixture
                .service
                .environment_connection(&fixture.claim.project_id, &fixture.claim.environment_id)
                .unwrap()
                .native_client_configuration
                .is_none()
        );
        fs::write(&path, b"invalid").unwrap();
        assert!(
            fixture
                .service
                .environment_connection(&fixture.claim.project_id, &fixture.claim.environment_id)
                .is_err()
        );
    }

    #[test]
    fn open_exec_preserves_selection_references_and_root_ownership() {
        let (mut fixture, original) = exec_fixture();
        let mut changed = original.clone();
        changed.prepared_input_reference = Some(PreparedProject::new_input_reference().unwrap());
        changed.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1, registration: {autoUpdate: false}}\nworkspace: {mode: local-only}\nnetwork: {mode: default-allow}\n"
        ).unwrap();
        changed.plan = plan_fixture::compile(&changed.configuration);
        changed.plan_fingerprint = changed.plan.fingerprint().clone();
        fixture.service.register_project(changed.clone()).unwrap();
        assert!(matches!(
            open_fixture_exec(&fixture, current_exec_selection(&original)).unwrap(),
            ControllerAdminResponse::ExecConfigurationMismatch {}
        ));
        assert!(
            matches!(open_fixture_exec(&fixture, ExecInputSelection::Saved {}).unwrap(), ControllerAdminResponse::ExecNotReady { prepared_input_reference: Some(reference) }
            if Some(&reference) == changed.prepared_input_reference.as_ref())
        );
        assert!(
            matches!(open_fixture_exec(&fixture, ExecInputSelection::Applied { identity: None }).unwrap(), ControllerAdminResponse::ExecHandoff { prepared_input_reference, .. }
            if Some(&prepared_input_reference) == original.prepared_input_reference.as_ref())
        );
        let applied_path = fixture
            .service
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{}.json", fixture.claim.environment_id));
        let mut applied: crate::PreparedLaunch = crate::project::read(&applied_path).unwrap();
        applied.project = changed.clone();
        crate::project::write(&applied_path, &applied).unwrap();
        fixture.service.register_project(original.clone()).unwrap();
        assert!(
            matches!(open_fixture_exec(&fixture, current_exec_selection(&changed)).unwrap(), ControllerAdminResponse::ExecHandoff { prepared_input_reference, .. }
            if Some(&prepared_input_reference) == changed.prepared_input_reference.as_ref())
        );
        let other = fixture.root.join("different-root");
        fs::create_dir(&other).unwrap();
        assert!(
            open_fixture_exec(
                &fixture,
                ExecInputSelection::Applied {
                    identity: Some(
                        crate::DevContainerAttachIdentity::for_project_root(&other).unwrap()
                    )
                }
            )
            .is_err()
        );
        for (runtime, key, invalid) in [
            (Id::new("different-runtime").unwrap(), None, true),
            (
                original.runtime_id.clone(),
                Some("invalid-key".to_owned()),
                true,
            ),
            (original.runtime_id.clone(), Some(public_key(99)), false),
        ] {
            let result = fixture.service.open_exec(
                runtime,
                fixture.claim.project_id.clone(),
                fixture.claim.environment_instance_id.clone(),
                key,
                ExecInputSelection::Applied { identity: None },
            );
            if invalid {
                assert!(result.is_err());
            } else {
                assert!(matches!(
                    result.unwrap(),
                    ControllerAdminResponse::ExecNotReady {
                        prepared_input_reference: Some(_)
                    }
                ));
            }
        }
        fs::remove_file(applied_path).unwrap();
        assert!(matches!(
            open_fixture_exec(&fixture, ExecInputSelection::Applied { identity: None }).unwrap(),
            ControllerAdminResponse::ExecNotReady {
                prepared_input_reference: None
            }
        ));
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
    }

    #[test]
    fn open_exec_blocks_only_collaboration_work_affecting_selected_environment() {
        let (mut fixture, _) = exec_fixture();
        let configuration = spacesuit_collaboration_protocol::Configuration {
            enabled: true,
            ..Default::default()
        };
        fixture
            .service
            .configure_collaboration(
                &fixture.claim.project_id,
                &Digest::of_text("enabled"),
                &configuration,
                Some(&collaboration_bundle("exec")),
            )
            .unwrap();
        let baseline = deployment(&fixture.service);
        fixture.fake.lock().unwrap().calls.clear();
        for (change, ready) in [
            ("healthy", true),
            ("selected-generation", false),
            ("disabled-generation", true),
            ("selected-pending", false),
            ("other-pending-same-release", true),
            ("other-pending-new-release", false),
            ("removed", true),
        ] {
            let mut state = baseline.clone();
            match change {
                "selected-generation" | "disabled-generation" => {
                    state["projects"]["project-1"]["environments"] = serde_json::json!({});
                    if change == "disabled-generation" {
                        state["projects"]["project-1"]["configuration"]["enabled"] =
                            serde_json::json!(false);
                    }
                }
                "selected-pending" | "other-pending-same-release" | "other-pending-new-release" => {
                    state["pendingRelease"] = if change == "other-pending-new-release" {
                        serde_json::json!("a".repeat(64))
                    } else {
                        state["release"].clone()
                    };
                    state["pendingConfiguration"] = serde_json::json!({
                        "project": if change == "selected-pending" { "project-1" } else { "other-project" },
                        "digest": Digest::of_text("pending"), "configuration": configuration,
                    });
                }
                _ => {}
            }
            fixture.service.backend.state.collaboration = if change == "removed" {
                None
            } else {
                Some(serde_json::from_value(state).unwrap())
            };
            let result =
                open_fixture_exec(&fixture, ExecInputSelection::Applied { identity: None })
                    .unwrap();
            assert_eq!(
                matches!(result, ControllerAdminResponse::ExecHandoff { .. }),
                ready,
                "{change}"
            );
            if change == "healthy" {
                assert!(matches!(
                    result,
                    ControllerAdminResponse::ExecHandoff {
                        collaboration_configuration_required: true,
                        ..
                    }
                ));
            }
        }
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
    }

    #[test]
    fn prepared_input_reference_rechecks_saved_and_applied_selection() {
        let (root, mut service, _) = recovery_fixture(false);
        let project_id = Id::new("project-1").unwrap();
        let instance = EnvironmentInstanceId::default();
        let environment_id =
            spacesuit_core::environment::derive_environment_id(project_id.as_str(), &instance)
                .unwrap();
        let prepared = |auto_update| {
            let mut project = native_project(&root, service.installation_quota());
            project.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version":"1", "project":{"name":"project-1", "registration":{"autoUpdate":auto_update}},
                    "workspace":{"mode":"local-only"},
                    "container":{"engine":{"host":"deny"}}, "network":{"mode":"default-allow"}
                })).unwrap(),
            ).unwrap();
            project.plan = plan_fixture::compile(&project.configuration);
            project.plan_fingerprint = project.plan.fingerprint().clone();
            project
        };
        let original = prepared(true);
        let local_only = prepared(false);
        let replacement = prepared(true);
        let applied_path = service
            .backend
            .store
            .root
            .join("environment-inputs")
            .join(format!("{environment_id}.json"));
        ensure_private_directory(applied_path.parent().unwrap()).unwrap();
        let write_applied = |project: PreparedProject| {
            crate::project::write(&applied_path, &crate::PreparedLaunch {
                project, environment_instance: instance.clone(), idempotency_key: Id::new("accepted-1").unwrap(),
                rebuild: false, cleanup: None,
                desktop_public_key: Some("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH".to_owned()),
                source_ref: None,
            }).unwrap();
        };
        service.register_project(original.clone()).unwrap();
        write_applied(original.clone());
        assert_eq!(
            service
                .registered_launch_project(
                    &project_id,
                    &instance,
                    original.prepared_input_reference.as_ref()
                )
                .unwrap()
                .prepared_input_reference,
            original.prepared_input_reference
        );
        service.register_project(replacement.clone()).unwrap();
        assert!(
            service
                .registered_launch_project(
                    &project_id,
                    &instance,
                    original.prepared_input_reference.as_ref()
                )
                .is_err(),
            "a replaced default-on saved capture cannot be revived through its applied copy"
        );
        write_applied(local_only.clone());
        assert_eq!(
            service
                .registered_launch_project(
                    &project_id,
                    &instance,
                    local_only.prepared_input_reference.as_ref()
                )
                .unwrap()
                .prepared_input_reference,
            local_only.prepared_input_reference
        );
        assert!(
            service
                .registered_launch_project(
                    &project_id,
                    &EnvironmentInstanceId::new("other").unwrap(),
                    local_only.prepared_input_reference.as_ref()
                )
                .is_err()
        );
        let before = serde_json::to_vec(&service.prepared_project(&project_id).unwrap()).unwrap();
        assert!(matches!(service.compare_prepared_inputs(
            local_only.runtime_id.clone(), project_id.clone(), instance.clone(),
            local_only.dev_container_attach.clone(), false, None, None,
            local_only.current_inputs().unwrap(),
        ).unwrap(), ControllerAdminResponse::PreparedInputsCompared {
            outcome: PreparedInputComparisonOutcome::Equal,
            prepared_input_reference: Some(reference), ..
        } if Some(&reference) == local_only.prepared_input_reference.as_ref()));
        assert_eq!(
            before,
            serde_json::to_vec(&service.prepared_project(&project_id).unwrap()).unwrap()
        );
        fs::remove_file(
            service
                .backend
                .store
                .root
                .join("projects")
                .join("project-1.json"),
        )
        .unwrap();
        assert!(
            service
                .registered_launch_project(
                    &project_id,
                    &instance,
                    local_only.prepared_input_reference.as_ref(),
                )
                .is_ok()
        );
        assert!(matches!(
            service
                .compare_prepared_inputs(
                    local_only.runtime_id.clone(),
                    project_id.clone(),
                    instance.clone(),
                    local_only.dev_container_attach.clone(),
                    false,
                    None,
                    None,
                    local_only.current_inputs().unwrap(),
                )
                .unwrap(),
            ControllerAdminResponse::PreparedInputsCompared {
                outcome: PreparedInputComparisonOutcome::Equal,
                ..
            }
        ));
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn project_preparation_checks_the_image_before_provisioning() {
        // TC-CON-CONFIGURATION-POLICY-001 / TC-SEC-BACKEND-KUBERNETES-001:
        // incompatible inputs and unavailable images have no provisioning effects.
        let (root, mut service, fake) = recovery_fixture(false);
        let runtime = spacesuit_core::operations::NamedRuntime {
            name: Id::new("docker").unwrap(),
            runtime_id: Id::new("runtime-1").unwrap(),
            target: target(),
        };
        let quota = service.installation_quota();
        // macOS temporary paths may traverse /var; credentials deliberately reject symlink ancestors.
        let authentication = fs::canonicalize(&root)
            .unwrap()
            .join("preparation-auth.json");
        fs::write(&authentication, br#"{"auth_mode":"apikey"}"#).unwrap();
        for (valid_endpoint, available) in [(false, true), (true, false), (true, true)] {
            fake.lock().unwrap().calls.clear();
            let checked = std::cell::Cell::new(false);
            let connected = std::cell::Cell::new(false);
            let mut configuration = serde_json::json!({
                "schema_version":"1", "project":{"name":"preparation"},
                "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}}
            });
            if !valid_endpoint {
                configuration["authentication"] = serde_json::json!({
                    "codex":{"file":authentication,"mode":"copy"}
                });
                configuration["network"] = serde_json::json!({"mode":"default-deny"});
                configuration["agents"] = serde_json::json!({"codex":{"configuration":{
                    "model_provider":"internal",
                    "model_providers":{"internal":{"base_url":"http://model.example.test/v1"}}
                }}});
            }
            let configuration =
                spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                    &serde_json::to_vec(&configuration).unwrap(),
                )
                .unwrap();
            let result = crate::preparation::prepare_project::<_, (), Box<dyn std::error::Error>>(
                &root,
                configuration,
                &runtime,
                service.backend.provider.as_mut(),
                None,
                |architecture| {
                    assert_eq!(architecture, crate::TargetArchitecture::Arm64);
                    checked.set(true);
                    if !available {
                        return Err(
                            HostControlError::invalid("selected image is unavailable").into()
                        );
                    }
                    Ok((
                        ContainerImage::new(format!("sha256:{}", "a".repeat(64)))?,
                        false,
                        None,
                    ))
                },
                || {
                    assert!(checked.get());
                    connected.set(true);
                    Ok((quota, ()))
                },
            );
            assert_eq!(checked.get(), valid_endpoint);
            assert_eq!(connected.get(), valid_endpoint && available);
            assert_eq!(result.is_ok(), valid_endpoint && available, "{result:?}");
            if !valid_endpoint {
                let error = result.unwrap_err().downcast::<HostControlError>().unwrap();
                assert_eq!(error.code.as_str(), "OPS_INVALID_REQUEST");
                assert_eq!(
                    error.message,
                    "strong network control requires an exact HTTPS DNS model endpoint without embedded credentials"
                );
            }
            assert_eq!(fake.lock().unwrap().calls, ["observe-engine"]);
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-002: registration refresh selects saved inputs without
    // changing an existing environment. Launch admission is tested separately
    // from Docker effects; the real lifecycle canary covers execution.
    #[test]
    fn project_registration_refresh_preserves_existing_environments() {
        for auto_update in [true, false] {
            let (root, mut service, fake) = recovery_fixture(false);
            let started = service
                .handle(request(
                    RuntimeControllerOperation::StartEnvironment,
                    "start-existing",
                    Some(1),
                ))
                .unwrap();
            assert_eq!(started.running, Some(true));
            let project_id = Id::new("project-1").unwrap();
            register_native_project(&mut service, &root);
            let configuration = |auto_update: bool| {
                let mut value = serde_json::json!({
                    "schema_version":"1", "project":{"name":"project-1"},
                    "workspace":{"mode":"local-only"},
                    "container":{"engine":{"host":"deny"}},
                    "network":{"mode":"default-allow"}
                });
                if !auto_update {
                    value["project"]["registration"] = serde_json::json!({"autoUpdate":false});
                }
                spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                    &serde_json::to_vec(&value).unwrap(),
                )
                .unwrap()
            };
            let mut original = service.prepared_project(&project_id).unwrap();
            original.configuration = configuration(true);
            original.plan = plan_fixture::compile(&original.configuration);
            original.plan_fingerprint = original.plan.fingerprint().clone();
            service.register_project(original.clone()).unwrap();
            let before = serde_json::to_value(&service.backend.state).unwrap();
            let existing_resources = service
                .backend
                .state
                .environments
                .get(&Id::new("env-project-1").unwrap())
                .unwrap()
                .resources
                .clone();
            let existing_plan = service
                .backend
                .environment_plan(&existing_resources)
                .unwrap();
            let running = {
                let state = fake.lock().unwrap();
                (state.environments.clone(), state.app_servers.clone())
            };
            let mut selected = original.clone();
            selected.configuration = configuration(auto_update);
            selected.plan =
                plan_fixture::compile_with_evidence(&selected.configuration, "refreshed-discovery");
            selected.plan_fingerprint = selected.plan.fingerprint().clone();
            selected.image = ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap();
            // TC-ACC-HOST-CONTROL-002: a different root may neither replace
            // the registration nor bypass it with autoUpdate disabled.
            let mut conflicting = selected.clone();
            conflicting.dev_container_attach = crate::DevContainerAttachIdentity::for_project_root(
                &root.join("another-project-root"),
            )
            .unwrap();
            let saved_before =
                serde_json::to_vec(&service.prepared_project(&project_id).unwrap()).unwrap();
            assert_eq!(
                service
                    .check_project_name(&project_id, &conflicting.dev_container_attach)
                    .unwrap_err()
                    .code,
                spacesuit_core::host_control::HostControlErrorCode::Conflict
            );
            assert_eq!(
                service
                    .register_project(conflicting.clone())
                    .unwrap_err()
                    .code,
                spacesuit_core::host_control::HostControlErrorCode::Conflict
            );
            let error = service
                .launch_prepared(crate::PreparedLaunch {
                    project: conflicting,
                    environment_instance: spacesuit_core::environment::EnvironmentInstanceId::new(
                        "conflicting-work",
                    )
                    .unwrap(),
                    idempotency_key: Id::new("conflicting-launch").unwrap(),
                    rebuild: false,
                    cleanup: None,
                    desktop_public_key: Some(public_key(20)),
                    source_ref: None,
                })
                .unwrap_err();
            assert_eq!(
                error.code,
                spacesuit_core::host_control::HostControlErrorCode::Conflict
            );
            assert!(error.message.contains("choose a different project.name"));
            assert_eq!(
                serde_json::to_vec(&service.prepared_project(&project_id).unwrap()).unwrap(),
                saved_before
            );
            service
                .check_project_name(&project_id, &selected.dev_container_attach)
                .unwrap();
            let receipt = service
                .launch_prepared(crate::PreparedLaunch {
                    project: selected.clone(),
                    environment_instance: spacesuit_core::environment::EnvironmentInstanceId::new(
                        "new-work",
                    )
                    .unwrap(),
                    idempotency_key: Id::new("local-launch").unwrap(),
                    rebuild: false,
                    cleanup: None,
                    desktop_public_key: Some(public_key(20)),
                    source_ref: None,
                })
                .unwrap();
            assert_eq!(
                receipt.outcome,
                spacesuit_core::runtime_control::FreshOutcome::Pending
            );
            let saved = service.prepared_project(&project_id).unwrap();
            assert_eq!(
                saved.image,
                if auto_update {
                    selected.image.clone()
                } else {
                    original.image
                }
            );
            // Explicit registration ignores the launch auto-refresh preference.
            service.register_project(selected.clone()).unwrap();
            assert_eq!(
                service.prepared_project(&project_id).unwrap().image,
                selected.image
            );
            assert_eq!(
                serde_json::to_value(&service.backend.state).unwrap(),
                before
            );
            assert_ne!(selected.plan.fingerprint(), existing_plan.fingerprint());
            assert_eq!(
                service
                    .backend
                    .environment_plan(&existing_resources)
                    .unwrap(),
                existing_plan
            );
            // Read-only provider calls after a registration refresh keep the
            // environment's accepted component plans and still inspect it.
            assert!(
                service
                    .backend
                    .inspect(
                        &request(
                            RuntimeControllerOperation::ObserveEnvironment,
                            "inspect-after-refresh",
                            Some(1)
                        ),
                        existing_resources,
                    )
                    .is_ok()
            );
            {
                let state = fake.lock().unwrap();
                assert_eq!(
                    (state.environments.clone(), state.app_servers.clone()),
                    running
                );
            }
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    struct FreshFixture {
        root: PathBuf,
        service: RuntimeControllerService,
        fake: Arc<Mutex<FakeDockerState>>,
        claim: FreshClaim,
        _wait: spacesuit_core::runtime_control::FreshWaitLease,
    }

    impl FreshFixture {
        fn new() -> Self {
            use spacesuit_core::runtime_control::{CreateFreshOperation, CreateFreshRequest};
            let root = std::env::temp_dir().join(format!(
                "spacesuit-docker-fresh-{}-{}",
                std::process::id(),
                jiff::Timestamp::now().as_nanosecond()
            ));
            fs::create_dir_all(&root).unwrap();
            let fake = Arc::new(Mutex::new(FakeDockerState::default()));
            let quota = RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            };
            let runtime = Id::new("runtime-1").unwrap();
            let host = Id::new("host-1").unwrap();
            let mut service = RuntimeControllerService {
                projects: BTreeMap::new(),
                package_worker: crate::codex_preparation::PackageWorker::default(),
                live_worker: crate::codex_live_update::Worker::default(),
                recovery_worker: None,
                protection_worker: None,
                controller: RuntimeController::open(
                    root.join("controller"),
                    runtime.clone(),
                    quota,
                )
                .unwrap(),
                backend: SharedRuntimeBackend::open_with_provider(
                    root.join("docker"),
                    target(),
                    Box::new(FakeDockerLifecycle {
                        state: Arc::clone(&fake),
                    }),
                )
                .unwrap(),
            };
            let template = register_native_project(&mut service, &root);
            service
                .register_fresh_host(FreshHostRegistration {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    runtime_id: runtime.clone(),
                    host_id: host.clone(),
                    host_generation: 1,
                    target_fingerprint: target().fingerprint().clone(),
                    templates: vec![template.clone()],
                })
                .unwrap();
            let wait = service.begin_fresh_wait(&runtime, &host, 1).unwrap();
            service
                .handle_remote(RuntimeControllerRemoteRequest::CreateFresh(
                    CreateFreshRequest {
                        contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                        operation: CreateFreshOperation::CreateFreshEnvironment,
                        runtime_id: runtime.clone(),
                        project_id: Id::new("project-1").unwrap(),
                        template_id: template.template_id,
                        template_revision: template.template_revision,
                        idempotency_key: Id::new("fresh-create").unwrap(),
                        session_name: None,
                        source_ref: None,
                    },
                ))
                .unwrap();
            let claim = service
                .claim_fresh_launch(&runtime, &host, 1)
                .unwrap()
                .unwrap();
            Self {
                root,
                service,
                fake,
                claim,
                _wait: wait,
            }
        }

        fn reopen(&mut self) {
            let quota = self.service.installation_quota();
            // Drop the original store's exclusive owner before reopening it.
            self.service.controller = RuntimeController::open(
                self.root.join("closed-controller"),
                Id::new("runtime-1").unwrap(),
                quota,
            )
            .unwrap();
            self.service = RuntimeControllerService {
                projects: BTreeMap::new(),
                package_worker: crate::codex_preparation::PackageWorker::default(),
                live_worker: crate::codex_live_update::Worker::default(),
                recovery_worker: None,
                protection_worker: None,
                controller: RuntimeController::open(
                    self.root.join("controller"),
                    Id::new("runtime-1").unwrap(),
                    self.service.installation_quota(),
                )
                .unwrap(),
                backend: SharedRuntimeBackend::open_with_provider(
                    self.root.join("docker"),
                    target(),
                    Box::new(FakeDockerLifecycle {
                        state: Arc::clone(&self.fake),
                    }),
                )
                .unwrap(),
            };
            self.service.load_project_capabilities().unwrap();
        }

        fn imported_resources(&self) -> FreshEnvironmentImport {
            let mut resources = fake_resources_for(
                &target(),
                self.claim.environment_id.as_str(),
                "fresh-nonce",
                true,
            );
            resources.environment_instance_id = self.claim.environment_instance_id.clone();
            resources.network_access = DockerNetworkAccess::Isolated;
            let readiness = readiness(&resources, 1);
            let process = fake_app_server(
                &readiness.app_server_request(resources.clone(), 1).unwrap(),
                true,
            );
            let mut fake = self.fake.lock().unwrap();
            fake.environments
                .insert(resources.environment_id.clone(), resources.clone());
            fake.app_servers
                .insert(resources.environment_id.clone(), process);
            FreshEnvironmentImport {
                profile: profile(&target(), &resources),
                realization: realization(&target(), &resources),
                environment_generation: 1,
                connection: spacesuit_core::runtime_control::RuntimeConnectionFacts {
                    ssh_host: resources.container_name.clone(),
                    ssh_port: 22,
                    ssh_user: resources.runtime_user.clone(),
                    ssh_host_public_key: readiness.ssh_host_public_key.clone(),
                    session_public_key: readiness.radio_authorized_public_key.clone(),
                    plan_fingerprint: Digest::of_text("prepared-plan"),
                    architecture: spacesuit_core::operations::TargetArchitecture::Amd64,
                    codex_release: "1.0.0".to_owned(),
                    codex_digest: readiness.app_server_runtime_digest.clone(),
                },
                readiness,
                resources: Box::new(resources),
            }
        }

        fn finish(
            &mut self,
            import: FreshEnvironmentImport,
        ) -> Result<FreshReceipt, HostControlError> {
            self.service.complete_fresh_launch(
                self.claim.fence(),
                FreshHostResult::Created {
                    import: Box::new(import),
                },
            )
        }
    }

    impl Drop for FreshFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    // TC-CON-BACKEND-KUBERNETES-001: the shared Controller retains the physical
    // target before provider effects, including when the effect reply is lost.
    #[test]
    fn physical_progress_survives_lost_reply_and_precedes_provider_effects() {
        for checkpoint_fails in [false, true] {
            let mut fixture = FreshFixture::new();
            let mut resources = *fixture.imported_resources().resources;
            resources.running = false;
            {
                let mut fake = fixture.fake.lock().unwrap();
                fake.record_start_progress = true;
                fake.uncertain_after_next_start = true;
                fake.environments
                    .insert(resources.environment_id.clone(), resources.clone());
            }
            if checkpoint_fails {
                let unavailable = fixture.root.join("unavailable-checkpoint");
                fs::create_dir(&unavailable).unwrap();
                fixture.service.backend.store.state_path = unavailable;
            }
            let plan = test_plan("resolved-project-plan-1");
            let effect = RuntimeEffect {
                operation_id: Id::new("physical-start").unwrap(),
                idempotency_key: Id::new("physical-start-key").unwrap(),
                plan: &plan,
                staged_runtime: None,
                process_generation: 1,
                preserve_compute_intent: false,
            };
            let error = fixture
                .service
                .backend
                .with_physical_progress(None, |provider| {
                    provider.start_compute(&effect, resources.clone())
                })
                .unwrap()
                .err()
                .expect("lost reply or checkpoint failure");
            assert_eq!(error.may_have_mutated, !checkpoint_fails);
            {
                let fake = fixture.fake.lock().unwrap();
                assert_eq!(fake.calls.contains(&"start"), !checkpoint_fails);
                assert!(fake.progress.is_none());
            }
            if checkpoint_fails {
                assert!(fixture.service.backend.state.physical_effect.is_none());
            } else {
                fixture.reopen();
                let retained = fixture
                    .service
                    .backend
                    .state
                    .physical_effect
                    .as_ref()
                    .unwrap();
                assert_eq!(retained.operation_id, effect.operation_id);
                assert_eq!(retained.idempotency_key, effect.idempotency_key);
                assert_eq!(retained.resources, resources);
                assert!(
                    fixture.fake.lock().unwrap().environments[&resources.environment_id].running
                );
            }
        }
    }

    #[test]
    fn stopped_checkpoint_survives_failed_stop_reply_and_controller_reopen() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let mut request = request(
            RuntimeControllerOperation::StopEnvironment,
            "stop-with-lost-reply",
            Some(import.environment_generation),
        );
        request.environment_id = import.resources.environment_id.clone();
        request.profile_generation = Some(import.profile.generation);
        fixture.finish(import).unwrap();
        {
            let mut state = fixture.fake.lock().unwrap();
            state.record_stop_progress = true;
            state.fail_stop_reply = true;
            // Reconciliation must use the saved checkpoint, without an
            // independent successful inspect repairing stale backend state.
            state.fail_next_inspect = true;
        }
        let uncertain = fixture.service.handle(request.clone()).unwrap();
        assert_eq!(
            uncertain.outcome,
            RuntimeControllerOutcome::Uncertain,
            "{uncertain:?}"
        );
        assert_eq!(
            uncertain.error_code,
            Some(RuntimeControllerErrorCode::Uncertain)
        );
        assert_eq!(uncertain.retryable, Some(true));
        assert_eq!(fixture.service.controller.pending_stop(), Some(&request));
        assert!(
            !fixture.service.backend.state.environments[&request.environment_id]
                .resources
                .running
        );
        {
            let state = fixture.fake.lock().unwrap();
            assert!(state.calls.contains(&"stop"));
            assert!(!state.environments[&request.environment_id].running);
            assert!(state.progress.is_none());
        }

        fixture.reopen();
        assert_eq!(fixture.service.controller.pending_stop(), Some(&request));
        let retained =
            &fixture.service.backend.state.environments[&request.environment_id].resources;
        assert!(!retained.running);
        assert_eq!(
            fixture
                .service
                .backend
                .state
                .physical_effect
                .as_ref()
                .unwrap()
                .resources,
            *retained
        );
        let ControllerAdminResponse::EnvironmentInspection { state, .. } = fixture
            .service
            .inspect_environment(
                request.project_id.as_ref().unwrap(),
                &request.environment_id,
            )
            .unwrap()
        else {
            panic!("environment inspection required")
        };
        assert_eq!(
            state.lifecycle,
            spacesuit_core::operations::LifecycleState::Stopped
        );
        fixture.fake.lock().unwrap().fail_stop_reply = false;
        let stopped = fixture.service.handle(request.clone()).unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.running, Some(false));
        assert_eq!(stopped.retained_workspace, Some(true));
        assert_eq!(stopped.retained_codex_home, Some(true));
        assert!(fixture.service.controller.pending_stop().is_none());
        assert!(fixture.service.backend.state.physical_effect.is_none());
        let calls = fixture.fake.lock().unwrap().calls.len();
        assert_eq!(fixture.service.handle(request).unwrap(), stopped);
        assert_eq!(fixture.fake.lock().unwrap().calls.len(), calls);
    }

    #[test]
    fn stop_checkpoint_rejects_an_unrelated_effect_or_compute_owner() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let environment_id = import.resources.environment_id.clone();
        fixture.finish(import).unwrap();
        let prior = fixture.service.backend.state.environments[&environment_id]
            .resources
            .clone();
        let plan = fixture.service.backend.environment_plan(&prior).unwrap();
        let key = Id::new("bound-stop-checkpoint").unwrap();
        for foreign_owner in [false, true] {
            let expected = RuntimeEffect::new(&key, "stop", &plan).unwrap();
            let mut effect = RuntimeEffect::new(&key, "stop", &plan).unwrap();
            let mut checkpoint = prior.clone();
            if foreign_owner {
                checkpoint.container_ownership.resource_id = Id::new("foreign-compute").unwrap();
            } else {
                effect.operation_id = Id::new("foreign-stop-effect").unwrap();
            }
            let result = fixture.service.backend.with_physical_progress(
                Some(PhysicalEffectProgress {
                    operation_id: expected.operation_id,
                    idempotency_key: expected.idempotency_key,
                    resources: prior.clone(),
                }),
                |_| {
                    let record = fixture.fake.lock().unwrap().progress.clone().unwrap();
                    record(&effect, &checkpoint)
                },
            );
            assert!(result.unwrap().is_err());
            assert!(fixture.service.backend.state.physical_effect.is_none());
            assert_eq!(
                fixture.service.backend.state.environments[&environment_id].resources,
                prior
            );
        }
        fixture.reopen();
        assert!(fixture.service.backend.state.physical_effect.is_none());
        assert_eq!(
            fixture.service.backend.state.environments[&environment_id].resources,
            prior
        );
    }

    // TC-CON-HOST-CONTROL-002 / TC-INT-BACKEND-KUBERNETES-001: transported
    // snapshots retain their binding checks without resolving the capture host path.
    #[test]
    fn authentication_refresh_uses_transported_delivery_and_preserves_input_validation() {
        let mut fixture = FreshFixture::new();
        let source = if cfg!(windows) {
            "/fixture/auth.json"
        } else {
            r"Z:\fixture\auth.json"
        };
        assert!(!Path::new(source).is_absolute());
        let mut applied = fixture
            .service
            .prepared_project(&fixture.claim.project_id)
            .unwrap();
        applied.configuration =
            spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version":"1", "project":{"name":"project-1"},
                    "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
                    "network":{"mode":"default-allow"},
                    "authentication":{"codex":{"file":source,"mode":"copy"}}
                }))
                .unwrap(),
            )
            .unwrap();
        let claims =
            spacesuit_core::projections::projection_target_claims(&applied.configuration).unwrap();
        applied.plan = plan_fixture::compile_with_binding_and_claims(
            &applied.configuration,
            "transported-authentication",
            None,
            &claims,
        );
        applied.plan_fingerprint = applied.plan.fingerprint().clone();
        let snapshot = AuthenticationSnapshot::new(
            "codex-owner",
            applied.plan_fingerprint.clone(),
            Digest::of_text(&claims[0].claim_id),
            claims[0].normalized_target.clone(),
            None,
            spacesuit_core::projections::SecretBytes::new(b"fixture-authentication".to_vec())
                .unwrap(),
        )
        .unwrap();
        applied.authentication = Some(snapshot.clone());

        let mut import = fixture.imported_resources();
        import.resources.network_access = DockerNetworkAccess::Unrestricted;
        import.realization = realization(&target(), &import.resources);
        import.realization.plan = applied.plan.clone();
        import.realization.plan_fingerprint = applied.plan_fingerprint.clone();
        import.profile.realization_digest = import.realization.digest().unwrap();
        import.connection.plan_fingerprint = applied.plan_fingerprint.clone();
        fixture.fake.lock().unwrap().environments.insert(
            import.resources.environment_id.clone(),
            *import.resources.clone(),
        );
        fixture.finish(import.clone()).unwrap();
        let launch = crate::PreparedLaunch {
            project: applied,
            environment_instance: import.resources.environment_instance_id.clone(),
            idempotency_key: Id::new("transported-authentication-launch").unwrap(),
            rebuild: false,
            cleanup: None,
            desktop_public_key: Some(public_key(20)),
            source_ref: None,
        };
        launch
            .validate(&import.profile.runtime_id, &target())
            .unwrap();
        let inputs = fixture
            .service
            .backend
            .store
            .root
            .join("environment-inputs");
        ensure_private_directory(&inputs).unwrap();
        crate::project::write(
            &inputs.join(format!("{}.json", import.resources.environment_id)),
            &launch,
        )
        .unwrap();
        let (projection, _, claim, path, _, _, _, secret) = snapshot.clone().into_parts();
        let unbound = AuthenticationSnapshot::new(
            projection.to_string(),
            Digest::of_text("unbound-plan"),
            claim,
            path,
            None,
            secret,
        )
        .unwrap();
        for (key, authentication, inspected) in [
            ("missing-authentication", None, false),
            ("unbound-authentication", Some(unbound), false),
            ("transported-authentication", Some(snapshot), true),
        ] {
            {
                let mut fake = fixture.fake.lock().unwrap();
                fake.calls.clear();
                fake.hub_attachment_missing = true;
            }
            let mut request = request(
                RuntimeControllerOperation::RefreshAuthentication,
                key,
                Some(import.environment_generation),
            );
            request.environment_id = import.resources.environment_id.clone();
            request.profile_generation = Some(import.profile.generation);
            let ControllerAdminResponse::AuthenticationRefresh { receipt } = fixture
                .service
                .refresh_authentication(request.clone(), authentication)
                .unwrap()
            else {
                panic!("authentication refresh receipt required")
            };
            receipt.validate_for_request(&request).unwrap();
            assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
            assert_eq!(
                receipt.error_code,
                Some(RuntimeControllerErrorCode::Runtime)
            );
            assert_eq!(receipt.retryable, Some(inspected));
            let calls = &fixture.fake.lock().unwrap().calls;
            assert_eq!(
                calls.as_slice(),
                if inspected { &["inspect"][..] } else { &[] }
            );
        }
    }

    // TC-CON-HOST-CONTROL-002: native callers supply facts, not profile counters.
    #[test]
    fn reconcile_owns_revisions_and_recovers_backend_first_commits() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let reconcile = |service: &mut RuntimeControllerService, plan: &str| {
            service
                .reconcile_environment(
                    test_plan(plan),
                    import.profile.project_quota,
                    1,
                    import.readiness.clone(),
                    *import.resources.clone(),
                )
                .unwrap()
        };
        assert_eq!(
            reconcile(&mut fixture.service, "resolved-project-plan-1"),
            import.profile
        );
        let changed = reconcile(&mut fixture.service, "new-observation");
        assert_eq!(changed.generation, 2);
        assert_eq!(changed.profile_id, import.profile.profile_id);
        assert_eq!(reconcile(&mut fixture.service, "new-observation"), changed);

        // Crash after the provider's durable write but before core publication.
        let mut realization = import.realization.clone();
        realization.profile_generation = 3;
        realization.plan = test_plan("interrupted-observation");
        realization.plan_fingerprint = realization.plan.fingerprint().clone();
        let pending = RegisteredEnvironmentProfile {
            generation: 3,
            realization_digest: realization.digest().unwrap(),
            ..changed
        };
        fixture
            .service
            .backend
            .import_environment(
                &pending,
                realization,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
                None,
            )
            .unwrap();
        fixture.reopen();
        let recovered = reconcile(&mut fixture.service, "latest-observation");
        assert_eq!(recovered.generation, 4);
        assert_eq!(recovered.profile_id, import.profile.profile_id);
        fixture.reopen();
        assert_eq!(
            reconcile(&mut fixture.service, "latest-observation"),
            recovered
        );
        assert_eq!(
            fixture.service.capability_snapshot().unwrap().environments[0].profile_generation,
            4
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "inspect-app" | "cleanup-observe"))
        );
        let mut stop = request(
            RuntimeControllerOperation::StopEnvironment,
            "original-stop",
            Some(1),
        );
        stop.environment_id = import.resources.environment_id.clone();
        stop.profile_generation = Some(4);
        let receipt = fixture.service.handle(stop.clone()).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::StoppedRetained);
        let mut stopped = *import.resources.clone();
        stopped.running = false;
        fixture
            .service
            .reconcile_environment(
                test_plan("after-stop"),
                import.profile.project_quota,
                1,
                import.readiness.clone(),
                stopped,
            )
            .unwrap();
        fixture.reopen();
        assert_eq!(fixture.service.handle(stop).unwrap(), receipt);
        assert_eq!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .filter(|call| **call == "stop")
                .count(),
            1
        );
    }

    #[test]
    fn reconcile_recovers_initial_import_without_requiring_native_identity_or_old_process() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        // A backend-only initial write has an older, non-derived profile ID.
        fixture.service.controller = RuntimeController::open(
            fixture.root.join("empty-controller"),
            import.profile.runtime_id.clone(),
            import.profile.project_quota,
        )
        .unwrap();
        let mut changed = import.clone();
        changed.environment_generation = 2;
        changed.readiness.app_server_process_generation = 2;
        let process = fake_app_server(
            &changed
                .readiness
                .app_server_request(*changed.resources.clone(), 2)
                .unwrap(),
            true,
        );
        fixture
            .fake
            .lock()
            .unwrap()
            .app_servers
            .insert(changed.resources.environment_id.clone(), process);
        let result = fixture
            .service
            .reconcile_environment(
                test_plan("current-plan"),
                changed.profile.project_quota,
                2,
                changed.readiness.clone(),
                *changed.resources.clone(),
            )
            .unwrap();
        assert_eq!(result.profile_id, import.profile.profile_id);
        assert_eq!(result.generation, 2);
        let environment = &fixture.service.capability_snapshot().unwrap().environments[0];
        assert_eq!(
            (
                environment.environment_generation,
                environment.app_server_process_generation
            ),
            (2, 2)
        );
        // A connection with old native logical generations observes the same process.
        assert_eq!(
            fixture
                .service
                .reconcile_environment(
                    test_plan("current-plan"),
                    changed.profile.project_quota,
                    1,
                    changed.readiness,
                    *changed.resources
                )
                .unwrap(),
            result
        );
    }

    // TC-ACC-RADIO-004: ordinary Radio can be enabled after the never-enabled
    // baseline without replacing the retained environment or Codex process.
    #[test]
    fn reconciliation_applies_only_the_fixed_radio_route_change_to_retained_compute() {
        let (root, mut service, fake) = recovery_fixture(true);
        let id = Id::new("env-project-1").unwrap();
        let initial = service.backend.state.environments[&id].clone();
        let processes = fake.lock().unwrap().app_servers.clone();
        fake.lock().unwrap().calls.clear();
        for enabled in [false, true, false] {
            let prior = service.backend.state.environments[&id].clone();
            let prior_profile =
                service.backend.state.realizations[&prior.realization_digest].profile_generation;
            let mut resources = prior.resources.clone();
            resources.private_control_ingress =
                enabled.then(|| PrivateControlIngress::radio_hub_ssh().unwrap());
            let mut readiness = prior.readiness.clone();
            readiness.radio_authorized_public_key = enabled.then(|| {
                initial
                    .readiness
                    .radio_authorized_public_key
                    .clone()
                    .unwrap()
            });
            fake.lock()
                .unwrap()
                .environments
                .insert(id.clone(), resources.clone());
            let plan = test_plan(&format!("radio-enabled-{enabled}"));
            let profile = service
                .reconcile_environment(
                    plan.clone(),
                    service.installation_quota(),
                    prior.environment_generation,
                    readiness.clone(),
                    resources.clone(),
                )
                .unwrap();
            assert_eq!(profile.generation, prior_profile + 1);
            assert_eq!(
                service
                    .reconcile_environment(
                        plan,
                        service.installation_quota(),
                        prior.environment_generation,
                        readiness.clone(),
                        resources.clone(),
                    )
                    .unwrap(),
                profile
            );
            let observed = &service.backend.state.environments[&id];
            assert_eq!(
                observed.environment_generation,
                initial.environment_generation
            );
            assert_eq!(observed.readiness, readiness);
            assert_eq!(observed.resources, resources);
            assert_eq!(fake.lock().unwrap().app_servers, processes);
        }
        assert!(
            fake.lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| { matches!(*call, "inspect" | "inspect-app" | "cleanup-observe") })
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-SEC-RADIO-005: changing Radio exposure is not authority to change
    // retained ownership, image, mounts, network, SSH identity or process.
    #[test]
    fn radio_route_refresh_rejects_other_retained_resource_or_readiness_changes() {
        let (root, mut service, fake) = recovery_fixture(true);
        let id = Id::new("env-project-1").unwrap();
        let initial = service.backend.state.environments[&id].clone();
        let before = serde_json::to_vec(&service.backend.state).unwrap();
        for crossing in ["owner", "network", "image", "mount", "host-key", "process"] {
            let mut resources = initial.resources.clone();
            resources.private_control_ingress = None;
            let mut readiness = initial.readiness.clone();
            readiness.radio_authorized_public_key = None;
            match crossing {
                "owner" => {
                    resources.container_ownership.creation_nonce = Id::new("foreign-owner").unwrap()
                }
                "network" => resources.network_name = Some("different-network".into()),
                "image" => {
                    resources.image =
                        ContainerImage::new(format!("sha256:{}", "b".repeat(64))).unwrap()
                }
                "mount" => resources.volume_name = Some("different-workspace".into()),
                "host-key" => readiness.ssh_host_public_key = public_key(9),
                "process" => readiness.app_server_process_generation += 1,
                _ => unreachable!(),
            }
            let process = fake_app_server(
                &readiness
                    .app_server_request(resources.clone(), readiness.app_server_process_generation)
                    .unwrap(),
                true,
            );
            {
                let mut actual = fake.lock().unwrap();
                actual.environments.insert(id.clone(), resources.clone());
                actual.app_servers.insert(id.clone(), process);
            }
            assert!(
                service
                    .reconcile_environment(
                        test_plan("changed-radio-plan"),
                        service.installation_quota(),
                        initial.environment_generation,
                        readiness,
                        resources,
                    )
                    .is_err(),
                "{crossing}"
            );
            assert_eq!(
                serde_json::to_vec(&service.backend.state).unwrap(),
                before,
                "{crossing}"
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reconciliation_refreshes_independently_stale_environment_and_process_records() {
        let (root, mut service, fake) = recovery_fixture(true);
        let restarted = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-before-local-reconnect",
                Some(1),
            ))
            .unwrap();
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(restarted.app_server_process_generation, Some(4));
        let retained = service.backend.state.environments[&restarted.environment_id].clone();
        let original_resources = fake.lock().unwrap().environments.clone();

        for (local_generation, process_generation, expected_generation) in
            [(1, 5, 2), (3, 6, 3), (1, 3, 3)]
        {
            let mut current = retained.readiness.clone();
            current.app_server_process_generation = process_generation;
            let process = fake_app_server(
                &current
                    .app_server_request(retained.resources.clone(), process_generation)
                    .unwrap(),
                true,
            );
            fake.lock()
                .unwrap()
                .app_servers
                .insert(restarted.environment_id.clone(), process.clone());
            fake.lock().unwrap().calls.clear();
            let imported = service
                .reconcile_environment(
                    test_plan("current-local-plan"),
                    RuntimeControllerQuota {
                        max_environments: 2,
                        max_running_environments: 2,
                    },
                    local_generation,
                    current.clone(),
                    retained.resources.clone(),
                )
                .unwrap();
            let capability = &service.capability_snapshot().unwrap().environments[0];
            assert_eq!(capability.environment_generation, expected_generation);
            assert_eq!(capability.app_server_process_generation, process_generation);
            assert_eq!(fake.lock().unwrap().environments, original_resources);
            assert_eq!(
                fake.lock().unwrap().app_servers[&restarted.environment_id],
                process
            );
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| { matches!(*call, "inspect" | "inspect-app" | "cleanup-observe") })
            );
            assert_eq!(
                service
                    .reconcile_environment(
                        test_plan("current-local-plan"),
                        imported.project_quota,
                        local_generation,
                        current,
                        retained.resources.clone(),
                    )
                    .unwrap(),
                imported
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retired_inventory_cannot_reauthorize_an_old_lifecycle_request() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        fixture
            .service
            .release_environment(
                &import.profile.runtime_id,
                &import.profile.project_id,
                &import.resources.environment_id,
                1,
                &import.resources,
            )
            .unwrap();
        fixture.reopen();
        assert!(
            fixture
                .service
                .import_environment(
                    import.profile.clone(),
                    import.realization.clone(),
                    1,
                    import.readiness.clone(),
                    *import.resources.clone()
                )
                .is_err()
        );
        let current = fixture
            .service
            .reconcile_environment(
                import.realization.plan.clone(),
                import.profile.project_quota,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        assert_eq!(current.generation, 2);
        let mut stale = request(
            RuntimeControllerOperation::StopEnvironment,
            "stale-before-release",
            Some(1),
        );
        stale.environment_id = import.resources.environment_id.clone();
        let receipt = fixture.service.handle(stale).unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| *call != "stop")
        );
        assert!(
            fixture.fake.lock().unwrap().environments[&import.resources.environment_id].running
        );
    }

    #[test]
    fn local_readiness_repair_changes_only_the_controller_inventory_revision() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let original_resources = fixture.fake.lock().unwrap().environments.clone();
        let original_processes = fixture.fake.lock().unwrap().app_servers.clone();
        let mut repaired = import.readiness.clone();
        repaired.desktop_authorized_public_key = Some(public_key(8));
        repaired.radio_authorized_public_key = Some(public_key(9));
        repaired.ssh_host_public_key = public_key(10);
        let result = fixture
            .service
            .reconcile_environment(
                import.realization.plan.clone(),
                import.profile.project_quota,
                1,
                repaired.clone(),
                *import.resources.clone(),
            )
            .unwrap();
        assert_eq!(result.generation, 2);
        assert_eq!(
            fixture.service.backend.state.environments[&import.resources.environment_id].readiness,
            repaired
        );
        assert_eq!(
            fixture.fake.lock().unwrap().environments,
            original_resources
        );
        assert_eq!(fixture.fake.lock().unwrap().app_servers, original_processes);
        assert_eq!(
            fixture
                .service
                .reconcile_environment(
                    import.realization.plan,
                    import.profile.project_quota,
                    1,
                    repaired,
                    *import.resources
                )
                .unwrap(),
            result
        );
    }

    #[test]
    fn reconcile_rejects_pending_mutation_and_foreign_facts_without_writes() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        // An admitted Fresh claim can only finish through its original completion.
        assert!(
            fixture
                .service
                .reconcile_environment(
                    import.realization.plan.clone(),
                    import.profile.project_quota,
                    1,
                    import.readiness.clone(),
                    *import.resources.clone()
                )
                .is_err()
        );
        assert!(fixture.service.backend.state.environments.is_empty());
        fixture.finish(import.clone()).unwrap();
        let paths = [
            fixture.root.join("controller/controller-state.json"),
            fixture.root.join("docker/docker-runtime-state.json"),
        ];
        let before = paths.each_ref().map(|path| fs::read(path).unwrap());
        for crossing in ["owner", "target", "container", "generation", "quota"] {
            let mut resources = *import.resources.clone();
            let mut generation = 1;
            let mut quota = import.profile.project_quota;
            match crossing {
                "owner" => resources.owner_id = Id::new("foreign-project").unwrap(),
                "target" => resources.target_fingerprint = Digest::of_text("foreign-engine"),
                "container" => {
                    resources.container_ownership.resource_id =
                        Id::new("foreign-container").unwrap()
                }
                "generation" => generation = 0,
                "quota" => quota.max_environments = 3,
                _ => unreachable!(),
            }
            assert!(
                fixture
                    .service
                    .reconcile_environment(
                        test_plan("new-plan"),
                        quota,
                        generation,
                        import.readiness.clone(),
                        resources
                    )
                    .is_err(),
                "{crossing}"
            );
            assert_eq!(
                paths.each_ref().map(|path| fs::read(path).unwrap()),
                before,
                "{crossing}"
            );
        }
    }

    #[test]
    fn release_selects_controller_revisions_and_preserves_exact_ownership_after_interruption() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let mut realization = import.realization.clone();
        realization.profile_generation = 2;
        realization.plan = test_plan("interrupted");
        realization.plan_fingerprint = realization.plan.fingerprint().clone();
        let profile = RegisteredEnvironmentProfile {
            generation: 2,
            realization_digest: realization.digest().unwrap(),
            ..import.profile.clone()
        };
        fixture
            .service
            .backend
            .import_environment(
                &profile,
                realization,
                1,
                import.readiness.clone(),
                *import.resources.clone(),
                None,
            )
            .unwrap();
        let release = |service: &mut RuntimeControllerService, resources: &DockerResourceSet| {
            service.release_environment(
                &import.profile.runtime_id,
                &resources.owner_id,
                &resources.environment_id,
                1,
                resources,
            )
        };
        let mut crossed = *import.resources.clone();
        crossed.container_ownership.resource_id = Id::new("foreign-container").unwrap();
        assert!(release(&mut fixture.service, &crossed).is_err());
        // Crash in release after removing backend data. The remaining core proof
        // still excludes a crossed instance; no cached profile counter is needed.
        fixture
            .service
            .backend
            .unregister_environment(
                &profile.runtime_id,
                &profile.project_id,
                &import.resources.environment_id,
                &profile.profile_id,
                2,
                1,
            )
            .unwrap();
        fixture.reopen();
        assert!(release(&mut fixture.service, &crossed).is_err());
        assert!(release(&mut fixture.service, &import.resources).unwrap());
        fixture.reopen();
        assert!(!release(&mut fixture.service, &import.resources).unwrap());
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .environments
                .contains_key(&import.resources.environment_id)
        );
    }

    #[test]
    fn release_retired_compute_requires_the_retained_data_lineage() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        fixture.finish(import.clone()).unwrap();
        let mut replacement = *import.resources.clone();
        replacement.container_ownership.resource_id = Id::new("replacement-compute").unwrap();
        let release =
            |service: &mut RuntimeControllerService, resources: &DockerResourceSet, generation| {
                service.release_environment(
                    &import.profile.runtime_id,
                    &resources.owner_id,
                    &resources.environment_id,
                    generation,
                    resources,
                )
            };
        assert!(release(&mut fixture.service, &replacement, 1).is_err());
        assert!(release(&mut fixture.service, &replacement, 3).is_err());
        let mut foreign = replacement.clone();
        foreign.volume_ownership.as_mut().unwrap().resource_id = Id::new("foreign-data").unwrap();
        assert!(release(&mut fixture.service, &foreign, 2).is_err());
        assert!(release(&mut fixture.service, &replacement, 2).unwrap());
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            fixture
                .fake
                .lock()
                .unwrap()
                .environments
                .contains_key(&import.resources.environment_id)
        );
    }

    #[test]
    fn compute_recreation_accepts_only_its_selected_network_replacement() {
        use spacesuit_core::operations::{DestructiveOperation, DurabilityScope};
        let current = fake_resources(&target(), false);
        let preview = spacesuit_core::backend::removal_preview(
            DestructiveOperation::Recreate,
            &current,
            &Digest::of_text("plan"),
            vec![DurabilityScope::Compute],
        )
        .unwrap();
        let mut replacement = current.clone();
        replacement
            .network_ownership
            .as_mut()
            .unwrap()
            .receipt_digest = Digest::of_text("new-network");
        assert!(!current.lineage_matches(&replacement, None));
        assert!(current.lineage_matches(&replacement, Some(&preview)));
        for field in ["owner", "resource", "provider", "nonce"] {
            let mut foreign = replacement.clone();
            let proof = foreign.network_ownership.as_mut().unwrap();
            match field {
                "owner" => proof.owner_id = Id::new("foreign").unwrap(),
                "resource" => proof.resource_id = Id::new("foreign").unwrap(),
                "provider" => proof.provider_id = Id::new("foreign").unwrap(),
                "nonce" => proof.creation_nonce = Id::new("foreign").unwrap(),
                _ => unreachable!(),
            }
            assert!(
                !current.lineage_matches(&foreign, Some(&preview)),
                "{field}"
            );
        }
    }

    #[test]
    fn release_replaced_primary_storage_preserves_lineage_and_exact_volume_fences() {
        for (workspace_volume, codex_volume) in [(false, false), (false, true), (true, false)] {
            let mut fixture = FreshFixture::new();
            let mut import = fixture.imported_resources();
            if !workspace_volume {
                import.resources.volume_name = None;
                import.resources.volume_ownership = None;
            }
            if !codex_volume {
                import.resources.codex_session_volume_name = None;
                import.resources.codex_session_volume_ownership = None;
            }
            import.profile = profile(&target(), &import.resources);
            import.realization = realization(&target(), &import.resources);
            fixture.fake.lock().unwrap().environments.insert(
                import.resources.environment_id.clone(),
                *import.resources.clone(),
            );
            fixture.finish(import.clone()).unwrap();
            fixture.reopen();

            let mut replacement = *import.resources.clone();
            replacement.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
            replacement.container_ownership.receipt_digest = Digest::of_text("replacement-receipt");
            let release = |service: &mut RuntimeControllerService,
                           resources: &DockerResourceSet,
                           generation| {
                service.release_environment(
                    &import.profile.runtime_id,
                    &resources.owner_id,
                    &resources.environment_id,
                    generation,
                    resources,
                )
            };
            assert!(release(&mut fixture.service, &replacement, 1).is_err());
            assert!(release(&mut fixture.service, &replacement, 3).is_err());
            for crossing in ["owner", "nonce", "provider", "workspace", "volume"] {
                let mut foreign = replacement.clone();
                match crossing {
                    "owner" => foreign.container_ownership.owner_id = Id::new("foreign").unwrap(),
                    "nonce" => {
                        foreign.container_ownership.creation_nonce = Id::new("foreign").unwrap();
                    }
                    "provider" => {
                        foreign.container_ownership.provider_id = Id::new("foreign").unwrap();
                    }
                    "workspace" => foreign.workspace_id = Id::new("foreign").unwrap(),
                    "volume" => {
                        if let Some(proof) = foreign.volume_ownership.as_mut() {
                            proof.receipt_digest = Digest::of_text("foreign-volume");
                        } else if let Some(proof) = foreign.codex_session_volume_ownership.as_mut()
                        {
                            proof.receipt_digest = Digest::of_text("foreign-volume");
                        } else {
                            foreign.volume_ownership = Some(foreign.container_ownership.clone());
                        }
                    }
                    _ => unreachable!(),
                }
                assert!(
                    release(&mut fixture.service, &foreign, 2).is_err(),
                    "{crossing}"
                );
            }
            assert!(release(&mut fixture.service, &replacement, 2).unwrap());
            fixture.reopen();
            assert!(!release(&mut fixture.service, &replacement, 2).unwrap());
            assert!(
                fixture
                    .service
                    .capability_snapshot()
                    .unwrap()
                    .environments
                    .is_empty()
            );
            assert!(
                fixture
                    .fake
                    .lock()
                    .unwrap()
                    .environments
                    .contains_key(&replacement.environment_id)
            );
        }
    }

    #[test]
    fn fresh_crossed_imports_fail_before_backend_writes() {
        let mut fixture = FreshFixture::new();
        let original = fixture.imported_resources();
        let before = fs::read(fixture.root.join("docker/docker-runtime-state.json")).ok();
        for crossing in [
            "instance",
            "target",
            "ownership",
            "realization",
            "readiness",
        ] {
            let mut import = original.clone();
            match crossing {
                "instance" => {
                    import.resources.environment_instance_id =
                        spacesuit_core::environment::EnvironmentInstanceId::new("other-instance")
                            .unwrap()
                }
                "target" => import.resources.target_fingerprint = Digest::of_text("other-target"),
                "ownership" => {
                    import.resources.container_ownership.owner_id =
                        Id::new("foreign-project").unwrap()
                }
                "realization" => {
                    import.realization.plan_fingerprint = Digest::of_text("other-plan")
                }
                "readiness" => import.readiness.ssh_host_public_key = "invalid".to_owned(),
                _ => unreachable!(),
            }
            assert!(fixture.finish(import).is_err(), "{crossing}");
            assert!(fixture.service.backend.state.environments.is_empty());
            assert_eq!(
                fs::read(fixture.root.join("docker/docker-runtime-state.json")).ok(),
                before
            );
            assert!(fixture.fake.lock().unwrap().calls.is_empty());
        }
        let receipt = fixture.finish(original).unwrap();
        assert_eq!(
            receipt.outcome,
            spacesuit_core::runtime_control::FreshOutcome::Created
        );
    }

    #[test]
    fn fresh_no_effect_wire_excludes_uncertainty() {
        for code in [
            "RTC_AUTH",
            "RTC_REGISTRATION",
            "RTC_FORBIDDEN",
            "RTC_QUOTA",
            "RTC_OWNERSHIP",
            "RTC_CONFLICT",
            "RTC_RUNTIME",
        ] {
            assert!(
                serde_json::from_value::<FreshHostResult>(
                    serde_json::json!({"kind":"no-effect", "errorCode":code})
                )
                .is_ok()
            );
        }
        assert!(
            serde_json::from_value::<FreshHostResult>(
                serde_json::json!({"kind":"no-effect", "errorCode":"RTC_UNCERTAIN"})
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<FreshHostResult>(serde_json::json!({"kind":"uncertain"}))
                .is_ok()
        );
    }

    #[test]
    fn fresh_host_acknowledgements_require_exact_camel_case_identity_fields() {
        for kind in ["fresh-host-registered", "fresh-host-revoked"] {
            let value = serde_json::json!({"kind":kind, "runtimeId":"runtime-1", "hostId":"host-1", "hostGeneration":2});
            let response: ControllerAdminResponse = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(response).unwrap(), value);
            for field in ["runtimeId", "hostId", "hostGeneration"] {
                let mut incomplete = value.clone();
                incomplete.as_object_mut().unwrap().remove(field);
                assert!(serde_json::from_value::<ControllerAdminResponse>(incomplete).is_err());
            }
        }
    }

    #[test]
    fn fresh_created_repetition_still_validates_provider_import_identity() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let created = fixture.finish(import.clone()).unwrap();
        let calls = fixture.fake.lock().unwrap().calls.clone();
        let before = fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap();
        let mut crossed = import.clone();
        crossed.resources.target_fingerprint = Digest::of_text("other-target");
        assert!(fixture.finish(crossed).is_err());
        let mut crossed = import.clone();
        crossed.realization.plan_fingerprint = Digest::of_text("other-realization");
        assert!(fixture.finish(crossed).is_err());
        let mut crossed = import.clone();
        crossed.readiness.ssh_host_public_key = "invalid".to_owned();
        assert!(fixture.finish(crossed).is_err());
        assert_eq!(fixture.finish(import).unwrap(), created);
        assert_eq!(fixture.fake.lock().unwrap().calls, calls);
        assert_eq!(
            fs::read(fixture.root.join("docker/docker-runtime-state.json")).unwrap(),
            before
        );
    }

    #[test]
    fn fresh_no_effect_needs_independent_absence_and_keeps_partial_or_error_reserved() {
        use spacesuit_core::runtime_control::FreshOutcome;
        for resource in ["container", "volume", "network", "provider-error", "absent"] {
            let mut fixture = FreshFixture::new();
            {
                let mut fake = fixture.fake.lock().unwrap();
                if resource == "provider-error" {
                    fake.fresh_absence_error = true;
                } else if resource != "absent" {
                    fake.fresh_partial_resources.insert(resource);
                }
            }
            let receipt = fixture
                .service
                .complete_fresh_launch(
                    fixture.claim.fence(),
                    FreshHostResult::NoEffect {
                        error_code: RuntimeControllerErrorCode::Runtime,
                    },
                )
                .unwrap();
            assert_eq!(
                receipt.outcome,
                if resource == "absent" {
                    FreshOutcome::Failed
                } else {
                    FreshOutcome::Uncertain
                },
                "{resource}"
            );
            let fake = fixture.fake.lock().unwrap();
            assert_eq!(fake.calls, vec!["fresh-absence"]);
            assert_eq!(
                fake.fresh_absence_requests,
                vec![(
                    fixture.claim.project_id.clone(),
                    fixture.claim.environment_id.clone()
                )]
            );
            let state: serde_json::Value = serde_json::from_slice(
                &fs::read(fixture.root.join("controller/controller-state.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(state.get("freshPending").is_some(), resource != "absent");
        }
    }

    #[test]
    fn delete_compute_observation_requires_fresh_owned_absence() {
        use spacesuit_core::runtime_control::RuntimeControllerOutcome;
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let profile = import.profile.clone();
        fixture.finish(import).unwrap();
        let request = observation_request(&profile, &fixture.claim.environment_id).unwrap();
        {
            let mut fake = fixture.fake.lock().unwrap();
            fake.calls.clear();
            fake.fail_next_inspect = true;
        }
        // Failed inspection cannot turn a still-running owned realization into
        // an inactive proof, even when the cached Controller state is intact.
        assert_eq!(
            fixture.service.handle(request.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        fixture
            .fake
            .lock()
            .unwrap()
            .environments
            .remove(&request.environment_id);
        let observed = fixture.service.handle(request.clone()).unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.running, Some(false));
        assert_eq!(observed.project_id, None);
        assert_eq!(observed.retained_workspace, None);
        assert_eq!(observed.retained_codex_home, None);
        assert!(observed.validate_for_request(&request).is_ok());
        fixture.fake.lock().unwrap().fresh_absence_error = true;
        assert_eq!(
            fixture.service.handle(request).unwrap().outcome,
            RuntimeControllerOutcome::Failed
        );
        let fake = fixture.fake.lock().unwrap();
        assert!(
            fake.calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "cleanup-observe"))
        );
    }

    #[test]
    fn delete_requires_independent_resource_absence_before_deregistration_and_completion() {
        use spacesuit_core::runtime_control::RuntimeControllerOutcome;
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        let profile = import.profile.clone();
        fixture.finish(import).unwrap();
        fixture.service.end_fresh_wait();
        let _wait = fixture
            .service
            .begin_host_wait(&fixture.claim.runtime_id, &fixture.claim.host_id, 1)
            .unwrap();
        let request = RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::DeleteEnvironment,
            runtime_id: profile.runtime_id.clone(),
            project_id: Some(profile.project_id.clone()),
            environment_id: fixture.claim.environment_id.clone(),
            profile_generation: Some(profile.generation),
            expected_environment_generation: Some(1),
            creation_idempotency_key: None,
            idempotency_key: Id::new("delete-fresh").unwrap(),
            retain_state: Some(false),
        };
        assert_eq!(
            fixture.service.handle(request.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Pending
        );
        let claim = fixture
            .service
            .claim_delete(&fixture.claim.runtime_id, &fixture.claim.host_id, 1)
            .unwrap()
            .unwrap();
        let fences = unregistration_fences(profile.profile_id.as_str(), profile.generation, 1);
        assert!(
            fixture
                .service
                .unregister_environment(
                    &profile.runtime_id,
                    &profile.project_id,
                    &request.environment_id,
                    &fences
                )
                .is_err()
        );
        assert!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .is_err()
        );
        {
            let mut fake = fixture.fake.lock().unwrap();
            fake.environments.remove(&request.environment_id);
            fake.fresh_partial_resources.insert("volume");
        }
        assert!(
            fixture
                .service
                .unregister_environment(
                    &profile.runtime_id,
                    &profile.project_id,
                    &request.environment_id,
                    &fences
                )
                .is_err()
        );
        fixture.fake.lock().unwrap().fresh_partial_resources.clear();
        assert!(
            fixture
                .service
                .unregister_environment(
                    &profile.runtime_id,
                    &profile.project_id,
                    &request.environment_id,
                    &fences
                )
                .unwrap()
        );
        fixture.fake.lock().unwrap().fresh_absence_error = true;
        assert!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .is_err()
        );
        fixture.fake.lock().unwrap().fresh_absence_error = false;
        let deleted = fixture
            .service
            .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
            .unwrap();
        assert_eq!(deleted.outcome, RuntimeControllerOutcome::Deleted);
        assert_eq!(
            fixture
                .service
                .complete_delete(&claim.fence(), DeleteHostResult::Deleted)
                .unwrap(),
            deleted
        );
        assert_eq!(fixture.service.handle(request).unwrap(), deleted);
        assert!(
            fixture
                .service
                .capability_snapshot()
                .unwrap()
                .environments
                .is_empty()
        );
        assert!(
            !fixture
                .fake
                .lock()
                .unwrap()
                .calls
                .iter()
                .any(|call| ["stop", "start"].contains(call))
        );
    }

    fn fake_app_server(request: &AppServerRequest, running: bool) -> AppServerProcess {
        AppServerProcess {
            app_server_instance_id: request.instance_id.clone(),
            process_generation: request.process_generation,
            primary_container_id: request.resources.container_ownership.resource_id.clone(),
            socket_path: format!(
                "/run/spacesuit/app-server/fake-{}.sock",
                request.process_generation
            ),
            pid: running.then_some(42),
            running,
            runtime_digest: request.runtime_digest.clone(),
        }
    }

    fn fake_resources(target: &DockerTarget, running: bool) -> DockerResourceSet {
        fake_resources_for(target, "env-project-1", "imported-environment-1", running)
    }

    fn fake_resources_for(
        target: &DockerTarget,
        environment: &str,
        nonce: &str,
        running: bool,
    ) -> DockerResourceSet {
        let environment_id = Id::new(environment).unwrap();
        let creation_nonce = Id::new(nonce).unwrap();
        let provider_id = Id::new("docker-provider-1").unwrap();
        let project_id = Id::new("project-1").unwrap();
        let proof = |kind: &str| OwnershipProof {
            owner_id: project_id.clone(),
            resource_id: Id::new(format!("{kind}-{environment_id}")).unwrap(),
            provider_id: provider_id.clone(),
            creation_nonce: creation_nonce.clone(),
            receipt_digest: Digest::of_text(&format!("{kind}-{environment_id}-{creation_nonce}")),
        };
        DockerResourceSet {
            target_fingerprint: target.fingerprint().clone(),
            owner_id: project_id.clone(),
            environment_id: environment_id.clone(),
            environment_instance_id: spacesuit_core::environment::EnvironmentInstanceId::default(),
            workspace_id: environment_id.clone(),
            creation_nonce: creation_nonce.clone(),
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            runtime_user: Id::new("spacesuit").unwrap(),
            engine_authority: DockerEngineAuthorityRequest::strict(),
            network_access: DockerNetworkAccess::Unrestricted,
            private_control_ingress: Some(
                spacesuit_core::network_control::PrivateControlIngress::radio_hub_ssh().unwrap(),
            ),
            runtime_security: DockerRuntimeSecurityIntent::restrictive(),
            runtime_resources: Some(ResourceLimits {
                cpu_milli: 1_000,
                memory_bytes: 1_073_741_824,
                process_limit: 512,
                storage_bytes: 10_737_418_240,
            }),
            gpus: Vec::new(),
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            pending_storage_predecessor: None,
            volume_name: Some(format!("workspace-{environment_id}")),
            codex_session_volume_name: Some(format!("codex-{environment_id}")),
            container_name: format!("environment-{environment_id}"),
            compute_instance_id: Some(
                Id::new(format!("compute-instance-{creation_nonce}")).unwrap(),
            ),
            volume_ownership: Some(proof("workspace")),
            codex_session_volume_ownership: Some(proof("codex")),
            container_ownership: proof("environment"),
            network_name: Some(format!("network-{environment_id}")),
            network_ownership: Some(proof("network")),
            private_engine: None,
            running,
        }
    }

    fn request(
        operation: RuntimeControllerOperation,
        idempotency_key: &str,
        expected_generation: Option<u64>,
    ) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation,
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Some(Id::new("project-1").unwrap()),
            environment_id: Id::new("env-project-1").unwrap(),
            profile_generation: Some(1),
            expected_environment_generation: expected_generation,
            creation_idempotency_key: None,
            idempotency_key: Id::new(idempotency_key).unwrap(),
            retain_state: matches!(operation, RuntimeControllerOperation::StopEnvironment)
                .then_some(true),
        }
    }

    fn public_key(seed: u8) -> String {
        let mut blob = Vec::with_capacity(51);
        blob.extend_from_slice(&11_u32.to_be_bytes());
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&32_u32.to_be_bytes());
        blob.extend_from_slice(&[seed; 32]);
        format!("ssh-ed25519 {}", general_purpose::STANDARD.encode(blob))
    }

    fn readiness(
        resources: &DockerResourceSet,
        process_generation: u64,
    ) -> EnvironmentReadinessRegistration {
        readiness_for(resources, process_generation, 1, 22022)
    }

    fn readiness_for(
        resources: &DockerResourceSet,
        process_generation: u64,
        key_seed: u8,
        port: u16,
    ) -> EnvironmentReadinessRegistration {
        EnvironmentReadinessRegistration {
            app_server_instance_id: Id::new(format!("app-server-{}", resources.environment_id))
                .unwrap(),
            app_server_process_generation: process_generation,
            app_server_runtime_digest: Digest::of_text("codex-runtime-1"),
            ssh_endpoint: RuntimeSshEndpoint {
                host_address: "127.0.0.1".to_owned(),
                host_port: port,
                runtime_user: resources.runtime_user.clone(),
            },
            ssh_host_public_key: public_key(key_seed),
            desktop_authorized_public_key: Some(public_key(key_seed.saturating_add(1))),
            radio_authorized_public_key: Some(public_key(key_seed.saturating_add(2))),
        }
    }

    fn open_recovery_service(
        root: &Path,
        fake: &Arc<Mutex<FakeDockerState>>,
    ) -> RuntimeControllerService {
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend: SharedRuntimeBackend::open_with_provider(
                root.join("docker"),
                target(),
                Box::new(FakeDockerLifecycle {
                    state: Arc::clone(fake),
                }),
            )
            .unwrap(),
        };
        service.load_project_capabilities().unwrap();
        service
    }

    fn recovery_fixture(
        radio: bool,
    ) -> (
        PathBuf,
        RuntimeControllerService,
        Arc<Mutex<FakeDockerState>>,
    ) {
        static FIXTURE_SEQUENCE: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "spacesuit-service-recovery-{}-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond(),
            FIXTURE_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        let mut resources = fake_resources(&target(), false);
        let mut readiness = readiness(&resources, 3);
        if !radio {
            resources.private_control_ingress = None;
            readiness.radio_authorized_public_key = None;
        }
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            hub_route: radio.then(|| {
                let endpoint = resources.radio_ssh_endpoint().unwrap();
                serde_json::json!({
                    "projectId": resources.project_id(), "environmentId": resources.environment_id,
                    "environmentGeneration": 1, "routeGeneration": 1,
                    "sessionName":resources.environment_instance_id(),
                    "appServerInstanceId":readiness.app_server_instance_id,
                    "appServerProcessGeneration":3,
                    "planFingerprint":realization(&target(), &resources).plan_fingerprint,
                    "session":{"host":endpoint.host,"port":endpoint.port,"user":endpoint.runtime_user,"credentialRef":"ssh-recovery"}
                })
            }),
            ..FakeDockerState::default()
        }));
        let mut service = open_recovery_service(&root, &fake);
        register_native_project(&mut service, &root);
        service
            .import_environment(
                profile(&target(), &resources),
                realization(&target(), &resources),
                1,
                readiness,
                resources,
            )
            .unwrap();
        fake.lock().unwrap().calls.clear();
        (root, service, fake)
    }

    fn codex_policy(service: &mut RuntimeControllerService, enabled: bool, activation: &str) {
        let mut project = service
            .prepared_project(&Id::new("project-1").unwrap())
            .unwrap();
        let value = serde_json::json!({
            "schema_version":"1", "project":{"name":"project-1"},
            "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
            "network":{"mode":"default-allow"},
            "agents":{"codex":{"auto_update":enabled,"update_activation":activation}}
        });
        project.configuration =
            spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&value).unwrap(),
            )
            .unwrap();
        project.plan = plan_fixture::compile(&project.configuration);
        project.plan_fingerprint = project.plan.fingerprint().clone();
        service.register_project(project).unwrap();
    }

    fn stage_codex_test_package(
        service: &mut RuntimeControllerService,
        fake: &Arc<Mutex<FakeDockerState>>,
    ) -> crate::codex_update::OfficialCodexRelease {
        let release = crate::codex_preparation::test_release("1.2.3", b"package");
        let root = crate::codex_preparation::cache_root(&service.backend.store.root);
        ensure_private_directory(&root).unwrap();
        write_new_file(&root.join("package.part"), b"package").unwrap();
        service
            .backend
            .state
            .codex_preparation
            .reserve(&release)
            .unwrap();
        service.backend.store.save(&service.backend.state).unwrap();
        crate::codex_preparation::publish_archive(&root, &release).unwrap();
        service
            .backend
            .state
            .codex_preparation
            .staged(release.clone());
        service.backend.store.save(&service.backend.state).unwrap();
        let environment = service.backend.state.environments.values().next().unwrap();
        fake.lock().unwrap().codex_runtime = Some(crate::CodexRuntimeIdentity {
            primary_container_id: environment
                .resources
                .container_ownership
                .resource_id
                .clone(),
            installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
            release: "1.0.0".to_owned(),
            architecture: crate::TargetArchitecture::Amd64,
            runtime_digest: environment.readiness.app_server_runtime_digest.clone(),
        });
        release
    }

    fn cached_native_launch(
        service: &mut RuntimeControllerService,
        fake: &Arc<Mutex<FakeDockerState>>,
    ) -> (
        crate::PreparedLaunch,
        crate::codex_update::OfficialCodexRelease,
    ) {
        codex_policy(service, true, "on-start");
        let release = stage_codex_test_package(service, fake);
        let launch = crate::PreparedLaunch {
            project: service
                .prepared_project(&Id::new("project-1").unwrap())
                .unwrap(),
            environment_instance: EnvironmentInstanceId::default(),
            idempotency_key: Id::new("cached-native-launch").unwrap(),
            rebuild: false,
            cleanup: None,
            desktop_public_key: Some(public_key(20)),
            source_ref: None,
        };
        let environment = spacesuit_core::environment::derive_environment_id(
            "project-1",
            &launch.environment_instance,
        )
        .unwrap();
        let mut resources = fake_resources_for(&target(), &environment, "native-launch", true);
        resources.private_control_ingress = None;
        let mut state = fake.lock().unwrap();
        state.codex_runtime.as_mut().unwrap().primary_container_id =
            resources.container_ownership.resource_id.clone();
        state
            .environments
            .insert(resources.environment_id.clone(), resources);
        (launch, release)
    }

    #[test]
    fn native_launch_retry_preserves_recorded_workspace_operation_after_reopen() {
        for changed_inputs in [false, true] {
            let (root, mut service, fake) = recovery_fixture(false);
            let (launch, _) = cached_native_launch(&mut service, &fake);
            let original = launch.request().unwrap();
            let effect = spacesuit_core::backend::effect_identity(
                &spacesuit_core::backend::launch_operation_id(&original).unwrap(),
                "ensure-workspace",
            )
            .unwrap();
            service.launch_prepared(launch.clone()).unwrap();
            let (failed, _) = service.execute_pending_runtime_launch().unwrap().unwrap();
            assert_eq!(
                failed.outcome,
                spacesuit_core::runtime_control::FreshOutcome::Uncertain
            );
            let environment = failed.environment_id.as_ref().unwrap();
            service.backend.state.physical_effect = Some(PhysicalEffectProgress {
                operation_id: effect.0.clone(),
                idempotency_key: effect.1.clone(),
                resources: fake.lock().unwrap().environments[environment].clone(),
            });
            service.backend.store.save(&service.backend.state).unwrap();
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            let mut retry = launch;
            retry.idempotency_key = Id::new("ordinary-launch-retry").unwrap();
            if changed_inputs {
                retry.project.image =
                    ContainerImage::new(format!("fixture@sha256:{}", "b".repeat(64))).unwrap();
            }
            service.launch_prepared(retry.clone()).unwrap();
            fake.lock().unwrap().workspace_effects.clear();
            let (retried, _) = service.execute_pending_runtime_launch().unwrap().unwrap();
            assert_eq!(retried.idempotency_key, retry.idempotency_key);
            assert_eq!(
                service
                    .controller
                    .fresh_receipt(&original.idempotency_key)
                    .unwrap(),
                &failed
            );
            let effects = fake.lock().unwrap().workspace_effects.clone();
            if changed_inputs {
                assert!(effects.is_empty());
                assert!(
                    retried
                        .diagnostic
                        .as_deref()
                        .unwrap()
                        .contains("unfinished workspace operation")
                );
            } else {
                assert_eq!(effects, vec![effect]);
                // The existing protocol fixture stops after workspace realization.
                assert!(
                    retried
                        .diagnostic
                        .as_deref()
                        .unwrap()
                        .contains("register-remote-project")
                );
            }
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn native_launch_publishes_initial_authentication_before_one_start_and_refreshes_later() {
        check_native_launch_authentication(false);
    }

    #[test]
    fn native_launch_batches_initial_inputs_before_one_start_and_refuses_partial_publication() {
        check_native_launch_authentication(true);
    }

    fn check_native_launch_authentication(batch_inputs: bool) {
        let (root, mut service, fake) = recovery_fixture(false);
        let (mut launch, release) = cached_native_launch(&mut service, &fake);
        fake.lock().unwrap().batch_launch_inputs = batch_inputs;
        launch.project.configuration =
            spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
                &serde_json::to_vec(&serde_json::json!({
                    "schema_version":"1", "project":{"name":"project-1"},
                    "workspace":{"mode":"local-only"}, "container":{"engine":{"host":"deny"}},
                    "network":{"mode":"default-allow"},
                    "agents":{"codex":{"auto_update":true,"update_activation":"on-start"}},
                    "authentication":{"codex":{"file":"/fixture/auth.json","mode":"copy"}}
                }))
                .unwrap(),
            )
            .unwrap();
        let claims =
            spacesuit_core::projections::projection_target_claims(&launch.project.configuration)
                .unwrap();
        launch.project.plan = plan_fixture::compile_with_binding_and_claims(
            &launch.project.configuration,
            "native-launch-authentication",
            None,
            &claims,
        );
        launch.project.plan_fingerprint = launch.project.plan.fingerprint().clone();
        let environment = Id::new(
            spacesuit_core::environment::derive_environment_id(
                "project-1",
                &launch.environment_instance,
            )
            .unwrap(),
        )
        .unwrap();
        let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
        for (attempt, generation, fail_publication) in [
            ("failed-initial", 1, true),
            ("initial", 1, false),
            ("changed", 2, false),
            ("unchanged", 2, false),
        ] {
            if attempt != "unchanged" {
                launch.project.authentication = Some(
                    AuthenticationSnapshot::new(
                        "codex-owner",
                        launch.project.plan_fingerprint.clone(),
                        Digest::of_text(&claims[0].claim_id),
                        claims[0].normalized_target.clone(),
                        fake.lock().unwrap().authentication_source_version.clone(),
                        spacesuit_core::projections::SecretBytes::new(
                            format!("fixture-authentication-{generation}").into_bytes(),
                        )
                        .unwrap(),
                    )
                    .unwrap(),
                );
            }
            let source_version = launch
                .project
                .authentication
                .as_ref()
                .unwrap()
                .source_version()
                .clone();
            launch.idempotency_key = Id::new(format!("authentication-launch-{attempt}")).unwrap();
            let input = launch
                .project
                .workspace_request(&target(), &launch.environment_instance, None, None, false)
                .unwrap();
            {
                let mut state = fake.lock().unwrap();
                state.calls.clear();
                state.fail_authentication_publication = fail_publication;
            }
            let operation =
                RuntimeEffect::new(&launch.idempotency_key, "launch", &launch.project.plan)
                    .unwrap();
            let mut loads = 0;
            let error = launch_environment(
                service.backend.provider.as_ref(),
                &launch.project,
                &operation,
                input,
                None,
                None,
                None,
                None,
                Some((
                    release.clone(),
                    |release: &crate::codex_update::OfficialCodexRelease| {
                        loads += 1;
                        crate::codex_preparation::read_archive(&cache, release).ok()
                    },
                )),
                None,
                &mut |generation, resources| {
                    assert_eq!(generation, 1);
                    assert_eq!(resources.environment_id(), &environment);
                    let mut state = fake.lock().unwrap();
                    assert_eq!(
                        state.authentication_source_version.as_ref(),
                        Some(&source_version)
                    );
                    let process = state.app_servers.get(&environment).unwrap();
                    assert!(process.running);
                    assert!(process.process_generation > 0);
                    state.calls.push("workspace-ready");
                },
            )
            .err()
            .unwrap();
            assert_eq!(loads, usize::from(attempt == "failed-initial"));
            let state = fake.lock().unwrap();
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "workspace-ready")
                    .count(),
                usize::from(!fail_publication)
            );
            let publications_and_starts = state
                .calls
                .iter()
                .copied()
                .filter(|call| {
                    matches!(
                        *call,
                        "publish-codex"
                            | "stop-app"
                            | "publish-authentication"
                            | "publish-input-batch"
                            | "start-app"
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                publications_and_starts,
                match attempt {
                    "failed-initial" if batch_inputs =>
                        vec!["publish-codex", "publish-input-batch"],
                    "initial" if batch_inputs => vec!["publish-input-batch", "start-app"],
                    "failed-initial" => vec!["publish-codex", "publish-authentication"],
                    "initial" => vec!["publish-authentication", "start-app"],
                    "changed" => vec!["stop-app", "publish-authentication", "start-app"],
                    "unchanged" => Vec::new(),
                    _ => unreachable!(),
                }
            );
            if fail_publication {
                assert!(error.message.starts_with(if batch_inputs {
                    "materialize-project-inputs:"
                } else {
                    "publish-authentication:"
                }));
                assert!(!state.app_servers.contains_key(&environment));
                assert!(state.authentication_source_version.is_none());
                continue;
            }
            // This fixture stops at the real protocol boundary after process start.
            assert!(error.message.starts_with("register-remote-project:"));
            let process = state.app_servers.get(&environment).unwrap();
            assert!(process.running);
            assert_eq!(process.process_generation, generation);
            assert_eq!(process.runtime_digest, release.package_digest);
            assert_eq!(
                state.authentication_source_version.as_ref(),
                Some(&source_version)
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-003: unused candidates do not load; eligible packages
    // still pass full cache validation before publication.
    #[test]
    fn native_launch_loads_cached_package_only_when_eligible() {
        for (case, current, strong, busy, loads) in [
            ("current", "1.2.3", false, false, 0),
            ("strong", "1.0.0", true, false, 0),
            ("busy", "1.0.0", false, true, 0),
            ("eligible", "1.0.0", false, false, 1),
        ] {
            let (root, mut service, fake) = recovery_fixture(false);
            let (mut launch, release) = cached_native_launch(&mut service, &fake);
            if strong {
                // Docker strong networking enters through its native owner;
                // this exercises only the shared launch helper's deferral gate.
                launch.project.configuration =
                    native_project(&root, service.installation_quota()).configuration;
                launch.project.plan = plan_fixture::compile(&launch.project.configuration);
                launch.project.plan_fingerprint = launch.project.plan.fingerprint().clone();
            }
            let input = launch
                .project
                .workspace_request(&target(), &launch.environment_instance, None, None, false)
                .unwrap();
            let environment = Id::new(
                spacesuit_core::environment::derive_environment_id(
                    "project-1",
                    &launch.environment_instance,
                )
                .unwrap(),
            )
            .unwrap();
            {
                let mut state = fake.lock().unwrap();
                state.codex_runtime.as_mut().unwrap().release = current.to_owned();
                let digest = state.codex_runtime.as_ref().unwrap().runtime_digest.clone();
                let resources = state.environments.get_mut(&environment).unwrap();
                if strong {
                    resources.network_access = DockerNetworkAccess::Isolated;
                }
                if busy {
                    let request = AppServerRequest::new(
                        resources.clone(),
                        Id::new(format!("app-server-{environment}")).unwrap(),
                        1,
                        digest,
                    )
                    .unwrap();
                    state
                        .app_servers
                        .insert(environment.clone(), fake_app_server(&request, true));
                }
            }
            let operation =
                RuntimeEffect::new(&launch.idempotency_key, "launch", &launch.project.plan)
                    .unwrap();
            let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
            let mut loaded = 0;
            let mut workspace_notifications = 0;
            let result = launch_environment(
                service.backend.provider.as_ref(),
                &launch.project,
                &operation,
                input,
                None,
                None,
                None,
                None,
                Some((
                    release,
                    |release: &crate::codex_update::OfficialCodexRelease| {
                        loaded += 1;
                        crate::codex_preparation::read_archive(&cache, release).ok()
                    },
                )),
                None,
                &mut |_, _| workspace_notifications += 1,
            );
            let error = result.err().unwrap();
            assert!(
                error.message.starts_with("register-remote-project:"),
                "{case}"
            );
            assert_eq!(loaded, loads, "{case}");
            assert_eq!(
                workspace_notifications,
                usize::from(!strong),
                "{case}: Strong must never publish early workspace completion"
            );
            let state = fake.lock().unwrap();
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "publish-codex")
                    .count(),
                loads,
                "{case}"
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    // TC-ACC-HOST-CONTROL-003: cache loss retains the installed runtime and its
    // persisted preparation diagnosis even when later launch work fails.
    #[test]
    fn native_launch_persists_cache_deferral_after_later_failure() {
        let (root, mut service, fake) = recovery_fixture(false);
        let (launch, release) = cached_native_launch(&mut service, &fake);
        crate::codex_preparation::remove_archive(
            &crate::codex_preparation::cache_root(&service.backend.store.root),
            &release,
        )
        .unwrap();
        assert_eq!(
            service.launch_prepared(launch).unwrap().outcome,
            spacesuit_core::runtime_control::FreshOutcome::Pending
        );
        let pending = service.pending_launch_receipt().unwrap();
        let mut published = Vec::new();
        let stages = Arc::new(Mutex::new(Vec::new()));
        let observed_stages = stages.clone();
        let observed_calls = fake.clone();
        observed_calls.lock().unwrap().calls.clear();
        let observer: spacesuit_core::backend::LaunchProgressObserver = Arc::new(move |event| {
            if let Some(spacesuit_core::backend::LaunchProgressEvent::Stage(stage)) = event {
                let calls = observed_calls.lock().unwrap();
                use spacesuit_core::backend::LaunchStage;
                match stage {
                    LaunchStage::PreparingWorkspace => assert!(!calls.calls.contains(&"realize")),
                    LaunchStage::CheckingCodex => assert!(!calls.calls.contains(&"inspect-app")),
                    _ => {}
                }
                observed_stages.lock().unwrap().push(stage);
            }
        });
        let (receipt, connection) = service
            .execute_pending_runtime_launch_with_progress(
                &mut |workspace, _| {
                    assert_eq!(workspace.receipt, pending);
                    published.push(workspace);
                },
                Some(observer),
            )
            .unwrap()
            .unwrap();
        assert_eq!(published.len(), 1);
        use spacesuit_core::backend::LaunchStage;
        let observed = stages.lock().unwrap();
        assert_eq!(observed.first(), Some(&LaunchStage::PreparingInputs));
        let position = |stage| {
            observed
                .iter()
                .position(|observed| *observed == stage)
                .unwrap()
        };
        assert!(position(LaunchStage::PreparingWorkspace) < position(LaunchStage::CheckingCodex));
        assert!(
            position(LaunchStage::CheckingCodex) < position(LaunchStage::PreparingAuthentication)
        );
        assert!(
            position(LaunchStage::PreparingAuthentication)
                < position(LaunchStage::RegisteringRemoteProject)
        );
        drop(observed);
        assert!(connection.is_none());
        assert_eq!(
            receipt.outcome,
            spacesuit_core::runtime_control::FreshOutcome::Uncertain
        );
        assert!(
            receipt
                .diagnostic
                .as_deref()
                .unwrap()
                .contains("register-remote-project")
        );
        assert!(!fake.lock().unwrap().calls.contains(&"publish-codex"));
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        assert!(
            matches!(service.query_launch(&receipt.idempotency_key).unwrap(), ControllerAdminResponse::Launch { receipt: restored, connection: None } if restored == receipt)
        );
        assert_eq!(
            service.backend.state.codex_preparation.phase,
            crate::CodexUpdatePhase::Deferred
        );
        assert_eq!(
            service.backend.state.codex_preparation.reason.as_deref(),
            Some("the verified package cache is unavailable; request preparation again")
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-003: recovery confirms a published package even after
    // cache loss; a policy disabled before publication cannot authorize a swap.
    #[test]
    fn codex_on_start_recovers_publication_and_obeys_disable_before_publication() {
        for published in [false, true] {
            let (root, mut service, fake) = recovery_fixture(false);
            register_native_project(&mut service, &root);
            codex_policy(&mut service, true, "on-start");
            let release = stage_codex_test_package(&mut service, &fake);
            {
                let mut state = fake.lock().unwrap();
                state.fail_codex_before_publish = !published;
                state.fail_codex_after_publish = published;
            }
            let start = request(
                RuntimeControllerOperation::StartEnvironment,
                "codex-start",
                Some(1),
            );
            let receipt = service.handle(start.clone()).unwrap();
            assert_eq!(
                receipt.error_code,
                Some(RuntimeControllerErrorCode::Uncertain),
                "{receipt:?}; {:?}",
                fake.lock().unwrap().calls
            );
            assert!(
                service
                    .backend
                    .state
                    .pending
                    .as_ref()
                    .unwrap()
                    .codex_update
                    .is_some()
            );
            if !published {
                codex_policy(&mut service, false, "on-start");
            }
            crate::codex_preparation::remove_archive(
                &crate::codex_preparation::cache_root(&service.backend.store.root),
                &release,
            )
            .unwrap();
            drop(service);
            fake.lock().unwrap().fail_codex_after_publish = false;
            let mut service = open_recovery_service(&root, &fake);
            let receipt = service.handle(start).unwrap();
            assert_eq!(receipt.error_code, None);
            assert!(service.backend.state.pending.is_none());
            assert!(service.backend.state.codex_preparation.working.is_none());
            let state = fake.lock().unwrap();
            let expected = if published {
                release.package_digest.clone()
            } else {
                Digest::of_text("codex-runtime-1")
            };
            assert_eq!(
                state.codex_runtime.as_ref().unwrap().runtime_digest,
                expected
            );
            assert_eq!(
                state.app_servers.values().next().unwrap().runtime_digest,
                expected
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "publish-codex")
                    .count(),
                usize::from(published)
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert!(!state.calls.contains(&"stop"));
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn live_codex_fixture() -> (
        PathBuf,
        RuntimeControllerService,
        Arc<Mutex<FakeDockerState>>,
        crate::codex_live_update::Activity,
    ) {
        live_codex_fixture_with_radio(false)
    }

    fn live_codex_fixture_with_radio(
        radio: bool,
    ) -> (
        PathBuf,
        RuntimeControllerService,
        Arc<Mutex<FakeDockerState>>,
        crate::codex_live_update::Activity,
    ) {
        let (root, mut service, fake) = recovery_fixture(radio);
        register_native_project(&mut service, &root);
        codex_policy(&mut service, true, "between-turns");
        let release = stage_codex_test_package(&mut service, &fake);
        service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "start-before-update",
                Some(1),
            ))
            .unwrap();
        let mut state = fake.lock().unwrap();
        let process = state.app_servers.values().next().unwrap().clone();
        let fingerprint = Digest::of_json(&serde_json::json!({
            "activity": Digest::of_json(&serde_json::json!({"process":process,"threads":[["thread-1",1]]})).unwrap(),
            "lifetime": spacesuit_core::codex::ProcessLifetime { pid: process.pid.unwrap(), start_time: 100 },
        })).unwrap();
        let activity = crate::codex_live_update::Activity {
            process,
            fingerprint,
            threads: vec!["thread-1".into()],
        };
        state.codex_activity = Some(activity.clone());
        let package = crate::codex_live_update::PreparedPackage {
            current: state.codex_runtime.clone().unwrap(),
            release,
        };
        service
            .backend
            .state
            .environments
            .values_mut()
            .next()
            .unwrap()
            .codex_live
            .prepared = Some(package);
        service.backend.store.save(&service.backend.state).unwrap();
        state.calls.clear();
        drop(state);
        (root, service, fake, activity)
    }

    #[test]
    fn remote_project_registration_discovers_and_creates_on_one_connection() {
        let (root, mut service, fake, activity) = live_codex_fixture();
        let resources = service
            .backend
            .state
            .environments
            .values()
            .next()
            .unwrap()
            .resources
            .clone();
        crate::register_remote_project(
            service.backend.provider.as_mut(),
            &resources,
            &activity.process,
            "Workspace",
        )
        .unwrap();
        assert_eq!(fake.lock().unwrap().calls, ["observe-codex-activity"]);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-003: automatic preparation must not add provider
    // work to an ordinary Controller tick when there is no eligible update.
    #[test]
    fn codex_update_tick_skips_provider_work_without_an_eligible_candidate() {
        for case in [
            "no-candidate",
            "current",
            "attempted",
            "on-start",
            "disabled",
        ] {
            let (root, mut service, fake, _) = live_codex_fixture();
            if case == "on-start" {
                codex_policy(&mut service, true, "on-start");
            } else if case == "disabled" {
                codex_policy(&mut service, false, "between-turns");
            }
            let candidate = service
                .backend
                .state
                .codex_preparation
                .candidate
                .as_mut()
                .unwrap();
            let environment = service
                .backend
                .state
                .environments
                .values_mut()
                .next()
                .unwrap();
            environment.codex_live.prepared = None;
            match case {
                "current" => {
                    candidate.package_digest =
                        environment.readiness.app_server_runtime_digest.clone()
                }
                "attempted" => {
                    environment.codex_live.attempted = Some(candidate.package_digest.clone())
                }
                "no-candidate" => service.backend.state.codex_preparation.candidate = None,
                _ => {}
            }
            fake.lock().unwrap().calls.clear();
            service
                .tick_codex_environments(
                    &crate::codex_preparation::cache_root(&service.backend.store.root),
                    std::time::Instant::now(),
                )
                .unwrap();
            assert!(!service.live_worker.busy(), "{case}");
            assert!(fake.lock().unwrap().calls.is_empty(), "{case}");
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn completed_codex_work(
        service: &mut RuntimeControllerService,
    ) -> crate::codex_live_update::Event {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if let Some(event) = service.live_worker.poll().unwrap() {
                return event;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Codex preparation worker did not finish"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    #[test]
    fn codex_update_inspection_and_staging_run_off_the_owner_thread() {
        let (root, mut service, fake, _) = live_codex_fixture();
        service
            .backend
            .state
            .environments
            .values_mut()
            .next()
            .unwrap()
            .codex_live
            .prepared = None;
        fake.lock().unwrap().codex_inspection_threads.clear();
        let process = fake.lock().unwrap().app_servers.clone();
        let now = std::time::Instant::now();
        service
            .tick_codex_environments(
                &crate::codex_preparation::cache_root(&service.backend.store.root),
                now,
            )
            .unwrap();
        let event = completed_codex_work(&mut service);
        assert!(matches!(
            &event.result,
            Ok(crate::codex_live_update::WorkResult::Staged(_))
        ));
        service.accept_live_event(event, now).unwrap();
        let state = fake.lock().unwrap();
        assert_eq!(state.codex_inspection_threads.len(), 1);
        assert_ne!(
            state.codex_inspection_threads[0],
            std::thread::current().id()
        );
        assert_eq!(state.calls, ["inspect-app", "prepare-codex"]);
        assert_eq!(state.app_servers, process);
        assert!(
            service
                .backend
                .state
                .environments
                .values()
                .next()
                .unwrap()
                .codex_live
                .prepared
                .is_some()
        );
        drop(state);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_update_observation_failure_remains_retryable_and_stale_results_are_ignored() {
        for changed in ["policy", "generation", "candidate"] {
            let (root, mut service, fake, _) = live_codex_fixture();
            service
                .backend
                .state
                .environments
                .values_mut()
                .next()
                .unwrap()
                .codex_live
                .prepared = None;
            fake.lock()
                .unwrap()
                .app_servers
                .values_mut()
                .next()
                .unwrap()
                .running = false;
            let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
            let now = std::time::Instant::now();
            service.tick_codex_environments(&cache, now).unwrap();
            let failed = completed_codex_work(&mut service);
            assert!(failed.result.is_err());
            assert!(!failed.candidate_checked);
            service.accept_live_event(failed, now).unwrap();
            assert!(
                service
                    .backend
                    .state
                    .environments
                    .values()
                    .next()
                    .unwrap()
                    .codex_live
                    .attempted
                    .is_none()
            );
            let failed_state = fs::read(&service.backend.store.state_path).unwrap();
            service
                .tick_codex_environments(&cache, now + crate::codex_live_update::POLL_INTERVAL)
                .unwrap();
            assert_eq!(
                fs::read(&service.backend.store.state_path).unwrap(),
                failed_state
            );
            let failed_again = completed_codex_work(&mut service);
            assert!(failed_again.result.is_err());
            service.accept_live_event(failed_again, now).unwrap();
            assert_eq!(
                fs::read(&service.backend.store.state_path).unwrap(),
                failed_state
            );
            fake.lock()
                .unwrap()
                .app_servers
                .values_mut()
                .next()
                .unwrap()
                .running = true;
            service
                .tick_codex_environments(&cache, now + 2 * crate::codex_live_update::POLL_INTERVAL)
                .unwrap();
            let prepared = completed_codex_work(&mut service);
            assert!(matches!(
                &prepared.result,
                Ok(crate::codex_live_update::WorkResult::Staged(_))
            ));
            match changed {
                "policy" => codex_policy(&mut service, false, "between-turns"),
                "generation" => {
                    service
                        .backend
                        .state
                        .environments
                        .values_mut()
                        .next()
                        .unwrap()
                        .readiness
                        .app_server_process_generation += 1
                }
                "candidate" => service.backend.state.codex_preparation.candidate = None,
                _ => unreachable!(),
            }
            service.accept_live_event(prepared, now).unwrap();
            let environment = service.backend.state.environments.values().next().unwrap();
            assert!(environment.codex_live.prepared.is_none(), "{changed}");
            assert!(environment.codex_live.attempted.is_none(), "{changed}");
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn codex_update_ineligible_candidate_finishes_without_staging_or_stale_progress() {
        for case in ["not-newer", "architecture"] {
            let (root, mut service, fake, _) = live_codex_fixture();
            let release = service
                .backend
                .state
                .codex_preparation
                .candidate
                .as_ref()
                .unwrap()
                .clone();
            {
                let mut state = fake.lock().unwrap();
                let current = state.codex_runtime.as_mut().unwrap();
                if case == "not-newer" {
                    current.release = release.release.clone();
                } else {
                    current.architecture = match release.architecture {
                        crate::TargetArchitecture::Amd64 => crate::TargetArchitecture::Arm64,
                        crate::TargetArchitecture::Arm64 => crate::TargetArchitecture::Amd64,
                    };
                }
            }
            let digest = release.package_digest.clone();
            let environment = service
                .backend
                .state
                .environments
                .values_mut()
                .next()
                .unwrap();
            environment.codex_live.prepared = None;
            environment.codex_live.manual = true;
            let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
            let now = std::time::Instant::now();
            service.tick_codex_environments(&cache, now).unwrap();
            let event = completed_codex_work(&mut service);
            assert!(event.candidate_checked);
            assert!(matches!(
                &event.result,
                Ok(crate::codex_live_update::WorkResult::Ineligible)
            ));
            service.accept_live_event(event, now).unwrap();
            let environment = service.backend.state.environments.values().next().unwrap();
            assert!(environment.codex_live.prepared.is_none(), "{case}");
            assert!(environment.codex_live.reason.is_none(), "{case}");
            assert!(!environment.codex_live.manual, "{case}");
            assert_eq!(environment.codex_live.attempted, Some(digest), "{case}");
            assert_eq!(fake.lock().unwrap().calls, ["inspect-app"], "{case}");
            service
                .tick_codex_environments(&cache, now + crate::codex_live_update::POLL_INTERVAL)
                .unwrap();
            assert!(!service.live_worker.busy(), "{case}");
            assert_eq!(fake.lock().unwrap().calls, ["inspect-app"], "{case}");
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn idle_event(
        service: &mut RuntimeControllerService,
        activity: &crate::codex_live_update::Activity,
        now: std::time::Instant,
    ) {
        let environment = service.backend.state.environments.values().next().unwrap();
        let project = service
            .prepared_project(&environment.resources.owner_id)
            .unwrap();
        let work = crate::codex_live_update::Work {
            resources: environment.resources.clone(),
            readiness: environment.readiness.clone(),
            policy: live_policy(&project, environment.codex_live.manual).unwrap(),
            kind: crate::codex_live_update::WorkKind::Observe,
        };
        service
            .accept_live_event(
                crate::codex_live_update::Event {
                    work,
                    started: now,
                    candidate_checked: false,
                    result: Ok(crate::codex_live_update::WorkResult::Observed(
                        activity.clone(),
                    )),
                },
                now,
            )
            .unwrap();
    }

    // TC-ACC-HOST-CONTROL-003: a complete idle interval precedes one admitted
    // prepared-package publication. No archive is needed during downtime.
    #[test]
    fn codex_idle_activation_waits_then_restores_one_generation_and_queues_notice() {
        let (root, mut service, fake, activity) = live_codex_fixture();
        let original = service
            .backend
            .state
            .environments
            .values()
            .next()
            .unwrap()
            .clone();
        let candidate = service
            .backend
            .state
            .codex_preparation
            .candidate
            .clone()
            .unwrap();
        crate::codex_preparation::remove_archive(
            &crate::codex_preparation::cache_root(&service.backend.store.root),
            &candidate,
        )
        .unwrap();
        let now = std::time::Instant::now();
        for seconds in 0..60 {
            idle_event(
                &mut service,
                &activity,
                now + std::time::Duration::from_secs(seconds),
            );
        }
        assert!(!fake.lock().unwrap().calls.contains(&"hup-codex"));
        idle_event(
            &mut service,
            &activity,
            now + std::time::Duration::from_secs(60),
        );
        assert!(service.controller.pending_maintenance_input().is_none());
        let environment = service.backend.state.environments.values().next().unwrap();
        assert_eq!(environment.resources, original.resources);
        assert_eq!(
            environment.readiness.app_server_process_generation,
            activity.process.process_generation + 1
        );
        assert_eq!(
            environment.readiness.app_server_runtime_digest,
            candidate.package_digest
        );
        let notice = environment.codex_live.notice.as_ref().unwrap();
        assert_eq!(notice.previous_release, "1.0.0");
        assert_eq!(notice.release, "1.2.3");
        assert_eq!(notice.threads, ["thread-1"]);
        let calls = &fake.lock().unwrap().calls;
        assert_eq!(
            calls
                .iter()
                .filter(|call| **call == "publish-prepared-codex")
                .count(),
            1
        );
        assert_eq!(calls.iter().filter(|call| **call == "start-app").count(), 1);
        let started = calls.iter().position(|call| *call == "start-app").unwrap();
        assert!(calls[started + 1..].contains(&"inspect"));
        assert!(!calls.contains(&"stop"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_status_reports_native_admission_without_scheduling_a_strong_network_swap() {
        let (root, mut service, fake, _) = live_codex_fixture();
        let environment = service
            .backend
            .state
            .environments
            .values_mut()
            .next()
            .unwrap();
        environment.resources.network_access = crate::DockerNetworkAccess::Isolated;
        let resources = environment.resources.clone();
        fake.lock()
            .unwrap()
            .environments
            .insert(resources.environment_id.clone(), resources.clone());
        let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
        let now = std::time::Instant::now();
        for seconds in [0, 60, 120] {
            service
                .tick_codex_environments(&cache, now + std::time::Duration::from_secs(seconds))
                .unwrap();
        }
        assert!(!service.live_worker.busy());
        assert!(!fake.lock().unwrap().calls.contains(&"hup-codex"));
        let status = service
            .codex_update_status(&resources.owner_id, &resources.environment_id)
            .unwrap();
        assert_eq!(
            status.phase,
            crate::codex_preparation::CodexUpdatePhase::Deferred
        );
        assert!(status.reason.unwrap().contains("native network admission"));
        codex_policy(&mut service, false, "between-turns");
        let disabled = service
            .codex_update_status(&resources.owner_id, &resources.environment_id)
            .unwrap();
        assert!(
            disabled
                .reason
                .unwrap()
                .contains("automatic updates are disabled")
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_idle_final_activity_check_keeps_new_work_running() {
        let (root, mut service, fake, activity) = live_codex_fixture();
        let now = std::time::Instant::now();
        for seconds in 0..60 {
            idle_event(
                &mut service,
                &activity,
                now + std::time::Duration::from_secs(seconds),
            );
        }
        fake.lock().unwrap().codex_activity = None;
        idle_event(
            &mut service,
            &activity,
            now + std::time::Duration::from_secs(60),
        );
        assert!(service.controller.pending_maintenance_input().is_none());
        assert_eq!(
            fake.lock().unwrap().app_servers.values().next().unwrap(),
            &activity.process
        );
        assert!(!fake.lock().unwrap().calls.contains(&"hup-codex"));
        assert!(
            service
                .backend
                .state
                .environments
                .values()
                .next()
                .unwrap()
                .codex_live
                .reason
                .as_ref()
                .unwrap()
                .contains("activity changed")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_manual_check_is_consumed_when_current_without_enabling_future_updates() {
        let (root, mut service, fake, mut activity) = live_codex_fixture();
        idle_event(&mut service, &activity, std::time::Instant::now());
        codex_policy(&mut service, false, "between-turns");
        let candidate = service
            .backend
            .state
            .codex_preparation
            .candidate
            .clone()
            .unwrap();
        let environment = service
            .backend
            .state
            .environments
            .values_mut()
            .next()
            .unwrap();
        environment.readiness.app_server_runtime_digest = candidate.package_digest.clone();
        environment.codex_live.manual = true;
        let id = environment.resources.environment_id.clone();
        activity.process.runtime_digest = candidate.package_digest.clone();
        fake.lock()
            .unwrap()
            .app_servers
            .insert(id.clone(), activity.process);
        service.backend.store.save(&service.backend.state).unwrap();
        let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
        service
            .tick_codex_environments(&cache, std::time::Instant::now())
            .unwrap();
        assert!(
            !service
                .backend
                .state
                .environments
                .get(&id)
                .unwrap()
                .codex_live
                .manual
        );
        assert!(
            !service
                .prepared_project(&Id::new("project-1").unwrap())
                .unwrap()
                .configuration
                .codex_auto_update_enabled()
        );
        assert!(!service.live_worker.busy());
        let waiting = Id::new("zz-waiting-environment").unwrap();
        assert_eq!(
            service
                .live_worker
                .next_environment([id, waiting.clone()].iter()),
            Some(waiting)
        );
        assert!(!fake.lock().unwrap().calls.contains(&"hup-codex"));
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_manual_update_status_reports_idle_progress_with_automatic_updates_disabled() {
        let (root, mut service, _, activity) = live_codex_fixture();
        codex_policy(&mut service, false, "between-turns");
        let capability = service.capability_snapshot().unwrap();
        let selected = &capability.environments[0];
        let mut update = request(
            RuntimeControllerOperation::UpdateCodex,
            "manual-codex",
            Some(1),
        );
        update.profile_generation = Some(selected.profile_generation);
        update.expected_environment_generation = Some(selected.environment_generation);
        let project = selected.project_id.clone();
        let environment = selected.environment_id.clone();
        service.update_codex(update).unwrap();
        let now = std::time::Instant::now();
        idle_event(&mut service, &activity, now);
        let status = service.codex_update_status(&project, &environment).unwrap();
        assert_eq!(status.phase, crate::CodexUpdatePhase::Deferred);
        assert!(
            status
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("configured idle interval")),
            "{status:?}"
        );
        assert_eq!(status.next_check_unix, None);
        let idle_seconds = service
            .prepared_project(&project)
            .unwrap()
            .configuration
            .codex_update_idle_seconds();
        for seconds in 1..=idle_seconds {
            idle_event(
                &mut service,
                &activity,
                now + std::time::Duration::from_secs(seconds),
            );
        }
        let status = service.codex_update_status(&project, &environment).unwrap();
        assert_eq!(status.phase, crate::CodexUpdatePhase::Applied);
        assert!(
            status
                .reason
                .as_deref()
                .is_some_and(|reason| reason.contains("completion notice")),
            "{status:?}"
        );
        assert_eq!(status.next_check_unix, None);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn codex_idle_update_recovers_drain_publication_and_readiness_without_replaying_publication() {
        for failure in ["drain", "publication", "readiness", "disabled"] {
            let (root, mut service, fake, activity) = live_codex_fixture();
            {
                let mut state = fake.lock().unwrap();
                state.codex_drain_ticks = 2 * usize::from(matches!(failure, "drain" | "disabled"));
                state.fail_codex_after_publish = failure == "publication";
                state.ssh_failures_remaining = 2 * usize::from(failure == "readiness");
            }
            let now = std::time::Instant::now();
            for seconds in 0..=60 {
                idle_event(
                    &mut service,
                    &activity,
                    now + std::time::Duration::from_secs(seconds),
                );
            }
            assert!(
                service.controller.pending_maintenance_input().is_some(),
                "{failure}"
            );
            assert!(
                service
                    .backend
                    .state
                    .environments
                    .values()
                    .next()
                    .unwrap()
                    .codex_live
                    .notice
                    .is_none()
            );
            if failure == "disabled" {
                codex_policy(&mut service, false, "between-turns");
            }
            assert!(
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .is_none()
            );
            drop(service);
            fake.lock().unwrap().fail_codex_after_publish = false;
            let mut service = open_recovery_service(&root, &fake);
            let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
            service
                .tick_codex_environments(&cache, std::time::Instant::now())
                .unwrap();
            assert!(
                service.controller.pending_maintenance_input().is_none(),
                "{failure}"
            );
            let environment = service.backend.state.environments.values().next().unwrap();
            assert_eq!(
                environment.readiness.app_server_process_generation,
                activity.process.process_generation + 1
            );
            assert_eq!(
                environment.codex_live.notice.is_some(),
                failure != "disabled"
            );
            let state = fake.lock().unwrap();
            assert_eq!(
                state.codex_runtime.as_ref().unwrap().release,
                if failure == "disabled" {
                    "1.0.0"
                } else {
                    "1.2.3"
                }
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "publish-prepared-codex")
                    .count(),
                usize::from(failure != "disabled")
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert!(!state.calls.contains(&"stop"));
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn codex_between_turns_leaves_the_serving_process_untouched() {
        let (root, mut service, fake) = recovery_fixture(false);
        register_native_project(&mut service, &root);
        codex_policy(&mut service, true, "between-turns");
        stage_codex_test_package(&mut service, &fake);
        service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "start-serving",
                Some(1),
            ))
            .unwrap();
        let process = fake.lock().unwrap().app_servers.clone();
        fake.lock().unwrap().calls.clear();
        service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "attach-serving",
                Some(1),
            ))
            .unwrap();
        service.backend.state.codex_preparation.last_check = Some(100);
        service
            .package_worker
            .policies
            .insert(Id::new("another-project").unwrap(), 1);
        let project = Id::new("project-1").unwrap();
        let environment = Id::new("env-project-1").unwrap();
        assert_eq!(
            service
                .codex_update_status(&project, &environment)
                .unwrap()
                .next_check_unix,
            Some(3700)
        );
        codex_policy(&mut service, false, "between-turns");
        assert_eq!(
            service
                .codex_update_status(&project, &environment)
                .unwrap()
                .next_check_unix,
            None
        );
        let state = fake.lock().unwrap();
        assert_eq!(state.app_servers, process);
        assert!(
            !state
                .calls
                .iter()
                .any(|call| matches!(*call, "publish-codex" | "stop" | "start-app"))
        );
        drop(state);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn environment_status_projects_committed_records_without_io() {
        use spacesuit_core::operations::LifecycleState;
        let (root, service, fake) = recovery_fixture(false);
        let paths = [
            root.join("controller/controller-state.json"),
            root.join("docker/docker-runtime-state.json"),
        ];
        let before = paths.each_ref().map(|path| fs::read(path).unwrap());
        // A different live fact cannot silently replace the committed lifecycle.
        fake.lock()
            .unwrap()
            .environments
            .get_mut(&Id::new("env-project-1").unwrap())
            .unwrap()
            .running = true;
        let statuses = service.environment_statuses().unwrap();
        let [ControllerAdminResponse::EnvironmentStatus { report, target }] = statuses.as_slice()
        else {
            panic!("one committed status required")
        };
        assert_eq!(report.project_id, Id::new("project-1").unwrap());
        assert_eq!(report.environment_id, Id::new("env-project-1").unwrap());
        assert_eq!(report.recorded_lifecycle, LifecycleState::Stopped);
        assert_eq!(report.environment_generation, Some(1));
        assert_eq!(
            report.plan_fingerprint,
            Some(test_plan("resolved-project-plan-1").fingerprint().clone())
        );
        assert!(report.current.is_none() && report.last_verification.is_none());
        let request = target.as_deref().unwrap();
        assert_eq!(request.process_generation, 3);
        assert!(!request.resources.running());
        assert!(fake.lock().unwrap().calls.is_empty());
        assert_eq!(paths.each_ref().map(|path| fs::read(path).unwrap()), before);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-ACC-HOST-CONTROL-002: deep status observes Controller-owned resources and
    // engine facts without a native host catalog or a lifecycle mutation.
    #[test]
    fn environment_inspection_reports_engine_facts_and_fails_closed() {
        use spacesuit_core::operations::{
            CompatibilityVerdict, LifecycleState, TargetArchitecture,
        };

        let (root, mut service, fake) = recovery_fixture(false);
        let project = Id::new("project-1").unwrap();
        let environment = Id::new("env-project-1").unwrap();
        for running in [false, true] {
            fake.lock()
                .unwrap()
                .environments
                .get_mut(&environment)
                .unwrap()
                .running = running;
            let ControllerAdminResponse::EnvironmentInspection {
                state,
                admission,
                governed_origins,
            } = service.inspect_environment(&project, &environment).unwrap()
            else {
                panic!("expected environment inspection");
            };
            assert!(admission.is_none());
            assert!(governed_origins.is_empty());
            state.validate().unwrap();
            assert_eq!(
                state.lifecycle,
                if running {
                    LifecycleState::Ready
                } else {
                    LifecycleState::Stopped
                }
            );
            let backend = state.backend.unwrap();
            assert_eq!(backend.runtime_version, "29.8.1");
            assert_eq!(backend.target_fingerprint, *target().fingerprint());
            assert_eq!(backend.verdict, CompatibilityVerdict::Compatible);
            assert_eq!(state.image.unwrap().architecture, TargetArchitecture::Arm64);
            assert!(!state.resources.is_empty());
            assert!(state.codex.is_none());
            assert!(state.session.is_none());
        }
        assert!(
            fake.lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| matches!(*call, "inspect" | "observe-engine"))
        );
        let ControllerAdminResponse::EnvironmentInspection { state, .. } = service
            .inspect_environment(&project, &Id::new("absent").unwrap())
            .unwrap()
        else {
            panic!("expected environment inspection");
        };
        assert_eq!(state.lifecycle, LifecycleState::Absent);
        register_native_project(&mut service, &root);
        let mut applied = service.prepared_project(&project).unwrap();
        applied.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject:\n  name: project-1\nworkspace:\n  mode: local-only\ncontainer:\n  engine:\n    host: deny\nnetwork:\n  mode: default-allow\n",
        ).unwrap();
        applied.plan = plan_fixture::compile(&applied.configuration);
        applied.plan_fingerprint = applied.plan.fingerprint().clone();
        let registered = service.backend.state.environments[&environment].clone();
        let process = fake_app_server(
            &registered
                .readiness
                .app_server_request(
                    registered.resources.clone(),
                    registered.readiness.app_server_process_generation,
                )
                .unwrap(),
            true,
        );
        fake.lock()
            .unwrap()
            .app_servers
            .insert(environment.clone(), process);
        let observed_resources = fake.lock().unwrap().environments[&environment].clone();
        service
            .reconcile_environment(
                applied.plan.clone(),
                applied.project_quota,
                registered.environment_generation,
                registered.readiness,
                observed_resources,
            )
            .unwrap();
        let configuration_digest = applied.configuration.configuration_digest().clone();
        let inputs = service.backend.store.root.join("environment-inputs");
        ensure_private_directory(&inputs).unwrap();
        crate::project::write(
            &inputs.join(format!("{environment}.json")),
            &crate::PreparedLaunch {
                project: applied,
                environment_instance: fake.lock().unwrap().environments[&environment]
                    .environment_instance_id
                    .clone(),
                idempotency_key: Id::new("inspected-launch").unwrap(),
                rebuild: false,
                cleanup: None,
                desktop_public_key: Some(public_key(20)),
                source_ref: None,
            },
        )
        .unwrap();
        let policy = service.inspect_policy(&project, &environment).unwrap();
        assert_eq!(policy.configuration_digest, configuration_digest);
        assert_eq!(policy.project_id, project);
        assert_eq!(policy.environment_id, environment);
        fake.lock().unwrap().fail_engine_observation = true;
        assert!(service.inspect_environment(&project, &environment).is_err());
        assert!(service.inspect_policy(&project, &environment).is_err());
        fake.lock().unwrap().fail_engine_observation = false;
        fake.lock().unwrap().fail_next_inspect = true;
        assert!(service.inspect_environment(&project, &environment).is_err());
        fake.lock()
            .unwrap()
            .environments
            .get_mut(&environment)
            .unwrap()
            .owner_id = Id::new("foreign-project").unwrap();
        assert!(service.inspect_environment(&project, &environment).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn same_boot_connection_waits_for_native_launch_completion() {
        let mut fixture = FreshFixture::new();
        let import = fixture.imported_resources();
        // Physical publication can survive before the logical launch commits.
        fixture
            .service
            .backend
            .import_environment(
                &import.profile,
                import.realization.clone(),
                import.environment_generation,
                import.readiness.clone(),
                *import.resources.clone(),
                None,
            )
            .unwrap();
        fixture.fake.lock().unwrap().calls.clear();
        let statuses = fixture.service.environment_statuses().unwrap();
        let [ControllerAdminResponse::EnvironmentStatus { report, target }] = statuses.as_slice()
        else {
            panic!("one pending native status required")
        };
        assert_eq!(report.project_id, fixture.claim.project_id);
        assert_eq!(report.environment_id, fixture.claim.environment_id);
        assert_eq!(
            report.recorded_lifecycle,
            spacesuit_core::operations::LifecycleState::Creating
        );
        assert!(report.current.is_none() && target.is_none());
        assert!(
            fixture
                .service
                .running_connection_if_available(
                    &fixture.claim.project_id,
                    &fixture.claim.environment_id,
                    None,
                )
                .is_err()
        );
        assert!(fixture.fake.lock().unwrap().calls.is_empty());
        fixture.finish(import).unwrap();
        assert!(
            fixture
                .service
                .running_connection_if_available(
                    &fixture.claim.project_id,
                    &fixture.claim.environment_id,
                    None,
                )
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn same_boot_connection_observes_process_without_rechecking_package_or_writing_state() {
        let (root, mut service, fake) = recovery_fixture(false);
        service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "start-for-connection",
                Some(1),
            ))
            .unwrap();
        let project = Id::new("project-1").unwrap();
        let environment = Id::new("env-project-1").unwrap();
        let first = service
            .environment_connection(&project, &environment)
            .unwrap();
        let inspections = fake.lock().unwrap().runtime_inspections;
        let state_before = fs::read(&service.backend.store.state_path).unwrap();
        fake.lock().unwrap().calls.clear();

        let second = service
            .running_connection_if_available(&project, &environment, Some(&public_key(2)))
            .unwrap()
            .unwrap();
        assert_eq!(second.process, first.process);
        assert_eq!(second.runtime, first.runtime);
        assert_eq!(fake.lock().unwrap().runtime_inspections, inspections);
        assert_eq!(fake.lock().unwrap().calls, ["inspect-app"]);
        assert_eq!(
            fs::read(&service.backend.store.state_path).unwrap(),
            state_before
        );

        // A different requested credential cannot inherit an existing grant.
        fake.lock().unwrap().calls.clear();
        assert!(
            service
                .running_connection_if_available(&project, &environment, Some(&public_key(99)),)
                .unwrap()
                .is_none()
        );
        assert!(fake.lock().unwrap().calls.is_empty());
        fake.lock()
            .unwrap()
            .app_servers
            .get_mut(&environment)
            .unwrap()
            .process_generation += 1;
        assert!(
            service
                .environment_connection(&project, &environment)
                .is_err()
        );
        fake.lock().unwrap().app_servers.remove(&environment);
        assert!(
            service
                .running_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_none()
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    fn current_hub_route(
        project: &PreparedProject,
        connection: &crate::LaunchedEnvironment<DockerResourceSet>,
    ) -> serde_json::Value {
        let endpoint = connection.ssh.radio_endpoint.as_ref().unwrap();
        serde_json::json!({
            "projectId": connection.resources.project_id(),
            "environmentId": connection.resources.environment_id(), "routeGeneration": 1,
            "environmentGeneration": connection.environment_generation,
            "appServerInstanceId": connection.process.app_server_instance_id,
            "appServerProcessGeneration": connection.process.process_generation,
            "planFingerprint": project.plan_fingerprint,
            "sessionName": connection.resources.environment_instance_id(),
            "session": {"host": endpoint.host, "port": endpoint.port, "user": endpoint.runtime_user},
        })
    }

    #[test]
    fn launch_reuse_requires_the_current_hub_route_but_connection_queries_do_not() {
        let (root, mut service, fake) = recovery_fixture(true);
        service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "start-for-radio-reuse",
                Some(1),
            ))
            .unwrap();
        let project_id = Id::new("project-1").unwrap();
        let environment = Id::new("env-project-1").unwrap();
        let connection = service
            .environment_connection(&project_id, &environment)
            .unwrap();
        let mut project = service.prepared_project(&project_id).unwrap();
        project.configuration = spacesuit_core::configuration::ConfigurationDocument::from_yaml_bytes(
            b"schema_version: '1'\nproject: {name: project-1}\nworkspace: {mode: local-only}\nradio: {enabled: true, slack: {app_token: 'env://SPACESUIT_TEST_APP_TOKEN', bot_token: 'env://SPACESUIT_TEST_BOT_TOKEN'}}\n",
        ).unwrap();
        let route = current_hub_route(&project, &connection);
        fake.lock().unwrap().hub_route = Some(route.clone());
        fake.lock().unwrap().hub_unavailable = true;
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_some()
        );
        assert!(!fake.lock().unwrap().hub_unavailable);
        assert_eq!(fake.lock().unwrap().hub_route, Some(route.clone()));

        fake.lock().unwrap().hub_unavailable = true;
        fake.lock().unwrap().reject_hub_registration = true;
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .is_err()
        );
        assert!(fake.lock().unwrap().hub_unavailable);
        fake.lock().unwrap().reject_hub_registration = false;

        // A completed retained restart advances the process and environment,
        // while the old route still exists. It must not yield launch readiness.
        service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-for-radio-reuse",
                Some(1),
            ))
            .unwrap();
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_none()
        );
        let current = service
            .environment_connection(&project_id, &environment)
            .unwrap();
        let mut refreshed = route.clone();
        refreshed["environmentGeneration"] = current.environment_generation.into();
        fake.lock().unwrap().hub_route = Some(refreshed.clone());
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_none()
        );
        refreshed["appServerProcessGeneration"] = current.process.process_generation.into();
        fake.lock().unwrap().hub_route = Some(refreshed.clone());
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_some()
        );

        fake.lock().unwrap().hub_route = Some(serde_json::Value::Null);
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .unwrap()
                .is_none()
        );
        fake.lock().unwrap().calls.clear();
        assert!(
            service
                .environment_connection(&project_id, &environment)
                .is_ok()
        );
        assert_eq!(fake.lock().unwrap().calls, ["inspect-app"]);

        refreshed["environmentGeneration"] = (current.environment_generation + 1).into();
        fake.lock().unwrap().hub_route = Some(refreshed.clone());
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .is_err()
        );
        refreshed["environmentGeneration"] = current.environment_generation.into();
        refreshed["projectId"] = "another-project".into();
        fake.lock().unwrap().hub_route = Some(refreshed);
        assert!(
            service
                .launch_connection_if_available(&project, &environment, None)
                .is_err()
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn completed_launch_import_uses_exact_proof_without_reinspection() {
        for invalid in [
            None,
            Some("generation"),
            Some("container"),
            Some("runtime"),
            Some("pending"),
        ] {
            let (root, mut service, fake) = recovery_fixture(false);
            let id = Id::new("env-project-1").unwrap();
            let registered = service.backend.state.environments[&id].clone();
            let mut resources = registered.resources.clone();
            resources.running = true;
            let readiness = registered.readiness;
            let mut process = fake_app_server(
                &readiness
                    .app_server_request(resources.clone(), readiness.app_server_process_generation)
                    .unwrap(),
                true,
            );
            let mut runtime = crate::CodexRuntimeIdentity {
                primary_container_id: resources.container_ownership.resource_id.clone(),
                installed_path: "/opt/spacesuit/codex-package/bin/codex".to_owned(),
                release: "0.153.2".to_owned(),
                architecture: crate::TargetArchitecture::Arm64,
                runtime_digest: readiness.app_server_runtime_digest.clone(),
            };
            match invalid {
                Some("generation") => process.process_generation += 1,
                Some("container") => {
                    process.primary_container_id = Id::new("foreign-container").unwrap()
                }
                Some("runtime") => runtime.runtime_digest = Digest::of_text("other-runtime"),
                Some("pending") => {
                    service.backend.state.pending = Some(PendingRuntimeMutation {
                        request: request(
                            RuntimeControllerOperation::StartEnvironment,
                            "pending-start",
                            Some(1),
                        ),
                        realization_digest: registered.realization_digest,
                        environment_generation: registered.environment_generation,
                        target_app_server_process_generation: readiness
                            .app_server_process_generation
                            + 1,
                        prior: resources.clone(),
                        resources: None,
                        recovery_only: false,
                        codex_update: None,
                    })
                }
                _ => (),
            }
            let launched = LaunchedEnvironment {
                native_client_configuration: None,
                environment_generation: registered.environment_generation,
                resources: resources.clone(),
                runtime: runtime.clone(),
                process: process.clone(),
                ssh: RuntimeSshReady {
                    endpoint: readiness.ssh_endpoint.clone(),
                    radio_endpoint: None,
                    host_public_key: readiness.ssh_host_public_key.clone(),
                },
                last_launch_codex_update: None,
            };
            let result = service.backend.import_completed_launch(
                &profile(&target(), &resources),
                RuntimeEnvironmentImport {
                    realization: realization(&target(), &resources),
                    environment_generation: registered.environment_generation,
                    readiness,
                    resources,
                    authentication_source_version: None,
                    last_launch_codex_update: None,
                },
                &launched,
                None,
            );
            assert!(fake.lock().unwrap().calls.is_empty(), "{invalid:?}");
            if invalid.is_some() {
                assert!(result.is_err(), "{invalid:?}");
            } else {
                assert_eq!(result.unwrap().1, Some(process));
                assert_eq!(
                    service.backend.state.environments[&id].verified_runtime,
                    Some(runtime)
                );
            }
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn import_returns_verified_process_only_for_unchanged_final_compute() {
        for change in ["none", "stopped", "replacement"] {
            let (root, mut service, fake) = recovery_fixture(false);
            let id = Id::new("env-project-1").unwrap();
            let registered = service.backend.state.environments[&id].clone();
            let mut resources = registered.resources.clone();
            resources.running = true;
            resources.pending_storage_predecessor = Some(Box::new(registered.resources));
            let process = fake_app_server(
                &registered
                    .readiness
                    .app_server_request(
                        resources.clone(),
                        registered.readiness.app_server_process_generation,
                    )
                    .unwrap(),
                true,
            );
            let mut completed = resources.clone();
            completed.pending_storage_predecessor = None;
            if change == "stopped" {
                completed.running = false;
            } else if change == "replacement" {
                completed.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
            }
            {
                let mut fake = fake.lock().unwrap();
                fake.environments.insert(id.clone(), resources.clone());
                fake.app_servers.insert(id.clone(), process.clone());
                fake.storage_transfer_result = Some(completed.clone());
            }
            let (record, verified) = service
                .backend
                .import_with_cleanup(
                    &profile(&target(), &resources),
                    RuntimeEnvironmentImport {
                        realization: realization(&target(), &resources),
                        environment_generation: registered.environment_generation,
                        readiness: registered.readiness,
                        resources,
                        authentication_source_version: None,
                        last_launch_codex_update: None,
                    },
                    None,
                )
                .unwrap();
            assert_eq!(record.running, completed.running, "{change}");
            assert_eq!(service.backend.state.environments[&id].resources, completed);
            assert_eq!(verified, (change == "none").then_some(process), "{change}");
            assert_eq!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .filter(|call| **call == "inspect-app")
                    .count(),
                1
            );
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn restart_finishes_retired_storage_cleanup_without_starting_compute() {
        let (root, mut service, fake) = recovery_fixture(false);
        let id = Id::new("env-project-1").unwrap();
        let environment = service.backend.state.environments.get_mut(&id).unwrap();
        let mut prior = environment.resources.clone();
        prior.compute_instance_id = Some(Id::new("retired-compute").unwrap());
        environment.resources.pending_storage_predecessor = Some(Box::new(prior));
        fake.lock()
            .unwrap()
            .environments
            .insert(id.clone(), environment.resources.clone());
        service.backend.store.save(&service.backend.state).unwrap();
        let capability = service.capability_snapshot().unwrap();
        drop(service);

        let mut service = open_recovery_service(&root, &fake);
        service.recover_next_environment(&mut None).unwrap();
        assert!(
            service.backend.state.environments[&id]
                .resources
                .pending_storage_predecessor
                .is_none()
        );
        assert_eq!(service.capability_snapshot().unwrap(), capability);
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        service.recover_next_environment(&mut None).unwrap();
        let fake = fake.lock().unwrap();
        assert_eq!(
            fake.calls
                .iter()
                .filter(|call| **call == "complete-storage-transfer")
                .count(),
            1
        );
        assert!(
            !fake
                .calls
                .iter()
                .any(|call| ["start", "stop"].contains(call))
        );
        drop(fake);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recovery_reconciles_a_retained_stop_after_controller_reopen() {
        let (root, mut service, fake) = recovery_fixture(false);
        let started = service
            .handle(request(
                RuntimeControllerOperation::StartEnvironment,
                "start-before-retained-stop",
                Some(1),
            ))
            .unwrap();
        assert_eq!(started.running, Some(true));
        let environment_id = Id::new("env-project-1").unwrap();
        let stopped = {
            let mut state = fake.lock().unwrap();
            state.app_servers.clear();
            let resources = state.environments.get_mut(&environment_id).unwrap();
            resources.running = false;
            resources.clone()
        };
        service
            .retain_protection_observation(&environment_id, &stopped)
            .unwrap();
        drop(service);

        let mut service = open_recovery_service(&root, &fake);
        assert!(
            !service.backend.state.environments[&environment_id]
                .resources
                .running()
        );
        assert!(service.capability_snapshot().unwrap().environments[0].running);
        fake.lock().unwrap().calls.clear();
        let observed = service
            .recover_next_environment(&mut None)
            .unwrap()
            .unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.running, Some(false));
        assert!(
            fake.lock()
                .unwrap()
                .calls
                .iter()
                .all(|call| !matches!(*call, "start" | "stop" | "start-app" | "stop-app"))
        );
        drop(service);
        let service = open_recovery_service(&root, &fake);
        assert!(!service.capability_snapshot().unwrap().environments[0].running);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn explicit_observation_refreshes_counters_but_detection_refuses_generation_conflicts() {
        let (root, mut service, fake) = recovery_fixture(true);
        service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-before-observation",
                Some(1),
            ))
            .unwrap();
        let environment_id = Id::new("env-project-1").unwrap();
        let retained = service.backend.state.environments[&environment_id].clone();
        let original_resources = fake.lock().unwrap().environments.clone();
        for generation in [5, 3] {
            let process = fake_app_server(
                &retained
                    .readiness
                    .app_server_request(retained.resources.clone(), generation)
                    .unwrap(),
                true,
            );
            fake.lock()
                .unwrap()
                .app_servers
                .insert(environment_id.clone(), process.clone());
            fake.lock().unwrap().calls.clear();
            let before = service.capability_snapshot().unwrap();
            assert!(service.recover_next_environment(&mut None).is_err());
            assert_eq!(service.capability_snapshot().unwrap(), before);
            assert_eq!(fake.lock().unwrap().calls, ["service-detect"]);
            let observed = service
                .handle(
                    super::observation_request(
                        &profile(&target(), &retained.resources),
                        &environment_id,
                    )
                    .unwrap(),
                )
                .unwrap();
            assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
            assert_eq!(observed.environment_generation, Some(2));
            assert_eq!(observed.app_server_process_generation, Some(generation));
            assert_eq!(fake.lock().unwrap().environments, original_resources);
            assert_eq!(fake.lock().unwrap().app_servers[&environment_id], process);
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| !matches!(*call, "start" | "stop" | "start-app" | "stop-app"))
            );
            drop(service);
            service = open_recovery_service(&root, &fake);
            assert_eq!(
                service.capability_snapshot().unwrap().environments[0]
                    .app_server_process_generation,
                generation
            );
        }
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-HOST-CONTROL-002: the listener can already be live when route
    // registration is refused or an earlier installation left its route behind.
    #[test]
    fn reboot_retries_the_same_listener_and_repairs_a_lagging_radio_route() {
        let (root, mut service, fake) = recovery_fixture(true);
        let prior = {
            let mut state = fake.lock().unwrap();
            state.environments.values_mut().next().unwrap().running = true;
            state.reject_hub_registration = true;
            state.hub_route.clone().unwrap()
        };
        let receipt = service
            .recover_next_environment(&mut None)
            .unwrap()
            .unwrap();
        assert_ne!(receipt.outcome, RuntimeControllerOutcome::Restarted);
        assert!(service.backend.state.pending.is_some());
        assert_eq!(fake.lock().unwrap().hub_route.as_ref(), Some(&prior));
        drop(service);
        let mut service = open_recovery_service(&root, &fake);
        fake.lock().unwrap().reject_hub_registration = false;
        let receipt = service
            .recover_next_environment(&mut None)
            .unwrap()
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
        let current = fake.lock().unwrap().hub_route.clone().unwrap();
        assert_eq!(current["environmentGeneration"], 2);
        assert_eq!(current["appServerProcessGeneration"], 4);
        assert_eq!(current["session"], prior["session"]);
        // A physical network attachment is already present in this case.
        fake.lock().unwrap().hub_route = Some(prior.clone());
        service.recover_next_environment(&mut None).unwrap();
        assert_eq!(fake.lock().unwrap().hub_route.as_ref(), Some(&current));

        for (field, invalid) in [
            ("projectId", serde_json::json!("different")),
            (
                "planFingerprint",
                serde_json::json!(Digest::of_text("different")),
            ),
            ("appServerInstanceId", serde_json::json!("different")),
            ("environmentGeneration", serde_json::json!(3)),
            ("appServerProcessGeneration", serde_json::json!(5)),
        ] {
            let mut crossed = prior.clone();
            crossed[field] = invalid;
            fake.lock().unwrap().hub_route = Some(crossed.clone());
            assert!(
                service.recover_next_environment(&mut None).is_err(),
                "{field}"
            );
            assert_eq!(fake.lock().unwrap().hub_route.as_ref(), Some(&crossed));
        }
        let state = fake.lock().unwrap();
        assert_eq!(
            state
                .calls
                .iter()
                .filter(|call| **call == "start-app")
                .count(),
            1
        );
        assert!(!state.calls.contains(&"stop"));
        drop(state);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    // TC-CON-HOST-CONTROL-002 / TC-ACC-RADIO-003. Exercise the physical
    // update, reopen the stores, and continue the prior chat route.
    #[test]
    fn interrupted_codex_restoration_recovers_with_or_without_the_old_request() {
        for closed in [false, true] {
            let (root, mut service, fake, activity) = live_codex_fixture_with_radio(true);
            fake.lock().unwrap().reject_hub_registration = true;
            let now = std::time::Instant::now();
            for seconds in 0..=60 {
                idle_event(
                    &mut service,
                    &activity,
                    now + std::time::Duration::from_secs(seconds),
                );
            }
            let key = service
                .controller
                .pending_maintenance_input()
                .unwrap()
                .clone();
            if closed {
                // Reproduce the persisted shape of an old terminal failure:
                // the receipt stays failed and its private input is gone.
                let path = maintenance_input_path(&service.backend.store.root, &key);
                let input: MaintenanceInput = crate::project::read(&path).unwrap();
                fs::remove_file(path).unwrap();
                let receipt = service
                    .controller
                    .maintain(
                        input.live_request().unwrap().clone(),
                        maintenance_input_digest(&input).unwrap(),
                        &mut service.backend,
                    )
                    .unwrap();
                assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
                assert!(service.controller.pending_maintenance_input().is_none());
            }
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            let cache = crate::codex_preparation::cache_root(&service.backend.store.root);
            let installed = fake.lock().unwrap().codex_runtime.clone().unwrap();
            let listener = fake
                .lock()
                .unwrap()
                .app_servers
                .values()
                .next()
                .unwrap()
                .clone();
            let id = listener.app_server_instance_id.clone();
            {
                let mut state = fake.lock().unwrap();
                state.reject_hub_registration = false;
                state.codex_runtime.as_mut().unwrap().runtime_digest =
                    Digest::of_text("other-package");
            }
            service.tick_codex_environments(&cache, now).unwrap();
            assert!(service.controller.pending_maintenance_input().is_some());
            {
                let mut state = fake.lock().unwrap();
                state.codex_runtime = Some(installed);
                state
                    .app_servers
                    .values_mut()
                    .next()
                    .unwrap()
                    .app_server_instance_id = Id::new("other-listener").unwrap();
            }
            service.tick_codex_environments(&cache, now).unwrap();
            assert!(service.controller.pending_maintenance_input().is_some());
            fake.lock()
                .unwrap()
                .app_servers
                .values_mut()
                .next()
                .unwrap()
                .app_server_instance_id = id;
            service.tick_codex_environments(&cache, now).unwrap();
            assert!(service.controller.pending_maintenance_input().is_none());
            let env = service.backend.state.environments.values().next().unwrap();
            assert!(env.codex_live.drain.is_none() && env.codex_live.restoring.is_none());
            assert_eq!(
                env.readiness.app_server_process_generation,
                listener.process_generation
            );
            let connection = service
                .environment_connection(
                    &Id::new("project-1").unwrap(),
                    &Id::new("env-project-1").unwrap(),
                )
                .unwrap();
            assert_eq!(connection.process, listener);
            let state = fake.lock().unwrap();
            assert_eq!(
                state.hub_route.as_ref().unwrap()["appServerProcessGeneration"],
                listener.process_generation
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "publish-prepared-codex")
                    .count(),
                1
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_preserves_compute_and_reuses_healthy_radio_and_remote_only_clients() {
        for radio in [true, false] {
            let (root, mut service, fake) = recovery_fixture(radio);
            let mut cursor = None;
            fake.lock().unwrap().hub_attachment_missing = radio;
            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            assert!(!fake.lock().unwrap().hub_attachment_missing);
            let retained = {
                let mut state = fake.lock().unwrap();
                let resources = state.environments.values_mut().next().unwrap();
                resources.running = true; // Docker restored the retained primary.
                resources.clone()
            };
            let receipt = service
                .recover_next_environment(&mut cursor)
                .unwrap()
                .unwrap();
            assert_eq!(receipt.outcome, RuntimeControllerOutcome::Restarted);
            assert_eq!(receipt.environment_generation, Some(2));
            assert_eq!(receipt.app_server_process_generation, Some(4));
            {
                let state = fake.lock().unwrap();
                let position = |call| {
                    state
                        .calls
                        .iter()
                        .position(|observed| *observed == call)
                        .unwrap()
                };
                assert!(position("service-detect") < position("recovery-observe"));
                assert!(position("recovery-observe") < position("start-app"));
            }
            // A recreated Hub has lost its endpoints while compute and Codex
            // remain healthy. Reattachment must not restart either of them.
            if radio {
                let mut state = fake.lock().unwrap();
                let route = state.hub_route.as_ref().unwrap();
                assert_eq!(route["environmentGeneration"], 2);
                assert_eq!(route["appServerProcessGeneration"], 4);
                assert_eq!(route["routeGeneration"], 2);
                assert_eq!(route["session"]["credentialRef"], "ssh-recovery");
                state.hub_attachment_missing = true;
                state.hub_unavailable = true;
            }

            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            assert!(!fake.lock().unwrap().hub_attachment_missing);
            assert!(!fake.lock().unwrap().hub_unavailable);
            let capability = service.capability_snapshot().unwrap();
            drop(service);
            let mut service = open_recovery_service(&root, &fake);
            assert_eq!(service.capability_snapshot().unwrap(), capability);
            assert!(
                service
                    .recover_next_environment(&mut cursor)
                    .unwrap()
                    .is_none()
            );
            let state = fake.lock().unwrap();
            assert_eq!(
                state.environments.get(&retained.environment_id),
                Some(&retained)
            );
            assert!(
                !state
                    .calls
                    .iter()
                    .any(|call| matches!(*call, "start" | "stop"))
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "restore-ssh")
                    .count(),
                1
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    fn block_recovery(
        service: &mut RuntimeControllerService,
        fake: &Arc<Mutex<FakeDockerState>>,
    ) -> std::sync::mpsc::SyncSender<()> {
        let (entered, waiting) = std::sync::mpsc::sync_channel(1);
        let (release, released) = std::sync::mpsc::sync_channel(1);
        fake.lock().unwrap().recovery_gate = Some(RecoveryGate {
            entered,
            release: Arc::new(Mutex::new(released)),
        });
        assert!(service.start_service_recovery(&mut None).unwrap().is_none());
        waiting
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        release
    }

    #[test]
    fn service_recovery_worker_leaves_owner_responsive_and_accepts_healthy_without_queries() {
        let (root, mut service, fake, _) = live_codex_fixture();
        let template = register_native_project(&mut service, &root);
        let before = service.backend.state.environments.clone();
        let release = block_recovery(&mut service, &fake);
        assert_eq!(fake.lock().unwrap().calls, ["service-detect"]);
        assert!(service.start_service_recovery(&mut None).unwrap().is_none());
        assert_eq!(fake.lock().unwrap().recovery_threads.len(), 1);
        assert_ne!(
            fake.lock().unwrap().recovery_threads[0],
            std::thread::current().id()
        );
        fake.lock().unwrap().calls.clear();
        service
            .register_fresh_host(FreshHostRegistration {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                runtime_id: Id::new("runtime-1").unwrap(),
                host_id: Id::new("responsive-host").unwrap(),
                host_generation: 1,
                target_fingerprint: target().fingerprint().clone(),
                templates: vec![template],
            })
            .unwrap();
        assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
        assert!(service.installation_quota().max_environments > 0);
        release.send(()).unwrap();
        assert!(
            service
                .recover_next_environment(&mut None)
                .unwrap()
                .is_none()
        );
        assert_eq!(service.backend.state.environments, before);
        assert!(fake.lock().unwrap().calls.is_empty());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_security_observation_progresses_during_each_blocked_stage() {
        for validation in [false, true] {
            let (root, mut service, fake, _) = live_codex_fixture();
            let (entered, waiting) = std::sync::mpsc::sync_channel(1);
            let (release, released) = std::sync::mpsc::sync_channel(1);
            let gate = RecoveryGate {
                entered,
                release: Arc::new(Mutex::new(released)),
            };
            {
                let mut state = fake.lock().unwrap();
                if validation {
                    state.hub_attachment_missing = true;
                    state.validation_gate = Some(gate);
                } else {
                    state.recovery_gate = Some(gate);
                }
            }
            service.start_service_recovery(&mut None).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while waiting.try_recv().is_err() {
                assert!(std::time::Instant::now() < deadline);
                service.poll_service_recovery().unwrap();
                std::thread::yield_now();
            }
            assert!(service.service_recovery_pending());
            service.start_protection_observation(&mut None).unwrap();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while service.protection_observation_pending() {
                assert!(std::time::Instant::now() < deadline);
                assert!(service.poll_protection_observation().unwrap().is_none());
                std::thread::yield_now();
            }
            assert!(service.service_recovery_pending());
            assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
            assert!(fake.lock().unwrap().calls.contains(&"protection-observe"));
            if validation {
                service
                    .backend
                    .state
                    .environments
                    .values_mut()
                    .next()
                    .unwrap()
                    .environment_generation += 1;
            }
            let current = service.backend.state.environments.clone();
            fake.lock().unwrap().calls.clear();
            release.send(()).unwrap();
            service.recover_next_environment(&mut None).unwrap();
            assert_eq!(service.backend.state.environments, current);
            assert!(fake.lock().unwrap().calls.is_empty());
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_requires_successful_validation_before_attachment_or_service_effects() {
        let (root, mut service, fake, _) = live_codex_fixture();
        let before = service.backend.state.environments.clone();
        {
            let mut state = fake.lock().unwrap();
            state.hub_attachment_missing = true;
            state.recovery_validation_failure = true;
        }
        assert!(service.recover_next_environment(&mut None).is_err());
        assert_eq!(
            fake.lock().unwrap().calls,
            ["service-detect", "recovery-observe"]
        );
        assert_eq!(service.backend.state.environments, before);
        assert!(service.backend.state.pending.is_none());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_preserves_a_process_that_returns_after_the_hint() {
        let (root, mut service, fake, _) = live_codex_fixture();
        let before = service.backend.state.environments.clone();
        let processes = std::mem::take(&mut fake.lock().unwrap().app_servers);
        let release = block_recovery(&mut service, &fake);
        fake.lock().unwrap().app_servers = processes.clone();
        release.send(()).unwrap();
        assert!(
            service
                .recover_next_environment(&mut None)
                .unwrap()
                .is_none()
        );
        assert_eq!(service.backend.state.environments, before);
        assert_eq!(fake.lock().unwrap().app_servers, processes);
        assert_eq!(
            fake.lock().unwrap().calls,
            ["service-detect", "recovery-observe"]
        );
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_discards_changed_bindings_and_concurrent_stop() {
        for change in [
            "profile",
            "generation",
            "readiness",
            "runtime",
            "resources",
            "storage",
            "drain",
            "pending",
            "physical-effect",
            "stop",
        ] {
            let (root, mut service, fake, activity) = live_codex_fixture();
            let release = block_recovery(&mut service, &fake);
            let id = Id::new("env-project-1").unwrap();
            if change == "stop" {
                let generation = service
                    .controller
                    .environment(&id)
                    .unwrap()
                    .environment_generation;
                let stopped = service
                    .handle(request(
                        RuntimeControllerOperation::StopEnvironment,
                        "stop-during-survey",
                        Some(generation),
                    ))
                    .unwrap();
                assert_eq!(stopped.running, Some(false));
            } else if change == "profile" {
                let mut recorded = service.controller.environment(&id).unwrap().clone();
                let mut profile = service
                    .controller
                    .profile(&recorded.profile_id)
                    .unwrap()
                    .clone();
                profile.generation += 1;
                recorded.profile_generation = profile.generation;
                service
                    .controller
                    .register_imported_environment(profile, recorded)
                    .unwrap();
            } else if change == "pending" || change == "physical-effect" {
                let environment = &service.backend.state.environments[&id];
                let request = request(
                    RuntimeControllerOperation::RestartEnvironment,
                    "operation-during-survey",
                    Some(environment.environment_generation),
                );
                if change == "pending" {
                    service.backend.state.pending = Some(PendingRuntimeMutation {
                        request,
                        realization_digest: environment.realization_digest.clone(),
                        environment_generation: environment.environment_generation + 1,
                        target_app_server_process_generation: environment
                            .readiness
                            .app_server_process_generation
                            + 1,
                        prior: environment.resources.clone(),
                        resources: None,
                        recovery_only: false,
                        codex_update: None,
                    });
                } else {
                    service.backend.state.physical_effect = Some(PhysicalEffectProgress {
                        operation_id: Id::new("effect-during-survey").unwrap(),
                        idempotency_key: request.idempotency_key,
                        resources: environment.resources.clone(),
                    });
                }
            } else {
                let environment = service.backend.state.environments.get_mut(&id).unwrap();
                match change {
                    "generation" => environment.environment_generation += 1,
                    "readiness" => environment.readiness.app_server_process_generation += 1,
                    "runtime" => {
                        let mut runtime = fake.lock().unwrap().codex_runtime.clone().unwrap();
                        runtime.release = "changed-release".to_owned();
                        environment.verified_runtime = Some(runtime);
                    }
                    "resources" => environment.resources.running = false,
                    "storage" => {
                        environment.resources.pending_storage_predecessor =
                            Some(Box::new(environment.resources.clone()))
                    }
                    "drain" => {
                        environment.codex_live.drain = Some(spacesuit_core::codex::DrainIdentity {
                            process: activity.process,
                            listener: spacesuit_core::codex::ProcessLifetime {
                                pid: 100,
                                start_time: 1,
                            },
                            proxies: Vec::new(),
                        })
                    }
                    _ => unreachable!(),
                }
            }
            let state = service.backend.state.environments.clone();
            let capability = service.capability_snapshot().unwrap();
            fake.lock().unwrap().calls.clear();
            release.send(()).unwrap();
            assert!(
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .is_none(),
                "{change}"
            );
            assert_eq!(service.backend.state.environments, state, "{change}");
            assert_eq!(
                service.capability_snapshot().unwrap(),
                capability,
                "{change}"
            );
            assert!(fake.lock().unwrap().calls.is_empty(), "{change}");
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_failed_service_inspection_is_not_process_absence() {
        let (root, mut service, fake, _) = live_codex_fixture();
        fake.lock().unwrap().recovery_service_failure = true;
        assert!(service.recover_next_environment(&mut None).is_err());
        assert_eq!(fake.lock().unwrap().calls, ["service-detect"]);
        assert!(service.backend.state.pending.is_none());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_observes_hub_while_pending_and_discards_changed_configuration() {
        use spacesuit_collaboration_protocol::Configuration;
        let (root, mut service, fake) = recovery_fixture(true);
        let project = Id::new("project-1").unwrap();
        let config = Configuration {
            enabled: true,
            ..Configuration::default()
        };
        let bundle = collaboration_bundle("current");
        service
            .configure_collaboration(&project, &Digest::of_text("first"), &config, Some(&bundle))
            .unwrap();
        let environment = service.backend.state.environments.values().next().unwrap();
        service.backend.state.pending = Some(PendingRuntimeMutation {
            request: request(
                RuntimeControllerOperation::RestartEnvironment,
                "pending-during-hub-observation",
                Some(environment.environment_generation),
            ),
            realization_digest: environment.realization_digest.clone(),
            environment_generation: environment.environment_generation + 1,
            target_app_server_process_generation: environment
                .readiness
                .app_server_process_generation
                + 1,
            prior: environment.resources.clone(),
            resources: None,
            recovery_only: false,
            codex_update: None,
        });
        service.backend.state.validate().unwrap();
        let (entered, waiting) = std::sync::mpsc::sync_channel(1);
        let (release, released) = std::sync::mpsc::sync_channel(1);
        {
            let mut state = fake.lock().unwrap();
            state.collaboration.configuration.as_mut().unwrap().enabled = false;
            state.collaboration.generation += 1;
            state.collaboration_gate = Some(RecoveryGate {
                entered,
                release: Arc::new(Mutex::new(released)),
            });
        }
        assert!(service.start_service_recovery(&mut None).unwrap().is_none());
        waiting
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        fake.lock().unwrap().collaboration_gate = None;
        service
            .configure_collaboration(
                &project,
                &Digest::of_text("replacement"),
                &config,
                Some(&bundle),
            )
            .unwrap();
        let current = deployment(&service);
        let payloads = fake.lock().unwrap().collaboration.payloads.len();
        release.send(()).unwrap();
        assert!(
            service
                .recover_next_environment(&mut None)
                .unwrap()
                .is_none()
        );
        assert_eq!(deployment(&service), current);
        assert_eq!(fake.lock().unwrap().collaboration.payloads.len(), payloads);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn service_recovery_reopens_uncertain_readiness_once_and_respects_a_concurrent_stop() {
        for stopped in [false, true] {
            let (root, mut service, fake) = recovery_fixture(false);
            let environment_id = Id::new("env-project-1").unwrap();
            let ownership = service
                .controller
                .environment(&environment_id)
                .unwrap()
                .ownership_fingerprint()
                .unwrap();
            {
                let mut state = fake.lock().unwrap();
                state.environments.values_mut().next().unwrap().running = true;
                state.ssh_failures_remaining = 2;
            }
            let receipt = service
                .recover_next_environment(&mut None)
                .unwrap()
                .unwrap();
            assert_eq!(
                receipt.error_code,
                Some(RuntimeControllerErrorCode::Uncertain)
            );
            let pending = service.backend.state.pending.as_ref().unwrap();
            assert!(pending.recovery_only);
            let key = pending.request.idempotency_key.clone();
            drop(service);
            if stopped {
                let mut state = fake.lock().unwrap();
                state.environments.values_mut().next().unwrap().running = false;
                state.app_servers.clear();
            }
            let mut service = open_recovery_service(&root, &fake);
            let receipt = service
                .start_protection_observation(&mut None)
                .unwrap()
                .unwrap();
            assert_eq!(receipt.idempotency_key, key);
            assert_eq!(
                receipt.outcome,
                if stopped {
                    RuntimeControllerOutcome::Failed
                } else {
                    RuntimeControllerOutcome::Restarted
                }
            );
            assert!(service.backend.state.pending.is_none());
            let followup = service.recover_next_environment(&mut None).unwrap();
            if stopped {
                // The failed repair retained the old logical running state.
                // Accept the current stopped observation without another effect.
                let followup = followup.unwrap();
                assert_eq!(followup.outcome, RuntimeControllerOutcome::Observed);
                assert_eq!(followup.running, Some(false));
                assert_eq!(followup.environment_generation, Some(1));
                assert_eq!(followup.app_server_process_generation, Some(3));
                assert_eq!(followup.ownership_fingerprint, Some(ownership));
                assert_eq!(followup.error_code, None);
                assert!(
                    !service
                        .controller
                        .environment(&environment_id)
                        .unwrap()
                        .running
                );
            } else {
                assert!(followup.is_none());
            }
            assert!(
                service
                    .recover_next_environment(&mut None)
                    .unwrap()
                    .is_none()
            );
            let state = fake.lock().unwrap();
            assert!(
                !state
                    .calls
                    .iter()
                    .any(|call| matches!(*call, "start" | "stop"))
            );
            assert_eq!(
                state
                    .calls
                    .iter()
                    .filter(|call| **call == "start-app")
                    .count(),
                1
            );
            assert_eq!(
                state.environments.values().next().unwrap().running,
                !stopped
            );
            drop(state);
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_rejects_missing_foreign_and_restricted_compute_before_effects() {
        for case in ["missing", "foreign", "restricted"] {
            let (root, mut service, fake) = recovery_fixture(true);
            {
                let mut state = fake.lock().unwrap();
                match case {
                    "missing" => state.environments.clear(),
                    "foreign" => {
                        state.environments.values_mut().next().unwrap().owner_id =
                            Id::new("other-project").unwrap()
                    }
                    "restricted" => {
                        state
                            .environments
                            .values_mut()
                            .next()
                            .unwrap()
                            .network_access = DockerNetworkAccess::Isolated
                    }
                    _ => unreachable!(),
                }
            }
            let recovered = service.recover_next_environment(&mut None);
            if case == "missing" {
                assert!(recovered.unwrap().is_none());
            } else {
                assert!(recovered.is_err(), "{case}");
            }
            assert!(service.backend.state.pending.is_none());
            assert!(
                fake.lock()
                    .unwrap()
                    .calls
                    .iter()
                    .all(|call| matches!(*call, "service-detect" | "recovery-observe"))
            );
            drop(service);
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn service_recovery_identity_is_private() {
        let (root, mut service, fake) = recovery_fixture(false);
        fake.lock()
            .unwrap()
            .environments
            .values_mut()
            .next()
            .unwrap()
            .running = true;
        let observe = observation_request(
            &profile(&target(), &fake_resources(&target(), false)),
            &Id::new("env-project-1").unwrap(),
        )
        .unwrap();
        assert_eq!(
            service.handle(observe.clone()).unwrap().outcome,
            RuntimeControllerOutcome::Observed
        );
        fake.lock().unwrap().calls.clear();
        let recovery = request(
            RuntimeControllerOperation::RestartEnvironment,
            "service-recovery-private",
            Some(1),
        );
        assert!(service.handle(recovery.clone()).is_err());
        assert!(
            service
                .handle_remote(RuntimeControllerRemoteRequest::Retained(recovery.clone()))
                .is_err()
        );
        assert!(fake.lock().unwrap().calls.is_empty());
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remote_only_readiness_preserves_exact_key_and_network_boundaries() {
        let mut resources = fake_resources(&target(), false);
        let original = readiness(&resources, 3);
        let encoded = serde_json::to_value(&original).unwrap();
        assert!(encoded["radioAuthorizedPublicKey"].is_string());
        assert_eq!(
            serde_json::from_value::<EnvironmentReadinessRegistration>(encoded).unwrap(),
            original
        );
        let mut remote_only = original.clone();
        remote_only.radio_authorized_public_key = None;
        assert!(remote_only.validate_for_resources(&resources).is_err());
        resources.private_control_ingress = None;
        remote_only.validate_for_resources(&resources).unwrap();
        let encoded = serde_json::to_value(&remote_only).unwrap();
        assert!(encoded.get("radioAuthorizedPublicKey").is_none());
        assert_eq!(
            serde_json::from_value::<EnvironmentReadinessRegistration>(encoded).unwrap(),
            remote_only
        );
        for key in [
            original.desktop_authorized_public_key.unwrap(),
            original.ssh_host_public_key,
            "invalid".to_owned(),
        ] {
            remote_only.radio_authorized_public_key = Some(key);
            assert!(remote_only.validate().is_err());
        }
    }

    #[test]
    fn local_unregistration_resumes_after_backend_commit_and_preserves_other_environments() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-unregister-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let first = fake_resources(&target, false);
        let second = fake_resources_for(&target, "env-project-2", "imported-environment-2", false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([
                (first.environment_id.clone(), first.clone()),
                (second.environment_id.clone(), second.clone()),
            ]),
            ..FakeDockerState::default()
        }));
        let reopen = || RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend: SharedRuntimeBackend::open_with_provider(
                root.join("docker"),
                target.clone(),
                Box::new(FakeDockerLifecycle {
                    state: Arc::clone(&fake),
                }),
            )
            .unwrap(),
        };
        let mut service = reopen();
        register_native_project(&mut service, &root);
        let mut first_realization = realization(&target, &first);
        first_realization.profile_generation = 2;
        let mut first_profile = profile(&target, &first);
        first_profile.generation = 2;
        first_profile.realization_digest = first_realization.digest().unwrap();
        let first_fences = unregistration_fences("profile-1", 2, 2);
        service
            .import_environment(
                first_profile,
                first_realization,
                2,
                readiness(&first, 1),
                first.clone(),
            )
            .unwrap();

        let mut second_realization = realization(&target, &second);
        second_realization.profile_id = Id::new("profile-2").unwrap();
        second_realization.plan = test_plan("resolved-project-plan-2");
        second_realization.plan_fingerprint = second_realization.plan.fingerprint().clone();
        let mut second_profile = profile(&target, &second);
        second_profile.profile_id = second_realization.profile_id.clone();
        second_profile.realization_digest = second_realization.digest().unwrap();
        service
            .import_environment(
                second_profile,
                second_realization,
                1,
                readiness_for(&second, 1, 7, 22023),
                second.clone(),
            )
            .unwrap();

        // TC-CON-HOST-CONTROL-002: retained receipts belong to the same exact
        // registration and must survive the cut until its retry completes.
        for (resources, generation) in [(&first, 2), (&second, 1)] {
            let mut stop = request(
                RuntimeControllerOperation::StopEnvironment,
                resources.environment_id.as_str(),
                Some(generation),
            );
            stop.environment_id = resources.environment_id.clone();
            stop.profile_generation = Some(generation);
            assert_eq!(
                service.handle(stop).unwrap().outcome,
                RuntimeControllerOutcome::StoppedRetained
            );
        }
        let read_controller = || {
            serde_json::from_slice::<serde_json::Value>(
                &fs::read(root.join("controller/controller-state.json")).unwrap(),
            )
            .unwrap()
        };
        let before = read_controller();
        let compute_calls = fake.lock().unwrap().calls.clone();
        assert_eq!(before["receipts"].as_object().unwrap().len(), 2);
        assert!(
            before["receipts"]
                .get(first.environment_id.as_str())
                .is_some()
        );

        // Simulate losing the process after the real backend store commit but
        // before the Controller store retirement. Do not synthesize state files.
        assert!(
            service
                .backend
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &first.owner_id,
                    &first.environment_id,
                    &Id::new("profile-1").unwrap(),
                    2,
                    2,
                )
                .unwrap()
        );
        drop(service);
        let mut service = reopen();
        assert!(
            !service
                .backend
                .state
                .environments
                .contains_key(&first.environment_id)
        );
        assert!(
            service
                .controller
                .environment(&first.environment_id)
                .is_some()
        );
        assert_eq!(read_controller(), before);

        let state_paths = [
            root.join("docker/docker-runtime-state.json"),
            root.join("controller/controller-state.json"),
            root.join("controller/controller-journal.jsonl"),
        ];
        let snapshots = state_paths.each_ref().map(|path| fs::read(path).unwrap());
        for (runtime, project, fences) in [
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-1", 1, 2),
            ),
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-1", 2, 1),
            ),
            (
                "runtime-1",
                "project-1",
                unregistration_fences("profile-2", 2, 2),
            ),
            ("foreign-runtime", "project-1", first_fences.clone()),
            ("runtime-1", "foreign-project", first_fences.clone()),
        ] {
            assert!(
                service
                    .unregister_environment(
                        &Id::new(runtime).unwrap(),
                        &Id::new(project).unwrap(),
                        &first.environment_id,
                        &fences,
                    )
                    .is_err()
            );
            assert_eq!(
                state_paths.each_ref().map(|path| fs::read(path).unwrap()),
                snapshots
            );
        }

        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &first.environment_id,
                    &first_fences,
                )
                .unwrap()
        );
        assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].environment_id,
            second.environment_id
        );
        assert_eq!(service.backend.state.environments.len(), 1);
        assert_eq!(service.backend.state.realizations.len(), 1);

        drop(service);
        let mut service = reopen();
        let after = read_controller();
        assert!(
            service
                .controller
                .environment(&first.environment_id)
                .is_none()
        );
        assert!(
            service
                .controller
                .profile(&Id::new("profile-1").unwrap())
                .is_none()
        );
        assert!(
            after["receipts"]
                .get(first.environment_id.as_str())
                .is_none()
        );
        for field in ["environments", "receipts"] {
            assert_eq!(
                after[field][second.environment_id.as_str()],
                before[field][second.environment_id.as_str()]
            );
        }
        assert_eq!(
            after["profiles"]["profile-2"],
            before["profiles"]["profile-2"]
        );
        assert_eq!(fs::read(&state_paths[0]).unwrap(), snapshots[0]);
        let finalized = state_paths.each_ref().map(|path| fs::read(path).unwrap());

        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &first.environment_id,
                    &first_fences,
                )
                .unwrap()
        );
        assert_eq!(
            state_paths.each_ref().map(|path| fs::read(path).unwrap()),
            finalized
        );
        assert_eq!(fake.lock().unwrap().calls, compute_calls);
        assert_eq!(fake.lock().unwrap().environments.len(), 2);
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &second.environment_id,
                    &unregistration_fences("profile-2", 1, 2),
                )
                .is_err()
        );
        assert_eq!(service.capability_snapshot().unwrap().environments.len(), 1);
        drop(service);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unregistration_recovers_a_backend_first_replacement_import() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-replacement-cleanup-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        service
            .import_environment(
                profile(&target, &resources),
                realization(&target, &resources),
                1,
                readiness(&resources, 1),
                resources.clone(),
            )
            .unwrap();

        let mut next_realization = realization(&target, &resources);
        next_realization.profile_generation = 2;
        next_realization.plan = test_plan("resolved-project-plan-2");
        next_realization.plan_fingerprint = next_realization.plan.fingerprint().clone();
        let mut next_profile = profile(&target, &resources);
        next_profile.generation = 2;
        next_profile.realization_digest = next_realization.digest().unwrap();
        service
            .backend
            .import_environment(
                &next_profile,
                next_realization,
                1,
                readiness(&resources, 1),
                resources.clone(),
                None,
            )
            .unwrap();

        assert_eq!(
            service
                .controller
                .environment(&resources.environment_id)
                .unwrap()
                .profile_generation,
            1
        );
        assert_eq!(
            service
                .backend
                .environment_unregistration_fence(&resources.environment_id)
                .unwrap()
                .unwrap()
                .profile_generation,
            2
        );
        let fences = ControllerUnregistrationFences {
            previous: Some(ControllerEnvironmentFence {
                profile_id: Id::new("profile-1").unwrap(),
                profile_generation: 1,
                environment_generation: 1,
            }),
            current: ControllerEnvironmentFence {
                profile_id: Id::new("profile-1").unwrap(),
                profile_generation: 2,
                environment_generation: 1,
            },
        };
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        assert!(
            service
                .controller
                .environment(&resources.environment_id)
                .is_none()
        );
        assert!(service.backend.state.environments.is_empty());
        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unregistration_recovers_a_backend_first_initial_import() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-initial-cleanup-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle { state: fake }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        let initial_profile = profile(&target, &resources);
        service
            .backend
            .import_environment(
                &initial_profile,
                realization(&target, &resources),
                1,
                readiness(&resources, 1),
                resources.clone(),
                None,
            )
            .unwrap();

        assert!(
            service
                .controller
                .environment(&resources.environment_id)
                .is_none()
        );
        let fences = unregistration_fences("profile-1", 1, 1);
        assert!(
            service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        assert!(service.backend.state.environments.is_empty());
        assert!(
            !service
                .unregister_environment(
                    &Id::new("runtime-1").unwrap(),
                    &Id::new("project-1").unwrap(),
                    &resources.environment_id,
                    &fences,
                )
                .unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn controller_admin_unregistration_has_a_closed_typed_wire_contract() {
        let request = ControllerAdminRequest::UnregisterEnvironment {
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            fences: unregistration_fences("profile-1", 3, 4),
        };
        let encoded = serde_json::to_value(&request).unwrap();
        assert_eq!(encoded["kind"], "unregister-environment");
        assert_eq!(encoded["fences"]["current"]["profileId"], "profile-1");
        assert_eq!(encoded["fences"]["current"]["profileGeneration"], 3);
        assert_eq!(encoded["fences"]["current"]["environmentGeneration"], 4);
        assert!(serde_json::from_value::<ControllerAdminRequest>(encoded.clone()).is_ok());
        let mut missing_profile_fence = encoded.clone();
        missing_profile_fence["fences"]["current"]
            .as_object_mut()
            .unwrap()
            .remove("profileGeneration");
        assert!(serde_json::from_value::<ControllerAdminRequest>(missing_profile_fence).is_err());
        let mut crossed = encoded;
        crossed["unknownField"] = serde_json::json!(true);
        assert!(serde_json::from_value::<ControllerAdminRequest>(crossed).is_err());

        let response = ControllerAdminResponse::Unregistered {
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            environment_id: Id::new("environment-1").unwrap(),
            fences: unregistration_fences("profile-1", 3, 4),
            removed: true,
        };
        let encoded = serde_json::to_value(response).unwrap();
        assert_eq!(encoded["fences"]["current"]["profileId"], "profile-1");
        assert_eq!(encoded["fences"]["current"]["profileGeneration"], 3);
        assert!(serde_json::from_value::<ControllerAdminResponse>(encoded).is_ok());
    }

    #[test]
    fn local_import_preserves_compute_ownership_through_readiness_successors() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-successor-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let first_resources = fake_resources(&target, false);
        let first_readiness = readiness(&first_resources, 1);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(
                first_resources.environment_id.clone(),
                first_resources.clone(),
            )]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        service
            .import_environment(
                profile(&target, &first_resources),
                realization(&target, &first_resources),
                1,
                first_readiness.clone(),
                first_resources.clone(),
            )
            .unwrap();

        let mut replacement = first_resources.clone();
        replacement.container_name = "replacement-environment".to_owned();
        replacement.compute_instance_id = Some(Id::new("replacement-compute").unwrap());
        replacement.container_ownership.resource_id = Id::new("replacement-environment").unwrap();
        replacement.container_ownership.receipt_digest =
            Digest::of_text("replacement-environment-receipt");
        let mut successor_readiness = first_readiness;
        successor_readiness.app_server_process_generation = 2;
        successor_readiness.app_server_runtime_digest = Digest::of_text("codex-runtime-2");
        successor_readiness.ssh_endpoint.host_port = 22023;
        successor_readiness.radio_authorized_public_key = Some(public_key(9));

        let successor_contract = |resources: &DockerResourceSet, generation| {
            let mut realization = realization(&target, resources);
            realization.profile_generation = generation;
            realization.plan = test_plan(&format!("resolved-project-plan-{generation}"));
            realization.plan_fingerprint = realization.plan.fingerprint().clone();
            let mut profile = profile(&target, resources);
            profile.generation = generation;
            profile.realization_digest = realization.digest().unwrap();
            (profile, realization)
        };

        let mut drifted = replacement.clone();
        drifted.volume_ownership.as_mut().unwrap().receipt_digest =
            Digest::of_text("crossed-workspace");
        fake.lock()
            .unwrap()
            .environments
            .insert(drifted.environment_id.clone(), drifted.clone());
        let (drifted_profile, drifted_realization) = successor_contract(&drifted, 2);
        assert!(
            service
                .import_environment(
                    drifted_profile,
                    drifted_realization,
                    2,
                    successor_readiness.clone(),
                    drifted,
                )
                .is_err()
        );
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].environment_generation,
            1
        );

        fake.lock()
            .unwrap()
            .environments
            .insert(replacement.environment_id.clone(), replacement.clone());
        let (successor_profile, successor_realization) = successor_contract(&replacement, 2);
        service
            .import_environment(
                successor_profile,
                successor_realization,
                2,
                successor_readiness.clone(),
                replacement.clone(),
            )
            .unwrap();
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.environments[0].profile_generation, 2);
        assert_eq!(capability.environments[0].environment_generation, 2);
        assert_eq!(capability.environments[0].app_server_process_generation, 2);
        assert_eq!(service.backend.state.realizations.len(), 1);

        let mut refreshed_readiness = successor_readiness;
        refreshed_readiness.radio_authorized_public_key = Some(public_key(10));
        let (refreshed_profile, refreshed_realization) = successor_contract(&replacement, 3);

        let mut crossed_readiness = refreshed_readiness.clone();
        crossed_readiness.app_server_instance_id = Id::new("crossed-app-server").unwrap();
        assert!(
            service
                .import_environment(
                    refreshed_profile.clone(),
                    refreshed_realization.clone(),
                    2,
                    crossed_readiness,
                    replacement.clone(),
                )
                .is_err()
        );

        let mut drifted_resources = replacement.clone();
        drifted_resources
            .runtime_resources
            .as_mut()
            .unwrap()
            .cpu_milli = 2_000;
        fake.lock().unwrap().environments.insert(
            drifted_resources.environment_id.clone(),
            drifted_resources.clone(),
        );
        let (drifted_profile, drifted_realization) = successor_contract(&drifted_resources, 3);
        assert!(
            service
                .import_environment(
                    drifted_profile,
                    drifted_realization,
                    2,
                    refreshed_readiness.clone(),
                    drifted_resources,
                )
                .is_err()
        );

        fake.lock()
            .unwrap()
            .environments
            .insert(replacement.environment_id.clone(), replacement.clone());
        service
            .import_environment(
                refreshed_profile,
                refreshed_realization,
                2,
                refreshed_readiness.clone(),
                replacement,
            )
            .unwrap();
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.environments[0].profile_generation, 3);
        assert_eq!(capability.environments[0].environment_generation, 2);
        assert_eq!(capability.environments[0].app_server_process_generation, 2);
        assert_eq!(
            service
                .backend
                .state
                .environments
                .get(&Id::new("env-project-1").unwrap())
                .unwrap()
                .readiness
                .radio_authorized_public_key,
            refreshed_readiness.radio_authorized_public_key
        );
        assert_eq!(service.backend.state.realizations.len(), 1);

        let runtime_id = Id::new("runtime-1").unwrap();
        let project_id = Id::new("project-1").unwrap();
        let environment_id = Id::new("env-project-1").unwrap();
        let profile_id = Id::new("profile-1").unwrap();
        assert!(
            service
                .controller
                .validate_imported_environment_unregistration(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &profile_id,
                    2,
                    2,
                )
                .is_err()
        );
        assert!(
            service
                .backend
                .validate_environment_unregistration(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &profile_id,
                    2,
                    2,
                )
                .is_err()
        );
        assert!(
            service
                .unregister_environment(
                    &runtime_id,
                    &project_id,
                    &environment_id,
                    &ControllerUnregistrationFences {
                        previous: None,
                        current: ControllerEnvironmentFence {
                            profile_id: profile_id.clone(),
                            profile_generation: 2,
                            environment_generation: 2,
                        },
                    },
                )
                .is_err()
        );
        assert_eq!(
            service.capability_snapshot().unwrap().environments[0].profile_generation,
            3
        );
        assert_eq!(service.backend.state.environments.len(), 1);
        assert_eq!(service.backend.state.realizations.len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retained_restart_is_idempotent_and_fails_closed_on_missing_or_drifted_compute() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-journey-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let imported_resources = fake_resources(&target, false);
        let realization = realization(&target, &imported_resources);
        let readiness = readiness(&imported_resources, 3);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(
                imported_resources.environment_id.clone(),
                imported_resources.clone(),
            )]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        service
            .import_environment(
                profile(&target, &imported_resources),
                realization,
                1,
                readiness,
                imported_resources,
            )
            .unwrap();
        assert_eq!(service.backend.state.realizations.len(), 1);
        assert_eq!(service.backend.state.environments.len(), 1);
        let capability = service.capability_snapshot().unwrap();
        assert_eq!(capability.runtime_id, Id::new("runtime-1").unwrap());
        assert_eq!(capability.environments.len(), 1);
        assert_eq!(
            capability.environments[0].environment_id,
            Id::new("env-project-1").unwrap()
        );
        assert_eq!(capability.environments[0].profile_generation, 1);
        assert_eq!(capability.environments[0].environment_generation, 1);
        assert_eq!(capability.environments[0].app_server_process_generation, 3);
        assert!(!capability.environments[0].running);

        let restart = request(
            RuntimeControllerOperation::RestartEnvironment,
            "restart-1",
            Some(1),
        );
        let restarted = service.handle(restart.clone()).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(2));
        assert_eq!(restarted.app_server_process_generation, Some(4));
        assert_eq!(service.handle(restart).unwrap(), restarted);

        let stopped = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "stop-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.environment_generation, Some(2));

        fake.lock().unwrap().fail_next_inspect = true;
        let missing = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-missing-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(missing.outcome, RuntimeControllerOutcome::Failed);

        let mut foreign = fake
            .lock()
            .unwrap()
            .environments
            .get(&Id::new("env-project-1").unwrap())
            .cloned()
            .unwrap();
        foreign.container_ownership.resource_id = Id::new("foreign-primary").unwrap();
        fake.lock()
            .unwrap()
            .environments
            .insert(Id::new("env-project-1").unwrap(), foreign);
        let drifted = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-drifted-1",
                Some(2),
            ))
            .unwrap();
        assert_eq!(drifted.outcome, RuntimeControllerOutcome::Failed);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn strong_network_restart_is_rejected_before_provider_mutation() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-strong-restart-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let mut resources = fake_resources(&target, true);
        resources.network_access = DockerNetworkAccess::Isolated;
        let readiness = readiness(&resources, 3);
        let app_server = fake_app_server(
            &readiness.app_server_request(resources.clone(), 3).unwrap(),
            true,
        );
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            app_servers: BTreeMap::from([(resources.environment_id.clone(), app_server)]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        let strong_profile = profile(&target, &resources);
        service
            .import_environment(
                strong_profile.clone(),
                realization(&target, &resources),
                1,
                readiness,
                resources,
            )
            .unwrap();
        fake.lock().unwrap().calls.clear();

        let recorded = service
            .controller
            .environment(&Id::new("env-project-1").unwrap())
            .unwrap()
            .clone();
        let failure = service
            .backend
            .restart(
                &strong_profile,
                &recorded,
                &request(
                    RuntimeControllerOperation::RestartEnvironment,
                    "strong-provider-restart-1",
                    Some(1),
                ),
            )
            .unwrap_err();
        assert!(!failure.retryable);
        assert!(!failure.may_have_mutated);
        assert!(service.backend.state.pending.is_none());
        assert!(fake.lock().unwrap().calls.is_empty());

        let receipt = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "strong-controller-restart-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(receipt.outcome, RuntimeControllerOutcome::Failed);
        assert!(
            service
                .recover_next_environment(&mut None)
                .unwrap()
                .is_none()
        );
        let state = fake.lock().unwrap();
        assert!(state.calls.is_empty());
        assert!(
            state
                .environments
                .get(&Id::new("env-project-1").unwrap())
                .unwrap()
                .running
        );
        drop(state);

        let observed = service
            .handle(
                observation_request(&strong_profile, &Id::new("env-project-1").unwrap()).unwrap(),
            )
            .unwrap();
        assert_eq!(observed.outcome, RuntimeControllerOutcome::Observed);
        assert_eq!(observed.running, Some(true));
        let stopped = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "strong-stop-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.running, Some(false));
        let capability = service.capability_snapshot().unwrap();
        assert!(!capability.environments[0].running);
        assert!(!capability.environments[0].restart_supported);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn same_project_environments_keep_independent_docker_resources_and_lifecycle() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-multiple-environments-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();

        let first_resources =
            fake_resources_for(&target, "env-project-1", "imported-environment-1", false);
        let second_resources =
            fake_resources_for(&target, "env-project-2", "imported-environment-2", false);
        let first_realization = realization(&target, &first_resources);
        let first_profile = profile(&target, &first_resources);
        let mut second_realization = realization(&target, &second_resources);
        second_realization.profile_id = Id::new("profile-2").unwrap();
        let mut second_profile = profile(&target, &second_resources);
        second_profile.profile_id = second_realization.profile_id.clone();
        second_profile.realization_digest = second_realization.digest().unwrap();
        let first_readiness = readiness_for(&first_resources, 3, 1, 22022);
        let second_readiness = readiness_for(&second_resources, 5, 4, 22023);
        assert_ne!(
            first_resources.container_name,
            second_resources.container_name
        );
        assert_ne!(first_resources.volume_name, second_resources.volume_name);
        assert_ne!(
            first_resources.codex_session_volume_name,
            second_resources.codex_session_volume_name
        );
        assert_ne!(first_readiness.ssh_endpoint, second_readiness.ssh_endpoint);

        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([
                (
                    first_resources.environment_id.clone(),
                    first_resources.clone(),
                ),
                (
                    second_resources.environment_id.clone(),
                    second_resources.clone(),
                ),
            ]),
            ..FakeDockerState::default()
        }));
        let backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target,
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = RuntimeControllerService {
            projects: BTreeMap::new(),
            package_worker: crate::codex_preparation::PackageWorker::default(),
            live_worker: crate::codex_live_update::Worker::default(),
            recovery_worker: None,
            protection_worker: None,
            controller: RuntimeController::open(
                root.join("controller"),
                Id::new("runtime-1").unwrap(),
                RuntimeControllerQuota {
                    max_environments: 2,
                    max_running_environments: 2,
                },
            )
            .unwrap(),
            backend,
        };
        register_native_project(&mut service, &root);
        service
            .import_environment(
                first_profile,
                first_realization,
                1,
                first_readiness,
                first_resources.clone(),
            )
            .unwrap();
        service
            .import_environment(
                second_profile,
                second_realization,
                1,
                second_readiness,
                second_resources.clone(),
            )
            .unwrap();
        let mut cursor = None;
        for expected in [
            &first_resources.environment_id,
            &second_resources.environment_id,
            &first_resources.environment_id,
        ] {
            let (captured, immediate) = service.prepare_environment_recovery(&mut cursor).unwrap();
            assert!(immediate.is_none());
            assert_eq!(&captured.unwrap().recorded.environment_id, expected);
        }
        let third_resources = fake_resources_for(
            &service.backend.state.target,
            "env-project-3",
            "imported-environment-3",
            false,
        );
        let mut third_realization = realization(&service.backend.state.target, &third_resources);
        third_realization.profile_id = Id::new("profile-3").unwrap();
        let mut third_profile = profile(&service.backend.state.target, &third_resources);
        third_profile.profile_id = third_realization.profile_id.clone();
        third_profile.realization_digest = third_realization.digest().unwrap();
        assert!(
            service
                .import_environment(
                    third_profile,
                    third_realization,
                    1,
                    readiness_for(&third_resources, 7, 7, 22024),
                    third_resources,
                )
                .is_err()
        );
        assert_eq!(service.backend.state.environments.len(), 2);
        assert_eq!(service.backend.state.realizations.len(), 2);

        let mut restart_second = request(
            RuntimeControllerOperation::RestartEnvironment,
            "restart-environment-2",
            Some(1),
        );
        restart_second.environment_id = second_resources.environment_id.clone();
        let restarted = service.handle(restart_second).unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_id, second_resources.environment_id);
        assert_eq!(restarted.environment_generation, Some(2));
        let state = fake.lock().unwrap();
        assert!(
            state
                .environments
                .get(&second_resources.environment_id)
                .unwrap()
                .running
        );
        assert!(
            !state
                .environments
                .get(&first_resources.environment_id)
                .unwrap()
                .running
        );
        drop(state);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn readiness_accepts_service_dns_without_changing_docker_endpoint_authority() {
        // WP-026: the shared readiness record carries the Kubernetes Service
        // name; the physical provider still verifies its own exact endpoint.
        let resources = fake_resources(&target(), true);
        let mut registration = readiness(&resources, 7);
        for host in ["127.0.0.1", "::1", "session.spacesuit-workload.svc"] {
            registration.ssh_endpoint.host_address = host.into();
            registration.validate().unwrap();
        }
        assert!(registration.validate_for_resources(&resources).is_err());
        registration.ssh_endpoint.host_address = "192.0.2.1".into();
        assert!(registration.validate_for_resources(&resources).is_err());
        registration.ssh_endpoint.host_address = "127.0.0.1".into();
        registration.validate_for_resources(&resources).unwrap();
        for host in ["", "session name", "*.spacesuit-workload.svc", "host:2222"] {
            registration.ssh_endpoint.host_address = host.into();
            assert!(registration.validate().is_err());
        }
    }

    #[test]
    fn readiness_accepts_only_the_supported_network_topologies() {
        let target = target();
        let default_allow = fake_resources(&target, true);
        let readiness = readiness(&default_allow, 7);
        readiness.validate_for_resources(&default_allow).unwrap();

        let mut strong = default_allow.clone();
        strong.network_access = DockerNetworkAccess::Isolated;
        readiness.validate_for_resources(&strong).unwrap();

        let mut incomplete_strong = strong.clone();
        incomplete_strong.private_control_ingress = None;
        assert!(
            readiness
                .validate_for_resources(&incomplete_strong)
                .is_err()
        );

        let mut incomplete_default_allow = default_allow;
        incomplete_default_allow.network_name = None;
        assert!(
            readiness
                .validate_for_resources(&incomplete_default_allow)
                .is_err()
        );
    }

    #[test]
    fn failed_directory_sync_retains_the_previous_backend_snapshot() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-state-sync-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        let (store, state) =
            RuntimeBackendStore::open::<DockerResourceSet>(&root, target.clone()).unwrap();
        store.save(&state).unwrap();
        let state_path = root.join("docker-runtime-state.json");
        let original = fs::read(&state_path).unwrap();

        assert!(
            store
                .save_with_directory_sync(&state, |_| {
                    Err(HostControlError::backend_failure(false))
                })
                .is_err()
        );
        let backup = state_path.with_extension("json.previous");
        assert!(state_path.is_file());
        assert_eq!(fs::read(&backup).unwrap(), original);

        fs::remove_file(&state_path).unwrap();
        drop(store);
        let (reopened, recovered) =
            RuntimeBackendStore::open::<DockerResourceSet>(&root, target).unwrap();
        assert_eq!(serde_json::to_vec(&recovered).unwrap(), original);
        drop(reopened);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn registration_persists_only_public_exact_readiness() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-registration-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let resources = fake_resources(&target, false);
        let readiness = readiness(&resources, 7);
        let fake = Arc::new(Mutex::new(FakeDockerState {
            environments: BTreeMap::from([(resources.environment_id.clone(), resources.clone())]),
            ..FakeDockerState::default()
        }));
        let mut backend = SharedRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let project = native_project(
            &root,
            RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
        );
        ensure_private_directory(&root.join("docker/projects")).unwrap();
        crate::project::write(&root.join("docker/projects/project-1.json"), &project).unwrap();
        backend
            .import_environment(
                &profile(&target, &resources),
                realization(&target, &resources),
                1,
                readiness.clone(),
                resources.clone(),
                None,
            )
            .unwrap();
        let persisted = fs::read_to_string(root.join("docker/docker-runtime-state.json")).unwrap();
        assert!(persisted.contains("\"appServerProcessGeneration\":7"));
        assert!(persisted.contains(&readiness.ssh_host_public_key));
        assert!(persisted.contains(readiness.desktop_authorized_public_key.as_deref().unwrap()));
        assert!(persisted.contains(readiness.radio_authorized_public_key.as_deref().unwrap()));
        assert!(!persisted.contains("\"pid\""));
        assert!(!persisted.contains("socketPath"));
        assert!(!persisted.contains("privateKey"));
        assert!(!persisted.contains("command"));
        fs::remove_dir_all(root).unwrap();
    }
}
