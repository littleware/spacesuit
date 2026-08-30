use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use spacesuit_core::{
    backend::{Provider, ProviderFailure, ProviderRequest, ProviderResponse, ProviderStatus},
    configuration::Digest,
    environment::ResourceLimits,
    host_control::{HostControlError, Id},
    runtime_control::{
        RegisteredEnvironmentProfile, RuntimeBackend, RuntimeBackendFailure, RuntimeController,
        RuntimeControllerControlFailure, RuntimeControllerOperation, RuntimeControllerQuota,
        RuntimeControllerReceipt, RuntimeControllerRequest, RuntimeEnvironmentObservation,
        RuntimeEnvironmentRecord,
    },
    workspace::{
        GitRemote, GitRemoteKind, PreparedWorkspace, RemoteWorkspaceIntent, WorkspaceRef,
        WorkspaceRefKind,
    },
};

use crate::{
    ContainerImage, DockerEngineAuthorityRequest, DockerFoundationProvider,
    DockerFoundationRequest, DockerFoundationResponse, DockerNetworkAccess, DockerResourceSet,
    DockerRuntimeSecurityIntent, DockerTarget, EnsureWorkspaceRequest,
};

pub const DOCKER_RUNTIME_BACKEND_KIND: &str = "docker-v1";
pub const DOCKER_RUNTIME_REALIZATION_VERSION: &str = "1.0.0";

const BACKEND_STATE_VERSION: &str = "1.0.0";
const MAX_BACKEND_STATE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_REALIZATIONS: usize = 256;
const MAX_ENVIRONMENTS: usize = 4_096;

/// A locally registered repository selector. Remote controller requests can
/// choose only an allowed ref; they cannot replace this repository.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockerRegisteredRepository {
    PublicHttps {
        url: String,
        shallow: bool,
        depth: u32,
        submodules: bool,
        lfs: bool,
    },
}

impl DockerRegisteredRepository {
    fn workspace(
        &self,
        environment_id: &Id,
        approved_ref: Option<&str>,
    ) -> Result<PreparedWorkspace, HostControlError> {
        let (url, shallow, depth, submodules, lfs) = match self {
            Self::PublicHttps {
                url,
                shallow,
                depth,
                submodules,
                lfs,
            } => (url, *shallow, *depth, *submodules, *lfs),
        };
        let remote = GitRemote::parse(GitRemoteKind::Https, url.clone())
            .map_err(|_| HostControlError::invalid("registered Docker repository is invalid"))?;
        let reference = approved_ref.map(parse_approved_ref).transpose()?;
        let intent = RemoteWorkspaceIntent::new(
            environment_id.as_str(),
            remote,
            None,
            reference,
            submodules,
            lfs,
        )
        .and_then(|intent| intent.with_clone_depth(shallow, depth))
        .map_err(|_| HostControlError::invalid("registered Docker workspace is invalid"))?;
        Ok(PreparedWorkspace::Remote(intent))
    }

