//! Typed runtime inputs and observations shared by physical providers.
use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id},
};
use base64::{Engine as _, engine::general_purpose};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path, sync::OnceLock, time::Instant};

static PHASE_TIMING_ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Metadata-only launch diagnostics. A scope ending, including on error or
/// unwind, reports elapsed work without claiming success. All offsets share
/// this process's monotonic origin, so overlapping scopes remain distinguishable.
#[must_use]
pub struct RuntimePhaseTiming {
    operation: Digest,
    phase: &'static str,
    origin: Instant,
    started: Instant,
}

impl RuntimePhaseTiming {
    pub fn new(operation: &Id, phase: &'static str) -> Self {
        Self {
            operation: Digest::of_text(operation.as_str()),
            phase,
            origin: *PHASE_TIMING_ORIGIN.get_or_init(Instant::now),
            started: Instant::now(),
        }
    }

    pub fn next(&mut self, phase: &'static str) {
        self.record();
        self.phase = phase;
        self.started = Instant::now();
    }

    /// Associate existing effect identities without logging their raw values.
    pub fn link(parent: &Id, operation: &Id) {
        let _ = writeln!(
            std::io::stderr().lock(),
            "spacesuit-phase-link parent={} operation={}",
            Digest::of_text(parent.as_str()),
            Digest::of_text(operation.as_str()),
        );
    }

    fn record(&self) {
        let duration = self.started.elapsed();
        // Diagnostic I/O cannot change a launch result or expose its inputs.
        let _ = writeln!(
            std::io::stderr().lock(),
            "spacesuit-phase operation={} phase={} start_us={} duration_us={}",
            self.operation,
            self.phase,
            self.started.duration_since(self.origin).as_micros(),
            duration.as_micros(),
        );
    }
}

impl Drop for RuntimePhaseTiming {
    fn drop(&mut self) {
        self.record();
    }
}

/// A selected physical target. Providers retain their own closed target type;
/// the lifecycle owner needs only its provider and immutable binding.
pub trait RuntimeTarget:
    Clone + std::fmt::Debug + Eq + Serialize + serde::de::DeserializeOwned + Send + Sync + 'static
{
    fn provider(&self) -> super::ProviderKind;
    fn fingerprint(&self) -> &Digest;
    fn backend_kind(&self) -> &'static str {
        match self.provider() {
            super::ProviderKind::Docker => "docker-v1",
            super::ProviderKind::Kubernetes => "kubernetes-v1",
        }
    }
}

/// Logical views of one provider's typed owned set. Physical names and handles
/// remain in that set and are never decoded as generic JSON by orchestration.
pub trait RuntimeResources:
    Clone + std::fmt::Debug + Eq + Serialize + serde::de::DeserializeOwned + Send + Sync + 'static
{
    type Target: RuntimeTarget;
    type ResponseExtension: Serialize;
    type Discovery: RuntimeDiscovery<Self>;
    type InventoryObservation: Clone
        + std::fmt::Debug
        + Serialize
        + serde::de::DeserializeOwned
        + Send
        + Sync
        + 'static;

    fn inventory_observation(&self) -> Option<Self::InventoryObservation>;

    /// Retain an effect's returned observation without another provider query.
    fn with_observation(
        &self,
        response: &Self::ResponseExtension,
    ) -> Result<Self, HostControlError>;

    fn admission_snapshot(&self) -> Option<&crate::host_control::AdmissionSnapshot> {
        None
    }
    fn admission_origins(&self) -> Vec<crate::network_control::GovernedOrigin> {
        Vec::new()
    }
    fn protection_requires_stop(&self) -> bool {
        self.admission_snapshot().is_some_and(|snapshot| {
            snapshot.observation == crate::host_control::AdmissionObservation::Revoked
        })
    }

    fn lineage_matches(
        &self,
        next: &Self,
        cleanup: Option<&crate::operations::DestructivePreview>,
    ) -> bool;
    fn target_fingerprint(&self) -> &Digest;
    fn project_id(&self) -> &Id;
    fn environment_id(&self) -> &Id;
    fn environment_instance_id(&self) -> &crate::environment::EnvironmentInstanceId;
    fn creation_nonce(&self) -> &Id;
    fn image(&self) -> &ContainerImage;
    fn runtime_user(&self) -> &Id;
    fn primary_ownership(&self) -> &crate::host_control::OwnershipProof;
    fn compute_instance_id(&self) -> Option<&Id>;
    fn running(&self) -> bool;
    fn compute_stopped(&self) -> bool;
    fn record_stopped(&mut self);
    /// Strong environments activate staged runtimes at their next admitted
    /// start; ordinary environments can update inside the current boot.
    fn defers_runtime_activation(&self) -> bool;
    fn requires_native_lifecycle(&self) -> bool;
    fn has_pending_storage_transfer(&self) -> bool;
    fn radio_ssh_endpoint(&self) -> Result<RuntimeRadioSshEndpoint, HostControlError>;
    fn with_private_control_ingress(
        &self,
        ingress: Option<crate::network_control::PrivateControlIngress>,
    ) -> Self;

    fn private_control_ingress(&self) -> Option<&crate::network_control::PrivateControlIngress>;
    fn accepts_ssh_endpoint(&self, endpoint: &RuntimeSshEndpoint) -> bool;
    fn identity_fingerprint(&self) -> Result<Digest, HostControlError>;
    fn validate_removal(
        &self,
        preview: &crate::operations::DestructivePreview,
    ) -> Result<(), HostControlError>;
    fn resource_observations(
        &self,
    ) -> Result<Vec<crate::operations::ResourceObservation>, HostControlError>;
}

/// An effect under an already journaled lifecycle operation. This is an
/// in-process input, not another wire envelope. The adapter binds the exact
/// typed physical arguments into the common provider envelope before I/O.
pub struct RuntimeEffect<'a> {
    pub operation_id: Id,
    pub idempotency_key: Id,
    pub plan: &'a crate::configuration::ResolvedPlan,
    /// Already staged package selected by the lifecycle owner for a closed start.
    pub staged_runtime: Option<&'a crate::codex::PreparedPackage>,
    /// Generation chosen by the shared owner when a new closed boot opens.
    pub process_generation: u64,
    /// Background reconciliation may open only already desired running compute.
    pub preserve_compute_intent: bool,
}

impl<'a> RuntimeEffect<'a> {
    pub fn new(
        parent: &Id,
        kind: &str,
        plan: &'a crate::configuration::ResolvedPlan,
    ) -> Result<Self, HostControlError> {
        let (operation_id, idempotency_key) = effect_identity(parent, kind)?;
        Ok(Self {
            operation_id,
            idempotency_key,
            plan,
            staged_runtime: None,
            process_generation: 1,
            preserve_compute_intent: false,
        })
    }
}

pub fn effect_identity(operation: &Id, kind: &str) -> Result<(Id, Id), HostControlError> {
    let identity = Digest::of_text(&format!("{operation}:{kind}"));
    Ok((
        Id::new(format!("effect-{}", &identity.as_str()[7..39]))?,
        Id::new(format!("effect-key-{}", &identity.as_str()[7..39]))?,
    ))
}

pub type RuntimeEffectResponse<R, T> =
    super::ProviderResponse<<R as RuntimeResources>::ResponseExtension, Option<T>>;

/// The existing Controller store records exact physical progress before an
/// effect whose cleanup requires identities that disappear with compute.
pub type RuntimeProgressRecorder<R> =
    std::sync::Arc<dyn Fn(&RuntimeEffect<'_>, &R) -> Result<(), HostControlError> + Send + Sync>;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClonePhase {
    Receiving,
    Resolving,
}

/// Numeric Git clone observations; never a whole-launch completion estimate.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CloneProgress {
    pub phase: ClonePhase,
    pub completed: u64,
    pub total: u64,
}

impl CloneProgress {
    pub const fn is_valid(self) -> bool {
        self.total > 0 && self.completed <= self.total
    }
}

/// Closed descriptions of existing launch work; never provider text or authority.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LaunchStage {
    ReadingConfiguration,
    PreparingClient,
    CheckingRuntime,
    ComparingInputs,
    PreparingImage,
    PreparingInputs,
    RegisteringProject,
    CheckingHub,
    PreparingWorkspace,
    CloningRepository,
    CheckingOutWorkspace,
    StartingEnvironment,
    CheckingCodex,
    UpdatingCodex,
    PreparingAuthentication,
    StartingCodex,
    RegisteringRemoteProject,
    StartingSsh,
    ConfiguringCollaboration,
    RegisteringClients,
    WaitingForServices,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub enum LaunchProgressEvent {
    Stage(LaunchStage),
    Clone(CloneProgress),
}

impl LaunchProgressEvent {
    pub const fn is_valid(self) -> bool {
        match self {
            Self::Stage(_) => true,
            Self::Clone(progress) => progress.is_valid(),
        }
    }
}

impl LaunchStage {
    pub fn report(self, observer: Option<&LaunchProgressObserver>) {
        if let Some(observer) = observer {
            observer(Some(LaunchProgressEvent::Stage(self)));
        }
    }
}

/// Lossy display observations only. `None` clears a completed clone phase.
pub type LaunchProgressObserver = std::sync::Arc<dyn Fn(Option<LaunchProgressEvent>) + Send + Sync>;

/// Synchronous physical effects. The shared lifecycle owner selects and
/// sequences these calls; each adapter validates its full provider envelopes
/// and exact ownership before exposing results through this port.
pub trait RuntimeProvider: Send {
    type ResourceSet: RuntimeResources;