    fn validate(&self) -> Result<(), HostControlError> {
        match self {
            Self::PublicHttps { url, depth, .. } => {
                GitRemote::parse(GitRemoteKind::Https, url.clone()).map_err(|_| {
                    HostControlError::invalid("registered Docker repository is invalid")
                })?;
                if *depth == 0 {
                    return Err(HostControlError::invalid(
                        "registered Docker clone depth must be positive",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Fixed resource values used when a registered launch omits an override.
/// Process and storage limits are never remotely changeable.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRegisteredResourceDefaults {
    pub cpu_milli: u64,
    pub memory_bytes: u64,
    pub process_limit: u64,
    pub storage_bytes: u64,
}

impl DockerRegisteredResourceDefaults {
    fn validate(&self) -> Result<(), HostControlError> {
        if self.cpu_milli == 0
            || self.memory_bytes == 0
            || self.process_limit == 0
            || self.storage_bytes == 0
        {
            Err(HostControlError::invalid(
                "registered Docker resource defaults must be positive",
            ))
        } else {
            Ok(())
        }
    }

    fn resolve(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<ResourceLimits, HostControlError> {
        let mut cpu_milli = self.cpu_milli;
        let mut memory_bytes = self.memory_bytes;
        if let Some(overrides) = &request.resources {
            if overrides.gpu_enabled == Some(true) {
                return Err(HostControlError::invalid(
                    "this registered Docker realization does not authorize a GPU",
                ));
            }
            if let Some(cpus) = overrides.cpus {
                let milli = (cpus * 1_000.0).ceil();
                if !milli.is_finite() || milli <= 0.0 || milli > u64::MAX as f64 {
                    return Err(HostControlError::invalid(
                        "Docker CPU override cannot be represented exactly",
                    ));
                }
                cpu_milli = milli as u64;
            }
            if let Some(memory) = overrides.memory_bytes {
                memory_bytes = memory;
            }
        }
        Ok(ResourceLimits {
            cpu_milli,
            memory_bytes,
            process_limit: self.process_limit,
            storage_bytes: self.storage_bytes,
        })
    }
}

/// The complete immutable Docker launch plan accepted at local registration.
/// It intentionally has no command, mount, network, privilege, device, or
/// purge fields. A runtime request names only this plan's digest.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DockerRuntimeRealization {
    pub contract_version: String,
    pub runtime_id: Id,
    pub project_id: Id,
    pub profile_id: Id,
    pub profile_generation: u64,
    pub target_fingerprint: Digest,
    pub image: ContainerImage,
    pub runtime_user: Id,
    pub repository: DockerRegisteredRepository,
    pub resources: DockerRegisteredResourceDefaults,
}

impl DockerRuntimeRealization {
    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(&serde_json::to_value(self).map_err(|_| {
            HostControlError::invalid("Docker runtime realization cannot be serialized")
        })?)
        .map_err(|_| HostControlError::invalid("Docker runtime realization is not canonical"))
    }

    pub fn validate_for(
        &self,
        profile: &RegisteredEnvironmentProfile,
        target: &DockerTarget,
    ) -> Result<(), HostControlError> {
        self.validate()?;
        profile.validate()?;
        let backend_kind = Id::new(DOCKER_RUNTIME_BACKEND_KIND)?;
        if self.profile_id != profile.profile_id
            || self.runtime_id != profile.runtime_id
            || self.project_id != profile.project_id
            || self.profile_generation != profile.generation
            || profile.backend_kind != backend_kind
            || self.target_fingerprint != *target.fingerprint()
            || profile.realization_digest != self.digest()?
            || profile.resource_ceiling.gpu_enabled
            || profile
                .resource_ceiling
                .cpus
                .is_some_and(|maximum| (self.resources.cpu_milli as f64 / 1_000.0) > maximum)
            || profile
                .resource_ceiling
                .memory_bytes
                .is_some_and(|maximum| self.resources.memory_bytes > maximum)
            || profile
                .allowed_refs
                .iter()
                .any(|reference| parse_approved_ref(reference).is_err())
        {
            return Err(HostControlError::invalid(
                "Docker realization does not match its registered profile and target",
            ));
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), HostControlError> {
        self.repository.validate()?;
        self.resources.validate()?;
        let image = ContainerImage::new(self.image.as_str())?;
        let valid_user = Id::new(self.runtime_user.as_str())?;
        if self.contract_version != DOCKER_RUNTIME_REALIZATION_VERSION
            || self.profile_generation == 0
            || image != self.image
            || valid_user != self.runtime_user
            || self.runtime_user.as_str().contains(['.', ':'])
        {
            return Err(HostControlError::invalid(
                "Docker runtime realization is invalid or unsupported",
            ));
        }
        Ok(())
    }

    fn ensure_request(
        &self,
        profile: &RegisteredEnvironmentProfile,
        request: &RuntimeControllerRequest,
        creation_nonce: &Id,
        approved_ref: Option<&str>,
        resources: Option<ResourceLimits>,
        prior: Option<&DockerResourceSet>,
    ) -> Result<EnsureWorkspaceRequest, HostControlError> {
        let workspace = self
            .repository
            .workspace(&request.environment_id, approved_ref)?;
        let mut ensure = EnsureWorkspaceRequest::new(
            profile.project_id.clone(),
            request.environment_id.clone(),
            creation_nonce.clone(),
            self.image.clone(),
            self.runtime_user.as_str(),
            workspace,
        )?
        .with_unrestricted_network()
        .with_runtime_security(DockerRuntimeSecurityIntent::restrictive())?
        .with_runtime_resources(resources.unwrap_or(self.resources.resolve(request)?))?;
        if let Some(prior) = prior {
            ensure =
                ensure.with_prior_replaceable_compute_ownership(prior.container_ownership.clone());
        }
        Ok(ensure)
    }

    fn realized_resources_are_closed(&self, resources: &DockerResourceSet) -> bool {
        let provider_id = &resources.container_ownership.provider_id;
        resources.owner_id == self.project_id
            && resources.workspace_id == resources.environment_id
            && resources.image == self.image
            && resources.runtime_user == self.runtime_user
            && resources.engine_authority == DockerEngineAuthorityRequest::strict()
            && resources.network_access == DockerNetworkAccess::Unrestricted
            && resources.runtime_security == DockerRuntimeSecurityIntent::restrictive()
            && resources.gpus.is_empty()
            && resources.projection_mounts.is_empty()
            && resources.projection_environment.is_empty()
            && resources.network_name.is_none()
            && resources.network_ownership.is_none()
            && resources.private_engine.is_none()
            && resources.volume_ownership.owner_id == self.project_id
            && resources.volume_ownership.resource_id.as_str() == resources.volume_name
            && resources.volume_ownership.provider_id == *provider_id
            && resources.codex_session_volume_ownership.owner_id == self.project_id
            && resources
                .codex_session_volume_ownership
                .resource_id
                .as_str()
                == resources.codex_session_volume_name
            && resources.codex_session_volume_ownership.provider_id == *provider_id
            && resources.container_ownership.owner_id == self.project_id
            && resources.container_ownership.resource_id.as_str() == resources.container_name
            && resources.container_ownership.creation_nonce == resources.creation_nonce
            && resources.runtime_resources.as_ref().is_some_and(|limits| {
                limits.cpu_milli > 0
                    && limits.memory_bytes > 0
                    && limits.process_limit == self.resources.process_limit
                    && limits.storage_bytes == self.resources.storage_bytes
            })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DockerEnvironmentState {
    realization_digest: Digest,
    environment_generation: u64,
    approved_ref: Option<String>,
    resources: DockerResourceSet,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PendingDockerMutation {
    request: RuntimeControllerRequest,
    creation_nonce: Id,
    realization_digest: Digest,
    environment_generation: u64,
    approved_ref: Option<String>,
    prior: Option<DockerResourceSet>,
    resources: Option<DockerResourceSet>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DockerRuntimeBackendState {
    contract_version: String,
    target: DockerTarget,
    realizations: BTreeMap<Digest, DockerRuntimeRealization>,
    environments: BTreeMap<Id, DockerEnvironmentState>,
    pending: Option<PendingDockerMutation>,
}

impl DockerRuntimeBackendState {
    fn new(target: DockerTarget) -> Self {
        Self {
            contract_version: BACKEND_STATE_VERSION.to_owned(),
            target,
            realizations: BTreeMap::new(),
            environments: BTreeMap::new(),
            pending: None,
        }
    }

    fn validate(&self) -> Result<(), HostControlError> {
        if self.contract_version != BACKEND_STATE_VERSION
            || self.realizations.len() > MAX_REALIZATIONS
            || self.environments.len() > MAX_ENVIRONMENTS
        {
            return Err(HostControlError::invalid(
                "Docker runtime backend state is invalid or exceeds its bound",
            ));
        }
        for (digest, realization) in &self.realizations {
            if realization.digest()? != *digest
                || realization.target_fingerprint != *self.target.fingerprint()
            {
                return Err(HostControlError::invalid(
                    "Docker runtime realization registry is inconsistent",
                ));
            }
        }
        for (environment_id, environment) in &self.environments {
            validate_environment_state(self, environment_id, environment)?;
        }
        if let Some(pending) = &self.pending {
            pending.request.validate().map_err(|_| {
                HostControlError::invalid("pending Docker runtime request is invalid")
            })?;
            let realization = self.realizations.get(&pending.realization_digest);
            let operation_shape = match pending.request.operation {
                RuntimeControllerOperation::LaunchRegisteredEnvironment => {
                    pending.environment_generation == 1 && pending.prior.is_none()
                }
                RuntimeControllerOperation::RestartEnvironment => {
                    pending.request.expected_environment_generation
                        == Some(pending.environment_generation)
                        && pending.prior.is_some()
                }
                RuntimeControllerOperation::ObserveEnvironment
                | RuntimeControllerOperation::StopEnvironment => false,
            };
            let resources_are_valid = |resources: &DockerResourceSet| {
                realization.is_some_and(|realization| {
                    resources.environment_id == pending.request.environment_id
                        && resources.owner_id == realization.project_id
                        && resources.target_fingerprint == *self.target.fingerprint()
                        && realization.realized_resources_are_closed(resources)
                })
            };
            if pending.request.environment_id.as_str().is_empty()
                || pending.environment_generation == 0
                || realization.is_none_or(|realization| {
                    pending.request.runtime_id != realization.runtime_id
                        || pending.request.project_id.as_ref() != Some(&realization.project_id)
                        || pending.request.profile_generation
                            != Some(realization.profile_generation)
                })
                || !operation_shape
                || pending
                    .approved_ref
                    .as_deref()
                    .is_some_and(|reference| parse_approved_ref(reference).is_err())
                || pending.resources.as_ref().is_some_and(|resources| {
                    (resources.creation_nonce != pending.creation_nonce
                        && pending.prior.as_ref().is_none_or(|prior| {
                            resources.container_ownership != prior.container_ownership
                        }))
                        || !resources_are_valid(resources)
                })
                || pending
                    .prior
                    .as_ref()
                    .is_some_and(|resources| !resources_are_valid(resources))
            {
                return Err(HostControlError::invalid(
                    "pending Docker runtime mutation is inconsistent",
                ));
            }
        }
        Ok(())
    }
}

fn validate_environment_state(
    state: &DockerRuntimeBackendState,
    environment_id: &Id,
    environment: &DockerEnvironmentState,
) -> Result<(), HostControlError> {
    let resources = &environment.resources;
    let realization = state.realizations.get(&environment.realization_digest);
    if environment.environment_generation == 0
        || environment_id != &resources.environment_id
        || resources.target_fingerprint != *state.target.fingerprint()
        || resources.owner_id != resources.container_ownership.owner_id
        || resources.creation_nonce != resources.container_ownership.creation_nonce
        || realization.is_none_or(|realization| {
            realization.project_id != resources.owner_id
                || realization.target_fingerprint != resources.target_fingerprint
                || !realization.realized_resources_are_closed(resources)
        })
        || environment
            .approved_ref
            .as_deref()
            .is_some_and(|reference| parse_approved_ref(reference).is_err())
    {
        Err(HostControlError::invalid(
            "Docker runtime environment record is inconsistent",
        ))
    } else {
        Ok(())
    }
}

struct DockerBackendStore {
    root: PathBuf,
    state_path: PathBuf,
}

impl DockerBackendStore {
    fn open(
        root: impl Into<PathBuf>,
        target: DockerTarget,
    ) -> Result<(Self, DockerRuntimeBackendState), HostControlError> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(HostControlError::invalid(
                "Docker runtime backend state root must be absolute",
            ));
        }
        ensure_private_directory(&root)?;
        let state_path = root.join("docker-runtime-state.json");
        reject_irregular_file(&state_path)?;
        recover_state_replace(&state_path)?;
        let state = if state_path.exists() {
            read_backend_state(&state_path)?
        } else {
            DockerRuntimeBackendState::new(target.clone())
        };
        state.validate()?;
        if state.target != target {
            return Err(HostControlError::invalid(
                "Docker runtime backend target changed",
            ));
        }
        Ok((Self { root, state_path }, state))
    }

    fn save(&self, state: &DockerRuntimeBackendState) -> Result<(), HostControlError> {
        state.validate()?;
        let bytes = serde_json::to_vec(state).map_err(|_| {
            HostControlError::invalid("Docker runtime backend state cannot serialize")
        })?;
        if bytes.len() as u64 > MAX_BACKEND_STATE_BYTES {
            return Err(HostControlError::invalid(
                "Docker runtime backend state exceeds its byte bound",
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
        if let Ok(directory) = File::open(&self.root) {
            let _ = directory.sync_all();
        }
        if backup.exists() {
            fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
        }
        Ok(())
    }
}

trait DockerLifecycle: Send {
    fn invoke(
        &mut self,
        request: ProviderRequest<DockerFoundationRequest>,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure>;
}

impl DockerLifecycle for DockerFoundationProvider {
    fn invoke(
        &mut self,
        request: ProviderRequest<DockerFoundationRequest>,
    ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure> {
        Provider::invoke(self, request)
    }
}

/// Docker realization of the provider-neutral RuntimeBackend port. Only the
/// closed lifecycle variants below can reach Docker.
pub struct DockerRuntimeBackend {
    store: DockerBackendStore,
    state: DockerRuntimeBackendState,
    provider: Box<dyn DockerLifecycle>,
}

impl DockerRuntimeBackend {
    pub fn open(root: impl Into<PathBuf>, target: DockerTarget) -> Result<Self, HostControlError> {
        let (store, state) = DockerBackendStore::open(root, target.clone())?;
        Ok(Self {
            store,
            state,
            provider: Box::new(DockerFoundationProvider::new(target)),
        })
    }

    #[cfg(test)]
    fn open_with_provider(
        root: impl Into<PathBuf>,
        target: DockerTarget,
        provider: Box<dyn DockerLifecycle>,
    ) -> Result<Self, HostControlError> {
        let (store, state) = DockerBackendStore::open(root, target)?;
        Ok(Self {
            store,
            state,
            provider,
        })
    }

    pub fn register_realization(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
    ) -> Result<(), HostControlError> {
        realization.validate_for(profile, &self.state.target)?;
        let digest = realization.digest()?;
        if self.state.realizations.get(&digest) == Some(&realization) {
            return Ok(());
        }
        if self.state.realizations.len() >= MAX_REALIZATIONS {
            return Err(HostControlError::invalid(
                "Docker runtime realization registry is full",
            ));
        }
        let mut next = self.state.clone();
        next.realizations.insert(digest, realization);
        self.store.save(&next)?;
        self.state = next;
        Ok(())
    }

    fn realization(
        &self,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<DockerRuntimeRealization, RuntimeBackendFailure> {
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
        pending: PendingDockerMutation,
    ) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        next.pending = Some(pending);
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(())
    }

    fn clear_pending(&mut self) -> Result<(), RuntimeBackendFailure> {
        let mut next = self.state.clone();
        next.pending = None;
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(())
    }

    fn finish_pending(
        &mut self,
        resources: DockerResourceSet,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
        let environment_generation = match pending.request.operation {
            RuntimeControllerOperation::LaunchRegisteredEnvironment => {
                pending.environment_generation
            }
            RuntimeControllerOperation::RestartEnvironment => {
                let current_instance = resources
                    .compute_instance_id
                    .as_ref()
                    .ok_or_else(definitive_failure)?;
                if pending
                    .prior
                    .as_ref()
                    .and_then(|prior| prior.compute_instance_id.as_ref())
                    .is_some_and(|prior_instance| prior_instance != current_instance)
                {
                    pending
                        .environment_generation
                        .checked_add(1)
                        .ok_or_else(definitive_failure)?
                } else {
                    pending.environment_generation
                }
            }
            RuntimeControllerOperation::ObserveEnvironment
            | RuntimeControllerOperation::StopEnvironment => return Err(definitive_failure()),
        };
        let environment = DockerEnvironmentState {
            realization_digest: pending.realization_digest,
            environment_generation,
            approved_ref: pending.approved_ref,
            resources,
        };
        let mut next = self.state.clone();
        next.environments
            .insert(pending.request.environment_id, environment.clone());
        next.pending = None;
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(observation(&environment))
    }

    fn provider_request(
        &mut self,
        request: &RuntimeControllerRequest,
        payload: DockerFoundationRequest,
    ) -> Result<DockerFoundationResponse, RuntimeBackendFailure> {
        let digest = request.digest().map_err(|_| definitive_failure())?;
        let operation_id = Id::new(format!(
            "docker-rtc-{}",
            &digest.as_str().trim_start_matches("sha256:")[..24]
        ))
        .map_err(|_| definitive_failure())?;
        let response = self
            .provider
            .invoke(ProviderRequest {
                operation_id,
                idempotency_key: request.idempotency_key.clone(),
                intent_digest: digest,
                payload,
            })
            .map_err(|failure| RuntimeBackendFailure {
                retryable: failure.retryable,
                may_have_mutated: failure.may_have_mutated,
            })?;
        match response.status {
            ProviderStatus::Succeeded => Ok(response.payload),
            ProviderStatus::Partial => Err(uncertain_failure()),
            ProviderStatus::Failed | ProviderStatus::Unsupported => Err(definitive_failure()),
        }
    }

    fn inspect(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Inspect(resources))? {
            DockerFoundationResponse::Workspace(resources) => Ok(*resources),
            _ => Err(definitive_failure()),
        }
    }

    fn stop(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Stop(resources))? {
            DockerFoundationResponse::Workspace(resources) if !resources.running => Ok(*resources),
            _ => Err(uncertain_failure()),
        }
    }

    fn start(
        &mut self,
        request: &RuntimeControllerRequest,
        resources: DockerResourceSet,
    ) -> Result<DockerResourceSet, RuntimeBackendFailure> {
        match self.provider_request(request, DockerFoundationRequest::Start(resources))? {
            DockerFoundationResponse::Workspace(resources) if resources.running => Ok(*resources),
            _ => Err(uncertain_failure()),
        }
    }

    fn ensure_pending(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        let pending = self.state.pending.clone().ok_or_else(definitive_failure)?;
        let realization = self.realization(profile)?;
        let resources = if let Some(resources) = pending.resources {
            self.inspect(&pending.request, resources)?
        } else {
            let previous_limits = pending
                .prior
                .as_ref()
                .and_then(|resources| resources.runtime_resources.clone());
            let retained = if matches!(
                pending.request.operation,
                RuntimeControllerOperation::RestartEnvironment
            ) {
                let prior = pending.prior.clone().ok_or_else(definitive_failure)?;
                match self.inspect(&pending.request, prior) {
                    Ok(resources) => Some(resources),
                    Err(failure) if !failure.retryable && !failure.may_have_mutated => None,
                    Err(failure) => return Err(failure),
                }
            } else {
                None
            };
            let resources = if let Some(resources) = retained {
                resources
            } else {
                let ensure = realization
                    .ensure_request(
                        profile,
                        &pending.request,
                        &pending.creation_nonce,
                        pending.approved_ref.as_deref(),
                        previous_limits,
                        pending.prior.as_ref(),
                    )
                    .map_err(|_| definitive_failure())?;
                let response = self.provider_request(
                    &pending.request,
                    DockerFoundationRequest::EnsureWorkspace(ensure),
                )?;
                let DockerFoundationResponse::Workspace(resources) = response else {
                    return Err(definitive_failure());
                };
                *resources
            };
            let mut updated = pending.clone();
            updated.resources = Some(resources.clone());
            self.save_pending(updated)
                .map_err(|_| uncertain_failure())?;
            resources
        };
        let resources = if resources.running {
            resources
        } else {
            self.start(&pending.request, resources)
                .map_err(|_| uncertain_failure())?
        };
        self.finish_pending(resources)
    }
}

impl RuntimeBackend for DockerRuntimeBackend {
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
            return match self.ensure_pending(profile) {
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
        let resources = self.inspect(&request, environment.resources)?;
        let mut next = self.state.clone();
        let updated = next
            .environments
            .get_mut(environment_id)
            .ok_or_else(definitive_failure)?;
        updated.resources = resources;
        let observation = observation(updated);
        self.store.save(&next).map_err(|_| unavailable_failure())?;
        self.state = next;
        Ok(observation)
    }

    fn launch_registered(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        request: &RuntimeControllerRequest,
        creation_nonce: &Id,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure> {
        self.realization(profile)?;
        if self.state.pending.is_some()
            || self
                .state
                .environments
                .contains_key(&request.environment_id)
        {
            return Err(definitive_failure());
        }
        self.save_pending(PendingDockerMutation {
            request: request.clone(),
            creation_nonce: creation_nonce.clone(),
            realization_digest: profile.realization_digest.clone(),
            environment_generation: 1,
            approved_ref: request.approved_ref.clone(),
            prior: None,
            resources: None,
        })?;
        match self.ensure_pending(profile) {
            Ok(observation) => Ok(observation),
            Err(failure) if !failure.may_have_mutated => {
                self.clear_pending()?;
                Err(failure)
            }
            Err(failure) => Err(failure),
        }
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
            || environment.resources.container_ownership != recorded.ownership
        {
            return Err(definitive_failure());
        }
        let resources = self.stop(request, environment.resources)?;
        let mut next = self.state.clone();
        let updated = next
            .environments
            .get_mut(&request.environment_id)
            .ok_or_else(definitive_failure)?;
        updated.resources = resources;
        let observation = observation(updated);
        self.store.save(&next).map_err(|_| uncertain_failure())?;
        self.state = next;
        Ok(observation)
    }

    fn restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
        creation_nonce: &Id,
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
        if environment.environment_generation != recorded.environment_generation
            || environment.resources.container_ownership != recorded.ownership
            || environment.realization_digest != profile.realization_digest
            || environment
                .approved_ref
                .as_ref()
                .is_some_and(|reference| !profile.allowed_refs.contains(reference))
        {
            return Err(definitive_failure());
        }
        self.save_pending(PendingDockerMutation {
            request: request.clone(),
            creation_nonce: creation_nonce.clone(),
            realization_digest: profile.realization_digest.clone(),
            environment_generation: environment.environment_generation,
            approved_ref: environment.approved_ref,
            prior: Some(environment.resources),
            resources: None,
        })?;
        match self.ensure_pending(profile) {
            Ok(observation) => Ok(observation),
            Err(failure) if !failure.may_have_mutated => {
                self.clear_pending()?;
                Err(failure)
            }
            Err(failure) => Err(failure),
        }
    }
}

/// Shared service used by both the controller executable and local callers.
pub struct DockerRuntimeControllerService {
    controller: RuntimeController,
    backend: DockerRuntimeBackend,
}

impl DockerRuntimeControllerService {
    pub fn open(
        root: impl Into<PathBuf>,
        runtime_id: Id,
        quota: RuntimeControllerQuota,
        target: DockerTarget,
    ) -> Result<Self, HostControlError> {
        let root = root.into();
        ensure_private_directory(&root)?;
        Ok(Self {
            controller: RuntimeController::open(root.join("controller"), runtime_id, quota)?,
            backend: DockerRuntimeBackend::open(root.join("docker"), target)?,
        })
    }

    pub fn register_profile(
        &mut self,
        profile: RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
    ) -> Result<(), HostControlError> {
        self.backend.register_realization(&profile, realization)?;
        self.controller.register_profile(profile)
    }

    pub fn handle(
        &mut self,
        request: RuntimeControllerRequest,
    ) -> Result<RuntimeControllerReceipt, HostControlError> {
        self.controller.handle(request, &mut self.backend)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockerControllerAdminRequest {
    RegisterProfile {
        profile: RegisteredEnvironmentProfile,
        realization: DockerRuntimeRealization,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DockerControllerAdminResponse {
    Registered {
        profile_id: Id,
        profile_generation: u64,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
}

fn observation(environment: &DockerEnvironmentState) -> RuntimeEnvironmentObservation {
    RuntimeEnvironmentObservation::Present {
        environment_generation: environment.environment_generation,
        running: environment.resources.running,
        retained_workspace: true,
        retained_codex_home: true,
        ownership: environment.resources.container_ownership.clone(),
    }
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
        contract_version: "1.0.0".to_owned(),
        operation: RuntimeControllerOperation::ObserveEnvironment,
        runtime_id: profile.runtime_id.clone(),
        project_id: None,
        environment_id: environment_id.clone(),
        profile_generation: None,
        expected_environment_generation: None,
        idempotency_key: Id::new(format!(
            "observe-{}",
            &digest.as_str().trim_start_matches("sha256:")[..24]
        ))
        .map_err(|_| definitive_failure())?,
        approved_ref: None,
        resources: None,
        retain_state: None,
    })
}

fn parse_approved_ref(value: &str) -> Result<WorkspaceRef, HostControlError> {
    let (kind, value) = value.split_once(':').ok_or_else(|| {
        HostControlError::invalid("approved Docker ref must be typed as kind:value")
    })?;
    let kind = match kind {
        "branch" => WorkspaceRefKind::Branch,
        "tag" => WorkspaceRefKind::Tag,
        "commit" => WorkspaceRefKind::Commit,
        "remote-ref" => WorkspaceRefKind::RemoteRef,
        "pull-request" => WorkspaceRefKind::PullRequest,
        _ => {
            return Err(HostControlError::invalid(
                "approved Docker ref kind is unsupported",
            ));
        }
    };
    WorkspaceRef::new(kind, value)
        .map_err(|_| HostControlError::invalid("approved Docker ref is invalid"))
}

const fn definitive_failure() -> RuntimeBackendFailure {
    RuntimeBackendFailure {
        retryable: false,
        may_have_mutated: false,
    }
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
                "Docker runtime state is not a bounded regular file",
            ))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(storage_failure(&error)),
    }
}

fn read_backend_state(path: &Path) -> Result<DockerRuntimeBackendState, HostControlError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| storage_failure(&error))?;
    let mut file = File::open(path).map_err(|error| storage_failure(&error))?;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.read_to_end(&mut bytes)
        .map_err(|error| storage_failure(&error))?;
    if bytes.len() as u64 != metadata.len() {
        return Err(HostControlError::invalid(
            "Docker runtime state changed while being read",
        ));
    }
    serde_json::from_slice(&bytes)
        .map_err(|_| HostControlError::invalid("Docker runtime state is corrupt"))
}

fn write_new_file(path: &Path, bytes: &[u8]) -> Result<(), HostControlError> {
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
            fs::remove_file(&backup).map_err(|error| storage_failure(&error))?;
        }
    } else if backup.exists() {
        fs::rename(&backup, path).map_err(|error| storage_failure(&error))?;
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

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeSet,
        sync::{Arc, Mutex},
    };

    use spacesuit_core::{
        host_control::OwnershipProof,
        runtime_control::{
            RuntimeControllerOutcome, RuntimeControllerQuota, RuntimeResourceCeiling,
        },
    };

    use super::*;
    use crate::DockerProduct;

    fn target() -> DockerTarget {
        DockerTarget::new(DockerProduct::DockerDesktop, "default").unwrap()
    }

    fn realization(target: &DockerTarget) -> DockerRuntimeRealization {
        DockerRuntimeRealization {
            contract_version: DOCKER_RUNTIME_REALIZATION_VERSION.to_owned(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            profile_id: Id::new("profile-1").unwrap(),
            profile_generation: 1,
            target_fingerprint: target.fingerprint().clone(),
            image: ContainerImage::new(format!("sha256:{}", "a".repeat(64))).unwrap(),
            runtime_user: Id::new("spacesuit").unwrap(),
            repository: DockerRegisteredRepository::PublicHttps {
                url: "https://example.test/owner/project.git".to_owned(),
                shallow: true,
                depth: 1,
                submodules: false,
                lfs: false,
            },
            resources: DockerRegisteredResourceDefaults {
                cpu_milli: 1_000,
                memory_bytes: 1_073_741_824,
                process_limit: 512,
                storage_bytes: 10_737_418_240,
            },
        }
    }

    fn profile(target: &DockerTarget) -> RegisteredEnvironmentProfile {
        let realization = realization(target);
        RegisteredEnvironmentProfile {
            contract_version: "1.0.0".to_owned(),
            profile_id: realization.profile_id.clone(),
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Id::new("project-1").unwrap(),
            generation: 1,
            backend_kind: Id::new(DOCKER_RUNTIME_BACKEND_KIND).unwrap(),
            realization_digest: realization.digest().unwrap(),
            allowed_refs: BTreeSet::from(["branch:main".to_owned()]),
            resource_ceiling: RuntimeResourceCeiling {
                cpus: Some(2.0),
                memory_bytes: Some(2_147_483_648),
                gpu_enabled: false,
            },
            project_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
        }
    }

    #[test]
    fn realization_is_exactly_bound_to_profile_target_image_and_typed_refs() {
        let target = target();
        let profile = profile(&target);
        assert!(realization(&target).validate_for(&profile, &target).is_ok());

        let mut changed = realization(&target);
        changed.resources.process_limit += 1;
        assert!(changed.validate_for(&profile, &target).is_err());

        let mut bad_ref = profile.clone();
        bad_ref.allowed_refs = BTreeSet::from(["main".to_owned()]);
        assert!(
            realization(&target)
                .validate_for(&bad_ref, &target)
                .is_err()
        );
    }

    #[test]
    fn runtime_request_cannot_smuggle_provider_options() {
        let request = serde_json::json!({
            "kind": "runtime",
            "request": {
                "contractVersion": "1.0.0",
                "operation": "observe-environment",
                "runtimeId": "runtime-1",
                "environmentId": "environment-1",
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
    fn backend_registry_survives_an_atomic_reopen() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-test-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let mut backend = DockerRuntimeBackend::open(&root, target.clone()).unwrap();
        backend
            .register_realization(&profile(&target), realization(&target))
            .unwrap();
        drop(backend);
        let reopened = DockerRuntimeBackend::open(&root, target).unwrap();
        assert_eq!(reopened.state.realizations.len(), 1);
        fs::remove_dir_all(root).unwrap();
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
        assert_eq!(controller["network_mode"].as_str(), Some("none"));
        let controller_volumes = serde_json::to_string(&controller["volumes"]).unwrap();
        let hub_volumes = serde_json::to_string(&hub["volumes"]).unwrap();
        assert!(controller_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(!hub_volumes.contains("SPACESUIT_ENGINE_SOCKET"));
        assert!(hub_volumes.contains("runtime-controller-control"));
    }

    #[derive(Default)]
    struct FakeDockerState {
        calls: Vec<&'static str>,
        current: Option<DockerResourceSet>,
        replace_on_next_inspect: bool,
    }

    struct FakeDockerLifecycle {
        target: DockerTarget,
        state: Arc<Mutex<FakeDockerState>>,
    }

    impl DockerLifecycle for FakeDockerLifecycle {
        fn invoke(
            &mut self,
            request: ProviderRequest<DockerFoundationRequest>,
        ) -> Result<ProviderResponse<DockerFoundationResponse>, ProviderFailure> {
            let ProviderRequest {
                operation_id,
                idempotency_key,
                payload,
                ..
            } = request;
            let mut state = self.state.lock().unwrap();
            let mut status = ProviderStatus::Succeeded;
            let payload = match payload {
                DockerFoundationRequest::EnsureWorkspace(ensure) => {
                    state.calls.push("ensure");
                    let resources = fake_resources(&self.target, &ensure);
                    state.current = Some(resources.clone());
                    DockerFoundationResponse::Workspace(Box::new(resources))
                }
                DockerFoundationRequest::Inspect(recorded) => {
                    state.calls.push("inspect");
                    let observed = state.current.clone().unwrap();
                    let mut normalized_recorded = recorded;
                    normalized_recorded.compute_instance_id = observed.compute_instance_id.clone();
                    assert_eq!(observed, normalized_recorded);
                    if state.replace_on_next_inspect {
                        state.replace_on_next_inspect = false;
                        status = ProviderStatus::Failed;
                    }
                    DockerFoundationResponse::Workspace(Box::new(observed))
                }
                DockerFoundationRequest::Start(mut recorded) => {
                    state.calls.push("start");
                    assert_eq!(state.current.as_ref(), Some(&recorded));
                    recorded.running = true;
                    state.current = Some(recorded.clone());
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                DockerFoundationRequest::Stop(mut recorded) => {
                    state.calls.push("stop");
                    assert_eq!(state.current.as_ref(), Some(&recorded));
                    recorded.running = false;
                    state.current = Some(recorded.clone());
                    DockerFoundationResponse::Workspace(Box::new(recorded))
                }
                _ => panic!("runtime backend emitted an unapproved Docker operation"),
            };
            Ok(ProviderResponse {
                operation_id,
                idempotency_key,
                status,
                receipt_digest: Some(Digest::of_text("fake-docker-receipt")),
                payload,
            })
        }
    }

    fn fake_resources(
        target: &DockerTarget,
        request: &EnsureWorkspaceRequest,
    ) -> DockerResourceSet {
        let provider_id = Id::new("docker-provider-1").unwrap();
        let proof = |kind: &str| OwnershipProof {
            owner_id: request.owner_id.clone(),
            resource_id: Id::new(format!("{kind}-{}", request.environment_id)).unwrap(),
            provider_id: provider_id.clone(),
            creation_nonce: request.creation_nonce.clone(),
            receipt_digest: Digest::of_text(&format!(
                "{kind}-{}-{}",
                request.environment_id, request.creation_nonce
            )),
        };
        DockerResourceSet {
            target_fingerprint: target.fingerprint().clone(),
            owner_id: request.owner_id.clone(),
            environment_id: request.environment_id.clone(),
            workspace_id: Id::new(request.workspace.workspace_id()).unwrap(),
            creation_nonce: request.creation_nonce.clone(),
            image: request.image.clone(),
            runtime_user: request.runtime_user.clone(),
            engine_authority: request.engine_authority.clone(),
            network_access: request.network_access,
            runtime_security: request.runtime_security.clone(),
            runtime_resources: request.runtime_resources.clone(),
            gpus: request.gpus.clone(),
            projection_mounts: Vec::new(),
            projection_environment: Vec::new(),
            volume_name: format!("workspace-{}", request.environment_id),
            codex_session_volume_name: format!("codex-{}", request.environment_id),
            container_name: format!("environment-{}", request.environment_id),
            compute_instance_id: Some(
                Id::new(format!("compute-instance-{}", request.creation_nonce)).unwrap(),
            ),
            volume_ownership: proof("workspace"),
            codex_session_volume_ownership: proof("codex"),
            container_ownership: proof("environment"),
            network_name: None,
            network_ownership: None,
            private_engine: None,
            running: false,
        }
    }

    fn request(
        operation: RuntimeControllerOperation,
        idempotency_key: &str,
        expected_generation: Option<u64>,
    ) -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: "1.0.0".to_owned(),
            operation,
            runtime_id: Id::new("runtime-1").unwrap(),
            project_id: Some(Id::new("project-1").unwrap()),
            environment_id: Id::new("environment-1").unwrap(),
            profile_generation: Some(1),
            expected_environment_generation: expected_generation,
            idempotency_key: Id::new(idempotency_key).unwrap(),
            approved_ref: matches!(
                operation,
                RuntimeControllerOperation::LaunchRegisteredEnvironment
            )
            .then(|| "branch:main".to_owned()),
            resources: None,
            retain_state: matches!(operation, RuntimeControllerOperation::StopEnvironment)
                .then_some(true),
        }
    }

    #[test]
    fn closed_backend_launch_stop_restart_is_idempotent_and_retains_state() {
        let target = target();
        let root = std::env::temp_dir().join(format!(
            "spacesuit-docker-runtime-journey-{}-{}",
            std::process::id(),
            jiff::Timestamp::now().as_nanosecond()
        ));
        fs::create_dir_all(&root).unwrap();
        let fake = Arc::new(Mutex::new(FakeDockerState::default()));
        let backend = DockerRuntimeBackend::open_with_provider(
            root.join("docker"),
            target.clone(),
            Box::new(FakeDockerLifecycle {
                target: target.clone(),
                state: Arc::clone(&fake),
            }),
        )
        .unwrap();
        let mut service = DockerRuntimeControllerService {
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
        service
            .register_profile(profile(&target), realization(&target))
            .unwrap();

        let launch = request(
            RuntimeControllerOperation::LaunchRegisteredEnvironment,
            "launch-1",
            None,
        );
        let launched = service.handle(launch.clone()).unwrap();
        assert_eq!(launched.outcome, RuntimeControllerOutcome::Launched);
        assert_eq!(launched.environment_generation, Some(1));
        assert_eq!(service.handle(launch).unwrap(), launched);

        let stopped = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "stop-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(stopped.outcome, RuntimeControllerOutcome::StoppedRetained);
        assert_eq!(stopped.retained_workspace, Some(true));
        assert_eq!(stopped.retained_codex_home, Some(true));

        let mut legacy = service.backend.state.clone();
        legacy
            .environments
            .get_mut(&Id::new("environment-1").unwrap())
            .unwrap()
            .resources
            .compute_instance_id = None;
        service.backend.store.save(&legacy).unwrap();
        service.backend.state = legacy;

        let restarted = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(restarted.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(restarted.environment_generation, Some(1));

        let stopped_again = service
            .handle(request(
                RuntimeControllerOperation::StopEnvironment,
                "stop-2",
                Some(1),
            ))
            .unwrap();
        assert_eq!(
            stopped_again.outcome,
            RuntimeControllerOutcome::StoppedRetained
        );
        fake.lock().unwrap().replace_on_next_inspect = true;
        let replaced = service
            .handle(request(
                RuntimeControllerOperation::RestartEnvironment,
                "restart-replaced-1",
                Some(1),
            ))
            .unwrap();
        assert_eq!(replaced.outcome, RuntimeControllerOutcome::Restarted);
        assert_eq!(replaced.environment_generation, Some(2));
        assert_eq!(
            fake.lock().unwrap().calls,
            [
                "ensure", "start", "stop", "inspect", "start", "stop", "inspect", "ensure", "start"
            ]
        );
        fs::remove_dir_all(root).unwrap();
    }
}