    fn target(&self) -> <Self::ResourceSet as RuntimeResources>::Target;

    fn collaboration_payload(
        &mut self,
        resources: Option<&Self::ResourceSet>,
        bundle: &spacesuit_collaboration_protocol::payload::Bundle,
        configuration: &spacesuit_collaboration_protocol::Configuration,
        generation: u64,
    ) -> Result<spacesuit_collaboration_protocol::payload::Descriptor, super::ProviderFailure>;
    fn collaboration_hub(
        &mut self,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError>;
    fn hub_request(
        &mut self,
        access: RuntimeHubAccess,
        action: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, HostControlError>;
    fn restore_hub_attachment(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<(), super::ProviderFailure>;
    #[allow(clippy::too_many_arguments)] // Existing exact SSH restoration inputs.
    fn restore_environment_ssh(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
        desktop_key: Option<&[u8]>,
        radio_key: Option<&[u8]>,
        environment_generation: u64,
        expected: &RuntimeSshReady,
    ) -> Result<RuntimeSshReady, super::ProviderFailure>;
    fn confirm_runtime(
        &mut self,
        resources: &Self::ResourceSet,
        expected: &crate::codex::CodexRuntimeIdentity,
    ) -> Result<bool, super::ProviderFailure>;
    fn runtime_is_quiescent(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<bool, super::ProviderFailure>;

    fn open_transport(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
        access: RuntimeTransportAccess,
    ) -> Result<Box<dyn RuntimeConnection>, super::ProviderFailure>;
    fn validate_transport(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
    ) -> Result<(), super::ProviderFailure>;
    fn retained_transport_matches(
        &self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
    ) -> bool;

    fn fork(&self) -> Box<dyn RuntimeProvider<ResourceSet = Self::ResourceSet>>;
    fn set_launch_progress_observer(&mut self, _observer: Option<LaunchProgressObserver>) {}
    fn set_progress_recorder(
        &mut self,
        _recorder: Option<RuntimeProgressRecorder<Self::ResourceSet>>,
    ) {
    }
    fn realize(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: RuntimeWorkspaceRequest<Self::ResourceSet>,
    ) -> Result<RuntimeEffectResponse<Self::ResourceSet, Self::ResourceSet>, super::ProviderFailure>;
    fn reconcile_projection_files(
        &mut self,
        resources: &Self::ResourceSet,
        previous: &[crate::projections::ProjectionFileRecord],
        files: Vec<crate::projections::ProjectionFile>,
    ) -> Result<Vec<crate::projections::ProjectionFileRecord>, super::ProviderFailure>;
    fn supports_launch_input_batch(&self, _resources: &Self::ResourceSet) -> bool {
        false
    }
    fn publish_launch_inputs(
        &mut self,
        _resources: &Self::ResourceSet,
        _inputs: crate::projections::materialize::LaunchInputs,
    ) -> Result<(), super::ProviderFailure> {
        Err(super::ProviderFailure {
            diagnostic: None,
            retryable: false,
            may_have_mutated: false,
        })
    }
    fn publish_context_injection(
        &mut self,
        resources: &Self::ResourceSet,
        files: Vec<crate::projections::ContextInjectionFile>,
    ) -> Result<(), super::ProviderFailure>;
    fn reconcile_codex_managed_requirements(
        &mut self,
        resources: &Self::ResourceSet,
        requirements: Option<crate::projections::PreparedManagedCodexRequirements>,
    ) -> Result<(), super::ProviderFailure>;
    fn authentication_matches(
        &mut self,
        resources: &Self::ResourceSet,
        snapshot: &crate::projections::AuthenticationSnapshot,
    ) -> Result<bool, super::ProviderFailure>;
    fn has_authentication(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<bool, super::ProviderFailure>;
    fn publish_authentication(
        &mut self,
        resources: &Self::ResourceSet,
        snapshot: crate::projections::AuthenticationSnapshot,
    ) -> Result<(), super::ProviderFailure>;
    /// Reopen the opted-in credential filename for an already admitted workload.
    fn publish_live_auth_view(
        &mut self,
        _resources: &Self::ResourceSet,
        _mount: &crate::projections::ProjectionMount,
    ) -> Result<(), super::ProviderFailure> {
        Err(super::ProviderFailure {
            diagnostic: None,
            retryable: false,
            may_have_mutated: false,
        })
    }
    fn publish_generated(
        &mut self,
        resources: &Self::ResourceSet,
        files: Vec<crate::projections::ProjectionFile>,
    ) -> Result<(), super::ProviderFailure>;
    fn discover_app_server(
        &mut self,
        resources: &Self::ResourceSet,
        instance: &Id,
        runtime: &Digest,
    ) -> Result<Option<crate::codex::AppServerProcess>, super::ProviderFailure>;
    /// Observe the accepted managed process on the exact retained compute.
    /// This does not grant authority or refresh package/network verification.
    fn observe_running_app_server(
        &mut self,
        resources: &Self::ResourceSet,
        instance: &Id,
        runtime: &Digest,
        generation: u64,
    ) -> Result<Option<crate::codex::AppServerProcess>, super::ProviderFailure> {
        let invalid = super::ProviderFailure {
            retryable: false,
            may_have_mutated: false,
            diagnostic: None,
        };
        if generation == 0 {
            return Err(invalid);
        }
        let process = self.discover_app_server(resources, instance, runtime)?;
        if process.as_ref().is_some_and(|process| {
            process.process_generation != generation
                || process.app_server_instance_id != *instance
                || process.runtime_digest != *runtime
                || process.primary_container_id != resources.primary_ownership().resource_id
        }) {
            return Err(invalid);
        }
        Ok(process)
    }
    fn inspect_app_server_runtime(
        &mut self,
        resources: &Self::ResourceSet,
        instance: &Id,
    ) -> Result<
        (
            crate::codex::CodexRuntimeIdentity,
            Option<crate::codex::AppServerProcess>,
        ),
        super::ProviderFailure,
    >;
    fn start_environment_ssh(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
        desktop_key: Option<&[u8]>,
        radio_key: Option<(&[u8], u64)>,
    ) -> Result<RuntimeSshReady, super::ProviderFailure>;

    fn discover(
        &mut self,
    ) -> Result<<Self::ResourceSet as RuntimeResources>::Discovery, super::ProviderFailure>;
    fn complete_storage_transfer(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<Self::ResourceSet, super::ProviderFailure>;
    fn observe_cleanup_resources(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<Self::ResourceSet, super::ProviderFailure>;
    /// A read-only hint, never readiness or permission to recover. Providers
    /// with a separate retained attachment include it in this observation.
    fn retained_services_need_recovery(
        &mut self,
        request: AppServerRequest<Self::ResourceSet>,
    ) -> Result<bool, super::ProviderFailure> {
        self.observe_running_app_server(
            &request.resources,
            &request.instance_id,
            &request.runtime_digest,
            request.process_generation,
        )
        .map(|process| process.is_none())
    }
    /// Observe current protection and services together without mutation.
    /// An outer failure means no coherent resource observation is available.
    fn observe_recovery(
        &mut self,
        request: AppServerRequest<Self::ResourceSet>,
    ) -> Result<RuntimeRecoveryObservation<Self::ResourceSet>, super::ProviderFailure>;
    /// Retain full admission observations in the existing owned resource set.
    /// Observation loss preserves historical proof; positive drift revokes it.
    fn observe_protection(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<Self::ResourceSet, super::ProviderFailure> {
        Ok(resources.clone())
    }
    fn remaining_resources(
        &mut self,
        resources: &Self::ResourceSet,
    ) -> Result<Vec<crate::operations::ResourceObservation>, super::ProviderFailure>;
    fn preview_creation_resources(
        &mut self,
        project: &Id,
        instance: &crate::environment::EnvironmentInstanceId,
        effects: &[(Id, Id)],
    ) -> Result<Vec<crate::host_control::OwnershipProof>, super::ProviderFailure>;
    fn remove_creation_resources(
        &mut self,
        project: &Id,
        instance: &crate::environment::EnvironmentInstanceId,
        effects: &[(Id, Id)],
        progress: Option<&Self::ResourceSet>,
    ) -> Result<(), super::ProviderFailure>;
    fn fresh_resources_absent(
        &mut self,
        project: &Id,
        environment: &Id,
    ) -> Result<bool, super::ProviderFailure>;
    fn process_lifetime(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
    ) -> Result<crate::codex::ProcessLifetime, super::ProviderFailure>;
    fn capture_codex_drain(
        &mut self,
        resources: &Self::ResourceSet,
        process: &crate::codex::AppServerProcess,
    ) -> Result<crate::codex::DrainIdentity, super::ProviderFailure>;
    fn drain_codex(
        &mut self,
        resources: &Self::ResourceSet,
        drain: &crate::codex::DrainIdentity,
    ) -> Result<bool, super::ProviderFailure>;
    fn prepare_runtime_package(
        &mut self,
        resources: &Self::ResourceSet,
        package: &crate::codex::PreparedPackage,
        archive: Vec<u8>,
    ) -> Result<(), super::ProviderFailure>;
    fn activate_prepared_runtime(
        &mut self,
        resources: &Self::ResourceSet,
        package: &crate::codex::PreparedPackage,
    ) -> Result<crate::codex::CodexRuntimeIdentity, super::ProviderFailure>;

    fn inspect(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: Self::ResourceSet,
    ) -> Result<RuntimeEffectResponse<Self::ResourceSet, Self::ResourceSet>, super::ProviderFailure>;
    fn start_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: Self::ResourceSet,
    ) -> Result<RuntimeEffectResponse<Self::ResourceSet, Self::ResourceSet>, super::ProviderFailure>;
    fn stop_compute(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: Self::ResourceSet,
    ) -> Result<RuntimeEffectResponse<Self::ResourceSet, Self::ResourceSet>, super::ProviderFailure>;
    fn inspect_runtime(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: Self::ResourceSet,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, crate::codex::CodexRuntimeIdentity>,
        super::ProviderFailure,
    >;
    fn inspect_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<Self::ResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, crate::codex::AppServerProcess>,
        super::ProviderFailure,
    >;
    fn start_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<Self::ResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, crate::codex::AppServerProcess>,
        super::ProviderFailure,
    >;
    fn stop_app_server(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: AppServerRequest<Self::ResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, crate::codex::AppServerProcess>,
        super::ProviderFailure,
    >;
    fn exec(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: CapturedExecRequest<Self::ResourceSet>,
    ) -> Result<RuntimeEffectResponse<Self::ResourceSet, CapturedExecResult>, super::ProviderFailure>;
    fn activate_runtime_package(
        &mut self,
        effect: &RuntimeEffect<'_>,
        request: CodexUpdateRequest<Self::ResourceSet>,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, RuntimePackageActivation>,
        super::ProviderFailure,
    >;
    fn remove_resources(
        &mut self,
        effect: &RuntimeEffect<'_>,
        resources: Self::ResourceSet,
        preview: &crate::operations::DestructivePreview,
        authorization: Id,
    ) -> Result<
        RuntimeEffectResponse<Self::ResourceSet, Vec<DeletionObservation>>,
        super::ProviderFailure,
    >;
}

const ADMISSION_SUPERVISOR_PATH: &str = "/usr/local/bin/spacesuit-admission-supervisor";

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

    pub fn digest(&self) -> Digest {
        let value = self
            .0
            .rsplit_once('@')
            .map_or(self.0.as_str(), |(_, digest)| digest);
        Digest::try_from(value.to_owned()).expect("container image was validated at construction")
    }

    /// Identity of the immutable supervisor command bound by this image.
    pub fn admission_supervisor_identity(&self) -> Digest {
        Digest::of_json(&serde_json::json!({
            "imageDigest": self.digest(),
            "entrypoint": ["/usr/bin/tini", "--"],
            "command": [ADMISSION_SUPERVISOR_PATH],
            "contractVersion": 2,
        }))
        .expect("a validated image and fixed supervisor command are canonical JSON")
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DevContainerAttachIdentity {
    local_folder: String,
    config_file: String,
}

impl DevContainerAttachIdentity {
    pub fn for_project_root(project_root: &Path) -> Result<Self, HostControlError> {
        if !project_root.is_absolute() {
            return Err(HostControlError::invalid(
                "the Dev Containers project root must be absolute",
            ));
        }
        let config_file = project_root.join(".devcontainer").join("devcontainer.json");
        Self::new(
            upstream_label_path(project_root)?,
            upstream_label_path(&config_file)?,
        )
    }

    pub fn from_label_values(
        local_folder: String,
        config_file: String,
    ) -> Result<Self, HostControlError> {
        let Some(dialect) = normalized_absolute_label_path(&local_folder) else {
            return Err(HostControlError::invalid(
                "the Dev Containers attach identity contains an invalid host path",
            ));
        };
        if normalized_absolute_label_path(&config_file) != Some(dialect)
            || config_file != dialect.devcontainer_config_path(&local_folder)
        {
            return Err(HostControlError::invalid(
                "the Dev Containers attach identity contains an invalid host path",
            ));
        }
        Ok(Self {
            local_folder,
            config_file,
        })
    }

    fn new(local_folder: String, config_file: String) -> Result<Self, HostControlError> {
        let valid = [local_folder.as_str(), config_file.as_str()]
            .into_iter()
            .all(|value| !value.is_empty() && !value.chars().any(char::is_control));
        let expected_config = Path::new(&local_folder)
            .join(".devcontainer")
            .join("devcontainer.json");
        if !valid || expected_config != Path::new(&config_file) {
            return Err(HostControlError::invalid(
                "the Dev Containers attach identity contains an invalid host path",
            ));
        }
        Ok(Self {
            local_folder,
            config_file,
        })
    }

    #[must_use]
    pub fn local_folder(&self) -> &str {
        &self.local_folder
    }

    #[must_use]
    pub fn config_file(&self) -> &str {
        &self.config_file
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LabelPathDialect {
    Posix,
    Windows,
}

impl LabelPathDialect {
    fn devcontainer_config_path(self, root: &str) -> String {
        let separator = match self {
            Self::Posix => '/',
            Self::Windows => '\\',
        };
        let root = root.trim_end_matches(separator);
        format!("{root}{separator}.devcontainer{separator}devcontainer.json")
    }
}

fn normalized_absolute_label_path(value: &str) -> Option<LabelPathDialect> {
    if value.is_empty() || value.chars().any(char::is_control) {
        return None;
    }
    if let Some(value_without_root) = value.strip_prefix('/') {
        if value.contains('\\') {
            return None;
        }
        return normalized_path_segments(value_without_root, '/', value == "/")
            .then_some(LabelPathDialect::Posix);
    }
    if value.contains('/') {
        return None;
    }
    let bytes = value.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_lowercase() && bytes[1] == b':' && bytes[2] == b'\\' {
        return normalized_path_segments(&value[3..], '\\', value.len() == 3)
            .then_some(LabelPathDialect::Windows);
    }
    let unc = value.strip_prefix(r"\\")?;
    if unc.starts_with("?\\") {
        return None;
    }
    let mut components = unc.split('\\');
    let server = components.next()?;
    let share = components.next()?;
    if invalid_label_path_segment(server) || invalid_label_path_segment(share) {
        return None;
    }
    components
        .all(|component| !invalid_label_path_segment(component))
        .then_some(LabelPathDialect::Windows)
}

fn normalized_path_segments(value: &str, separator: char, root: bool) -> bool {
    root || (!value.is_empty()
        && !value.ends_with(separator)
        && value
            .split(separator)
            .all(|component| !invalid_label_path_segment(component)))
}

fn invalid_label_path_segment(value: &str) -> bool {
    value.is_empty() || matches!(value, "." | "..")
}

fn upstream_label_path(path: &Path) -> Result<String, HostControlError> {
    let value = path.to_str().ok_or_else(|| {
        HostControlError::invalid("the Dev Containers host path is not valid Unicode")
    })?;
    #[cfg(target_os = "windows")]
    {
        let value = value
            .strip_prefix(r"\\?\UNC\")
            .map(|suffix| format!(r"\\{suffix}"))
            .or_else(|| value.strip_prefix(r"\\?\").map(str::to_owned))
            .unwrap_or_else(|| value.to_owned());
        let bytes = value.as_bytes();
        if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
            return Ok(format!(
                "{}{}",
                char::from(bytes[0].to_ascii_lowercase()),
                &value[1..]
            ));
        }
        Ok(value)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(value.to_owned())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSshEndpoint {
    pub host_address: String,
    pub host_port: u16,
    pub runtime_user: Id,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeSshReady {
    pub endpoint: RuntimeSshEndpoint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radio_endpoint: Option<RuntimeRadioSshEndpoint>,
    pub host_public_key: String,
}

/// The environment SSH endpoint visible only from the installation Radio Hub
/// on the environment's owned Docker network.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeRadioSshEndpoint {
    pub host: String,
    pub port: u16,
    pub runtime_user: Id,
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

pub fn normalize_ed25519_public_key(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > 1024 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    let mut fields = text.split_ascii_whitespace();
    if fields.next()? != "ssh-ed25519" {
        return None;
    }
    let encoded = fields.next()?;
    let decoded = general_purpose::STANDARD.decode(encoded).ok()?;
    let exact = decoded.len() == 51
        && decoded.get(..4) == Some(&[0, 0, 0, 11])
        && decoded.get(4..15) == Some(b"ssh-ed25519")
        && decoded.get(15..19) == Some(&[0, 0, 0, 32]);
    exact.then(|| format!("ssh-ed25519 {encoded}"))
}

/// Bind the Hub's key to one environment, listener and provider-observed peer.
/// Public key options and the forced command are never supplied by a project.
pub fn restricted_radio_authorized_key<R: RuntimeResources>(
    resources: &R,
    process: &crate::codex::AppServerProcess,
    environment_generation: u64,
    public_key: &str,
    hub_sources: &[std::net::IpAddr],
) -> Option<String> {
    if environment_generation == 0
        || !process.running
        || process.process_generation == 0
        || process.primary_container_id != resources.primary_ownership().resource_id
        || !crate::codex::process::is_managed_app_server_socket(&process.socket_path)
        || normalize_ed25519_public_key(public_key.as_bytes()).as_deref() != Some(public_key)
        || hub_sources.is_empty()
        || hub_sources.len() > 2
        || hub_sources
            .iter()
            .any(|address| address.is_loopback() || address.is_unspecified())
    {
        return None;
    }
    let generation = environment_generation.to_string();
    let arguments = [
        "/usr/local/bin/spacesuit-agent-session",
        "--project-id",
        resources.project_id().as_str(),
        "--environment-id",
        resources.environment_id().as_str(),
        "--app-server-id",
        process.app_server_instance_id.as_str(),
        "--environment-generation",
        &generation,
        "--app-server-socket",
        &process.socket_path,
        "--inbox-root",
        "/run/spacesuit/radio/inbox",
        "--outbox-root",
        "/run/spacesuit/radio/outbox",
    ];
    if arguments.iter().any(|value| {
        value.is_empty()
            || value.len() > 4096
            || !value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'.' | b'_' | b'-' | b':')
            })
    }) {
        return None;
    }
    let command = arguments.join(" ");
    let sources = hub_sources
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    Some(format!(
        "from=\"{sources}\",restrict,command=\"{command}\" {public_key}"
    ))
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CapturedExecRequest<R> {
    pub resources: R,
    pub argv: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppServerRequest<R> {
    pub resources: R,
    pub instance_id: Id,
    pub process_generation: u64,
    pub runtime_digest: Digest,
}

/// Transient facts from one read-only recovery survey, never execution authority.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeRecoveryObservation<R> {
    pub resources: R,
    /// A current read proved the owned Hub attachment needs repair. Observation
    /// failure must not set this flag; only the lifecycle owner may repair it.
    pub hub_attachment_required: bool,
    /// None means protection or stopped compute prevented service inspection.
    /// Some(Ok(None)) is current, positively observed process absence; an inner
    /// failure preserves the resource/protection observation without implying absence.
    /// A stopped compute may still carry a failure from its Hub attachment check.
    pub services: Option<Result<Option<crate::codex::AppServerProcess>, super::ProviderFailure>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexUpdateRequest<R> {
    pub resources: R,
    pub previous: crate::codex::CodexRuntimeIdentity,
    pub release: String,
    pub architecture: crate::operations::TargetArchitecture,
    pub package_digest: Digest,
    pub archive: Vec<u8>,
}

impl<R: RuntimeResources> CodexUpdateRequest<R> {
    pub fn new(
        resources: R,
        previous: crate::codex::CodexRuntimeIdentity,
        release: String,
        architecture: crate::operations::TargetArchitecture,
        package_digest: Digest,
        archive: Vec<u8>,
    ) -> Result<Self, HostControlError> {
        let release_is_valid = !release.is_empty()
            && release.len() <= 64
            && release
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'+'));
        if !release_is_valid
            || archive.is_empty()
            || archive.len() > crate::codex::MAXIMUM_PACKAGE_BYTES
            || previous.architecture != architecture
            || previous.primary_container_id != resources.primary_ownership().resource_id
        {
            return Err(HostControlError::invalid(
                "the official Codex update package is outside its bounded contract",
            ));
        }
        Ok(Self {
            resources,
            previous,
            release,
            architecture,
            package_digest,
            archive,
        })
    }
}

impl<R: RuntimeResources> AppServerRequest<R> {
    pub fn new(
        resources: R,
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

impl<R: RuntimeResources> CapturedExecRequest<R> {
    pub fn new(resources: R, argv: Vec<String>) -> Result<Self, HostControlError> {
        let valid = !argv.is_empty()
            && argv.len() <= 256
            && argv
                .iter()
                .all(|argument| argument.len() <= 32 * 1024 && !argument.contains('\0'));
        if valid {
            Ok(Self { resources, argv })
        } else {
            Err(HostControlError::invalid(
                "captured exec argv is empty or outside its bounded contract",
            ))
        }
    }
}

/// Per-resource cleanup facts. Exact physical handles remain in the provider's
/// response extension; shared cleanup compares these ownership receipts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeletionObservation {
    pub ownership: crate::host_control::OwnershipProof,
    pub outcome: DeletionOutcome,
    pub observed_at: crate::network_control::Timestamp,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeletionOutcome {
    Absent,
    Deleted,
    Pending,
    Conflict,
    Unverifiable,
}

/// Bind a shared destructive selection to the exact recorded owned set.
/// Providers observe ownership again before removal; activity is not consent.
pub fn removal_preview<R: RuntimeResources>(
    operation: crate::operations::DestructiveOperation,
    resources: &R,
    plan: &Digest,
    components: Vec<crate::operations::DurabilityScope>,
) -> Result<crate::operations::DestructivePreview, HostControlError> {
    use crate::operations::{
        DestructiveOperation, DestructivePreview, DurabilityScope, OperationScope, ResourceActivity,
    };
    if components.is_empty()
        || components.iter().any(|scope| {
            !matches!(
                scope,
                DurabilityScope::Compute
                    | DurabilityScope::Workspace
                    | DurabilityScope::CodexSession
                    | DurabilityScope::Engine
            )
        })
    {
        return Err(HostControlError::destructive_refused());
    }
    let mut observations = resources.resource_observations()?;
    for resource in &mut observations {
        resource.activity = ResourceActivity::Inactive;
    }
    DestructivePreview::new(
        operation,
        OperationScope::Environment {
            project_id: resources.project_id().clone(),
            environment_id: resources.environment_id().clone(),
        },
        (operation != DestructiveOperation::GarbageCollection).then(|| plan.clone()),
        components,
        &observations,
    )
}

/// Physical package publication either observes the selected runtime or reports
/// a known nonmutating refusal. The lifecycle decides whether it may defer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuntimePackageActivation {
    Active(crate::codex::CodexRuntimeIdentity),
    Refused { reason: String },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeTransportAccess {
    New,
    Retained,
}

/// An owned cancellable byte connection to an already selected primary.
/// Protocol framing and reconnect policy remain with the shared client.
pub trait RuntimeConnection: Send {
    fn take_stdin(&mut self) -> Option<Box<dyn std::io::Write + Send>>;
    fn take_stdout(&mut self) -> Option<Box<dyn std::io::Read + Send>>;
    fn take_stderr(&mut self) -> Option<Box<dyn std::io::Read + Send>>;
    fn try_wait(&mut self) -> std::io::Result<Option<RuntimeExit>>;
    fn terminate(&mut self);
}

/// Captured logical inputs for one physical workspace realization. The shared
/// owner supplies its accepted plan separately through RuntimeEffect.
#[derive(Clone, Debug)]
pub struct RuntimeWorkspaceRequest<R: RuntimeResources> {
    pub configuration: crate::configuration::ConfigurationDocument,
    pub codex_egress: Option<crate::network_control::CodexEgressRequirement>,
    pub environment_instance: crate::environment::EnvironmentInstanceId,
    pub image: ContainerImage,
    pub image_root_layout: Option<super::ImageRootLayout>,
    pub workspace: crate::workspace::PreparedWorkspace,
    pub dev_container_attach: DevContainerAttachIdentity,
    pub projections: crate::projections::PreparedProjectionSet,
    pub prior: Option<R>,
    pub rebuild: bool,
    /// Exact scope removal already committed by the shared lifecycle owner.
    /// A missing retained claim without this authorization is not empty storage.
    pub cleanup: Option<crate::operations::DestructivePreview>,
}

pub fn materialize_projections<P: RuntimeProvider + ?Sized>(
    provider: &mut P,
    resources: &P::ResourceSet,
    previous: &[crate::projections::ProjectionFileRecord],
    files: Vec<crate::projections::ProjectionFile>,
    context: Vec<crate::projections::ContextInjectionFile>,
    requirements: Option<crate::projections::PreparedManagedCodexRequirements>,
) -> Result<Vec<crate::projections::ProjectionFileRecord>, super::ProviderFailure> {
    let files = provider.reconcile_projection_files(resources, previous, files)?;
    provider.publish_context_injection(resources, context)?;
    provider.reconcile_codex_managed_requirements(resources, requirements)?;
    Ok(files)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeExit {
    pub exit_code: Option<i32>,
}

/// Read-only physical discovery. The adapter retains its closed observations
/// and exposes the existing capability and environment report contracts.
pub trait RuntimeDiscovery<R: RuntimeResources>: Serialize {
    fn target(&self) -> &R::Target;
    fn architecture(&self) -> crate::operations::TargetArchitecture;
    fn capabilities(
        &self,
        configuration: &crate::configuration::ConfigurationDocument,
        observed_at: &str,
        expires_at: &str,
    ) -> Result<
        crate::configuration::BackendCapabilityInput,
        crate::configuration::ConfigurationError,
    >;
    fn environment_state(
        &self,
        resources: &R,
        plan: Digest,
        evidence: crate::operations::ContractRecordReference,
        updated_at: String,
    ) -> Result<crate::operations::EnvironmentStateRecord, HostControlError>;
}

/// The two existing private Hub channels retain their distinct credentials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuntimeHubAccess {
    Admin,
    Reconcile,
}

pub fn launch_operation_id(
    request: &crate::runtime_control::CreateFreshRequest,
) -> Result<Id, HostControlError> {
    let digest =
        crate::runtime_control::RuntimeControllerRemoteRequest::CreateFresh(request.clone())
            .digest()?;
    Id::new(format!("runtime-launch-{}", &digest.as_str()[7..39]))
}

/// Context comes from Spacesuit's operation names, never command output.
pub fn at_step(step: &str, mut error: HostControlError) -> HostControlError {
    error.message = format!("{step}: {}", error.message);
    error
}

pub fn effect_failure(failure: super::ProviderFailure) -> HostControlError {
    let mut error = if failure.may_have_mutated {
        HostControlError::partial_state()
    } else {
        HostControlError::backend_failure(failure.retryable)
    };
    if let Some(diagnostic) = failure.diagnostic {
        error.message = format!("{}: {}", diagnostic.code, diagnostic.detail);
    }
    error
}
