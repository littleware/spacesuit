#[cfg(unix)]
use crate::hub_state::ProjectPreference;
#[cfg(unix)]
use crate::provider_requests::*;
#[cfg(unix)]
use crate::slack_render::render_slack_app_home;
use std::{
    fmt,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::{Cursor, Read, Write},
    os::unix::net::UnixStream,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
#[cfg(unix)]
use serde_json::json;
#[cfg(unix)]
use spacesuit_agent_session::{AgentSessionIdentity, Identifier, decode_strict_json};
#[cfg(unix)]
use spacesuit_core::configuration::Digest;
#[cfg(unix)]
use spacesuit_core::host_control::Id as HostControlId;
#[cfg(unix)]
use spacesuit_core::runtime_control::{
    CreateFreshOperation, CreateFreshRequest, RUNTIME_CONTROLLER_CONTRACT_VERSION,
    RuntimeControllerCapabilitySnapshot, RuntimeControllerEnvironmentCapability,
    RuntimeControllerErrorCode, RuntimeControllerOutcome, RuntimeControllerReceipt,
    RuntimeControllerRemoteReceipt, RuntimeControllerRemoteRequest, RuntimeControllerRequest,
};
#[cfg(unix)]
use spacesuit_core::workspace::{WorkspaceRef, WorkspaceRefKind};
#[cfg(unix)]
use zeroize::{Zeroize, Zeroizing};

#[cfg(unix)]
use crate::controller::provider_questions;
#[cfg(unix)]
use crate::driver::{
    DriverMissionControlSnapshot, DriverMissionControlState, PendingDisplayBudget,
    RetainedPendingRequestDisplay,
};
#[cfg(unix)]
use crate::hub_state::{
    HubCreationJob, HubCreationProgress, HubCreationReadyDelivery, HubCreationTarget,
    HubEnvironmentSessionRoute,
};
#[cfg(unix)]
use crate::mission_control::{
    MissionControlAgent, MissionControlAgentState, MissionControlAttention,
    MissionControlBlankTask, MissionControlBlankTaskLink, MissionControlBlankTaskState,
    MissionControlCreationChoice, MissionControlCreationExistingTask, MissionControlCreationField,
    MissionControlCreationPage, MissionControlCreationTaskPage, MissionControlCreationView,
    MissionControlEnvironment, MissionControlEnvironmentState, MissionControlNavigation,
    MissionControlNavigationIntent, MissionControlNotificationChoice, MissionControlPendingRequest,
    MissionControlPendingRequestKind, MissionControlProject, MissionControlSnapshot,
    MissionControlTaskCursor, MissionControlTaskLink, MissionControlThreadCounts,
    MissionControlThreadState, MissionControlView, ProviderCreationMode, ProviderCreationSelection,
    ProviderCreationSource, mission_control_navigation_intents, mission_control_revision,
    task_state_label, visible_mission_control_blank_tasks, visible_mission_control_tasks,
};
#[cfg(unix)]
use crate::mission_control_correlation::{
    MissionControlCorrelationKey, MissionControlCorrelationPurpose, MissionControlStaticAction,
    mission_control_correlation_expiry, mission_control_correlation_issued_at,
    mission_control_correlation_refresh_epoch,
};
#[cfg(unix)]
use crate::slack_transport::{
    SLACK_CREATION_READY_TEXT, SlackCreationReadyUpdate, SlackModalRef, SlackNewTaskAction,
    SlackNewTaskRequest, SlackRemotePairDelivery, SlackSettingsAction, SlackSettingsMetadata,
    SlackSettingsRequest, validate_home_approval_modal, validate_home_question_modal,
};
#[cfg(unix)]
use crate::state::PendingOwnerRequestKind;
#[cfg(unix)]
use crate::{
    AcquiredAttachment, AttachmentAcquisition, BoundedText, ContentKeyStore, DriverBinding,
    DriverCommand, DriverCommandEnvelope, DriverEvent, DriverThreadRecord, DriverThreadState,
    EncryptedSpool, HubAttachmentTarget, HubLifecycleAction, HubLifecycleJob, HubLifecycleResult,
    HubOwnerLease, HubProjectRoute, HubProjectSetupFailure, HubProviderAttachment,
    HubProviderRegistration, HubSshCredentialStore, HubState, HubStateStore, InboundAction,
    LocalBindingTarget, MAX_HUB_LIFECYCLE_CYCLES, MAX_QUEUED_JOBS, MappedAttachmentResolver,
    NativeCodexDriver, NotificationHint, OpaqueRef, OutboundPresentation,
    PendingDriverRouteBinding, ProjectNotificationPolicy, ProviderConversation,
    ProviderDeliveryReceipt, ProviderIdentity, ProviderOutboundEnvelope, ProviderPoll,
    ProviderReconciliation, ProviderRouteCandidate, ProviderWatermark, RadioBinding,
    RadioController, RadioCore, RadioErrorCode, RadioFence, RadioProviderPort, RadioService,
    RadioServiceStep, RadioStateStore, RadioTimestamp, ResultArtifactSource,
    RuntimeControllerClientError, RuntimeControllerClientErrorCode, SlackConnection,
    SlackCredentials, SlackHubLifecycleDelivery, SlackHubResumeDelivery,
    SlackMissionControlAgentAction, SlackMissionControlAgentControl, SlackReceive,
    SlackRouteReceive, SlackTransport, ThreadLifecycle,
};
use crate::{HubEnvironmentRoute, HubProjectSetup, RadioError, RadioId, RuntimeControllerClient};

#[cfg(unix)]
#[path = "hub_collaboration.rs"]
mod collaboration;

#[cfg(unix)]
#[path = "hub_discovery.rs"]
mod discovery;

#[cfg(unix)]
mod private_control;
#[cfg(unix)]
use private_control::{AdminConnection, HubControlListener};
pub use spacesuit_core::runtime_control::hub_control::MAX_BODY_BYTES as MAX_HUB_ADMIN_BODY_BYTES;
#[cfg(unix)]
use spacesuit_core::runtime_control::hub_control::{
    self, HubControlAction, IO_TIMEOUT as ADMIN_IO_TIMEOUT,
    MAX_HEADER_BYTES as MAX_ADMIN_HEADER_BYTES, MAX_RESPONSE_BYTES as MAX_ADMIN_RESPONSE_BYTES,
    UNREGISTER_READ_TIMEOUT as ADMIN_UNREGISTER_READ_TIMEOUT,
};
#[cfg(unix)]
const APP_HOME_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
#[cfg(unix)]
const RUNTIME_CONTROLLER_CAPABILITY_TTL: Duration = Duration::from_secs(10 * 60);
#[cfg(unix)]
const ENVIRONMENT_SESSION_RECOVERY_WINDOW: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub struct HubRuntimeError {
    code: &'static str,
    message: &'static str,
    #[cfg(unix)]
    fail_stop: bool,
}

impl HubRuntimeError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self {
            code,
            message,
            #[cfg(unix)]
            fail_stop: false,
        }
    }

    #[cfg(unix)]
    const fn fail_stop(mut self) -> Self {
        self.fail_stop = true;
        self
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    #[cfg(unix)]
    const fn requires_fail_stop(&self) -> bool {
        self.fail_stop
    }
}

impl From<RadioError> for HubRuntimeError {
    fn from(error: RadioError) -> Self {
        Self::new(error.code.as_str(), error.message())
    }
}

impl fmt::Display for HubRuntimeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for HubRuntimeError {}

#[derive(Clone, Debug)]
pub struct HubConfig {
    pub state_root: PathBuf,
    pub secrets_root: PathBuf,
    pub socket: PathBuf,
    pub runtime_controller: RuntimeControllerClient,
    pub private_control: Option<HubControlConfig>,
}

#[derive(Clone, Debug)]
pub struct HubControlConfig {
    pub address: std::net::SocketAddr,
    pub installation: spacesuit_core::configuration::Digest,
    pub tls_directory: PathBuf,
}

impl HubConfig {
    pub fn new(
        state_root: impl Into<PathBuf>,
        secrets_root: impl Into<PathBuf>,
        socket: impl Into<PathBuf>,
    ) -> Result<Self, HubRuntimeError> {
        let config = Self {
            state_root: state_root.into(),
            secrets_root: secrets_root.into(),
            socket: socket.into(),
            runtime_controller: RuntimeControllerClient::default(),
            private_control: None,
        };
        if !config.state_root.is_absolute()
            || !config.secrets_root.is_absolute()
            || !config.socket.is_absolute()
            || config.state_root == config.secrets_root
            || config.state_root.starts_with(&config.secrets_root)
            || config.secrets_root.starts_with(&config.state_root)
            || config.socket.starts_with(&config.state_root)
            || config.socket.starts_with(&config.secrets_root)
            || config.socket.as_os_str().len() > 4_096
        {
            return Err(HubRuntimeError::new(
                "HUB_CONFIG",
                "Hub paths must be distinct bounded absolute paths",
            ));
        }
        Ok(config)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubStatus {
    pub ready: bool,
    pub enabled: bool,
    pub panic_locked: bool,
    pub provider_count: usize,
    pub project_count: usize,
    pub environment_count: usize,
    pub thread_count: usize,
    pub attachment_count: usize,
    pub outbox_count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum HubAdminResult {
    ProjectSetup {
        setup: Option<Box<HubProjectSetup>>,
    },
    Collaboration {
        #[serde(rename = "radioEnabled")]
        radio_enabled: bool,
        generation: u64,
        enabled: bool,
        #[serde(rename = "readyEnvironments")]
        ready_environments: usize,
        #[serde(rename = "cleanupPending")]
        cleanup_pending: usize,
        #[serde(rename = "pendingFiles")]
        pending_files: usize,
        #[serde(rename = "bindingReady")]
        binding_ready: bool,
        #[serde(rename = "setupPhase")]
        setup_phase: Option<crate::CompanionSetupPhase>,
        #[serde(rename = "reconciliationPending")]
        reconciliation_pending: bool,
        #[serde(rename = "reconciliationPages")]
        reconciliation_pages: u64,
        failure: Option<spacesuit_collaboration_protocol::communication::ErrorCode>,
        #[serde(rename = "unsupportedRetainedState")]
        unsupported_retained_state: bool,
        #[serde(rename = "workerRunning")]
        worker_running: bool,
    },
    Status {
        status: HubStatus,
    },
    EnvironmentRoute {
        route: Option<Box<HubEnvironmentRoute>>,
    },
    EnvironmentCredential {
        credential_ref: RadioId,
        public_key: String,
    },
    Accepted {
        action: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubAdminFailure {
    pub code: String,
    pub message: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HubAdminResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<HubAdminResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<HubAdminFailure>,
}

#[cfg(unix)]
impl HubAdminResponse {
    fn success(result: HubAdminResult) -> Self {
        Self {
            ok: true,
            result: Some(result),
            error: None,
        }
    }

    fn failure(error: &HubRuntimeError) -> Self {
        Self {
            ok: false,
            result: None,
            error: Some(HubAdminFailure {
                code: error.code.to_owned(),
                message: error.message.to_owned(),
            }),
        }
    }

    fn validate(&self) -> Result<(), HubRuntimeError> {
        if self.ok != (self.result.is_some() && self.error.is_none()) {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "Hub response has an invalid result shape",
            ));
        }
        Ok(())
    }
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum AdminAction {
    Status,
    Enable,
    EnableForLaunch,
    Disable,
    Panic,
    Shutdown,
    InstallSlackCredentials,
    EnsureEnvironmentCredential,
    RetireEnvironmentCredential,
    InstallEnvironmentKnownHost,
    GetEnvironment,
    RegisterProvider,
    RegisterProjectChannel,
    EnsureProjectSetup,
    GetProjectSetup,
    SetProjectNotificationPolicy,
    ConfigureCollaboration,
    SetCollaborationPayload,
    RegisterCollaborationEnvironment,
    GetCollaboration,
    DetachProjectChannel,
    RegisterEnvironment,
    SetDefaultEnvironment,
    MarkEnvironmentUnavailable,
    UnregisterEnvironment,
}

#[cfg(unix)]
impl AdminAction {
    fn parse(value: &str) -> Result<Self, HubRuntimeError> {
        match value {
            "status" => Ok(Self::Status),
            "enable" => Ok(Self::Enable),
            "enable-for-launch" => Ok(Self::EnableForLaunch),
            "disable" => Ok(Self::Disable),
            "panic" => Ok(Self::Panic),
            "shutdown" => Ok(Self::Shutdown),
            "install-slack-credentials" => Ok(Self::InstallSlackCredentials),
            "ensure-environment-credential" => Ok(Self::EnsureEnvironmentCredential),
            "retire-environment-credential" => Ok(Self::RetireEnvironmentCredential),
            "install-environment-known-host" => Ok(Self::InstallEnvironmentKnownHost),
            "get-environment" => Ok(Self::GetEnvironment),
            "register-provider" => Ok(Self::RegisterProvider),
            "register-project-channel" => Ok(Self::RegisterProjectChannel),
            "ensure-project-setup" => Ok(Self::EnsureProjectSetup),
            "get-project-setup" => Ok(Self::GetProjectSetup),
            "set-project-notification-policy" => Ok(Self::SetProjectNotificationPolicy),
            "configure-collaboration" => Ok(Self::ConfigureCollaboration),
            "set-collaboration-payload" => Ok(Self::SetCollaborationPayload),
            "register-collaboration-environment" => Ok(Self::RegisterCollaborationEnvironment),
            "get-collaboration" => Ok(Self::GetCollaboration),
            "detach-project-channel" => Ok(Self::DetachProjectChannel),
            "register-environment" => Ok(Self::RegisterEnvironment),
            "set-default-environment" => Ok(Self::SetDefaultEnvironment),
            "mark-environment-unavailable" => Ok(Self::MarkEnvironmentUnavailable),
            "unregister-environment" => Ok(Self::UnregisterEnvironment),
            _ => Err(HubRuntimeError::new(
                "HUB_ACTION",
                "Hub admin action is not supported",
            )),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Enable => "enable",
            Self::EnableForLaunch => "enable-for-launch",
            Self::Disable => "disable",
            Self::Panic => "panic",
            Self::Shutdown => "shutdown",
            Self::InstallSlackCredentials => "install-slack-credentials",
            Self::EnsureEnvironmentCredential => "ensure-environment-credential",
            Self::RetireEnvironmentCredential => "retire-environment-credential",
            Self::InstallEnvironmentKnownHost => "install-environment-known-host",
            Self::GetEnvironment => "get-environment",
            Self::RegisterProvider => "register-provider",
            Self::RegisterProjectChannel => "register-project-channel",
            Self::EnsureProjectSetup => "ensure-project-setup",
            Self::GetProjectSetup => "get-project-setup",
            Self::SetProjectNotificationPolicy => "set-project-notification-policy",
            Self::ConfigureCollaboration => "configure-collaboration",
            Self::SetCollaborationPayload => "set-collaboration-payload",
            Self::RegisterCollaborationEnvironment => "register-collaboration-environment",
            Self::GetCollaboration => "get-collaboration",
            Self::DetachProjectChannel => "detach-project-channel",
            Self::RegisterEnvironment => "register-environment",
            Self::SetDefaultEnvironment => "set-default-environment",
            Self::MarkEnvironmentUnavailable => "mark-environment-unavailable",
            Self::UnregisterEnvironment => "unregister-environment",
        }
    }

    const fn expects_body(self) -> bool {
        matches!(
            self,
            Self::InstallSlackCredentials
                | Self::EnsureEnvironmentCredential
                | Self::RetireEnvironmentCredential
                | Self::InstallEnvironmentKnownHost
                | Self::GetEnvironment
                | Self::RegisterProvider
                | Self::RegisterProjectChannel
                | Self::EnsureProjectSetup
                | Self::GetProjectSetup
                | Self::SetProjectNotificationPolicy
                | Self::ConfigureCollaboration
                | Self::SetCollaborationPayload
                | Self::RegisterCollaborationEnvironment
                | Self::GetCollaboration
                | Self::DetachProjectChannel
                | Self::RegisterEnvironment
                | Self::SetDefaultEnvironment
                | Self::MarkEnvironmentUnavailable
                | Self::UnregisterEnvironment
        )
    }

    const fn reconfigures_live_runtime(self) -> bool {
        !matches!(
            self,
            Self::Status
                | Self::Shutdown
                | Self::GetEnvironment
                | Self::RetireEnvironmentCredential
                | Self::GetProjectSetup
                | Self::GetCollaboration
        )
    }
}

#[cfg(unix)]
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct AdminHeader {
    action: AdminAction,
}

#[cfg(unix)]
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackCredentialBody {
    credential_ref: RadioId,
    app_token: String,
    bot_token: String,
}

#[cfg(unix)]
impl Drop for SlackCredentialBody {
    fn drop(&mut self) {
        self.app_token.zeroize();
        self.bot_token.zeroize();
    }
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectIdBody {
    project_id: RadioId,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectSetupBody {
    project_id: RadioId,
    #[serde(default)]
    channel_name: Option<String>,
    credential_ref: RadioId,
    #[serde(default)]
    owner_user_id: Option<RadioId>,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProjectNotificationPolicyBody {
    project_id: RadioId,
    policy: crate::ProjectNotificationPolicy,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentCredentialBody {
    credential_ref: RadioId,
    #[serde(default)]
    retained: bool,
    #[serde(default)]
    known_host: Option<EnvironmentObservedHost>,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentObservedHost {
    host: RadioId,
    port: u16,
    host_public_key: String,
}

#[cfg(unix)]
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentCredentialRetirementBody {
    project_id: RadioId,
    environment_id: RadioId,
    expected_route_generation: u64,
    expected_environment_generation: u64,
    active_credential_ref: RadioId,
    retired_credential_ref: RadioId,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentIdBody {
    environment_id: RadioId,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentKnownHostBody {
    credential_ref: RadioId,
    host: RadioId,
    port: u16,
    host_public_key: String,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentBody {
    expected_route_generation: Option<u64>,
    route: HubEnvironmentRoute,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(untagged)]
enum EnvironmentRegistrationBody {
    Native(EnvironmentBody),
    Runtime(RuntimeEnvironmentBody),
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RuntimeEnvironmentBody {
    receipt: spacesuit_core::runtime_control::FreshReceipt,
    #[serde(default)]
    session_name: Option<spacesuit_core::environment::EnvironmentInstanceId>,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DefaultEnvironmentBody {
    project_id: RadioId,
    environment_id: RadioId,
}

/// Result of reading at most one route-neutral delivery from the installation's
/// single Slack Socket Mode connection.
#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HubSlackPumpStep {
    Idle,
    Disconnected,
    AppHomeOpened {
        request: ProviderHomeOpened,
    },
    Navigation {
        request: ProviderNavigationRequest,
    },
    NotificationPolicy {
        request: ProviderNotificationRequest,
    },
    Settings {
        request: SlackSettingsRequest,
    },
    NewTask {
        request: SlackNewTaskRequest,
    },
    LifecycleCapabilityRequired,
    LifecycleSelection {
        project: HubProjectRoute,
        delivery_id: RadioId,
        request_id: RadioId,
        provider_thread_id: RadioId,
    },
    Lifecycle {
        project: HubProjectRoute,
        delivery: SlackHubLifecycleDelivery,
    },
    Resume {
        project: HubProjectRoute,
        delivery: SlackHubResumeDelivery,
    },
    RemotePair {
        binding: RadioBinding,
        delivery: SlackRemotePairDelivery,
    },
    Routed {
        binding: RadioBinding,
    },
    ControllerInteraction {
        binding: RadioBinding,
    },
    InteractionHandled {
        delivery_id: RadioId,
    },
    PermanentlyRejected {
        delivery_id: RadioId,
    },
}

#[cfg(unix)]
struct HubSlackShared {
    connection: SlackConnection,
    queues: BTreeMap<RadioId, VecDeque<ProviderPoll>>,
    claimed_routes: BTreeSet<RadioId>,
    collaboration_incoming: VecDeque<collaboration::OwnerMessage>,
}

#[cfg(unix)]
impl HubSlackShared {
    fn open_question(
        &mut self,
        delivery: &RadioId,
        trigger: &str,
        binding: &RadioBinding,
        service: Option<&mut HubRadioService>,
        locator: &OpaqueRef,
        at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let view = self.connection.start_question_view(delivery, trigger)?;
        let form = service
            .map(|service| service.open_question(locator, at))
            .transpose()
            .map(Option::flatten);
        self.connection
            .finish_question_view(&view, &binding.provider_route(), form.as_ref())?;
        form.map(|_| ())
    }
}

/// One ingress reader and output transport shared by every route belonging to
/// the same Slack installation. Route ports never read from Socket Mode.
#[cfg(unix)]
pub struct HubSlackRouter {
    shared: Rc<RefCell<HubSlackShared>>,
}

#[cfg(unix)]
impl HubSlackRouter {
    #[must_use]
    pub fn new(connection: SlackConnection) -> Self {
        Self {
            shared: Rc::new(RefCell::new(HubSlackShared {
                connection,
                queues: BTreeMap::new(),
                claimed_routes: BTreeSet::new(),
                collaboration_incoming: VecDeque::new(),
            })),
        }
    }

    /// Claim the provider side of one exact persisted attachment route.
    pub fn route_port(
        &self,
        provider_attachment_id: RadioId,
        notification_policy: ProjectNotificationPolicy,
        owner_user_id: RadioId,
    ) -> Result<HubSlackRoutePort, RadioError> {
        let mut shared = self.shared.borrow_mut();
        if !shared.claimed_routes.insert(provider_attachment_id.clone()) {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Slack route already has a controller",
            ));
        }
        shared
            .queues
            .entry(provider_attachment_id.clone())
            .or_default();
        drop(shared);
        Ok(HubSlackRoutePort {
            provider_attachment_id,
            notification_policy,
            owner_user_id,
            notification_context: None,
            input_after: None,
            history_walk: Default::default(),
            shared: Rc::clone(&self.shared),
        })
    }

    /// Discard only queues that can no longer belong to the current committed
    /// routes. Existing route ports and the shared Socket Mode connection stay
    /// alive.
    fn reconcile_attachment_routes(&self, eligible: &BTreeSet<RadioId>, reset: &BTreeSet<RadioId>) {
        let mut shared = self.shared.borrow_mut();
        shared.queues.retain(|attachment_id, queue| {
            if !eligible.contains(attachment_id) {
                return false;
            }
            if reset.contains(attachment_id) {
                queue.clear();
            }
            true
        });
        shared
            .claimed_routes
            .retain(|attachment_id| eligible.contains(attachment_id));
    }

    fn discard_attachment_routes(&self, discarded: &BTreeSet<RadioId>) {
        let mut shared = self.shared.borrow_mut();
        shared
            .queues
            .retain(|attachment_id, _| !discarded.contains(attachment_id));
        shared
            .claimed_routes
            .retain(|attachment_id| !discarded.contains(attachment_id));
    }

    /// Authorize and normalize one provider delivery, then enqueue it only for
    /// the selected attachment controller. The selector must durably reserve a
    /// new root before returning its binding.
    fn route_once(
        &self,
        observed_at: RadioTimestamp,
        state: &mut HubState,
        store: &dyn HubStateAccess,
        services: &mut BTreeMap<RadioId, HubRadioService>,
        mission_control_correlations: &MissionControlCorrelationKey,
        runtime_controller_capability: Option<&RuntimeControllerCapabilitySnapshot>,
    ) -> Result<HubSlackPumpStep, RadioError> {
        let received = self.shared.borrow_mut().connection.receive_routable()?;
        if let Some(delivery_id) = received.owner_delivery_id() {
            let authorization = received.owner_request().and_then(|request| {
                let request = request.expect("owner delivery has a normalized request");
                authorize_provider_owner_request(state, &request)
            });
            if authorization.is_err() {
                self.acknowledge(delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected {
                    delivery_id: delivery_id.clone(),
                });
            }
        }
        let routed = match received {
            SlackRouteReceive::Idle => return Ok(HubSlackPumpStep::Idle),
            SlackRouteReceive::Disconnect => return Ok(HubSlackPumpStep::Disconnected),
            SlackRouteReceive::AppHomeOpened(request) => {
                return Ok(HubSlackPumpStep::AppHomeOpened { request });
            }
            SlackRouteReceive::MissionControlNavigation(request) => {
                return Ok(HubSlackPumpStep::Navigation { request });
            }
            SlackRouteReceive::MissionControlNotificationPolicy(request) => {
                return Ok(HubSlackPumpStep::NotificationPolicy { request });
            }
            SlackRouteReceive::Settings(request) => {
                return Ok(HubSlackPumpStep::Settings { request });
            }
            SlackRouteReceive::MissionControlLifecycleControl(request) => {
                let delivery_id = request.delivery_id.clone();
                if runtime_controller_capability.is_none() {
                    // Owner authentication above permits a bounded read. Verify
                    // the signed target only after receiving fresh capabilities.
                    return Ok(HubSlackPumpStep::LifecycleCapabilityRequired);
                }
                let choice = match authorize_mission_control_lifecycle_control(
                    state,
                    mission_control_correlations,
                    runtime_controller_capability,
                    &request,
                    &observed_at,
                ) {
                    Ok(choice) => choice,
                    Err(error) if !error.retryable => {
                        self.shared
                            .borrow_mut()
                            .connection
                            .acknowledge(&delivery_id)?;
                        return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
                    }
                    Err(error) => return Err(error),
                };
                let action_label = match request.action {
                    HubLifecycleAction::Stop => "Stop",
                    HubLifecycleAction::Restart => "Restart",
                    HubLifecycleAction::Delete => "Delete",
                };
                let text = format!(
                    "{action_label} requested for environment `{}`. Lifecycle results will appear in this thread.",
                    choice.environment_id,
                );
                // Keep the Socket Mode delivery unacknowledged while the
                // deterministic root is projected. The caller durably accepts
                // the lifecycle job before acknowledging this delivery.
                let provider_thread_id =
                    self.shared.borrow().connection.post_mission_control_root(
                        &choice.project.conversation_id,
                        &request.job_id,
                        &text,
                    )?;
                return Ok(HubSlackPumpStep::Lifecycle {
                    project: choice.project,
                    delivery: SlackHubLifecycleDelivery {
                        delivery_id: request.delivery_id,
                        job_id: request.job_id,
                        provider_thread_id,
                        principal_id: request.owner_user_id,
                        is_new_root: true,
                        expected_environment_generation: choice
                            .lifecycle_capability
                            .as_ref()
                            .and_then(HubLifecycleCapability::environment_generation),
                        expected_app_server_process_generation: choice
                            .lifecycle_capability
                            .as_ref()
                            .and_then(HubLifecycleCapability::app_server_process_generation),
                        controller_capability_revision: choice
                            .lifecycle_capability
                            .as_ref()
                            .map(HubLifecycleCapability::revision)
                            .transpose()?,
                        content_digest: request.content_digest,
                        action: request.action,
                        environment_id: Some(choice.environment_id),
                    },
                });
            }
            SlackRouteReceive::NewTask(request) => {
                return Ok(HubSlackPumpStep::NewTask { request });
            }
            SlackRouteReceive::MissionControlAgentControl(request) => {
                let delivery_id = request.delivery_id.clone();
                let binding = match authorize_mission_control_agent_control(
                    state,
                    services,
                    mission_control_correlations,
                    &request,
                    &observed_at,
                ) {
                    Ok(binding) => binding,
                    Err(error) if !error.retryable => {
                        self.shared
                            .borrow_mut()
                            .connection
                            .acknowledge(&delivery_id)?;
                        return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
                    }
                    Err(error) => return Err(error),
                };
                if matches!(
                    &request.action,
                    SlackMissionControlAgentAction::OpenSteer { .. }
                ) {
                    self.shared
                        .borrow_mut()
                        .connection
                        .open_mission_control_steer(&request)?;
                    return Ok(HubSlackPumpStep::ControllerInteraction { binding });
                }
                if matches!(
                    &request.action,
                    SlackMissionControlAgentAction::OpenQuestion { .. }
                        | SlackMissionControlAgentAction::OpenApproval { .. }
                ) {
                    let (correlation, kind) =
                        request.action.pending_owner_interaction().ok_or_else(|| {
                            radio_error(
                                RadioErrorCode::Authority,
                                false,
                                "Home request has no exact pending interaction",
                            )
                        })?;
                    if let SlackMissionControlAgentAction::OpenQuestion { trigger_id, .. } =
                        &request.action
                    {
                        let mut shared = self.shared.borrow_mut();
                        shared.open_question(
                            &delivery_id,
                            trigger_id.as_str(),
                            &binding,
                            services.get_mut(&binding.binding_id),
                            correlation,
                            &observed_at,
                        )?;
                        return Ok(HubSlackPumpStep::ControllerInteraction { binding });
                    }
                    let display = services.get(&binding.binding_id).and_then(|service| {
                        service.pending_owner_request_display(correlation, kind, &observed_at)
                    });
                    let Some(display) = display else {
                        self.shared
                            .borrow_mut()
                            .connection
                            .open_mission_control_pending_unavailable(
                                &request,
                                &binding.provider_route(),
                            )?;
                        return Ok(HubSlackPumpStep::ControllerInteraction { binding });
                    };
                    let mut shared = self.shared.borrow_mut();
                    shared.connection.open_mission_control_approval(
                        &request,
                        &binding.provider_route(),
                        &display.text,
                    )?;
                    return Ok(HubSlackPumpStep::ControllerInteraction { binding });
                }
                let mut shared = self.shared.borrow_mut();
                if queued_delivery_count(&shared.queues) == MAX_QUEUED_JOBS {
                    return Err(radio_error(
                        RadioErrorCode::QueueFull,
                        true,
                        "Hub Slack ingress queue is full",
                    ));
                }
                let envelope = request.normalize(&binding.provider_route(), observed_at.clone())?;
                shared
                    .queues
                    .entry(binding.binding_id.clone())
                    .or_default()
                    .push_back(ProviderPoll::Delivery(Box::new(envelope)));
                return Ok(HubSlackPumpStep::Routed { binding });
            }
            SlackRouteReceive::PermanentlyRejected(delivery_id) => {
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            SlackRouteReceive::Delivery(routed) => routed,
        };
        let delivery_id = routed.delivery_id().clone();
        if let Some((project_id, companion)) = state.collaboration().and_then(|metadata| {
            metadata.projects.iter().find_map(|(project, record)| {
                record
                    .binding
                    .as_ref()
                    .filter(|binding| binding.conversation_id == routed.candidate().conversation_id)
                    .map(|binding| (project.clone(), binding.clone()))
            })
        }) {
            let candidate = routed.candidate();
            let provider = state.provider(&companion.provider_registration_id);
            let authorized = provider.is_some_and(|provider| {
                provider.identity() == candidate.provider
                    && provider.owner_user_id == candidate.owner_user_id
            }) && state.project(&project_id).is_some_and(|project| {
                project.provider_registration_id == companion.provider_registration_id
                    && project
                        .authorized_principals
                        .contains(&candidate.owner_user_id)
            }) && state.mode().enabled()
                && !state.mode().panic_locked()
                && state
                    .collaboration()
                    .and_then(|m| m.projects.get(&project_id))
                    .is_some_and(|p| p.configuration.enabled)
                && !candidate.is_new_root;
            let message = routed.collaboration_message();
            if !authorized || message.is_err() {
                self.acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            let (event_id, message) = message?;
            let expires_at = routed
                .input_timestamp()?
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "companion input timestamp is missing",
                    )
                })?
                .instant()
                .as_second()
                .max(0) as u64
                + spacesuit_collaboration_protocol::communication::MAX_CONTEXT_SECONDS;
            if expires_at <= jiff::Timestamp::now().as_second().max(0) as u64 {
                self.acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            let mut shared = self.shared.borrow_mut();
            if shared.collaboration_incoming.len() < 32
                && !shared
                    .collaboration_incoming
                    .iter()
                    .any(|queued| queued.event_id == event_id)
            {
                shared
                    .collaboration_incoming
                    .push_back(collaboration::OwnerMessage {
                        project: project_id,
                        channel: companion.conversation_id,
                        root: candidate.provider_thread_id.clone(),
                        message,
                        event_id,
                        delivery_id,
                        expires_at,
                    });
            }
            // Admission is persisted before acknowledgement or native input.
            return Ok(HubSlackPumpStep::Idle);
        }
        let project = match authorize_provider_project(state, routed.candidate()) {
            Ok(project) => project,
            Err(error) if !error.retryable => {
                self.acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Err(error) => return Err(error),
        };
        if let Some(job) = state.creation_for_root(
            &project.provider_registration_id,
            &routed.candidate().conversation_id,
            &routed.candidate().provider_thread_id,
        ) {
            if job.ready_publication_pending()
                || (job.ready_delivery == Some(HubCreationReadyDelivery::Confirmed)
                    && job.progress == HubCreationProgress::Ready)
            {
                // This may be post-Ready input. Leave it with Slack's existing
                // retry/history recovery until the durable boundary is known.
                return Ok(HubSlackPumpStep::Idle);
            }
            self.acknowledge(&delivery_id)?;
            let _ = self.post_thread_notice(&job.conversation_id, &routed.candidate().provider_thread_id, &delivery_id,
                "This task is not ready for input. Your message was not saved or sent. Wait for the Ready reply, then send it again.");
            return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
        }
        if let Some(cutoff) = state
            .provider_attachment_for_thread(
                &project.provider_registration_id,
                &routed.candidate().conversation_id,
                &routed.candidate().provider_thread_id,
            )
            .and_then(|attachment| attachment.input_after.as_ref())
        {
            match routed.input_timestamp() {
                Ok(Some(timestamp)) if timestamp.instant() <= cutoff.instant() => {
                    self.acknowledge(&delivery_id)?;
                    return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
                }
                Err(_) => {
                    self.acknowledge(&delivery_id)?;
                    return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
                }
                _ => {}
            }
        }
        let pairing = self
            .shared
            .borrow()
            .connection
            .classify_remote_pair(&routed);
        match pairing {
            Ok(Some(delivery)) => {
                let binding = remote_pair_binding(state, &project, routed.candidate());
                return match binding {
                    Ok(binding) => Ok(HubSlackPumpStep::RemotePair { binding, delivery }),
                    Err(_) => {
                        self.acknowledge(&delivery_id)?;
                        Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id })
                    }
                };
            }
            Err(_) => {
                self.acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Ok(None) => {}
        }
        let lifecycle = self
            .shared
            .borrow()
            .connection
            .classify_hub_lifecycle(&routed);
        match lifecycle {
            Ok(Some(delivery)) => {
                return Ok(HubSlackPumpStep::LifecycleSelection {
                    project,
                    delivery_id: delivery.delivery_id,
                    request_id: delivery.job_id,
                    provider_thread_id: delivery.provider_thread_id,
                });
            }
            Err(error) if !error.retryable => {
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Err(error) => return Err(error),
            Ok(None) => {}
        }
        let resume = self.shared.borrow().connection.classify_hub_resume(&routed);
        match resume {
            Ok(Some(delivery)) => {
                return Ok(HubSlackPumpStep::Resume { project, delivery });
            }
            Err(error) if !error.retryable => {
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Err(error) => return Err(error),
            Ok(None) => {}
        }
        let binding = match select_provider_binding_with_store(state, store, routed.candidate()) {
            Ok(binding) => binding,
            Err(error) if !error.retryable => {
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Err(error) => return Err(error),
        };

        let mut shared = self.shared.borrow_mut();
        if queued_delivery_count(&shared.queues) == MAX_QUEUED_JOBS {
            return Err(radio_error(
                RadioErrorCode::QueueFull,
                true,
                "Hub Slack ingress queue is full",
            ));
        }
        let normalized = shared.connection.normalize_routable(
            routed,
            &binding.provider_route(),
            observed_at.clone(),
        )?;
        let Some(normalized) = normalized else {
            return Ok(HubSlackPumpStep::ControllerInteraction { binding });
        };
        let poll = match normalized {
            SlackReceive::QuestionLauncher {
                delivery_id,
                trigger_id,
                interaction_correlation_ref,
            } => {
                shared.open_question(
                    &delivery_id,
                    trigger_id.as_str(),
                    &binding,
                    services.get_mut(&binding.binding_id),
                    &interaction_correlation_ref,
                    &observed_at,
                )?;
                return Ok(HubSlackPumpStep::ControllerInteraction { binding });
            }
            SlackReceive::Delivery(envelope) => ProviderPoll::Delivery(envelope),
            SlackReceive::AttachmentIntent(intent) => ProviderPoll::AttachmentIntent(intent),
            SlackReceive::PermanentlyRejected(delivery_id) => {
                ProviderPoll::PermanentlyRejected(delivery_id)
            }
            SlackReceive::Idle => ProviderPoll::Idle,
            SlackReceive::Disconnect => ProviderPoll::Disconnected,
        };
        shared
            .queues
            .entry(binding.binding_id.clone())
            .or_default()
            .push_back(poll);
        Ok(HubSlackPumpStep::Routed { binding })
    }

    fn acknowledge(&self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.shared.borrow_mut().connection.acknowledge(delivery_id)
    }

    fn post_remote_pair_notice(
        &self,
        binding: &RadioBinding,
        text: &str,
    ) -> Result<bool, RadioError> {
        if self
            .shared
            .borrow()
            .connection
            .post_remote_pair_notice(&binding.provider_route(), text)
            .is_err()
        {
            self.post_thread_notice(
                &binding.conversation_id, &binding.provider_thread_id,
                &RadioId::new(format!("remote-pair-notice:{}", jiff::Timestamp::now().as_nanosecond()))?,
                "The private Remote pairing reply could not be confirmed. Request @Spacesuit /remote pair again for a fresh code, or use spacesuit remote pair locally.",
            )?;
            return Ok(false);
        }
        Ok(true)
    }

    fn present_lifecycle(
        &self,
        envelope: &ProviderOutboundEnvelope,
        observed_at: RadioTimestamp,
        notification_owner: Option<&RadioId>,
    ) -> Result<ProviderDeliveryReceipt, RadioError> {
        self.shared
            .borrow()
            .connection
            .present_with_owner_notification(envelope, &[], observed_at, notification_owner, None)
    }

    pub fn reconnect(&self) -> Result<(), RadioError> {
        self.shared.borrow_mut().connection.reconnect()
    }

    pub fn publish_app_home(
        &self,
        request: &ProviderHomeOpened,
        view: &serde_json::Value,
    ) -> Result<(), RadioError> {
        self.shared
            .borrow_mut()
            .connection
            .publish_app_home(request, view)
    }

    pub fn reject_app_home(&self, request: &ProviderHomeOpened) -> Result<(), RadioError> {
        self.shared.borrow_mut().connection.reject_app_home(request)
    }

    pub fn refresh_app_home(
        &self,
        owner_user_id: &RadioId,
        view: &serde_json::Value,
    ) -> Result<(), RadioError> {
        self.shared
            .borrow_mut()
            .connection
            .refresh_app_home(owner_user_id, view)
    }

    fn thread_permalink(
        &self,
        attachment: &HubProviderAttachment,
        timeout: Duration,
    ) -> Result<String, RadioError> {
        self.shared.borrow().connection.thread_permalink(
            &attachment.conversation_id,
            &attachment.provider_thread_id,
            timeout,
        )
    }

    fn post_mission_control_root(
        &self,
        conversation_id: &RadioId,
        request_id: &RadioId,
        text: &str,
    ) -> Result<RadioId, RadioError> {
        self.shared
            .borrow()
            .connection
            .post_mission_control_root(conversation_id, request_id, text)
    }

    fn post_thread_notice(
        &self,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
        request_id: &RadioId,
        text: &str,
    ) -> Result<RadioId, RadioError> {
        self.shared.borrow().connection.post_thread_notice(
            conversation_id,
            provider_thread_id,
            request_id,
            text,
        )
    }

    #[must_use]
    pub fn queued_deliveries(&self) -> usize {
        queued_delivery_count(&self.shared.borrow().queues)
    }
}

#[cfg(unix)]
fn queued_delivery_count(queues: &BTreeMap<RadioId, VecDeque<ProviderPoll>>) -> usize {
    queues.values().map(VecDeque::len).sum()
}

/// Provider port for one attachment. Every transport operation delegates to
/// the router's one authenticated Slack connection; only ingress is isolated
/// by the exact attachment ID.
#[cfg(unix)]
pub struct HubSlackRoutePort {
    provider_attachment_id: RadioId,
    notification_policy: ProjectNotificationPolicy,
    owner_user_id: RadioId,
    notification_context: Option<HubNotificationContext>,
    input_after: Option<RadioTimestamp>,
    history_walk: crate::slack_transport::SlackHistoryWalk,
    shared: Rc<RefCell<HubSlackShared>>,
}

#[cfg(unix)]
struct HubNotificationContext {
    conversation: ProviderConversation,
    project: Box<str>,
    task: Box<str>,
}

#[cfg(unix)]
impl HubSlackRoutePort {
    fn validate_binding(&self, binding: &crate::ProviderRoute) -> Result<(), RadioError> {
        if binding.binding_id == self.provider_attachment_id {
            Ok(())
        } else {
            Err(radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack route port received another attachment binding",
            ))
        }
    }
}

#[cfg(unix)]
impl Drop for HubSlackRoutePort {
    fn drop(&mut self) {
        if let Ok(mut shared) = self.shared.try_borrow_mut() {
            shared.claimed_routes.remove(&self.provider_attachment_id);
        }
    }
}

#[cfg(unix)]
impl RadioProviderPort for HubSlackRoutePort {
    fn history_cutover(&self, observed_at: &RadioTimestamp) -> Result<RadioTimestamp, RadioError> {
        self.shared.borrow().connection.history_cutover(observed_at)
    }

    fn capabilities(
        &mut self,
        provider: &crate::ProviderIdentity,
    ) -> Result<crate::AcceptedProviderCapabilities, RadioError> {
        self.shared
            .borrow_mut()
            .connection
            .accepted_capabilities(provider)
    }

    fn reconcile(
        &mut self,
        binding: &crate::ProviderRoute,
        watermark: Option<&ProviderWatermark>,
        observed_at: RadioTimestamp,
        until: &RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        self.validate_binding(binding)?;
        self.shared.borrow_mut().connection.reconcile_history_page(
            binding,
            watermark,
            observed_at,
            until,
            self.input_after.as_ref(),
            &mut self.history_walk,
        )
    }

    fn reset_history_walk(&mut self) {
        self.history_walk = Default::default();
    }

    fn poll(
        &mut self,
        binding: &crate::ProviderRoute,
        _observed_at: RadioTimestamp,
    ) -> Result<ProviderPoll, RadioError> {
        self.validate_binding(binding)?;
        Ok(self
            .shared
            .borrow_mut()
            .queues
            .get_mut(&self.provider_attachment_id)
            .and_then(VecDeque::pop_front)
            .unwrap_or(ProviderPoll::Idle))
    }

    fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.shared.borrow_mut().connection.acknowledge(delivery_id)
    }

    fn acquire_attachments(
        &mut self,
        acquisition: &AttachmentAcquisition,
    ) -> Result<Vec<AcquiredAttachment>, RadioError> {
        self.shared
            .borrow_mut()
            .connection
            .acquire_attachments(acquisition)
    }

    fn present(
        &mut self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
    ) -> Result<ProviderDeliveryReceipt, RadioError> {
        let notification_context = self
            .notification_context
            .as_ref()
            .map(|context| {
                if context.conversation != envelope.conversation {
                    return Err(radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "Slack notification context belongs to another conversation",
                    ));
                }
                Ok((context.project.as_ref(), context.task.as_ref()))
            })
            .transpose()?;
        let notification_owner =
            notification_owner_for(self.notification_policy, &self.owner_user_id, envelope);
        self.shared
            .borrow_mut()
            .connection
            .present_with_owner_notification(
                envelope,
                artifacts,
                observed_at,
                notification_owner,
                notification_context,
            )
    }
}

#[cfg(unix)]
fn notification_owner_for<'a>(
    policy: ProjectNotificationPolicy,
    owner_user_id: &'a RadioId,
    envelope: &ProviderOutboundEnvelope,
) -> Option<&'a RadioId> {
    let needs_attention = envelope.notification_hint == NotificationHint::Attention
        && matches!(
            &envelope.presentation,
            OutboundPresentation::InnerApproval { .. }
                | OutboundPresentation::RequestUserInput { .. }
                | OutboundPresentation::Failure { .. }
                | OutboundPresentation::Rejection { .. }
                | OutboundPresentation::Status { .. }
        );
    let completed = envelope.notification_hint == NotificationHint::Normal
        && matches!(
            &envelope.presentation,
            OutboundPresentation::Final { .. }
                | OutboundPresentation::ConversationMessage {
                    final_response: true,
                    ..
                }
        );
    match policy {
        ProjectNotificationPolicy::Off => None,
        ProjectNotificationPolicy::NeedsAttention if needs_attention => Some(owner_user_id),
        ProjectNotificationPolicy::NeedsAttentionAndCompletion if needs_attention || completed => {
            Some(owner_user_id)
        }
        ProjectNotificationPolicy::NeedsAttention
        | ProjectNotificationPolicy::NeedsAttentionAndCompletion => None,
    }
}

#[cfg(unix)]
fn radio_error(code: RadioErrorCode, retryable: bool, message: &'static str) -> RadioError {
    RadioError::new(code, retryable, message)
}

/// Open the one Socket Mode connection for an exact registered Slack
/// installation. Credentials stay inside the Hub secret root.
#[cfg(unix)]
pub fn connect_hub_slack_router(
    state: &HubState,
    secrets_root: &Path,
    provider_registration_id: &RadioId,
) -> Result<HubSlackRouter, RadioError> {
    open_slack_router(
        state,
        secrets_root,
        provider_registration_id,
        Arc::default(),
    )
}

#[cfg(unix)]
fn open_slack_router(
    state: &HubState,
    secrets_root: &Path,
    provider_registration_id: &RadioId,
    stopping: Arc<AtomicBool>,
) -> Result<HubSlackRouter, RadioError> {
    let registration = state
        .provider(provider_registration_id)
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack provider registration is missing",
            )
        })?;
    let credentials = HubSecretStore(secrets_root.to_owned())
        .load_slack(&registration.credential_ref)
        .map_err(|_| {
            radio_error(
                RadioErrorCode::ProviderUnauthorized,
                false,
                "Slack provider credential is unavailable",
            )
        })?;
    let connection = SlackTransport::new(credentials)
        .with_shutdown(stopping)
        .connect()?;
    if connection.identity().team_id != registration.tenant_id {
        return Err(radio_error(
            RadioErrorCode::Identity,
            false,
            "Slack credential does not match its registered installation",
        ));
    }
    Ok(HubSlackRouter::new(connection))
}

/// Select exactly one authorized project/attachment route before provider wire
/// data is normalized. A new root reservation is durably published before the
/// caller can enqueue its first delivery.
#[cfg(unix)]
fn authorize_provider_project(
    state: &HubState,
    candidate: &ProviderRouteCandidate,
) -> Result<HubProjectRoute, RadioError> {
    if !state.mode().enabled() {
        return Err(radio_error(
            RadioErrorCode::Disabled,
            false,
            "Hub Radio is disabled",
        ));
    }
    let registration = state
        .provider_registrations()
        .find(|registration| {
            registration.provider_kind == candidate.provider.provider_kind
                && registration.installation_id == candidate.provider.installation_id
                && registration.tenant_id == candidate.provider.tenant_id
                && registration.application_id == candidate.provider.application_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Identity,
                false,
                "Slack installation is not registered",
            )
        })?;
    state
        .project_for_channel(
            &registration.provider_registration_id,
            &candidate.conversation_id,
            &candidate.owner_user_id,
        )
        .cloned()
}

#[cfg(unix)]
fn remote_pair_binding(
    state: &HubState,
    project: &HubProjectRoute,
    candidate: &ProviderRouteCandidate,
) -> Result<RadioBinding, RadioError> {
    let attachment = state
        .provider_attachment_for_thread(
            &project.provider_registration_id,
            &candidate.conversation_id,
            &candidate.provider_thread_id,
        )
        .filter(|attachment| {
            !candidate.is_new_root
                && attachment.project_id == project.project_id
                && match &attachment.target {
                    HubAttachmentTarget::Reserved { .. } => true,
                    HubAttachmentTarget::Attached { codex_thread_id } => state
                        .thread(codex_thread_id)
                        .is_some_and(|thread| thread.lifecycle == ThreadLifecycle::Active),
                }
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Remote pairing requires an existing ready Slack task",
            )
        })?;
    binding_for_attachment_with_readiness(
        state,
        &project.provider_registration_id,
        candidate,
        attachment,
        true,
    )
}

#[cfg(unix)]
fn remote_pair_binding_is_current(state: &HubState, binding: &RadioBinding) -> bool {
    let candidate = ProviderRouteCandidate {
        provider: binding.provider.clone(),
        owner_user_id: binding.owner_user_id.clone(),
        conversation_id: binding.conversation_id.clone(),
        provider_thread_id: binding.provider_thread_id.clone(),
        is_new_root: false,
    };
    authorize_provider_project(state, &candidate)
        .and_then(|project| remote_pair_binding(state, &project, &candidate))
        .is_ok_and(|current| current == *binding)
}

#[cfg(unix)]
pub fn select_provider_binding(
    state: &mut HubState,
    store: &HubStateStore,
    candidate: &ProviderRouteCandidate,
) -> Result<RadioBinding, RadioError> {
    select_provider_binding_with_store(state, store, candidate)
}

#[cfg(unix)]
fn select_provider_binding_with_store(
    state: &mut HubState,
    store: &dyn HubStateAccess,
    candidate: &ProviderRouteCandidate,
) -> Result<RadioBinding, RadioError> {
    if !state.mode().enabled() {
        return Err(radio_error(
            RadioErrorCode::Disabled,
            false,
            "Hub Radio is disabled",
        ));
    }
    let registration = state
        .provider_registrations()
        .find(|registration| {
            registration.provider_kind == candidate.provider.provider_kind
                && registration.installation_id == candidate.provider.installation_id
                && registration.tenant_id == candidate.provider.tenant_id
                && registration.application_id == candidate.provider.application_id
        })
        .cloned()
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Identity,
                false,
                "Slack installation is not registered",
            )
        })?;
    let project = state
        .project_for_channel(
            &registration.provider_registration_id,
            &candidate.conversation_id,
            &candidate.owner_user_id,
        )?
        .clone();

    if state
        .creation_for_root(
            &registration.provider_registration_id,
            &candidate.conversation_id,
            &candidate.provider_thread_id,
        )
        .is_some()
    {
        return Err(radio_error(
            RadioErrorCode::Binding,
            false,
            "creation is not ready for task input",
        ));
    }

    let attachment = match state.provider_attachment_for_thread(
        &registration.provider_registration_id,
        &candidate.conversation_id,
        &candidate.provider_thread_id,
    ) {
        Some(attachment) => attachment.clone(),
        None if !candidate.is_new_root => {
            return Err(radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack reply has no attached Codex thread",
            ));
        }
        None => {
            let environment_id = project.default_environment_id.clone().ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "project has no default running environment",
                )
            })?;
            let environment = state.environment(&environment_id).ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "project default environment is unavailable",
                )
            })?;
            if !state.environment_ready(&environment_id) {
                return Err(radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "project default environment is not ready",
                ));
            }
            let attachment = HubProviderAttachment {
                input_after: None,
                provider_attachment_id: deterministic_attachment_id(
                    &registration.provider_registration_id,
                    candidate,
                )?,
                project_id: project.project_id.clone(),
                environment_id,
                provider_registration_id: registration.provider_registration_id.clone(),
                conversation_id: candidate.conversation_id.clone(),
                provider_thread_id: candidate.provider_thread_id.clone(),
                principal_id: candidate.owner_user_id.clone(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: environment.route_generation,
                },
            };
            let mut next = state.clone();
            next.reserve_provider_attachment(attachment.clone())?;
            store.write(&next)?;
            *state = next;
            harden_state_files(store.root()).map_err(|_| {
                radio_error(
                    RadioErrorCode::Storage,
                    true,
                    "Hub routing state permissions could not be restricted",
                )
            })?;
            attachment
        }
    };
    binding_for_attachment_with_readiness(
        state,
        &registration.provider_registration_id,
        candidate,
        &attachment,
        true,
    )
}

#[cfg(unix)]
fn deterministic_attachment_id(
    provider_registration_id: &RadioId,
    candidate: &ProviderRouteCandidate,
) -> Result<RadioId, RadioError> {
    let value = serde_json::json!({
        "providerRegistrationId": provider_registration_id,
        "conversationId": candidate.conversation_id,
        "providerThreadId": candidate.provider_thread_id,
    });
    let digest = spacesuit_core::configuration::Digest::of_json(&value).map_err(|_| {
        radio_error(
            RadioErrorCode::Integrity,
            false,
            "Slack attachment identity cannot be canonicalized",
        )
    })?;
    RadioId::new(format!(
        "attachment:{}",
        &digest.as_str()["sha256:".len()..]
    ))
}

#[cfg(unix)]
#[derive(Clone)]
struct HubResumeContext {
    candidate: ProviderRouteCandidate,
    environment: HubEnvironmentRoute,
    attachment: HubProviderAttachment,
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
struct HubResumeThreadObservation {
    codex_thread_id: RadioId,
    thread_generation: u64,
    state: DriverThreadState,
}

#[cfg(all(test, unix))]
thread_local! {
    static TEST_HUB_RESUME_SESSION_INPUT: RefCell<Option<Vec<u8>>> = const { RefCell::new(None) };
}

#[cfg(unix)]
fn hub_resume_context(
    state: &HubState,
    project: &HubProjectRoute,
    delivery: &SlackHubResumeDelivery,
) -> Result<HubResumeContext, RadioError> {
    let current_project = state
        .project(&project.project_id)
        .filter(|current| {
            *current == project
                && current
                    .authorized_principals
                    .contains(&delivery.principal_id)
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Authority,
                false,
                "Slack resume project authority is unavailable",
            )
        })?;
    let existing_reservation = if delivery.is_new_root {
        None
    } else {
        Some(
            state
                .provider_attachment_for_thread(
                    &current_project.provider_registration_id,
                    &current_project.conversation_id,
                    &delivery.provider_thread_id,
                )
                .filter(|attachment| {
                    attachment.project_id == current_project.project_id
                        && attachment.principal_id == delivery.principal_id
                        && matches!(attachment.target, HubAttachmentTarget::Reserved { .. })
                })
                .cloned()
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "Slack resume reply has no selected environment reservation",
                    )
                })?,
        )
    };
    let known_thread = state.thread(&delivery.codex_thread_id);
    if known_thread.is_some_and(|route| route.project_id != current_project.project_id) {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Codex thread belongs to another project",
        ));
    }
    let environment_id = existing_reservation
        .as_ref()
        .map(|attachment| &attachment.environment_id)
        .or_else(|| known_thread.map(|route| &route.environment_id))
        .or(current_project.default_environment_id.as_ref())
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack resume has no selected environment",
            )
        })?;
    let environment = state
        .environment(environment_id)
        .filter(|environment| {
            environment.project_id == current_project.project_id
                && state.environment_ready(environment_id)
        })
        .cloned()
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack resume environment is unavailable",
            )
        })?;
    if let Some(route) = known_thread {
        if route.environment_id != environment.environment_id {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Codex thread environment selection changed",
            ));
        }
        if route.lifecycle != ThreadLifecycle::Active {
            return Err(radio_error(
                RadioErrorCode::InvalidState,
                false,
                "Codex thread is not active",
            ));
        }
    }
    let registration = state
        .provider(&current_project.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack resume provider is unavailable",
            )
        })?;
    let candidate = ProviderRouteCandidate {
        provider: registration.identity(),
        owner_user_id: delivery.principal_id.clone(),
        conversation_id: current_project.conversation_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        is_new_root: delivery.is_new_root,
    };
    let attachment = existing_reservation.unwrap_or(HubProviderAttachment {
        input_after: None,
        provider_attachment_id: deterministic_attachment_id(
            &current_project.provider_registration_id,
            &candidate,
        )?,
        project_id: current_project.project_id.clone(),
        environment_id: environment.environment_id.clone(),
        provider_registration_id: current_project.provider_registration_id.clone(),
        conversation_id: current_project.conversation_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        principal_id: delivery.principal_id.clone(),
        target: HubAttachmentTarget::Reserved {
            environment_route_generation: environment.route_generation,
        },
    });
    Ok(HubResumeContext {
        candidate,
        environment,
        attachment,
    })
}

#[cfg(unix)]
fn apply_hub_resume_observation(
    state: &HubState,
    project: &HubProjectRoute,
    delivery: &SlackHubResumeDelivery,
    context: &HubResumeContext,
    observation: &HubResumeThreadObservation,
) -> Result<(HubState, RadioBinding), RadioError> {
    if observation.codex_thread_id != delivery.codex_thread_id
        || observation.state != DriverThreadState::Active
    {
        return Err(radio_error(
            RadioErrorCode::InvalidState,
            false,
            "Codex thread is missing or archived",
        ));
    }
    let current_context = hub_resume_context(state, project, delivery)?;
    if current_context.environment != context.environment
        || current_context.attachment != context.attachment
        || current_context.candidate != context.candidate
    {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Slack resume route changed during discovery",
        ));
    }
    let mut next = state.clone();
    next.attach_existing_provider_root(
        context.attachment.clone(),
        delivery.codex_thread_id.clone(),
        observation.thread_generation,
    )?;
    let attachment = next
        .provider_attachment(&context.attachment.provider_attachment_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "Slack resume attachment was not persisted",
            )
        })?;
    let binding = binding_for_attachment_with_readiness(
        &next,
        &project.provider_registration_id,
        &context.candidate,
        attachment,
        true,
    )?;
    Ok((next, binding))
}

#[cfg(unix)]
fn inspect_hub_resume_thread(
    runtime: &HubRuntime,
    context: &HubResumeContext,
    delivery: &SlackHubResumeDelivery,
) -> Result<HubResumeThreadObservation, RadioError> {
    let threads = inspect_hub_thread_catalog(
        &runtime.ssh_credentials,
        &context.environment,
        &context.attachment.provider_attachment_id,
        &delivery.delivery_id,
        None,
    )?;
    let mut matching = threads
        .iter()
        .filter(|record| record.thread_ref.as_str() == delivery.codex_thread_id.as_str());
    let record = matching.next().ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Codex thread is unavailable in the selected environment",
        )
    })?;
    if matching.next().is_some() {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Slack resume thread identity is ambiguous",
        ));
    }
    Ok(HubResumeThreadObservation {
        codex_thread_id: delivery.codex_thread_id.clone(),
        thread_generation: record.thread_generation,
        state: record.state,
    })
}

#[cfg(unix)]
type HubSessionIo = (Box<dyn Read + Send>, Box<dyn Write + Send>);

#[cfg(unix)]
fn connect_hub_session(
    credentials: &HubSshCredentialStore,
    environment: &HubEnvironmentRoute,
    deadline: Option<Arc<crate::hub_ssh::SshIoDeadline>>,
) -> Result<HubSessionIo, RadioError> {
    #[cfg(test)]
    let injected_input = TEST_HUB_RESUME_SESSION_INPUT.with(|input| input.borrow_mut().take());
    #[cfg(test)]
    let (input, output): (Box<dyn Read + Send>, Box<dyn Write + Send>) =
        if let Some(input) = injected_input {
            (
                Box::new(std::io::Cursor::new(input)),
                Box::new(std::io::sink()),
            )
        } else {
            let connection = credentials.connect(&environment.session)?;
            let connection = if let Some(deadline) = deadline.clone() {
                connection.bounded(deadline)?
            } else {
                connection
            };
            (Box::new(connection.reader), Box::new(connection.writer))
        };
    #[cfg(not(test))]
    let (input, output): (Box<dyn Read + Send>, Box<dyn Write + Send>) = {
        let connection = credentials.connect(&environment.session)?;
        let connection = if let Some(deadline) = deadline.clone() {
            connection.bounded(deadline)?
        } else {
            connection
        };
        (Box::new(connection.reader), Box::new(connection.writer))
    };
    Ok((input, output))
}

#[cfg(unix)]
fn inspect_hub_thread_catalog(
    credentials: &HubSshCredentialStore,
    environment: &HubEnvironmentRoute,
    route_id: &RadioId,
    request_id: &RadioId,
    deadline: Option<Arc<crate::hub_ssh::SshIoDeadline>>,
) -> Result<Vec<DriverThreadRecord>, RadioError> {
    credentials.ensure_complete(&environment.session.credential_ref)?;
    let (input, output) = connect_hub_session(credentials, environment, deadline)?;
    let expected_identity = AgentSessionIdentity::new(
        session_identifier(&environment.project_id)?,
        session_identifier(&environment.environment_id)?,
        session_identifier(&environment.app_server_instance_id)?,
        environment.environment_generation,
    )
    .map_err(|_| {
        radio_error(
            RadioErrorCode::DriverSession,
            false,
            "Radio catalog environment identity is invalid",
        )
    })?;
    let pending_route = PendingDriverRouteBinding::new(
        route_id.clone(),
        environment.project_id.clone(),
        environment.environment_id.clone(),
        environment.environment_generation,
        environment.session.credential_ref.clone(),
        environment.app_server_instance_id.clone(),
        environment.app_server_process_generation,
        environment.plan_fingerprint.clone(),
        environment.driver_compatibility.digest()?,
    )?;
    let inspection_digest = Digest::of_text(&format!("{route_id}:{request_id}"));
    let component = inspection_digest
        .as_str()
        .strip_prefix("sha256:")
        .expect("Digest uses the canonical sha256 prefix");
    let inspection_root = std::env::temp_dir().join(format!("spacesuit-radio-catalog-{component}"));
    ensure_private_directory(&inspection_root).map_err(|_| {
        radio_error(
            RadioErrorCode::Storage,
            true,
            "Radio catalog inspection staging is unavailable",
        )
    })?;
    let result = (|| {
        let mut driver = NativeCodexDriver::connect_environment_session(
            input,
            output,
            expected_identity,
            pending_route,
            environment.driver_compatibility.clone(),
            Box::<MappedAttachmentResolver>::default(),
            inspection_root.clone(),
        )?;
        let command_id = RadioId::new(format!("catalog-inspect:{component}"))?;
        let idempotency_key = RadioId::new(format!("catalog-inspect-key:{component}"))?;
        let envelope = DriverCommandEnvelope::new(
            command_id,
            idempotency_key,
            1,
            DriverBinding::Route(driver.route_binding().clone()),
            DriverCommand::ListThreads,
        )?;
        let events = driver.dispatch(envelope).map_err(|_| {
            radio_error(
                RadioErrorCode::DriverSession,
                false,
                "Radio catalog could not inspect the environment thread catalog",
            )
        })?;
        let [event] = events.as_slice() else {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Radio catalog thread catalog response is ambiguous",
            ));
        };
        let DriverEvent::ThreadList {
            threads,
            complete,
            next_cursor,
        } = &event.event
        else {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Radio catalog received an unexpected thread catalog response",
            ));
        };
        if !complete || next_cursor.is_some() {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Radio catalog thread catalog is incomplete",
            ));
        }
        let mut identities = BTreeSet::new();
        if threads
            .iter()
            .any(|record| !identities.insert(&record.thread_ref))
        {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Radio catalog contains ambiguous thread identities",
            ));
        }
        Ok(threads.clone())
    })();
    let cleanup = fs::remove_dir(&inspection_root);
    match (result, cleanup) {
        (Ok(observation), Ok(())) => Ok(observation),
        (Err(error), _) => Err(error),
        (Ok(_), Err(_)) => Err(radio_error(
            RadioErrorCode::Storage,
            true,
            "Radio catalog inspection staging could not be removed",
        )),
    }
}

#[cfg(unix)]
fn binding_for_attachment_with_readiness(
    state: &HubState,
    provider_registration_id: &RadioId,
    candidate: &ProviderRouteCandidate,
    attachment: &HubProviderAttachment,
    require_ready: bool,
) -> Result<RadioBinding, RadioError> {
    if &attachment.provider_registration_id != provider_registration_id
        || attachment.conversation_id != candidate.conversation_id
        || attachment.provider_thread_id != candidate.provider_thread_id
        || attachment.principal_id != candidate.owner_user_id
    {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack attachment route is unauthorized",
        ));
    }
    let environment = state
        .environment(&attachment.environment_id)
        .filter(|environment| {
            environment.project_id == attachment.project_id
                && (!require_ready || state.environment_ready(&attachment.environment_id))
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack attachment environment is unavailable",
            )
        })?;
    let (codex_thread_ref, radio_fence) = match &attachment.target {
        HubAttachmentTarget::Reserved { .. } => (None, RadioFence::new(1)?),
        HubAttachmentTarget::Attached { codex_thread_id } => {
            let thread = state
                .thread(codex_thread_id)
                .filter(|thread| {
                    thread.project_id == attachment.project_id
                        && thread.environment_id == attachment.environment_id
                })
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "attached Codex thread route is stale",
                    )
                })?;
            (
                Some(OpaqueRef::new(thread.codex_thread_id.as_str().to_owned())?),
                thread.radio_fence,
            )
        }
    };
    RadioBinding::new(
        attachment.provider_attachment_id.clone(),
        candidate.provider.clone(),
        candidate.owner_user_id.clone(),
        candidate.conversation_id.clone(),
        candidate.provider_thread_id.clone(),
        LocalBindingTarget {
            project_id: attachment.project_id.clone(),
            environment_id: attachment.environment_id.clone(),
            environment_generation: environment.environment_generation,
            stable_app_server_id: environment.app_server_instance_id.clone(),
            app_server_process_generation: environment.app_server_process_generation,
            plan_fingerprint: environment.plan_fingerprint.clone(),
            driver_compatibility_key: environment.driver_compatibility.digest()?,
        },
        codex_thread_ref,
        radio_fence,
    )
}

#[cfg(unix)]
struct HubContentKeyStore {
    path: PathBuf,
}

#[cfg(unix)]
impl HubContentKeyStore {
    fn open(secrets_root: &Path, provider_attachment_id: &RadioId) -> Result<Self, RadioError> {
        let root = secrets_root.join("radio-content-keys");
        ensure_private_directory(&root).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content-key directory is unavailable",
            )
        })?;
        Ok(Self {
            path: root.join(format!("{}.key", provider_attachment_id.as_str())),
        })
    }
}

#[cfg(unix)]
impl ContentKeyStore for HubContentKeyStore {
    fn load(&self) -> Result<Option<Vec<u8>>, RadioError> {
        let exists = safe_regular_or_missing(&self.path).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content key cannot be inspected",
            )
        })?;
        if !exists {
            return Ok(None);
        }
        let bytes = fs::read(&self.path).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content key cannot be read",
            )
        })?;
        if bytes.len() != 32 {
            return Err(radio_error(
                RadioErrorCode::KeyMissing,
                false,
                "Hub content key has an invalid length",
            ));
        }
        Ok(Some(bytes))
    }

    fn store(&self, key: &[u8]) -> Result<(), RadioError> {
        if key.len() != 32 {
            return Err(radio_error(
                RadioErrorCode::KeyMissing,
                false,
                "Hub content key has an invalid length",
            ));
        }
        if safe_regular_or_missing(&self.path).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content key cannot be inspected",
            )
        })? {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Hub content key already exists",
            ));
        }
        replace_private_file(&self.path, key).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content key cannot be stored",
            )
        })
    }

    fn delete(&self) -> Result<(), RadioError> {
        remove_safe_file(&self.path).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub content key cannot be deleted",
            )
        })
    }
}

/// One live Radio controller connected to its exact authenticated environment
/// session and to one route queue on the shared Slack connection.
#[cfg(unix)]
pub struct HubRadioService {
    provider_attachment_id: RadioId,
    service: RadioService<NativeCodexDriver, HubSlackRoutePort>,
    settings_view: Option<SettingsViewTarget>,
}

#[cfg(unix)]
struct SettingsViewTarget {
    view: SlackModalRef,
    metadata: SlackSettingsMetadata,
    expires_at: u64,
    rendered: Digest,
    accepted_job: Option<RadioId>,
}

#[cfg(unix)]
fn settings_unavailable() -> RadioError {
    radio_error(
        RadioErrorCode::Authority,
        false,
        "Settings changed or are unavailable. Reopen Settings from Home.",
    )
}

#[cfg(unix)]
fn settings_binding(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    key: &MissionControlCorrelationKey,
    provider: &ProviderIdentity,
    owner_user_id: &RadioId,
    route_correlation: &RadioId,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
    // Authenticate the original read-only launcher. This control is never
    // normalized or dispatched as a ListModels job.
    let launcher = SlackMissionControlAgentControl {
        delivery_id: route_correlation.clone(),
        job_id: route_correlation.clone(),
        message_id: route_correlation.clone(),
        provider_timestamp: None,
        provider: provider.clone(),
        owner_user_id: owner_user_id.clone(),
        route_correlation: Some(route_correlation.clone()),
        action: SlackMissionControlAgentAction::Dispatch(InboundAction::ListModels),
        content_digest: Digest::of_text("Settings launcher"),
    };
    let binding =
        authorize_mission_control_agent_control(state, services, key, &launcher, observed_at)?;
    let service = services
        .get(&binding.binding_id)
        .ok_or_else(settings_unavailable)?;
    let core = service.service.controller().core();
    let driver_route = service.service.controller().driver().route_binding();
    crate::controller::validate_controller_route(core, driver_route)?;
    let thread = state
        .thread_routes()
        .find(|thread| thread.driver_route_id == binding.binding_id)
        .ok_or_else(settings_unavailable)?;
    if !state.mode().enabled()
        || state.mode().panic_locked()
        || driver_route.driver_route_id != binding.binding_id
        || !service.has_current_pending_route(state)
        || !core.workload_admission_open()
        || core.thread_lifecycle().is_terminal()
        || !core
            .binding()
            .same_route_across_runtime_replacement(&binding)
        || core.thread_generation() != thread.thread_generation
    {
        return Err(settings_unavailable());
    }
    Ok(binding)
}

#[cfg(unix)]
fn settings_snapshot(service: &HubRadioService) -> Option<DriverMissionControlSnapshot> {
    let controller = service.service.controller();
    controller.driver().mission_control_snapshot_for(
        controller.core().binding().codex_thread_ref.as_ref()?,
        controller.core().thread_generation(),
    )
}

#[cfg(unix)]
fn settings_semantic_digest(
    service: &HubRadioService,
    target: &SettingsViewTarget,
) -> Result<Digest, RadioError> {
    let snapshot = settings_snapshot(service);
    let controller = service.service.controller();
    let job = target
        .accepted_job
        .as_ref()
        .and_then(|id| controller.core().job(id));
    serde_json::to_string(&json!({
        "model": snapshot.as_ref().and_then(|value| value.model.as_deref()),
        "effort": snapshot.as_ref().and_then(|value| value.effort.as_deref()),
        "available": snapshot.is_some(), "page": target.metadata.page,
        "pending": controller.has_unsettled_settings(),
        "job": job.map(|job| (&job.job_id, job.state)),
    }))
    .map(|value| Digest::of_text(&value))
    .map_err(|_| settings_unavailable())
}

#[cfg(unix)]
fn settings_options(
    models: &[crate::DriverModelOption],
    current_model: Option<&str>,
    action_kind: crate::ActionKind,
) -> Vec<(String, InboundAction)> {
    match action_kind {
        crate::ActionKind::SetModel => models
            .iter()
            .map(|model| {
                (
                    model.display_name.as_str().to_owned(),
                    InboundAction::SetModel {
                        model_id: model.model_id.clone(),
                    },
                )
            })
            .collect(),
        crate::ActionKind::SetEffort => models
            .iter()
            .find(|model| Some(model.model_id.as_str()) == current_model)
            .map(|model| {
                model
                    .efforts
                    .iter()
                    .map(|effort| {
                        (
                            effort.as_str().to_owned(),
                            InboundAction::SetEffort {
                                effort: effort.clone(),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

#[cfg(unix)]
fn settings_static_action(
    action: &InboundAction,
) -> Result<MissionControlStaticAction, RadioError> {
    match action {
        InboundAction::SetModel { .. } => Ok(MissionControlStaticAction::SetModel),
        InboundAction::SetEffort { .. } => Ok(MissionControlStaticAction::SetEffort),
        _ => Err(settings_unavailable()),
    }
}

#[cfg(unix)]
impl HubRadioService {
    fn hold_creation_input(&mut self, state: &HubState) -> Result<bool, RadioError> {
        let attachment = state
            .provider_attachment(&self.provider_attachment_id)
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub input attachment is unavailable",
                )
            })?;
        self.service
            .provider_mut()
            .input_after
            .clone_from(&attachment.input_after);
        let hold = creation_owns_attachment(state, &self.provider_attachment_id);
        if hold && !self.service.controller().core().is_unused_reservation() {
            return Err(radio_error(
                RadioErrorCode::Integrity,
                false,
                "unsettled creation cannot ingest or recover task work",
            ));
        }
        Ok(hold)
    }
    #[must_use]
    pub fn provider_attachment_id(&self) -> &RadioId {
        &self.provider_attachment_id
    }

    pub fn recover(
        &mut self,
        state: &mut HubState,
        store: &HubStateStore,
        observed_at: RadioTimestamp,
    ) -> Result<usize, RadioError> {
        self.recover_with_store(state, store, observed_at)
    }

    fn recover_with_store(
        &mut self,
        state: &mut HubState,
        store: &dyn HubStateAccess,
        observed_at: RadioTimestamp,
    ) -> Result<usize, RadioError> {
        let environment_id = &self
            .service
            .controller()
            .core()
            .binding()
            .target
            .environment_id;
        if !state.environment_ready(environment_id)
            && !environment_is_draining_for_restart(state, environment_id)
        {
            return Ok(0);
        }
        if self.hold_creation_input(state)? {
            return Ok(0);
        }
        self.service.provider_mut().notification_context = None;
        self.sync_thread_binding(state, store)?;
        self.sync_thread_tombstone(state, store)?;
        let draining = environment_is_draining_for_restart(
            state,
            &self
                .service
                .controller()
                .core()
                .binding()
                .target
                .environment_id,
        );
        let provider_attachment_id = self.provider_attachment_id.clone();
        let before_delivery = |controller: &RadioController<NativeCodexDriver>,
                               provider: &mut HubSlackRoutePort,
                               output: &[ProviderOutboundEnvelope]| {
            prepare_hub_delivery(
                state,
                store,
                &provider_attachment_id,
                controller,
                provider,
                !output.is_empty(),
            )
        };
        let result = if draining {
            self.service
                .recover_for_environment_drain(observed_at, before_delivery)
        } else {
            self.service
                .begin_recovery_with_pre_delivery(observed_at, before_delivery)
        };
        self.service.provider_mut().notification_context = None;
        if result.is_ok() || draining && result.as_ref().is_err_and(retryable_lifecycle_publication)
        {
            self.sync_thread_binding(state, store)?;
            self.sync_thread_tombstone(state, store)?;
        }
        result
    }

    pub fn step(
        &mut self,
        state: &mut HubState,
        store: &HubStateStore,
        observed_at: RadioTimestamp,
    ) -> Result<RadioServiceStep, RadioError> {
        self.step_with_store(state, store, observed_at)
    }

    fn step_with_store(
        &mut self,
        state: &mut HubState,
        store: &dyn HubStateAccess,
        observed_at: RadioTimestamp,
    ) -> Result<RadioServiceStep, RadioError> {
        if self.hold_creation_input(state)? {
            return Ok(RadioServiceStep::Idle);
        }
        self.service.provider_mut().notification_context = None;
        let provider_attachment_id = self.provider_attachment_id.clone();
        let environment_id = self
            .service
            .controller()
            .core()
            .binding()
            .target
            .environment_id
            .clone();
        let ready = state.environment_ready(&environment_id);
        let draining = environment_is_draining_for_restart(state, &environment_id);
        let before_delivery = |controller: &RadioController<NativeCodexDriver>,
                               provider: &mut HubSlackRoutePort,
                               output: &[ProviderOutboundEnvelope]| {
            prepare_hub_delivery(
                state,
                store,
                &provider_attachment_id,
                controller,
                provider,
                !output.is_empty(),
            )
        };
        let result = if draining {
            self.service
                .step_for_environment_drain_with_pre_delivery(observed_at, before_delivery)
        } else if ready {
            self.service
                .step_with_pre_delivery(observed_at, before_delivery)
        } else {
            return Ok(RadioServiceStep::Idle);
        };
        self.service.provider_mut().notification_context = None;
        if result.is_ok() || draining && result.as_ref().is_err_and(retryable_lifecycle_publication)
        {
            self.sync_thread_binding(state, store)?;
            self.sync_thread_tombstone(state, store)?;
        }
        result
    }

    fn sync_thread_tombstone(
        &self,
        state: &mut HubState,
        store: &dyn HubStateAccess,
    ) -> Result<(), RadioError> {
        let core = self.service.controller().core();
        let lifecycle = core.thread_lifecycle();
        if !lifecycle.is_terminal() {
            return Ok(());
        }
        let binding = core.binding();
        let codex_thread_id = binding
            .codex_thread_ref
            .as_ref()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Integrity,
                    false,
                    "terminal Radio lifecycle has no Codex thread identity",
                )
            })
            .and_then(|thread_ref| RadioId::new(thread_ref.as_str().to_owned()))?;
        let environment_route_generation = state
            .thread(&codex_thread_id)
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "terminal Radio lifecycle has no Hub thread route",
                )
            })?
            .environment_route_generation;
        let mut next = state.clone();
        if !next.tombstone_thread(
            &codex_thread_id,
            &self.provider_attachment_id,
            environment_route_generation,
            core.thread_generation(),
            binding.radio_fence,
            lifecycle,
        )? {
            return Ok(());
        }
        store.write(&next)?;
        *state = next;
        harden_state_files(store.root()).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                true,
                "Hub routing state permissions could not be restricted",
            )
        })
    }

    fn mission_control_state(&self) -> MissionControlThreadState {
        let core = self.service.controller().core();
        if !core.enabled() || !core.enforcement_healthy() || core.reconciliation_gap() {
            return MissionControlThreadState::Unavailable;
        }
        let pending = core.pending_owner_requests();
        if pending.questions > 0 || pending.approvals > 0 {
            return MissionControlThreadState::Waiting;
        }
        match self.mission_control_agent().map(|snapshot| snapshot.state) {
            Some(DriverMissionControlState::Working) => MissionControlThreadState::Working,
            Some(DriverMissionControlState::Idle) => MissionControlThreadState::Idle,
            Some(DriverMissionControlState::Waiting) => MissionControlThreadState::Waiting,
            Some(DriverMissionControlState::Failed) => MissionControlThreadState::Failed,
            Some(DriverMissionControlState::ReplyReady) => MissionControlThreadState::ReplyReady,
            Some(DriverMissionControlState::Completed) => MissionControlThreadState::Completed,
            None if core.active_turn().is_some() => MissionControlThreadState::Working,
            None => MissionControlThreadState::Idle,
        }
    }

    fn mission_control_attention(&self) -> MissionControlAttention {
        let core = self.service.controller().core();
        if !core.enabled() || !core.enforcement_healthy() || core.reconciliation_gap() {
            return MissionControlAttention::None;
        }
        let pending = core.pending_owner_requests();
        let snapshot = self.mission_control_agent();
        if pending.questions > 0 || snapshot.as_ref().is_some_and(|state| state.awaiting_input) {
            MissionControlAttention::Question
        } else if pending.approvals > 0
            || snapshot
                .as_ref()
                .is_some_and(|state| state.awaiting_approval)
        {
            MissionControlAttention::Approval
        } else if snapshot
            .as_ref()
            .is_some_and(|state| state.state == DriverMissionControlState::Waiting)
        {
            MissionControlAttention::Blocked
        } else {
            MissionControlAttention::None
        }
    }

    fn mission_control_last_update(&self) -> Option<&RadioTimestamp> {
        self.service.controller().core().last_reconciled_at()
    }

    fn mission_control_agent(&self) -> Option<DriverMissionControlSnapshot> {
        self.service
            .controller()
            .driver()
            .mission_control_snapshot()
    }

    fn mission_control_steer_interaction_correlation(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Option<OpaqueRef> {
        self.service
            .controller()
            .core()
            .pending_steer_interaction_correlation(observed_at)
    }

    fn mission_control_interrupt_interaction_correlation(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Option<OpaqueRef> {
        self.service
            .controller()
            .core()
            .pending_interrupt_interaction_correlation(observed_at)
    }

    fn pending_thread_fork(&self) -> Option<(OpaqueRef, OpaqueRef, u64)> {
        let core = self.service.controller().core();
        let (source, fork) = core.last_thread_fork()?;
        Some((
            source.clone(),
            fork.clone(),
            core.last_thread_fork_generation()?,
        ))
    }

    fn open_question(
        &mut self,
        locator: &OpaqueRef,
        observed_at: &RadioTimestamp,
    ) -> Result<Option<(OpaqueRef, Vec<crate::ProviderInteractiveQuestion>)>, RadioError> {
        let controller = self.service.controller_mut();
        let Some(request) = controller.core().owner_request_launcher(
            locator,
            PendingOwnerRequestKind::Question,
            observed_at,
        ) else {
            return Ok(None);
        };
        let target =
            crate::TurnTarget::new(request.target.turn_ref, request.target.turn_generation)?;
        let questions = if controller.driver().is_async_question(&request.request_ref) {
            let Some((_, question)) = controller
                .driver_mut()
                .current_async_question(&target, &request.request_ref)?
            else {
                return Ok(None);
            };
            provider_questions(&[question])?
        } else {
            let Some(questions) = controller
                .driver_mut()
                .current_blocking_question(&request.request_ref, &target)?
            else {
                return Ok(None);
            };
            provider_questions(&questions)?
        };
        let binding = controller.core().binding();
        validate_home_question_modal(
            locator,
            &questions,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )?;
        let submission =
            controller.issue_question_submission(locator, &request.request_ref, observed_at)?;
        Ok(Some((submission, questions)))
    }

    fn pending_owner_request_display(
        &self,
        correlation: &OpaqueRef,
        kind: PendingOwnerRequestKind,
        observed_at: &RadioTimestamp,
    ) -> Option<Arc<RetainedPendingRequestDisplay>> {
        let controller = self.service.controller();
        let request = controller.core().authorized_pending_owner_interaction(
            correlation,
            kind,
            observed_at,
        )?;
        let target =
            crate::TurnTarget::new(request.target.turn_ref, request.target.turn_generation).ok()?;
        controller
            .driver()
            .pending_request_display(&request.request_ref, &target)
    }

    fn mission_control_pending_requests(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Vec<MissionControlPendingRequest> {
        let controller = self.service.controller();
        let binding = controller.core().binding();
        controller
            .core()
            .pending_owner_interactions(observed_at)
            .filter_map(|request| {
                let target =
                    crate::TurnTarget::new(request.target.turn_ref, request.target.turn_generation)
                        .ok()?;
                if request.kind == PendingOwnerRequestKind::Question {
                    let preview = controller
                        .driver()
                        .pending_question_preview(&request.request_ref, &target)?;
                    return Some(MissionControlPendingRequest {
                        kind: MissionControlPendingRequestKind::Question,
                        preview: preview.to_owned(),
                        interaction_correlation_ref: request.correlation,
                    });
                }
                let display = controller
                    .driver()
                    .pending_request_display(&request.request_ref, &target)?;
                validate_home_approval_modal(
                    &request.correlation,
                    &display.text,
                    &binding.conversation_id,
                    &binding.provider_thread_id,
                )
                .ok()?;
                let mut characters = display.text.as_str().chars();
                let mut preview = characters.by_ref().take(240).collect::<String>();
                if characters.next().is_some() {
                    preview.pop();
                    preview.push('…');
                }
                Some(MissionControlPendingRequest {
                    kind: MissionControlPendingRequestKind::Approval,
                    preview,
                    interaction_correlation_ref: request.correlation,
                })
            })
            .collect()
    }

    fn acknowledge_thread_fork_projection(
        &mut self,
        source: &OpaqueRef,
        fork: &OpaqueRef,
        fork_generation: u64,
    ) -> Result<bool, RadioError> {
        self.service
            .acknowledge_thread_fork_projection(source, fork, fork_generation)
    }

    fn is_quiescent_for_environment_restart(&self) -> bool {
        self.service
            .controller()
            .core()
            .is_quiescent_for_environment_restart()
    }

    fn matches_committed_route(
        &self,
        state: &HubState,
        expected: &RadioBinding,
        owner_user_id: &RadioId,
    ) -> bool {
        state
            .environment(&expected.target.environment_id)
            .is_some_and(|environment| environment.project_id == expected.target.project_id)
            && self
                .service
                .controller()
                .core()
                .binding()
                .same_route_across_runtime_replacement(expected)
            && &self.service.provider().owner_user_id == owner_user_id
    }

    fn has_current_pending_route(&self, state: &HubState) -> bool {
        let controller = self.service.controller();
        state
            .environment(&controller.core().binding().target.environment_id)
            .is_some_and(|environment| {
                environment.project_id == controller.core().binding().target.project_id
            })
    }

    fn sync_thread_binding(
        &self,
        state: &mut HubState,
        store: &dyn HubStateAccess,
    ) -> Result<(), RadioError> {
        let binding = self.service.controller().core().binding();
        finalize_hub_thread(
            state,
            store,
            &self.provider_attachment_id,
            binding,
            self.service.controller().core().thread_generation(),
        )
    }
}

#[cfg(unix)]
fn prepare_hub_delivery(
    state: &mut HubState,
    store: &dyn HubStateAccess,
    provider_attachment_id: &RadioId,
    controller: &RadioController<NativeCodexDriver>,
    provider: &mut HubSlackRoutePort,
    has_output: bool,
) -> Result<(), RadioError> {
    provider.notification_context = None;
    let core = controller.core();
    let binding = core.binding();
    // New threads and advanced generations must be committed before any
    // presentation, including one recovered or produced before the driver pump.
    finalize_hub_thread(
        state,
        store,
        provider_attachment_id,
        binding,
        core.thread_generation(),
    )?;
    if !has_output {
        return Ok(());
    }
    let mismatch = || {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Slack notification context has no exact current task route",
        )
    };
    let attachment = state
        .provider_attachment(provider_attachment_id)
        .ok_or_else(mismatch)?;
    let expected = persisted_attachment_binding_with_readiness(state, attachment, false)?;
    let (_, owner) = hub_route_notifications(state, provider_attachment_id)?;
    let project = state.project(&attachment.project_id).ok_or_else(mismatch)?;
    let driver_route = controller.driver().route_binding();
    if !binding.same_route_across_runtime_replacement(&expected)
        || provider.provider_attachment_id != *provider_attachment_id
        || provider.owner_user_id != owner
        || binding.owner_user_id != owner
        || !project.authorized_principals.contains(&owner)
        || driver_route.driver_route_id != binding.binding_id
        || driver_route.project_id != binding.target.project_id
        || driver_route.environment_id != binding.target.environment_id
        || driver_route.agent_session_connection_generation == 0
        || driver_route.app_server_instance_id != binding.target.stable_app_server_id
    {
        return Err(mismatch());
    }
    let task = binding.codex_thread_ref.as_ref().and_then(|thread_ref| {
        controller
            .driver()
            .mission_control_snapshot_for(thread_ref, core.thread_generation())
            .and_then(|snapshot| snapshot.objective.or(snapshot.title))
    });
    provider.notification_context = Some(HubNotificationContext {
        conversation: ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        ),
        project: bounded_notification_label(
            project.display_name.as_deref(),
            80,
            "Name unavailable",
        ),
        task: bounded_notification_label(task.as_deref(), 96, "Title unavailable"),
    });
    Ok(())
}

#[cfg(unix)]
fn bounded_notification_label(value: Option<&str>, maximum: usize, unavailable: &str) -> Box<str> {
    let value = value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(unavailable);
    let mut characters = value.chars();
    let mut label = characters.by_ref().take(maximum).collect::<String>();
    if characters.next().is_some() {
        label.pop();
        label.push('…');
    }
    label.into_boxed_str()
}

#[cfg(unix)]
fn finalize_hub_thread(
    state: &mut HubState,
    store: &dyn HubStateAccess,
    provider_attachment_id: &RadioId,
    binding: &RadioBinding,
    thread_generation: u64,
) -> Result<(), RadioError> {
    let Some(thread_ref) = &binding.codex_thread_ref else {
        return Ok(());
    };
    let attachment = state
        .provider_attachment(provider_attachment_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub attachment disappeared while its controller was active",
            )
        })?;
    if let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target {
        if codex_thread_id.as_str() == thread_ref.as_str() {
            let route = state
                .thread(codex_thread_id)
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "Hub attachment has no exact Codex thread route",
                    )
                })?
                .clone();
            if route.driver_route_id != binding.binding_id
                || route.radio_fence != binding.radio_fence
                || thread_generation < route.thread_generation
            {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "persisted Radio thread generation or fence is crossed",
                ));
            }
            if route.thread_generation == thread_generation {
                return Ok(());
            }
            if route.lifecycle != ThreadLifecycle::Active {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "terminal Hub thread cannot advance to a new Radio turn",
                ));
            }
            let route_generation = route.route_generation.checked_add(1).ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "Hub thread route generation overflowed",
                )
            })?;
            let mut next = state.clone();
            next.bind_thread(
                route.project_id,
                route.environment_id,
                route.codex_thread_id,
                route.driver_route_id,
                Some(route.route_generation),
                route_generation,
                thread_generation,
                binding.radio_fence,
            )?;
            store.write(&next)?;
            *state = next;
            return harden_state_files(store.root()).map_err(|_| {
                radio_error(
                    RadioErrorCode::Storage,
                    true,
                    "Hub routing state permissions could not be restricted",
                )
            });
        }
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Hub attachment changed Codex thread identity",
        ));
    }
    let codex_thread_id = RadioId::new(thread_ref.as_str().to_owned())?;
    let mut next = state.clone();
    next.bind_thread(
        binding.target.project_id.clone(),
        binding.target.environment_id.clone(),
        codex_thread_id.clone(),
        provider_attachment_id.clone(),
        None,
        1,
        thread_generation,
        binding.radio_fence,
    )?;
    next.finalize_provider_attachment(provider_attachment_id, &codex_thread_id, 1)?;
    store.write(&next)?;
    *state = next;
    harden_state_files(store.root()).map_err(|_| {
        radio_error(
            RadioErrorCode::Storage,
            true,
            "Hub routing state permissions could not be restricted",
        )
    })
}

/// Build or restore one exact route controller. No lifecycle or provider
/// authority crosses the authenticated SSH environment-session boundary.
#[cfg(unix)]
pub fn open_hub_radio_service(
    state_root: &Path,
    secrets_root: &Path,
    state: &HubState,
    binding: RadioBinding,
    provider: HubSlackRoutePort,
) -> Result<HubRadioService, RadioError> {
    let recovery_observed_at = current_radio_timestamp()?;
    open_hub_radio_service_with_recovery(
        state_root,
        secrets_root,
        state,
        binding,
        provider,
        Some(&recovery_observed_at),
        PendingDisplayBudget::new(),
    )
}

#[cfg(unix)]
fn open_hub_radio_service_with_recovery(
    state_root: &Path,
    secrets_root: &Path,
    state: &HubState,
    binding: RadioBinding,
    provider: HubSlackRoutePort,
    recovery_observed_at: Option<&RadioTimestamp>,
    pending_display_budget: Arc<PendingDisplayBudget>,
) -> Result<HubRadioService, RadioError> {
    #[cfg(test)]
    tests::SERVICE_OPEN_ATTEMPTS.with(|attempts| attempts.set(attempts.get() + 1));

    let attachment = state
        .provider_attachment(&binding.binding_id)
        .filter(|attachment| {
            attachment.project_id == binding.target.project_id
                && attachment.environment_id == binding.target.environment_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub Radio binding has no exact attachment route",
            )
        })?;
    let show_slack_progress = state.shows_slack_progress(&attachment.project_id);
    let environment = state
        .environment(&attachment.environment_id)
        .filter(|environment| {
            environment.project_id == attachment.project_id
                && (recovery_observed_at.is_some()
                    || state.environment_ready(&attachment.environment_id))
                && environment.app_server_instance_id == binding.target.stable_app_server_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::PlanDrift,
                false,
                "Hub Radio binding does not match its environment route",
            )
        })?;

    let controller_root = state_root
        .join("controllers")
        .join(binding.binding_id.as_str());
    let state_path = controller_root.join("state");
    let spool_path = controller_root.join("spool");
    let attachment_path = controller_root.join("attachments");
    let result_path = controller_root.join("results");
    for path in [
        &controller_root,
        &state_path,
        &spool_path,
        &attachment_path,
        &result_path,
    ] {
        ensure_private_directory(path).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                false,
                "Hub controller storage is unavailable",
            )
        })?;
    }

    let state_store = RadioStateStore::open(state_path)?;
    let mut persisted_core = state_store.read()?;
    if creation_owns_attachment(state, &binding.binding_id)
        && persisted_core
            .as_ref()
            .is_some_and(|core| !core.is_unused_reservation())
    {
        return Err(radio_error(
            RadioErrorCode::Integrity,
            false,
            "unsettled creation cannot recover task work",
        ));
    }
    if persisted_core.as_ref().is_some_and(|core| {
        !core
            .binding()
            .same_route_across_runtime_replacement(&binding)
    }) {
        return Err(radio_error(
            RadioErrorCode::PlanDrift,
            false,
            "Hub attachment does not match its persisted Radio route",
        ));
    }
    if let Some(core) = &mut persisted_core
        && reconcile_persisted_core_tombstone(state, attachment, &binding, core)?
    {
        state_store.write(core)?;
    }
    let restoring = persisted_core.is_some();
    let ssh = HubSshCredentialStore::open(secrets_root)?;
    ssh.ensure_complete(&environment.session.credential_ref)?;
    let (input, output) = connect_hub_session(&ssh, environment, None)?;
    let expected_identity = AgentSessionIdentity::new(
        session_identifier(&environment.project_id)?,
        session_identifier(&environment.environment_id)?,
        session_identifier(&environment.app_server_instance_id)?,
        environment.environment_generation,
    )
    .map_err(|_| {
        radio_error(
            RadioErrorCode::DriverSession,
            false,
            "environment session identity is invalid",
        )
    })?;
    let pending_route = PendingDriverRouteBinding::new(
        binding.binding_id.clone(),
        environment.project_id.clone(),
        environment.environment_id.clone(),
        environment.environment_generation,
        environment.session.credential_ref.clone(),
        environment.app_server_instance_id.clone(),
        environment.app_server_process_generation,
        environment.plan_fingerprint.clone(),
        environment.driver_compatibility.digest()?,
    )?;
    let mut driver = NativeCodexDriver::connect_environment_session(
        input,
        output,
        expected_identity,
        pending_route,
        environment.driver_compatibility.clone(),
        Box::<MappedAttachmentResolver>::default(),
        result_path,
    )?;
    // Recovery may immediately replay a still-pending request. Its display must
    // be charged to the same Hub budget before that replay can be admitted.
    driver.set_pending_display_budget(pending_display_budget)?;

    let content_keys = HubContentKeyStore::open(secrets_root, &binding.binding_id)?;
    let spool = EncryptedSpool::open(spool_path, &content_keys, !restoring)?;
    // A newly discovered native task already has history and may have an active
    // turn or pending request. Adopt it through the same read/resume recovery
    // used by retained attachments before accepting provider input.
    let existing_thread = binding.codex_thread_ref.is_some();
    if !restoring && existing_thread {
        state_store.write(&RadioCore::new(binding.clone()))?;
    }
    let mut controller = match (restoring || existing_thread, recovery_observed_at) {
        (true, Some(observed_at)) => {
            RadioController::restore_after_restart_with_progress(
                state_store,
                spool,
                attachment_path,
                driver,
                &binding,
                observed_at,
                show_slack_progress,
            )?
            .0
        }
        (true, None) => RadioController::restore(state_store, spool, attachment_path, driver)?,
        (false, _) => RadioController::create(
            RadioCore::new(binding.clone()),
            state_store,
            spool,
            attachment_path,
            driver,
        )?,
    };
    controller.set_show_slack_progress(show_slack_progress);
    if let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target {
        let route = state.thread(codex_thread_id).ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub Radio attachment has no Codex thread route",
            )
        })?;
        controller
            .reconcile_persisted_thread_tombstone(route.lifecycle, route.thread_generation)?;
    }
    controller.set_enabled(state.mode().enabled())?;
    Ok(HubRadioService {
        provider_attachment_id: binding.binding_id,
        service: RadioService::new(controller, provider)?,
        settings_view: None,
    })
}

#[cfg(unix)]
fn session_identifier(value: &RadioId) -> Result<Identifier, RadioError> {
    Identifier::new(value.as_str().to_owned()).map_err(|_| {
        radio_error(
            RadioErrorCode::DriverSession,
            false,
            "environment route identity is outside the session grammar",
        )
    })
}

#[cfg(unix)]
enum RuntimeControllerWorkerRequest {
    Capabilities,
    Fresh {
        job_id: RadioId,
        request: RuntimeControllerRemoteRequest,
    },
    Runtime {
        job_id: RadioId,
        request: RuntimeControllerRequest,
    },
}

#[cfg(unix)]
enum RuntimeControllerWorkerResult {
    Capabilities(Box<Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerClientError>>),
    Fresh {
        job_id: RadioId,
        request: RuntimeControllerRemoteRequest,
        result: Box<Result<RuntimeControllerRemoteReceipt, RuntimeControllerClientError>>,
    },
    Runtime {
        job_id: RadioId,
        result: Result<RuntimeControllerReceipt, RuntimeControllerClientError>,
    },
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum RuntimeControllerWorkerSendError {
    Full,
    Disconnected,
}

#[cfg(unix)]
struct RuntimeControllerWorker {
    requests: Option<SyncSender<RuntimeControllerWorkerRequest>>,
    results: Receiver<RuntimeControllerWorkerResult>,
    worker: Option<thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl RuntimeControllerWorker {
    fn start(client: RuntimeControllerClient) -> Result<Self, RadioError> {
        let (request_sender, request_receiver) = mpsc::sync_channel(1);
        let (result_sender, result_receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("spacesuit-runtime-controller-client".to_owned())
            .spawn(move || {
                while let Ok(request) = request_receiver.recv() {
                    let result = match request {
                        RuntimeControllerWorkerRequest::Fresh { job_id, request } => {
                            let result = client.fresh_request(request.clone());
                            RuntimeControllerWorkerResult::Fresh {
                                job_id,
                                request,
                                result: Box::new(result),
                            }
                        }
                        RuntimeControllerWorkerRequest::Capabilities => {
                            RuntimeControllerWorkerResult::Capabilities(Box::new(client.health()))
                        }
                        RuntimeControllerWorkerRequest::Runtime { job_id, request } => {
                            RuntimeControllerWorkerResult::Runtime {
                                job_id,
                                result: client.request(request),
                            }
                        }
                    };
                    if result_sender.send(result).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::InvalidState,
                    false,
                    "Runtime Controller worker could not start",
                )
            })?;
        Ok(Self {
            requests: Some(request_sender),
            results: result_receiver,
            worker: Some(worker),
        })
    }

    fn try_send(
        &self,
        request: RuntimeControllerWorkerRequest,
    ) -> Result<(), RuntimeControllerWorkerSendError> {
        self.requests
            .as_ref()
            .expect("live Runtime Controller worker retains its request channel")
            .try_send(request)
            .map_err(|error| match error {
                TrySendError::Full(_) => RuntimeControllerWorkerSendError::Full,
                TrySendError::Disconnected(_) => RuntimeControllerWorkerSendError::Disconnected,
            })
    }
}

#[cfg(unix)]
impl Drop for RuntimeControllerWorker {
    fn drop(&mut self) {
        self.requests.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(unix)]
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "camelCase")]
enum MissionControlViewState {
    #[default]
    Overview,
    NeedsYou {
        after: Option<MissionControlTaskCursor>,
    },
    AllWork {
        after: Option<MissionControlTaskCursor>,
    },
    Projects,
    Project {
        project_id: RadioId,
        environment_after: Option<RadioId>,
        task_after: Option<MissionControlTaskCursor>,
    },
    Thread {
        project_id: RadioId,
        codex_thread_id: RadioId,
        #[serde(default, skip_serializing_if = "crate::mission_control::is_first_page")]
        request_page: usize,
    },
}

#[cfg(unix)]
impl MissionControlViewState {
    fn intent(&self) -> MissionControlNavigationIntent<'_> {
        match self {
            Self::Overview => MissionControlNavigationIntent::Overview,
            Self::NeedsYou { after } => MissionControlNavigationIntent::NeedsYou {
                after: after.clone(),
            },
            Self::AllWork { after } => MissionControlNavigationIntent::AllWork {
                after: after.clone(),
            },
            Self::Projects => MissionControlNavigationIntent::Projects,
            Self::Project {
                project_id,
                environment_after,
                task_after,
            } => MissionControlNavigationIntent::Project {
                project_id,
                environment_after: environment_after.as_ref(),
                task_after: task_after.clone(),
            },
            Self::Thread {
                project_id,
                codex_thread_id,
                request_page,
            } => MissionControlNavigationIntent::Thread {
                project_id,
                codex_thread_id,
                request_page: *request_page,
            },
        }
    }

    fn from_intent(intent: MissionControlNavigationIntent<'_>) -> Self {
        match intent {
            MissionControlNavigationIntent::Overview => Self::Overview,
            MissionControlNavigationIntent::NeedsYou { after } => Self::NeedsYou { after },
            MissionControlNavigationIntent::AllWork { after } => Self::AllWork { after },
            MissionControlNavigationIntent::Projects => Self::Projects,
            MissionControlNavigationIntent::Project {
                project_id,
                environment_after,
                task_after,
            } => Self::Project {
                project_id: project_id.clone(),
                environment_after: environment_after.cloned(),
                task_after,
            },
            MissionControlNavigationIntent::Thread {
                project_id,
                codex_thread_id,
                request_page,
            } => Self::Thread {
                project_id: project_id.clone(),
                codex_thread_id: codex_thread_id.clone(),
                request_page,
            },
        }
    }
}

#[cfg(unix)]
#[derive(Default)]
struct MissionControlConversationLink {
    selected: Vec<(HubProviderAttachment, String)>,
    creations: Vec<(RadioId, RadioId, RadioId, RadioId, String)>,
    retry_after: Option<Instant>,
}

#[cfg(unix)]
impl MissionControlConversationLink {
    // Keep only exact attachments on the bounded visible page. Provider-wide
    // backoff survives page changes, so navigation cannot bypass a rate limit.
    fn retain(&mut self, attachments: &[&HubProviderAttachment]) -> bool {
        let before = self.selected.len();
        self.selected
            .retain(|(current, _)| attachments.contains(&current));
        self.selected.len() != before
    }

    fn resolve(
        &mut self,
        attachment: &HubProviderAttachment,
        now: Instant,
        fetch: impl FnOnce(&HubProviderAttachment) -> Result<String, RadioError>,
    ) {
        if self
            .selected
            .iter()
            .any(|(current, _)| current == attachment)
            || self.retry_after.is_some_and(|deadline| now < deadline)
        {
            return;
        }
        match fetch(attachment) {
            Ok(url) => {
                self.selected.push((attachment.clone(), url));
                self.retry_after = None;
            }
            Err(error) if error.retryable => {
                self.retry_after = Some(Instant::now() + live_retry_delay(&error));
            }
            // A permanently missing or inaccessible conversation must not
            // suppress links for the remaining authorized visible tasks.
            Err(_) => self.retry_after = None,
        }
    }

    fn links(&self) -> Vec<MissionControlTaskLink<'_>> {
        self.selected
            .iter()
            .filter_map(|(attachment, url)| {
                let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target else {
                    return None;
                };
                Some(MissionControlTaskLink {
                    project_id: &attachment.project_id,
                    codex_thread_id,
                    url,
                })
            })
            .collect()
    }

    fn blank_links(&self) -> Vec<MissionControlBlankTaskLink<'_>> {
        self.selected
            .iter()
            .filter(|(attachment, _)| {
                matches!(attachment.target, HubAttachmentTarget::Reserved { .. })
            })
            .map(|(attachment, url)| MissionControlBlankTaskLink {
                project_id: &attachment.project_id,
                destination_id: &attachment.provider_attachment_id,
                url,
            })
            .chain(self.creations.iter().map(|(job, project, _, _, url)| {
                MissionControlBlankTaskLink {
                    project_id: project,
                    destination_id: job,
                    url,
                }
            }))
            .collect()
    }
}

#[cfg(unix)]
struct HubLiveSlack {
    provider_registration_id: RadioId,
    router: HubSlackRouter,
    runtime_controller: RuntimeControllerWorker,
    native_tasks: discovery::Discovery,
    services: BTreeMap<RadioId, HubRadioService>,
    retry_after: BTreeMap<RadioId, Instant>,
    retry_started_at: BTreeMap<RadioId, Instant>,
    lifecycle_retry_after: BTreeMap<RadioId, Instant>,
    setup_retry_after: BTreeMap<RadioId, Instant>,
    runtime_controller_capability: Option<(RuntimeControllerCapabilitySnapshot, Instant)>,
    runtime_controller_probe_in_flight: bool,
    runtime_controller_job_in_flight: Option<RadioId>,
    next_runtime_controller_health_check: Instant,
    mission_control_view: MissionControlViewState,
    conversation_link: MissionControlConversationLink,
    last_app_home_revision: Option<Digest>,
    next_app_home_refresh_check: Instant,
}

#[cfg(unix)]
impl HubLiveSlack {
    fn open(
        runtime: &mut HubRuntime,
        config: &HubConfig,
        stopping: Arc<AtomicBool>,
    ) -> Result<Option<Self>, RadioError> {
        if !slack_connection_required(&runtime.state) {
            return Ok(None);
        }
        let pending = runtime.state.pending_project_setups().next().cloned();
        let (provider_registration_id, router) = if let Some(setup) = pending {
            let credentials = runtime
                .secrets
                .load_slack(&setup.credential_ref)
                .map_err(|_| {
                    radio_error(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "configured Slack credentials are unavailable",
                    )
                })?;
            let mut connection = SlackTransport::new(credentials)
                .with_shutdown(stopping)
                .connect()?;
            let provider = runtime.register_setup_connection(&setup, &mut connection)?;
            (
                provider.provider_registration_id,
                HubSlackRouter::new(connection),
            )
        } else {
            let provider = runtime.state.active_provider().or_else(|| {
                runtime
                    .state
                    .provider_registrations()
                    .find(|p| p.provider_kind.as_str() == "slack")
            });
            let Some(provider) = provider else {
                return Ok(None);
            };
            let id = provider.provider_registration_id.clone();
            let router = open_slack_router(&runtime.state, &config.secrets_root, &id, stopping)?;
            (id, router)
        };
        router
            .shared
            .borrow_mut()
            .connection
            .use_reply_quota(&config.state_root)?;
        let runtime_controller = RuntimeControllerWorker::start(config.runtime_controller.clone())?;
        Ok(Some(Self {
            provider_registration_id,
            router,
            runtime_controller,
            native_tasks: discovery::Discovery::default(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        }))
    }

    fn drive_one_project_setup(&mut self, runtime: &mut HubRuntime) -> Result<(), RadioError> {
        let setup = runtime
            .state
            .pending_project_setups()
            .find(|setup| {
                self.setup_retry_after
                    .get(&setup.project_id)
                    .is_none_or(|retry| Instant::now() >= *retry)
            })
            .cloned();
        let Some(setup) = setup else {
            return Ok(());
        };
        let result = (|| {
            let active = runtime
                .state
                .provider(&self.provider_registration_id)
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "active provider registration is missing",
                    )
                })?;
            if !runtime
                .secrets
                .same_slack(&setup.credential_ref, &active.credential_ref)
                .map_err(|_| {
                    radio_error(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "configured Slack credential cannot be checked",
                    )
                })?
            {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "setup credentials belong to another connection",
                ));
            }
            let shared = self.router.shared.borrow();
            let identity = shared.connection.observed_provider_identity()?;
            let mut next = runtime.state.clone();
            let provider = next.reconcile_setup_provider(&setup.project_id, &identity)?;
            // A setup arriving on another credential must reconnect through its
            // own probe; it cannot borrow this connection's installation.
            if provider.provider_registration_id != self.provider_registration_id {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "project setup differs from the active installation",
                ));
            }
            if next != runtime.state {
                runtime.store.write(&next)?;
                runtime.state = next;
            }
            let current = runtime
                .state
                .project_setup(&setup.project_id)
                .expect("checked setup");
            let channel = shared.connection.ensure_project_channel(
                &setup.project_id,
                current.channel_name.as_deref(),
                current.conversation_id.as_ref(),
            )?;
            let mut next = runtime.state.clone();
            next.observe_setup_channel(&setup.project_id, channel.clone())?;
            if next != runtime.state {
                runtime.store.write(&next)?;
                runtime.state = next;
            }
            shared
                .connection
                .ensure_project_owner(&channel, &provider.owner_user_id)?;
            let mut next = runtime.state.clone();
            next.complete_project_setup(&setup.project_id)?;
            runtime.store.write(&next)?;
            runtime.state = next;
            Ok::<(), RadioError>(())
        })();
        match result {
            Ok(()) => {
                self.setup_retry_after.remove(&setup.project_id);
            }
            Err(error) if error.retryable => {
                self.setup_retry_after
                    .insert(setup.project_id, Instant::now() + live_retry_delay(&error));
            }
            Err(error) => runtime.record_project_setup_failure(&setup.project_id, &error)?,
        }
        Ok(())
    }

    fn step(&mut self, runtime: &mut HubRuntime, config: &HubConfig) -> Result<(), RadioError> {
        self.drive_one_project_setup(runtime)?;
        let observed_at = current_radio_timestamp()?;
        self.drain_runtime_controller_results(runtime)?;
        self.drive_one_creation(runtime, config, &observed_at)?;
        self.drive_one_lifecycle(runtime, config, observed_at.clone())?;
        self.native_tasks.step(
            runtime,
            config,
            &self.provider_registration_id,
            |channel, request, text| {
                self.router
                    .post_mission_control_root(channel, request, text)
            },
        )?;
        self.ensure_persisted_services(runtime, config);
        let runtime_controller_capability = self.fresh_runtime_controller_capability().cloned();
        let routed = self.router.route_once(
            observed_at.clone(),
            &mut runtime.state,
            &runtime.store,
            &mut self.services,
            &runtime.mission_control_correlations,
            runtime_controller_capability.as_ref(),
        )?;
        match routed {
            HubSlackPumpStep::Disconnected => {
                self.router.reconnect()?;
                for route in self.services.values_mut() {
                    route.service.begin_catch_up(&observed_at)?;
                }
            }
            HubSlackPumpStep::AppHomeOpened { request } => {
                match authorize_slack_app_home(
                    &runtime.state,
                    &self.provider_registration_id,
                    &request,
                ) {
                    Ok(()) => {
                        self.schedule_creation_capability_probe();
                        self.schedule_demanded_lifecycle_capability_probe(&runtime.state);
                        // Socket Mode delivery must be acknowledged before the
                        // replaceable Web API projection can block or rate-limit.
                        self.router.acknowledge(&request.delivery_id)?;
                        self.mission_control_view = MissionControlViewState::Overview;
                        self.conversation_link.retain(&[]);
                        let snapshot = mission_control_snapshot(
                            &runtime.state,
                            &self.services,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &observed_at,
                            self.fresh_runtime_controller_capability(),
                        )?;
                        self.prepare_mission_control_links(runtime, &snapshot, true)?;
                        let view = render_current_mission_control_view(
                            &snapshot,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &self.mission_control_view,
                            &observed_at,
                            &self.conversation_link,
                        )?;
                        match self.router.publish_app_home(&request, &view) {
                            Ok(()) => {
                                self.last_app_home_revision = Some(app_home_revision(
                                    &snapshot,
                                    &self.mission_control_view,
                                    &observed_at,
                                    &self.conversation_link.links(),
                                    &self.conversation_link.blank_links(),
                                )?);
                                self.next_app_home_refresh_check =
                                    Instant::now() + APP_HOME_REFRESH_INTERVAL;
                            }
                            Err(error) => {
                                // App Home is a replaceable projection. A failed
                                // publish must not disconnect live Radio routes.
                                self.next_app_home_refresh_check =
                                    Instant::now() + live_retry_delay(&error);
                            }
                        }
                    }
                    Err(error) if !error.retryable => {
                        self.router.reject_app_home(&request)?;
                    }
                    Err(error) => return Err(error),
                }
            }
            HubSlackPumpStep::LifecycleSelection {
                project,
                delivery_id,
                request_id,
                provider_thread_id,
            } => {
                self.mission_control_view = MissionControlViewState::Project {
                    project_id: project.project_id,
                    environment_after: None,
                    task_after: None,
                };
                self.schedule_demanded_lifecycle_capability_probe(&runtime.state);
                self.last_app_home_revision = None;
                self.next_app_home_refresh_check = Instant::now();
                self.router.acknowledge(&delivery_id)?;
                self.router.post_thread_notice(
                    &project.conversation_id, &provider_thread_id, &request_id,
                    "Open Mission Control, choose the environment, and select Stop or Restart to confirm the current target.",
                )?;
            }
            HubSlackPumpStep::Navigation { request } => {
                let snapshot = mission_control_snapshot(
                    &runtime.state,
                    &self.services,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &request.owner_user_id,
                    &observed_at,
                    self.fresh_runtime_controller_capability(),
                )?;
                match authorize_mission_control_navigation(
                    &runtime.state,
                    &snapshot,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &self.mission_control_view,
                    &request,
                    &observed_at,
                ) {
                    Ok(next_view) => {
                        self.schedule_demanded_lifecycle_capability_probe(&runtime.state);
                        self.router.acknowledge(&request.delivery_id)?;
                        self.mission_control_view = next_view;
                        self.prepare_mission_control_links(runtime, &snapshot, true)?;
                        let view = render_current_mission_control_view(
                            &snapshot,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &self.mission_control_view,
                            &observed_at,
                            &self.conversation_link,
                        )?;
                        match self.router.refresh_app_home(&request.owner_user_id, &view) {
                            Ok(()) => {
                                self.last_app_home_revision = Some(app_home_revision(
                                    &snapshot,
                                    &self.mission_control_view,
                                    &observed_at,
                                    &self.conversation_link.links(),
                                    &self.conversation_link.blank_links(),
                                )?);
                                self.next_app_home_refresh_check =
                                    Instant::now() + APP_HOME_REFRESH_INTERVAL;
                            }
                            Err(error) => {
                                self.next_app_home_refresh_check =
                                    Instant::now() + live_retry_delay(&error);
                            }
                        }
                    }
                    Err(error) if !error.retryable => {
                        self.router.acknowledge(&request.delivery_id)?;
                        if mission_control_navigation_principal_matches(
                            &runtime.state,
                            &self.provider_registration_id,
                            &request,
                        ) {
                            self.mission_control_view = MissionControlViewState::Overview;
                            self.prepare_mission_control_links(runtime, &snapshot, false)?;
                            let mut view = render_current_mission_control_view(
                                &snapshot,
                                &runtime.mission_control_correlations,
                                &self.provider_registration_id,
                                &request.owner_user_id,
                                &self.mission_control_view,
                                &observed_at,
                                &self.conversation_link,
                            )?;
                            mark_stale_mission_control_view(&mut view)?;
                            // The expired action never runs. Reopening the
                            // current attention list gives the owner recovery.
                            if self
                                .router
                                .refresh_app_home(&request.owner_user_id, &view)
                                .is_ok()
                            {
                                self.last_app_home_revision = Some(app_home_revision(
                                    &snapshot,
                                    &self.mission_control_view,
                                    &observed_at,
                                    &self.conversation_link.links(),
                                    &self.conversation_link.blank_links(),
                                )?);
                            }
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
            HubSlackPumpStep::NotificationPolicy { request } => {
                self.change_notification_policy(runtime, &request, &observed_at)?;
            }
            HubSlackPumpStep::Settings { request } => {
                self.handle_settings(runtime, &request, &observed_at)?;
            }
            HubSlackPumpStep::NewTask { request } => {
                self.handle_new_task(runtime, &request, &observed_at)?;
            }
            HubSlackPumpStep::LifecycleCapabilityRequired => {
                self.schedule_demanded_lifecycle_capability_probe(&runtime.state);
            }
            HubSlackPumpStep::Routed { binding }
            | HubSlackPumpStep::ControllerInteraction { binding } => {
                self.ensure_service(runtime, config, binding, true);
            }
            HubSlackPumpStep::RemotePair { binding, delivery } => {
                let mut next = runtime.state.clone();
                let digest = Digest::of_text(&format!(
                    "remote-pair:{}:{}:{}",
                    binding.owner_user_id, binding.provider_thread_id, delivery.new_device
                ));
                let fresh = next.remember_event(
                    &self.provider_registration_id,
                    &binding.conversation_id,
                    delivery.message_id,
                    digest,
                )?;
                // Commit the receipt and acknowledge before minting a code. A
                // crash or uncertain result must never trigger automatic replay.
                runtime.commit(next)?;
                self.router.acknowledge(&delivery.delivery_id)?;
                if fresh {
                    self.ensure_service(runtime, config, binding.clone(), true);
                    let busy = self.services.values().any(|service| {
                        service
                            .service
                            .controller()
                            .core()
                            .binding()
                            .target
                            .environment_id
                            == binding.target.environment_id
                            && service
                                .service
                                .controller()
                                .driver()
                                .remote_pairing_pending()
                    });
                    let result = if busy {
                        Err(radio_error(
                            RadioErrorCode::Conflict,
                            false,
                            "Remote pairing is already pending for this environment",
                        ))
                    } else if let Some(service) = self.services.get_mut(&binding.binding_id) {
                        service
                            .service
                            .controller_mut()
                            .driver_mut()
                            .start_remote_pairing(delivery.new_device)
                    } else {
                        Err(radio_error(
                            RadioErrorCode::Binding,
                            false,
                            "Remote pairing is unavailable until this task reconnects",
                        ))
                    };
                    if let Err(error) = result {
                        self.router
                            .post_remote_pair_notice(&binding, error.message())?;
                    }
                }
            }
            HubSlackPumpStep::Resume { project, delivery } => {
                let context = match hub_resume_context(&runtime.state, &project, &delivery) {
                    Ok(context) => context,
                    Err(error) if !error.retryable => {
                        self.reject_resume_delivery(&project, &delivery)?;
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                let observation = match inspect_hub_resume_thread(runtime, &context, &delivery) {
                    Ok(observation) => observation,
                    Err(error) if !error.retryable => {
                        self.reject_resume_delivery(&project, &delivery)?;
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                let (next, binding) = match apply_hub_resume_observation(
                    &runtime.state,
                    &project,
                    &delivery,
                    &context,
                    &observation,
                ) {
                    Ok(applied) => applied,
                    Err(error) if !error.retryable => {
                        self.reject_resume_delivery(&project, &delivery)?;
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                runtime.commit(next)?;
                harden_state_files(runtime.store.root()).map_err(|_| {
                    radio_error(
                        RadioErrorCode::Storage,
                        true,
                        "Hub resume attachment permissions could not be restricted",
                    )
                })?;
                self.ensure_service(runtime, config, binding, true);
                self.router.acknowledge(&delivery.delivery_id)?;
            }
            HubSlackPumpStep::Lifecycle { project, delivery } => {
                let Some(environment_id) = delivery
                    .environment_id
                    .as_ref()
                    .or(project.default_environment_id.as_ref())
                else {
                    self.reject_lifecycle_delivery(
                        &runtime.state,
                        &project,
                        &delivery,
                        observed_at,
                        "No default environment is configured. Name a registered environment or reconnect one locally.",
                    )?;
                    return Ok(());
                };
                let environment = runtime.state.environment(environment_id).cloned();
                let Some(capability_snapshot) = self.fresh_runtime_controller_capability() else {
                    self.schedule_runtime_controller_capability_probe(
                        &runtime.state,
                        None,
                        environment.as_ref(),
                    );
                    // Leave the delivery unacknowledged until fresh inventory is available.
                    return Ok(());
                };
                let capability = environment
                    .as_ref()
                    .and_then(|environment| {
                        controller_capability_for_environment(capability_snapshot, environment)
                            .cloned()
                            .map(HubLifecycleCapability::Registered)
                    })
                    .or_else(|| {
                        unfinished_launch_for_environment(
                            capability_snapshot,
                            &project.project_id,
                            environment_id,
                        )
                        .cloned()
                        .map(|receipt| HubLifecycleCapability::Unfinished(Box::new(receipt)))
                    });
                let Some(capability) = capability else {
                    self.reject_lifecycle_delivery(
                        &runtime.state,
                        &project,
                        &delivery,
                        observed_at,
                        "Remote lifecycle control is unavailable. Enable the Runtime Controller locally and retry.",
                    )?;
                    return Ok(());
                };
                // Resolve the command against fresh Controller facts. Cached UI
                // observations do not require a refresh before an owner can act.
                let job_id = match accept_lifecycle_ingress(
                    runtime,
                    &project,
                    &capability,
                    &delivery,
                    |_| self.router.acknowledge(&delivery.delivery_id),
                ) {
                    Ok(job_id) => job_id,
                    Err(error) if !error.retryable => {
                        self.reject_lifecycle_delivery(
                            &runtime.state,
                            &project,
                            &delivery,
                            observed_at,
                            &format!(
                                "The lifecycle request for environment `{environment_id}` was rejected because its registration changed or another lifecycle operation is active."
                            ),
                        )?;
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                };
                self.drive_lifecycle_job(runtime, config, &job_id, observed_at.clone())?;
            }
            HubSlackPumpStep::Idle
            | HubSlackPumpStep::InteractionHandled { .. }
            | HubSlackPumpStep::PermanentlyRejected { .. } => {}
        }

        let service_ids = self.services.keys().cloned().collect::<Vec<_>>();
        for service_id in service_ids {
            let Some(service) = self.services.get(&service_id) else {
                continue;
            };
            let binding = service.service.controller().core().binding().clone();
            if !remote_pair_binding_is_current(&runtime.state, &binding) {
                self.services
                    .get_mut(&service_id)
                    .expect("collected service remains present")
                    .service
                    .controller_mut()
                    .driver_mut()
                    .cancel_remote_pairing();
            }
            let draining =
                environment_is_draining_for_restart(&runtime.state, &binding.target.environment_id);
            if draining
                && self
                    .retry_after
                    .get(&service_id)
                    .is_some_and(|retry| retry > &Instant::now())
            {
                continue;
            }
            let result = self
                .services
                .get_mut(&service_id)
                .expect("collected Hub service remains present")
                .step_with_store(&mut runtime.state, &runtime.store, observed_at.clone());
            if let Err(error) = result {
                if draining && retryable_lifecycle_publication(&error) {
                    // The terminal effects remain in the durable outbox.
                    // Preserve the synchronized driver for quiescence proof;
                    // retry publication through the existing route backoff.
                    self.retry_after.insert(
                        service_id.clone(),
                        Instant::now() + live_retry_delay(&error),
                    );
                    continue;
                }
                self.recover_failed_service(runtime, &binding, &error)?;
                continue;
            }
            self.retry_after.remove(&service_id);
            if !runtime
                .state
                .environment_ready(&binding.target.environment_id)
            {
                continue;
            }
            self.materialize_pending_fork(runtime, &service_id)?;
            let service = self
                .services
                .get_mut(&service_id)
                .expect("live service remains present");
            if let Some(result) = service
                .service
                .controller_mut()
                .driver_mut()
                .take_remote_pairing()
            {
                // Validate the route again after asynchronous enrollment. Route
                // replacement drops the pending driver; revoked users get no code.
                if remote_pair_binding_is_current(&runtime.state, &binding) {
                    let project_name = runtime
                        .state
                        .project(&binding.target.project_id)
                        .and_then(|project| project.display_name.as_deref())
                        .unwrap_or(binding.target.project_id.as_str());
                    let now = jiff::Timestamp::now().as_second();
                    let text = Zeroizing::new(match result {
                        Ok(spacesuit_core::codex::RemoteSetupUpdate::SignIn(login)) => format!(
                            "Set up Codex Remote for project {project_name}, environment {}. Open {} and enter sign-in code {}. Complete sign-in and MFA on OpenAI's page; pairing will continue automatically here (up to 10 minutes). Signing in updates this environment's Codex credentials; configured live sharing also updates the selected host auth file. Do not send passwords or MFA codes to Slack.",
                            binding.target.environment_id, login.verification_url(), login.user_code(),
                        ),
                        Ok(spacesuit_core::codex::RemoteSetupUpdate::AlreadyPaired) => format!(
                            "Codex Remote is already paired for project {project_name}, environment {}. Open that environment's project in Remote; reused tasks share its connection. To add another device, request @Spacesuit /remote pair new in this task thread.",
                            binding.target.environment_id,
                        ),
                        Ok(spacesuit_core::codex::RemoteSetupUpdate::Pairing(pairing)) if pairing.expires_at() > now => format!(
                            "Pair Codex Remote with project {project_name}, environment {}. Code: {}. Expires in {} seconds. Enter it in ChatGPT Remote's pairing screen.",
                            binding.target.environment_id,
                            pairing.manual_code(),
                            pairing.expires_at().saturating_sub(now),
                        ),
                        Ok(spacesuit_core::codex::RemoteSetupUpdate::Pairing(_)) => "The Remote pairing code expired before delivery. Request @Spacesuit /remote pair again for a fresh code.".to_owned(),
                        Err(error) => error.message().to_owned(),
                    });
                    let delivered = self.router.post_remote_pair_notice(&binding, &text);
                    if !matches!(&delivered, Ok(true)) {
                        service
                            .service
                            .controller_mut()
                            .driver_mut()
                            .cancel_remote_pairing();
                    }
                    delivered?;
                } else {
                    service
                        .service
                        .controller_mut()
                        .driver_mut()
                        .cancel_remote_pairing();
                }
            }
        }
        self.refresh_settings_views(runtime, &observed_at);
        self.refresh_app_home_if_changed(runtime, &observed_at)?;
        Ok(())
    }

    fn recover_failed_service(
        &mut self,
        runtime: &mut HubRuntime,
        binding: &RadioBinding,
        error: &RadioError,
    ) -> Result<(), RadioError> {
        let pairing_notice = self
            .remove_service(&binding.binding_id)
            .and_then(|mut service| {
                service
                    .service
                    .controller_mut()
                    .driver_mut()
                    .abandon_remote_pairing()
            });
        // Check before recovery may fence the failed environment unavailable.
        let pairing_notice =
            pairing_notice.filter(|_| remote_pair_binding_is_current(&runtime.state, binding));
        if schedule_or_fence_failed_service(
            runtime,
            &mut self.retry_after,
            &mut self.retry_started_at,
            binding,
            error,
        ) {
            self.suspend_environment_services(&runtime.state, &binding.target.environment_id);
        }
        if let Some(notice) = pairing_notice {
            self.router.post_remote_pair_notice(binding, notice)?;
        }
        Ok(())
    }

    fn handle_settings(
        &mut self,
        runtime: &mut HubRuntime,
        request: &SlackSettingsRequest,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        if !mission_control_principal_matches(
            &runtime.state,
            &self.provider_registration_id,
            &request.provider,
            &request.owner_user_id,
        ) {
            return self.router.acknowledge(&request.delivery_id);
        }
        if let SlackSettingsAction::Select {
            job_id,
            message_id,
            content_digest,
            ..
        } = &request.action
        {
            for service in self.services.values() {
                match service.service.controller().native_settings_duplicate_ack(
                    &request.provider,
                    &request.owner_user_id,
                    job_id,
                    &request.delivery_id,
                    message_id,
                    content_digest,
                    observed_at.clone(),
                ) {
                    Ok(Some(_)) => return self.router.acknowledge(&request.delivery_id),
                    Ok(None) => {}
                    Err(error) if !error.retryable => {
                        return self.router.acknowledge(&request.delivery_id);
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        if let SlackSettingsAction::Close { view_id } = &request.action {
            for service in self.services.values_mut() {
                if service
                    .settings_view
                    .as_ref()
                    .is_some_and(|target| target.view.view_id == *view_id)
                {
                    service.settings_view = None;
                }
            }
            return self.router.acknowledge(&request.delivery_id);
        }
        let binding = match settings_binding(
            &runtime.state,
            &self.services,
            &runtime.mission_control_correlations,
            &request.provider,
            &request.owner_user_id,
            &request.metadata.route_correlation,
            observed_at,
        ) {
            Ok(binding) => binding,
            Err(_) => return self.show_settings_unavailable(request),
        };
        let service_id = binding.binding_id.clone();
        let service = self
            .services
            .get_mut(&service_id)
            .ok_or_else(settings_unavailable)?;
        if !matches!(request.action, SlackSettingsAction::Open { .. }) {
            let view = match &request.action {
                SlackSettingsAction::Select { view, .. }
                | SlackSettingsAction::Page { view, .. }
                | SlackSettingsAction::Refresh { view } => view,
                _ => return self.router.acknowledge(&request.delivery_id),
            };
            if !service.settings_view.as_ref().is_some_and(|target| {
                target.view.view_id == view.view_id
                    && target.view.hash == view.hash
                    && target.metadata.route_correlation == request.metadata.route_correlation
                    && target.metadata.page == request.metadata.page
            }) {
                return self.show_settings_unavailable(request);
            }
        }
        match &request.action {
            SlackSettingsAction::Open { .. } => {
                let view = self
                    .router
                    .shared
                    .borrow_mut()
                    .connection
                    .open_settings_loading(request)?;
                service.settings_view = Some(SettingsViewTarget {
                    view,
                    metadata: request.metadata.clone(),
                    expires_at: mission_control_correlation_expiry(
                        &request.metadata.route_correlation,
                    )?,
                    rendered: Digest::of_text("loading"),
                    accepted_job: None,
                });
            }
            SlackSettingsAction::Page { page, .. } => {
                self.router.acknowledge(&request.delivery_id)?;
                service
                    .settings_view
                    .as_mut()
                    .expect("matched Settings view")
                    .metadata
                    .page = *page;
            }
            SlackSettingsAction::Refresh { .. } => self.router.acknowledge(&request.delivery_id)?,
            SlackSettingsAction::Select {
                choice,
                action_kind,
                job_id,
                ..
            } => {
                let result = self.admit_settings(runtime, request, &binding, choice, *action_kind);
                if let Err(error) = result {
                    if !self.services.contains_key(&service_id) {
                        return Err(error);
                    }
                    if error.code == RadioErrorCode::Storage {
                        // An uncertain write must recover this exact controller
                        // before the regular service pump can read or dispatch it.
                        self.recover_failed_service(runtime, &binding, &error)?;
                        return Err(error);
                    }
                    self.router.acknowledge(&request.delivery_id)?;
                    self.render_settings_view(runtime, &service_id, Some(error.message()));
                    return Ok(());
                }
                self.services
                    .get_mut(&service_id)
                    .and_then(|service| service.settings_view.as_mut())
                    .expect("admitted Settings view remains present")
                    .accepted_job = Some(job_id.clone());
                self.router.acknowledge(&request.delivery_id)?;
            }
            SlackSettingsAction::Close { .. } => {
                unreachable!("close handled before route resolution")
            }
        }
        self.render_settings_view(runtime, &service_id, None);
        Ok(())
    }

    fn show_settings_unavailable(
        &mut self,
        request: &SlackSettingsRequest,
    ) -> Result<(), RadioError> {
        let (view, metadata) = match &request.action {
            SlackSettingsAction::Open { .. } => (
                self.router
                    .shared
                    .borrow_mut()
                    .connection
                    .open_settings_loading(request)?,
                request.metadata.clone(),
            ),
            SlackSettingsAction::Select { view, .. }
            | SlackSettingsAction::Page { view, .. }
            | SlackSettingsAction::Refresh { view } => {
                self.router.acknowledge(&request.delivery_id)?;
                let target = self.services.values_mut().find_map(|service| {
                    if service
                        .settings_view
                        .as_ref()
                        .is_some_and(|target| target.view.view_id == view.view_id)
                    {
                        service.settings_view.take()
                    } else {
                        None
                    }
                });
                target.map_or_else(
                    || (view.clone(), request.metadata.clone()),
                    |target| (target.view, target.metadata),
                )
            }
            SlackSettingsAction::Close { .. } => {
                return self.router.acknowledge(&request.delivery_id);
            }
        };
        self.update_settings_unavailable(&view, &metadata);
        Ok(())
    }

    fn update_settings_unavailable(&self, view: &SlackModalRef, metadata: &SlackSettingsMetadata) {
        // An authenticated stale view may display a refusal, but never current
        // task data or choices, and cannot extend the original view's authority.
        let _ = self.router.shared.borrow().connection.update_settings_view(
            view,
            metadata,
            &SettingsView {
                current_model: None,
                current_effort: None,
                model_choices: &[],
                effort_choices: &[],
                page_count: 1,
                state: SettingsViewState::Unavailable,
                notice: Some("Reopen Settings from Home to use the current task."),
            },
        );
    }

    fn retire_settings_view(&mut self, service_id: &RadioId) {
        if let Some(target) = self
            .services
            .get_mut(service_id)
            .and_then(|service| service.settings_view.take())
        {
            self.update_settings_unavailable(&target.view, &target.metadata);
        }
    }

    fn remove_service(&mut self, service_id: &RadioId) -> Option<HubRadioService> {
        self.retire_settings_view(service_id);
        self.services.remove(service_id)
    }

    fn admit_settings(
        &mut self,
        runtime: &mut HubRuntime,
        request: &SlackSettingsRequest,
        binding: &RadioBinding,
        choice: &RadioId,
        action_kind: crate::ActionKind,
    ) -> Result<(), RadioError> {
        let service_id = &binding.binding_id;
        let service = self
            .services
            .get_mut(service_id)
            .ok_or_else(settings_unavailable)?;
        if service.service.controller().has_unsettled_settings() {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "A setting change is pending. Wait for confirmation, then refresh Settings.",
            ));
        }
        let models = service
            .service
            .controller_mut()
            .driver_mut()
            .refresh_model_catalog()?;
        let observed_at = current_radio_timestamp()?;
        if settings_binding(
            &runtime.state,
            &self.services,
            &runtime.mission_control_correlations,
            &request.provider,
            &request.owner_user_id,
            &request.metadata.route_correlation,
            &observed_at,
        )? != *binding
            || mission_control_correlation_expiry(choice)?
                != mission_control_correlation_expiry(&request.metadata.route_correlation)?
        {
            return Err(settings_unavailable());
        }
        let service = self
            .services
            .get_mut(service_id)
            .ok_or_else(settings_unavailable)?;
        let snapshot = settings_snapshot(service).ok_or_else(settings_unavailable)?;
        let controller = service.service.controller_mut();
        let revision = controller.native_settings_revision();
        let mut resolved = None;
        for (_, action) in settings_options(&models, snapshot.model.as_deref(), action_kind) {
            let digest = controller.settings_authority_digest(&action, revision)?;
            if runtime.mission_control_correlations.authenticates(
                choice,
                MissionControlCorrelationPurpose::Settings,
                settings_static_action(&action)?,
                digest.as_str().as_bytes(),
                &observed_at,
            )? && resolved.replace((action, digest)).is_some()
            {
                return Err(settings_unavailable());
            }
        }
        let (action, digest) = resolved.ok_or_else(settings_unavailable)?;
        let envelope =
            request.selection_envelope(&binding.provider_route(), action, observed_at.clone())?;
        let (acknowledgement, _) = match controller.ingest_native_settings(
            envelope,
            choice.clone(),
            digest,
            revision,
            observed_at,
        ) {
            Ok(result) => result,
            Err(error) => {
                self.recover_failed_service(runtime, binding, &error)?;
                return Err(error);
            }
        };
        if acknowledgement.disposition == crate::AcknowledgementDisposition::PermanentlyRejected {
            return Err(radio_error(
                RadioErrorCode::Authority,
                false,
                "The setting change was rejected. Refresh Settings before trying again.",
            ));
        }
        Ok(())
    }

    fn refresh_settings_views(&mut self, runtime: &HubRuntime, observed_at: &RadioTimestamp) {
        let ids = self
            .services
            .iter()
            .filter_map(|(id, service)| service.settings_view.as_ref().map(|_| id.clone()))
            .collect::<Vec<_>>();
        for id in ids {
            let service = &self.services[&id];
            let target = service
                .settings_view
                .as_ref()
                .expect("collected Settings view");
            let binding = service.service.controller().core().binding();
            if u64::try_from(observed_at.instant().as_second())
                .map_or(true, |now| now > target.expires_at)
                || settings_binding(
                    &runtime.state,
                    &self.services,
                    &runtime.mission_control_correlations,
                    &binding.provider,
                    &binding.owner_user_id,
                    &target.metadata.route_correlation,
                    observed_at,
                )
                .is_err()
            {
                self.retire_settings_view(&id);
            } else if settings_semantic_digest(service, target).as_ref() != Ok(&target.rendered) {
                self.render_settings_view(runtime, &id, None);
            }
        }
    }

    fn render_settings_view(
        &mut self,
        runtime: &HubRuntime,
        service_id: &RadioId,
        notice: Option<&str>,
    ) {
        let Some(mut target) = self
            .services
            .get_mut(service_id)
            .and_then(|service| service.settings_view.take())
        else {
            return;
        };
        let mut provider_update_started = false;
        let result = (|| -> Result<(), RadioError> {
            let binding = self.services[service_id]
                .service
                .controller()
                .core()
                .binding();
            settings_binding(
                &runtime.state,
                &self.services,
                &runtime.mission_control_correlations,
                &binding.provider,
                &binding.owner_user_id,
                &target.metadata.route_correlation,
                &current_radio_timestamp()?,
            )?;
            let service = self
                .services
                .get_mut(service_id)
                .ok_or_else(settings_unavailable)?;
            let models = if service.service.controller().has_unsettled_settings() {
                Ok(Vec::new())
            } else {
                service
                    .service
                    .controller_mut()
                    .driver_mut()
                    .refresh_model_catalog()
            };
            let service = &self.services[service_id];
            let binding = service.service.controller().core().binding();
            let now = current_radio_timestamp()?;
            settings_binding(
                &runtime.state,
                &self.services,
                &runtime.mission_control_correlations,
                &binding.provider,
                &binding.owner_user_id,
                &target.metadata.route_correlation,
                &now,
            )?;
            let snapshot = settings_snapshot(service);
            let current_model = snapshot.as_ref().and_then(|value| value.model.as_deref());
            let current_effort = snapshot.as_ref().and_then(|value| value.effort.as_deref());
            let controller = service.service.controller();
            let pending = controller.has_unsettled_settings();
            let catalog_available = models.as_ref().is_ok_and(|models| !models.is_empty());
            let state = if pending {
                SettingsViewState::Pending
            } else if !catalog_available || snapshot.is_none() {
                SettingsViewState::Unavailable
            } else {
                SettingsViewState::Ready
            };
            let models = models.unwrap_or_default();
            let page_count = u8::try_from(models.len().div_ceil(100).max(1))
                .map_err(|_| settings_unavailable())?;
            if !models.is_empty() {
                target.metadata.page = target.metadata.page.min(page_count.saturating_sub(1));
            }
            let issued_at =
                mission_control_correlation_issued_at(&target.metadata.route_correlation)?;
            let choices = |kind, current| -> Result<Vec<SettingsChoice>, RadioError> {
                settings_options(&models, current_model, kind)
                    .into_iter()
                    .skip(if kind == crate::ActionKind::SetModel {
                        usize::from(target.metadata.page) * 100
                    } else {
                        0
                    })
                    .take(100)
                    .map(|(label, action)| {
                        let value = match &action {
                            InboundAction::SetModel { model_id } => model_id,
                            InboundAction::SetEffort { effort } => effort,
                            _ => return Err(settings_unavailable()),
                        };
                        let digest = controller.settings_authority_digest(
                            &action,
                            controller.native_settings_revision(),
                        )?;
                        Ok(SettingsChoice {
                            label,
                            selected: Some(value.as_str()) == current,
                            value: runtime.mission_control_correlations.issue(
                                MissionControlCorrelationPurpose::Settings,
                                settings_static_action(&action)?,
                                digest.as_str().as_bytes(),
                                &issued_at,
                            )?,
                        })
                    })
                    .collect()
            };
            let (model_choices, effort_choices) = if state == SettingsViewState::Ready {
                (
                    choices(crate::ActionKind::SetModel, current_model)?,
                    choices(crate::ActionKind::SetEffort, current_effort)?,
                )
            } else {
                (Vec::new(), Vec::new())
            };
            let failed = target
                .accepted_job
                .as_ref()
                .and_then(|id| controller.core().job(id))
                .is_some_and(|job| {
                    matches!(
                        job.state,
                        crate::JobState::Failed
                            | crate::JobState::Expired
                            | crate::JobState::Cancelled
                            | crate::JobState::Interrupted
                    )
                });
            let rendered = settings_semantic_digest(service, &target)?;
            provider_update_started = true;
            target.view.hash = self
                .router
                .shared
                .borrow()
                .connection
                .update_settings_view(
                    &target.view,
                    &target.metadata,
                    &SettingsView {
                        current_model,
                        current_effort,
                        model_choices: &model_choices,
                        effort_choices: &effort_choices,
                        page_count,
                        state,
                        notice: notice.or(failed.then_some("The setting change did not succeed.")),
                    },
                )?;
            target.rendered = rendered;
            Ok(())
        })();
        if result.is_ok() {
            self.services
                .get_mut(service_id)
                .expect("rendered service remains present")
                .settings_view = Some(target);
        } else if !provider_update_started {
            self.update_settings_unavailable(&target.view, &target.metadata);
        }
    }

    fn refresh_notification_policies(&mut self, state: &HubState) {
        for (attachment_id, service) in &mut self.services {
            if let Ok((policy, owner)) = hub_route_notifications(state, attachment_id)
                && service.service.provider().owner_user_id == owner
            {
                let project = &service
                    .service
                    .controller()
                    .core()
                    .binding()
                    .target
                    .project_id;
                let show = state.shows_slack_progress(project);
                service
                    .service
                    .controller_mut()
                    .set_show_slack_progress(show);
                service.service.provider_mut().notification_policy = policy;
            }
        }
    }

    fn handle_new_task(
        &mut self,
        runtime: &mut HubRuntime,
        request: &SlackNewTaskRequest,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        if !mission_control_principal_matches(
            &runtime.state,
            &self.provider_registration_id,
            &request.provider,
            &request.owner_user_id,
        ) {
            return self.router.acknowledge(&request.delivery_id);
        }
        if let SlackNewTaskAction::Submit { view, selection } = &request.action {
            let job_id = request.owner_request()?.request_id;
            let digest = creation_selection_digest(&request.launcher_correlation, selection)?;
            match runtime
                .state
                .creation_seen(&self.provider_registration_id, &job_id, &digest)
            {
                Ok(true) => {
                    return self
                        .router
                        .shared
                        .borrow_mut()
                        .connection
                        .acknowledge_new_task_submission(&request.delivery_id);
                }
                Err(error) => {
                    return self
                        .router
                        .shared
                        .borrow_mut()
                        .connection
                        .reject_new_task_submission(
                            &request.delivery_id,
                            view,
                            MissionControlCreationField::Target,
                            error.message(),
                        );
                }
                Ok(false) => {}
            }
            if !runtime.state.mode().enabled() {
                return self
                    .router
                    .shared
                    .borrow_mut()
                    .connection
                    .reject_new_task_submission(
                        &request.delivery_id,
                        view,
                        MissionControlCreationField::Mode,
                        "New task is disabled. Reopen this form after Radio is enabled.",
                    );
            }
            if selection.project.is_none() {
                return self
                    .router
                    .shared
                    .borrow_mut()
                    .connection
                    .reject_new_task_submission(
                        &request.delivery_id,
                        view,
                        MissionControlCreationField::Project,
                        "Choose a project before creating a task.",
                    );
            }
            let session_name = match creation_session_name(&selection.session_name) {
                Ok(name) => name,
                Err(error) => {
                    return self
                        .router
                        .shared
                        .borrow_mut()
                        .connection
                        .reject_new_task_submission(
                            &request.delivery_id,
                            view,
                            MissionControlCreationField::Session,
                            error.message(),
                        );
                }
            };
            let admission = (|| {
                if !runtime.state.mode().enabled()
                    || !creation_launcher_authenticates(
                        &runtime.mission_control_correlations,
                        &self.provider_registration_id,
                        &request.owner_user_id,
                        &request.launcher_correlation,
                        None,
                        observed_at,
                    )?
                {
                    return Err(radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "New task is disabled or this form expired. Reopen it from Home.",
                    ));
                }
                if selection.project.is_none() || selection.target.is_none() {
                    return Err(radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "Choose the project and exact environment setup.",
                    ));
                }
                let projection = creation_projection(
                    &runtime.state,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    selection,
                    &request.launcher_correlation,
                    None,
                    observed_at,
                    self.fresh_runtime_controller_capability(),
                )?;
                let project = projection.project.ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "Project selection changed. Select the project again.",
                    )
                })?;
                let selected = projection.target.ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "Environment setup is unavailable or changed. Refresh the choices.",
                    )
                })?;
                let target = selected.admit(
                    HostControlId::new(job_id.as_str().to_owned()).map_err(|_| {
                        radio_error(
                            RadioErrorCode::InvalidState,
                            false,
                            "creation identity is incompatible",
                        )
                    })?,
                    &selection.source,
                    session_name,
                )?;
                let environment_id = match &target {
                    HubCreationTarget::Reuse { environment_id, .. } => Some(environment_id.clone()),
                    HubCreationTarget::Fresh { .. } => None,
                };
                Ok(HubCreationJob {
                    ready_delivery: None,
                    job_id,
                    content_digest: digest,
                    provider_registration_id: self.provider_registration_id.clone(),
                    provider: request.provider.clone(),
                    principal_id: request.owner_user_id.clone(),
                    project_id: project.project_id,
                    project_channel_registration_id: project.project_channel_registration_id,
                    conversation_id: project.conversation_id,
                    admitted_at: observed_at.clone(),
                    target,
                    progress: HubCreationProgress::Admitted,
                    provider_thread_id: None,
                    environment_id,
                    provider_attachment_id: None,
                    receipt: None,
                    client_failure: None,
                    presented_revision: None,
                })
            })();
            let job = match admission {
                Ok(job) => job,
                Err(error) => {
                    let field = if error.code == RadioErrorCode::Malformed {
                        MissionControlCreationField::Source
                    } else {
                        MissionControlCreationField::Target
                    };
                    return self
                        .router
                        .shared
                        .borrow_mut()
                        .connection
                        .reject_new_task_submission(
                            &request.delivery_id,
                            view,
                            field,
                            error.message(),
                        );
                }
            };
            let mut next = runtime.state.clone();
            if let Err(error) = next.admit_creation(job) {
                return self
                    .router
                    .shared
                    .borrow_mut()
                    .connection
                    .reject_new_task_submission(
                        &request.delivery_id,
                        view,
                        MissionControlCreationField::Target,
                        error.message(),
                    );
            }
            runtime.commit(next)?;
            return self
                .router
                .shared
                .borrow_mut()
                .connection
                .acknowledge_new_task_submission(&request.delivery_id);
        }
        if !runtime.state.mode().enabled() {
            return self.router.acknowledge(&request.delivery_id);
        }
        match &request.action {
            SlackNewTaskAction::Open { context, .. } => {
                let registration = runtime
                    .state
                    .provider(&self.provider_registration_id)
                    .expect("authorized creation provider");
                let mut selection = ProviderCreationSelection::default();
                let mut environment = None;
                let project = match context {
                    ProviderCreationContext::Environment => {
                        let choice = match authorize_creation_reuse_launcher(
                            &runtime.state,
                            &runtime.mission_control_correlations,
                            &request.provider,
                            &request.owner_user_id,
                            &request.launcher_correlation,
                            observed_at,
                        ) {
                            Ok(choice) => choice,
                            Err(_) => return self.router.acknowledge(&request.delivery_id),
                        };
                        selection.mode = ProviderCreationMode::Reuse;
                        environment = runtime.state.environment(&choice.environment_id).cloned();
                        Some(choice.project)
                    }
                    ProviderCreationContext::Project => runtime
                        .state
                        .project_routes()
                        .filter(|project| {
                            project.provider_registration_id == self.provider_registration_id
                                && project
                                    .authorized_principals
                                    .contains(&request.owner_user_id)
                        })
                        .find(|project| {
                            creation_launcher_authenticates(
                                &runtime.mission_control_correlations,
                                &self.provider_registration_id,
                                &request.owner_user_id,
                                &request.launcher_correlation,
                                Some(&project.project_id),
                                observed_at,
                            )
                            .unwrap_or(false)
                        })
                        .cloned(),
                    ProviderCreationContext::Global => {
                        if !creation_launcher_authenticates(
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &request.launcher_correlation,
                            None,
                            observed_at,
                        )? {
                            return self.router.acknowledge(&request.delivery_id);
                        }
                        let projects = runtime
                            .state
                            .project_routes()
                            .filter(|project| {
                                project.provider_registration_id == self.provider_registration_id
                                    && project
                                        .authorized_principals
                                        .contains(&request.owner_user_id)
                            })
                            .collect::<Vec<_>>();
                        (projects.len() == 1).then(|| projects[0].clone())
                    }
                };
                if *context == ProviderCreationContext::Project && project.is_none() {
                    return self.router.acknowledge(&request.delivery_id);
                }
                let issued_at =
                    mission_control_correlation_issued_at(&request.launcher_correlation)?;
                let mut open_request = request.clone();
                open_request.launcher_correlation = runtime.mission_control_correlations.issue(
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::OpenCreation,
                    &creation_launcher_claims(
                        &self.provider_registration_id,
                        &request.owner_user_id,
                        None,
                    )?,
                    &issued_at,
                )?;
                if let Some(project) = &project {
                    selection.project = Some(runtime.mission_control_correlations.issue(
                        MissionControlCorrelationPurpose::Creation,
                        MissionControlStaticAction::SelectCreationProject,
                        &creation_project_claims(registration, project)?,
                        &issued_at,
                    )?);
                    let mut targets = creation_targets(
                        &runtime.state,
                        project,
                        selection.mode,
                        self.fresh_runtime_controller_capability(),
                    );
                    let selected = environment
                        .map(SelectedCreationTarget::Reuse)
                        .or_else(|| (targets.len() == 1).then(|| targets.remove(0)));
                    if let Some(target) = selected {
                        selection.target = Some(runtime.mission_control_correlations.issue(
                            MissionControlCorrelationPurpose::Creation,
                            MissionControlStaticAction::SelectCreationTarget,
                            &target.claims(registration, project)?,
                            &issued_at,
                        )?);
                    }
                }
                let projection = creation_view_projection(
                    &runtime.state,
                    &self.services,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &selection,
                    &open_request.launcher_correlation,
                    None,
                    observed_at,
                    self.fresh_runtime_controller_capability(),
                )?;
                self.schedule_creation_capability_probe();
                self.router
                    .shared
                    .borrow_mut()
                    .connection
                    .open_new_task_modal(&open_request, &projection.view())?;
                Ok(())
            }
            SlackNewTaskAction::Change { view, selection }
            | SlackNewTaskAction::Refresh { view, selection }
            | SlackNewTaskAction::Page {
                view, selection, ..
            } => {
                if !creation_launcher_authenticates(
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &request.owner_user_id,
                    &request.launcher_correlation,
                    None,
                    observed_at,
                )? {
                    return self.router.acknowledge(&request.delivery_id);
                }
                let page = match &request.action {
                    SlackNewTaskAction::Page {
                        page_correlation, ..
                    } => Some(page_correlation),
                    _ => None,
                };
                let mut projection = match creation_view_projection(
                    &runtime.state,
                    &self.services,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    selection,
                    &request.launcher_correlation,
                    page,
                    observed_at,
                    self.fresh_runtime_controller_capability(),
                ) {
                    Ok(projection) => projection,
                    Err(error) if error.code == RadioErrorCode::Authority => {
                        let mut projection = creation_view_projection(
                            &runtime.state,
                            &self.services,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            selection,
                            &request.launcher_correlation,
                            None,
                            observed_at,
                            self.fresh_runtime_controller_capability(),
                        )?;
                        projection.notice = Some(
                            "Choices changed. Review the current selection before creating a task.",
                        );
                        projection
                    }
                    Err(error) => return Err(error),
                };
                if matches!(request.action, SlackNewTaskAction::Refresh { .. }) {
                    self.schedule_creation_capability_probe();
                    if self.runtime_controller_probe_in_flight && projection.targets.is_empty() {
                        projection.notice = Some(
                            "Checking the registered host. Refresh choices again in a moment.",
                        );
                    }
                }
                self.router.acknowledge(&request.delivery_id)?;
                self.router
                    .shared
                    .borrow()
                    .connection
                    .update_new_task_modal(
                        view,
                        &request.launcher_correlation,
                        &projection.view(),
                    )?;
                Ok(())
            }
            SlackNewTaskAction::Close { .. } => self.router.acknowledge(&request.delivery_id),
            SlackNewTaskAction::Submit { .. } => {
                unreachable!("mutating creation paths handled before view actions")
            }
        }
    }

    fn drive_one_creation(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let Some(job) = runtime
            .state
            .creation_jobs()
            .find(|job| {
                job.provider_registration_id == self.provider_registration_id
                    && runtime.state.creation_authority_current(job)
                    && self
                        .lifecycle_retry_after
                        .get(&job.job_id)
                        .is_none_or(|retry| retry <= &Instant::now())
            })
            .cloned()
        else {
            return Ok(());
        };
        if !runtime.state.creation_authority_current(&job) {
            return Ok(());
        }
        if job.provider_thread_id.is_none() {
            let posted = self.router.shared.borrow().connection.post_creation_root(
                &job.conversation_id,
                &job.job_id,
                &creation_root_text(&runtime.state, &job, &creation_progress_text(&job)),
            );
            match posted {
                Ok(root) => {
                    let mut next = runtime.state.clone();
                    next.record_creation_root(&job.job_id, root)?;
                    runtime.commit(next)?;
                }
                Err(error) => {
                    self.lifecycle_retry_after
                        .insert(job.job_id, Instant::now() + live_retry_delay(&error));
                }
            }
            return Ok(());
        }
        // Query the original operation after a lost response or interruption.
        if matches!(
            job.progress,
            HubCreationProgress::Queued
                | HubCreationProgress::Preparing
                | HubCreationProgress::Uncertain
        ) && self.runtime_controller_job_in_flight.is_none()
            && !self.runtime_controller_probe_in_flight
            && let Some(request) = job.controller_request()
        {
            if job.progress == HubCreationProgress::Queued {
                let mut next = runtime.state.clone();
                next.mark_creation_dispatched(&job.job_id)?;
                runtime.commit(next)?;
            }
            match self
                .runtime_controller
                .try_send(RuntimeControllerWorkerRequest::Fresh {
                    job_id: job.job_id.clone(),
                    request,
                }) {
                Ok(()) => self.runtime_controller_job_in_flight = Some(job.job_id.clone()),
                Err(RuntimeControllerWorkerSendError::Full) => {}
                Err(RuntimeControllerWorkerSendError::Disconnected) => {
                    let mut next = runtime.state.clone();
                    next.record_creation_client_failure(
                        &job.job_id,
                        RuntimeControllerClientErrorCode::Unavailable,
                    )?;
                    runtime.commit(next)?;
                }
            }
        }
        if matches!(
            job.progress,
            HubCreationProgress::Connecting | HubCreationProgress::Ready
        ) && runtime.state.creation_target_ready(&job)
        {
            let attachment_id = if let Some(id) = &job.provider_attachment_id {
                id.clone()
            } else {
                let root = job.provider_thread_id.clone().expect("known creation root");
                let environment_id = job
                    .environment_id
                    .clone()
                    .expect("ready creation environment");
                let environment = runtime
                    .state
                    .environment(&environment_id)
                    .expect("ready route");
                let candidate = ProviderRouteCandidate {
                    provider: job.provider.clone(),
                    conversation_id: job.conversation_id.clone(),
                    provider_thread_id: root.clone(),
                    owner_user_id: job.principal_id.clone(),
                    is_new_root: false,
                };
                let id = deterministic_attachment_id(&self.provider_registration_id, &candidate)?;
                let attachment = HubProviderAttachment {
                    input_after: None,
                    provider_attachment_id: id.clone(),
                    project_id: job.project_id.clone(),
                    environment_id,
                    provider_registration_id: self.provider_registration_id.clone(),
                    conversation_id: job.conversation_id.clone(),
                    provider_thread_id: root,
                    principal_id: job.principal_id.clone(),
                    target: HubAttachmentTarget::Reserved {
                        environment_route_generation: environment.route_generation,
                    },
                };
                let mut next = runtime.state.clone();
                next.reserve_creation_attachment(&job.job_id, attachment)?;
                runtime.commit(next)?;
                id
            };
            let attachment = runtime
                .state
                .provider_attachment(&attachment_id)
                .expect("committed creation reservation");
            let binding =
                persisted_attachment_binding_with_readiness(&runtime.state, attachment, true)?;
            self.ensure_service(runtime, config, binding.clone(), true);
            let (_, owner) = hub_route_notifications(&runtime.state, &attachment_id)?;
            if job.progress == HubCreationProgress::Connecting
                && self.services.get(&attachment_id).is_some_and(|service| {
                    service.matches_committed_route(&runtime.state, &binding, &owner)
                        && service.has_current_pending_route(&runtime.state)
                })
            {
                let mut next = runtime.state.clone();
                next.mark_creation_ready(&job.job_id)?;
                runtime.commit(next)?;
            }
        }
        let current = runtime
            .state
            .creation_job(&job.job_id)
            .expect("creation remains until presentation")
            .clone();
        self.lifecycle_retry_after.insert(
            job.job_id.clone(),
            Instant::now() + APP_HOME_REFRESH_INTERVAL,
        );
        self.present_creation(runtime, &current, observed_at, false)?;
        Ok(())
    }

    fn present_creation(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubCreationJob,
        observed_at: &RadioTimestamp,
        force: bool,
    ) -> Result<(), RadioError> {
        let Some(root) = &job.provider_thread_id else {
            return Ok(());
        };
        let ready = creation_session_ready(&runtime.state, &self.services, job);
        if job.ready_publication_pending() {
            return self.reconcile_creation_ready(runtime, job, observed_at);
        }
        if job.progress == HubCreationProgress::Ready {
            if job.ready_delivery == Some(HubCreationReadyDelivery::Confirmed) {
                if ready {
                    self.complete_creation_ready(runtime, job, None, observed_at)?;
                }
                return Ok(());
            }
            if ready
                && matches!(
                    job.ready_delivery,
                    None | Some(HubCreationReadyDelivery::Rejected { retryable: true })
                )
            {
                let mut next = runtime.state.clone();
                next.begin_creation_ready_delivery(&job.job_id)?;
                runtime.commit(next)?;
                let marker = creation_ready_marker(job)?;
                let result = self
                    .router
                    .shared
                    .borrow()
                    .connection
                    .post_creation_ready_reply(
                        &job.conversation_id,
                        root,
                        &job.provider.application_id,
                        &marker,
                    );
                match result {
                    Ok(SlackCreationReadyUpdate::Confirmed(cutoff)) => {
                        return self.complete_creation_ready(
                            runtime,
                            job,
                            Some(cutoff),
                            observed_at,
                        );
                    }
                    Ok(SlackCreationReadyUpdate::Rejected { retryable }) => {
                        let mut next = runtime.state.clone();
                        next.reject_creation_ready_delivery(&job.job_id, retryable)?;
                        runtime.commit(next)?;
                    }
                    Err(error) => {
                        self.lifecycle_retry_after.insert(
                            job.job_id.clone(),
                            Instant::now() + live_retry_delay(&error),
                        );
                    }
                }
                return Ok(());
            }
        }
        let connection_unavailable = (job.progress == HubCreationProgress::Ready && !ready)
            || (job.progress == HubCreationProgress::Connecting
                && (job.environment_id.as_ref().is_some_and(|id| {
                    runtime.state.environment(id).is_some() && !runtime.state.environment_ready(id)
                }) || job.provider_attachment_id.as_ref().is_some_and(|id| {
                    !self.services.contains_key(id) && self.retry_after.contains_key(id)
                })));
        let revision = if connection_unavailable {
            Digest::of_json(
                &json!({"progress":job.presentation_revision()?, "session":"unavailable"}),
            )
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::Integrity,
                    false,
                    "creation connection progress is not canonical",
                )
            })?
        } else {
            job.presentation_revision()?
        };
        if !force && job.presented_revision.as_ref() == Some(&revision) {
            return Ok(());
        }
        let text = if connection_unavailable {
            "The environment session is unavailable. No task message was sent. Restore the environment connection and wait for Ready before sending your first message.".to_owned()
        } else {
            creation_progress_text(job)
        };
        let result = self.router.shared.borrow().connection.update_creation_root(
            &job.conversation_id,
            root,
            &creation_root_text(&runtime.state, job, &text),
        );
        match result {
            Ok(()) => {
                let mut next = runtime.state.clone();
                next.record_creation_presentation(&job.job_id, revision)?;
                if job.failed_attempt() {
                    next.settle_creation(&job.job_id)?;
                }
                runtime.commit(next)?;
            }
            Err(error) => {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
            }
        }
        Ok(())
    }

    fn reconcile_creation_ready(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubCreationJob,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let marker = creation_ready_marker(job)?;
        let result = {
            let shared = self.router.shared.borrow();
            let root = job
                .provider_thread_id
                .as_ref()
                .expect("attempted Ready has a root");
            shared.connection.read_creation_ready_reply(
                &job.conversation_id,
                root,
                &job.provider.application_id,
                &marker,
            )
        };
        match result {
            Ok(cutoff) => self.complete_creation_ready(runtime, job, Some(cutoff), observed_at),
            Err(error) => {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
                Ok(())
            }
        }
    }

    fn complete_creation_ready(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubCreationJob,
        cutoff: Option<RadioTimestamp>,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let handoff = job.progress == HubCreationProgress::Ready
            && creation_session_ready(&runtime.state, &self.services, job);
        if let Some(cutoff) = cutoff {
            let mut next = runtime.state.clone();
            next.confirm_creation_ready_delivery(&job.job_id, cutoff)?;
            runtime.commit(next)?;
        }
        if handoff {
            let result = self.router.shared.borrow().connection.update_creation_root(
                &job.conversation_id,
                job.provider_thread_id.as_ref().expect("Ready has a root"),
                &creation_root_text(&runtime.state, job, SLACK_CREATION_READY_TEXT),
            );
            if let Err(error) = result {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
                return Ok(());
            }
            let mut next = runtime.state.clone();
            let revision = next
                .creation_job(&job.job_id)
                .expect("confirmed creation")
                .presentation_revision()?;
            next.record_creation_presentation(&job.job_id, revision)?;
            next.settle_creation(&job.job_id)?;
            runtime.commit(next)?;
        }
        if handoff {
            let attachment = job
                .provider_attachment_id
                .as_ref()
                .expect("Ready reservation");
            if let Some(service) = self.services.get_mut(attachment)
                && let Err(error) = service.recover_with_store(
                    &mut runtime.state,
                    &runtime.store,
                    observed_at.clone(),
                )
            {
                self.remove_service(attachment);
                self.retry_after.insert(
                    attachment.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
            }
        }
        Ok(())
    }

    fn schedule_creation_capability_probe(&mut self) {
        if self.runtime_controller_probe_in_flight
            || self.runtime_controller_job_in_flight.is_some()
            || Instant::now() < self.next_runtime_controller_health_check
        {
            return;
        }
        self.next_runtime_controller_health_check = Instant::now() + APP_HOME_REFRESH_INTERVAL;
        if self
            .runtime_controller
            .try_send(RuntimeControllerWorkerRequest::Capabilities)
            .is_ok()
        {
            self.runtime_controller_probe_in_flight = true;
        }
    }

    fn change_notification_policy(
        &mut self,
        runtime: &mut HubRuntime,
        request: &ProviderNotificationRequest,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        // This acknowledges delivery only. The state owner must confirm its
        // atomic commit before any saved-policy presentation is produced.
        self.router.acknowledge(&request.delivery_id)?;
        if !mission_control_principal_matches(
            &runtime.state,
            &self.provider_registration_id,
            &request.provider,
            &request.owner_user_id,
        ) {
            return Ok(());
        }
        let notice = match runtime.change_notification_policy(
            &self.provider_registration_id,
            request,
            observed_at,
        ) {
            Ok(project_id) => {
                self.mission_control_view = MissionControlViewState::Project {
                    project_id,
                    environment_after: None,
                    task_after: None,
                };
                "Project preference saved. Pending requests remain in Needs you."
            }
            Err(error) => {
                // A conflict or uncertain reply cannot authorize replay. Read
                // the committed state and also refresh the state client's CAS
                // expectation before issuing any new controls.
                match runtime.store.read() {
                    Ok(Some(state)) => runtime.state = state,
                    _ => {
                        let view = json!({"type": "home", "blocks": [
                            {"type": "header", "text": {"type": "plain_text", "text": "Your work"}},
                            {"type": "section", "text": {"type": "plain_text", "text":
                                "The notification change could not be confirmed. Reopen Home to read the saved settings before selecting again."}},
                        ]});
                        let _ = self.router.refresh_app_home(&request.owner_user_id, &view);
                        self.next_app_home_refresh_check =
                            Instant::now() + live_retry_delay(&error);
                        return Err(error);
                    }
                }
                if !mission_control_principal_matches(
                    &runtime.state,
                    &self.provider_registration_id,
                    &request.provider,
                    &request.owner_user_id,
                ) {
                    return Ok(());
                }
                self.mission_control_view = MissionControlViewState::Projects;
                "This selection was not confirmed. Choose the project to review its current saved preference and select again."
            }
        };
        self.refresh_notification_policies(&runtime.state);
        let snapshot = mission_control_snapshot(
            &runtime.state,
            &self.services,
            &runtime.mission_control_correlations,
            &self.provider_registration_id,
            &request.owner_user_id,
            observed_at,
            self.fresh_runtime_controller_capability(),
        )?;
        // This preference neither requests lifecycle capability nor resolves
        // conversation links. Existing valid links may remain in the view.
        self.prepare_mission_control_links(runtime, &snapshot, false)?;
        let mut view = render_current_mission_control_view(
            &snapshot,
            &runtime.mission_control_correlations,
            &self.provider_registration_id,
            &request.owner_user_id,
            &self.mission_control_view,
            observed_at,
            &self.conversation_link,
        )?;
        if let Some(blocks) = view
            .get_mut("blocks")
            .and_then(serde_json::Value::as_array_mut)
        {
            blocks.insert(
                1.min(blocks.len()),
                json!({
                    "type": "context", "elements": [{"type": "plain_text", "text": notice}],
                }),
            );
        }
        crate::slack_render::validate_slack_app_home(&view)?;
        self.next_app_home_refresh_check = Instant::now() + APP_HOME_REFRESH_INTERVAL;
        match self.router.refresh_app_home(&request.owner_user_id, &view) {
            Ok(()) => {
                self.last_app_home_revision = Some(app_home_revision(
                    &snapshot,
                    &self.mission_control_view,
                    observed_at,
                    &self.conversation_link.links(),
                    &self.conversation_link.blank_links(),
                )?)
            }
            Err(error) => {
                // The policy is already committed. A failed replaceable Home
                // publication must not undo it or retry the old selection.
                self.next_app_home_refresh_check = Instant::now() + live_retry_delay(&error);
            }
        }
        Ok(())
    }

    fn fresh_runtime_controller_capability(&self) -> Option<&RuntimeControllerCapabilitySnapshot> {
        self.runtime_controller_capability
            .as_ref()
            .filter(|(_, received_at)| received_at.elapsed() <= RUNTIME_CONTROLLER_CAPABILITY_TTL)
            .map(|(capability, _)| capability)
    }

    fn schedule_runtime_controller_capability_probe(
        &mut self,
        state: &HubState,
        lifecycle_job: Option<&HubLifecycleJob>,
        demanded_environment: Option<&HubEnvironmentRoute>,
    ) {
        if !runtime_controller_probe_is_authorized(state, lifecycle_job, demanded_environment) {
            return;
        }
        let now = Instant::now();
        if now < self.next_runtime_controller_health_check
            || self.runtime_controller_probe_in_flight
            || self.runtime_controller_job_in_flight.is_some()
        {
            return;
        }
        self.next_runtime_controller_health_check = now + APP_HOME_REFRESH_INTERVAL;
        match self
            .runtime_controller
            .try_send(RuntimeControllerWorkerRequest::Capabilities)
        {
            Ok(()) => self.runtime_controller_probe_in_flight = true,
            Err(RuntimeControllerWorkerSendError::Full) => {}
            Err(RuntimeControllerWorkerSendError::Disconnected) => {
                self.runtime_controller_capability = None;
            }
        }
    }

    fn schedule_demanded_lifecycle_capability_probe(&mut self, state: &HubState) {
        if self.fresh_runtime_controller_capability().is_some() {
            return;
        }
        let environment = state
            .environment_routes()
            .find(|environment| !state.environment_cleanup_pending(&environment.environment_id));
        self.schedule_runtime_controller_capability_probe(state, None, environment);
    }

    fn drain_runtime_controller_results(
        &mut self,
        runtime: &mut HubRuntime,
    ) -> Result<(), RadioError> {
        loop {
            match self.runtime_controller.results.try_recv() {
                Ok(RuntimeControllerWorkerResult::Fresh {
                    job_id,
                    request,
                    result,
                }) => {
                    if self.runtime_controller_job_in_flight.as_ref() != Some(&job_id) {
                        return Err(radio_error(
                            RadioErrorCode::Conflict,
                            false,
                            "Runtime Controller returned a crossed creation result",
                        ));
                    }
                    self.runtime_controller_job_in_flight = None;
                    // Only the current creation may consume this response.
                    if runtime
                        .state
                        .creation_job(&job_id)
                        .and_then(HubCreationJob::controller_request)
                        .as_ref()
                        != Some(&request)
                    {
                        continue;
                    }
                    let mut next = runtime.state.clone();
                    match *result {
                        Ok(receipt) => {
                            next.record_creation_result(&job_id, &request, receipt.clone())?;
                            let session_name = match &request {
                                RuntimeControllerRemoteRequest::CreateFresh(request) => {
                                    Some(request.session_name.clone().unwrap_or_default())
                                }
                                _ => None,
                            };
                            runtime.bind_created_environment(&mut next, &receipt, session_name)?;
                        }
                        Err(error) => next.record_creation_client_failure(&job_id, error.code)?,
                    }
                    runtime.commit(next)?;
                    self.lifecycle_retry_after
                        .insert(job_id, Instant::now() + APP_HOME_REFRESH_INTERVAL);
                    self.runtime_controller_capability = None;
                }
                Ok(RuntimeControllerWorkerResult::Capabilities(result)) => {
                    self.runtime_controller_probe_in_flight = false;
                    self.next_runtime_controller_health_check =
                        Instant::now() + APP_HOME_REFRESH_INTERVAL;
                    self.runtime_controller_capability = (*result)
                        .ok()
                        .map(|capability| (capability, Instant::now()));
                }
                Ok(RuntimeControllerWorkerResult::Runtime { job_id, result }) => {
                    if self.runtime_controller_job_in_flight.as_ref() != Some(&job_id) {
                        return Err(radio_error(
                            RadioErrorCode::Conflict,
                            false,
                            "Runtime Controller worker returned a crossed lifecycle result",
                        ));
                    }
                    self.runtime_controller_job_in_flight = None;
                    let job = runtime
                        .state
                        .lifecycle_job(&job_id)
                        .cloned()
                        .ok_or_else(|| {
                            radio_error(
                                RadioErrorCode::Binding,
                                false,
                                "Runtime Controller worker lifecycle job is unavailable",
                            )
                        })?;
                    match result {
                        Ok(receipt) => {
                            self.persist_lifecycle_receipt(runtime, &job, receipt)?;
                        }
                        Err(error) => {
                            Self::persist_lifecycle_client_error(
                                &mut self.lifecycle_retry_after,
                                runtime,
                                &job,
                                error.code,
                                error.retryable,
                            )?;
                        }
                    }
                    // A lifecycle result can change whether an environment is
                    // running and can advance its generations. Never issue the
                    // next lifecycle control from the pre-mutation snapshot.
                    self.runtime_controller_capability = None;
                    self.next_runtime_controller_health_check = Instant::now();
                }
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    self.runtime_controller_capability = None;
                    self.runtime_controller_probe_in_flight = false;
                    if let Some(job_id) = self.runtime_controller_job_in_flight.take() {
                        if runtime.state.creation_job(&job_id).is_some() {
                            let mut next = runtime.state.clone();
                            next.record_creation_client_failure(
                                &job_id,
                                RuntimeControllerClientErrorCode::OutcomeUnknown,
                            )?;
                            runtime.commit(next)?;
                            return Ok(());
                        }
                        let job = runtime.state.lifecycle_job(&job_id).cloned().ok_or_else(|| {
                            radio_error(
                                RadioErrorCode::Binding,
                                false,
                                "disconnected Runtime Controller worker lifecycle job is unavailable",
                            )
                        })?;
                        persist_lifecycle_result(
                            runtime,
                            &job,
                            HubLifecycleResult::ClientFailure {
                                failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                            },
                        )?;
                    }
                    return Ok(());
                }
            }
        }
    }

    fn prepare_mission_control_links(
        &mut self,
        runtime: &HubRuntime,
        snapshot: &MissionControlSnapshot,
        resolve: bool,
    ) -> Result<(), RadioError> {
        let attachments = mission_control_visible_attachments(
            &runtime.state,
            snapshot,
            &self.provider_registration_id,
            &self.mission_control_view,
        )?;
        self.conversation_link.retain(&attachments);
        let creations =
            visible_mission_control_blank_tasks(snapshot, &self.mission_control_view.intent())?
                .into_iter()
                .filter_map(|(_, blank)| runtime.state.creation_job(&blank.destination_id))
                .filter(|job| {
                    runtime.state.creation_authority_current(job)
                        && job.provider_thread_id.is_some()
                })
                .collect::<Vec<_>>();
        self.conversation_link
            .creations
            .retain(|(id, project, channel, root, _)| {
                creations.iter().any(|job| {
                    &job.job_id == id
                        && &job.project_id == project
                        && &job.conversation_id == channel
                        && job.provider_thread_id.as_ref() == Some(root)
                })
            });
        if resolve {
            // Every lookup shares the remaining five-second budget, including
            // its HTTP response body. A slow provider cannot delay the page by
            // the normal API timeout for each visible task.
            let deadline = Instant::now() + Duration::from_secs(5);
            for attachment in attachments {
                let now = Instant::now();
                let remaining = deadline.saturating_duration_since(now);
                if remaining.is_zero() {
                    break;
                }
                self.conversation_link.resolve(attachment, now, |target| {
                    self.router.thread_permalink(target, remaining)
                });
            }
            for job in creations {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero()
                    || self
                        .conversation_link
                        .retry_after
                        .is_some_and(|retry| retry > Instant::now())
                {
                    break;
                }
                if self
                    .conversation_link
                    .creations
                    .iter()
                    .any(|(id, _, _, _, _)| id == &job.job_id)
                {
                    continue;
                }
                let root = job
                    .provider_thread_id
                    .as_ref()
                    .expect("known creation root");
                match self.router.shared.borrow().connection.thread_permalink(
                    &job.conversation_id,
                    root,
                    remaining,
                ) {
                    Ok(url) => self.conversation_link.creations.push((
                        job.job_id.clone(),
                        job.project_id.clone(),
                        job.conversation_id.clone(),
                        root.clone(),
                        url,
                    )),
                    Err(error) if error.retryable => {
                        self.conversation_link.retry_after =
                            Some(Instant::now() + live_retry_delay(&error))
                    }
                    Err(_) => {}
                }
            }
        }
        Ok(())
    }

    fn refresh_app_home_if_changed(
        &mut self,
        runtime: &HubRuntime,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let now = Instant::now();
        if now < self.next_app_home_refresh_check
            || !app_home_refresh_is_requested(&runtime.state, self.last_app_home_revision.as_ref())
        {
            return Ok(());
        }
        self.next_app_home_refresh_check = now + APP_HOME_REFRESH_INTERVAL;
        let owner_user_id = runtime
            .state
            .provider(&self.provider_registration_id)
            .filter(|registration| registration.provider_kind.as_str() == "slack")
            .map(|registration| registration.owner_user_id.clone())
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Mission Control provider registration is unavailable",
                )
            })?;
        let snapshot = mission_control_snapshot(
            &runtime.state,
            &self.services,
            &runtime.mission_control_correlations,
            &self.provider_registration_id,
            &owner_user_id,
            observed_at,
            self.fresh_runtime_controller_capability(),
        )?;
        // Invalidate a replaced attachment before revision deduplication.
        // Refresh never resolves links; only acknowledged navigation does so.
        let stale_view = self
            .prepare_mission_control_links(runtime, &snapshot, false)
            .is_err();
        if stale_view {
            self.mission_control_view = MissionControlViewState::Overview;
            self.conversation_link.retain(&[]);
        }
        let mut revision = app_home_revision(
            &snapshot,
            &self.mission_control_view,
            observed_at,
            &self.conversation_link.links(),
            &self.conversation_link.blank_links(),
        )?;
        if self.last_app_home_revision.as_ref() == Some(&revision) {
            return Ok(());
        }
        let mut view = match render_current_mission_control_view(
            &snapshot,
            &runtime.mission_control_correlations,
            &self.provider_registration_id,
            &owner_user_id,
            &self.mission_control_view,
            observed_at,
            &self.conversation_link,
        ) {
            Ok(view) => view,
            Err(error)
                if self.mission_control_view != MissionControlViewState::Overview
                    && error.code == RadioErrorCode::ProviderInteraction =>
            {
                // A selected project or thread can disappear while App Home is
                // open. Return to the stable overview instead of allowing one
                // stale projection to stop the installation Hub.
                self.mission_control_view = MissionControlViewState::Overview;
                self.conversation_link.retain(&[]);
                revision = app_home_revision(
                    &snapshot,
                    &self.mission_control_view,
                    observed_at,
                    &self.conversation_link.links(),
                    &self.conversation_link.blank_links(),
                )?;
                render_current_mission_control_view(
                    &snapshot,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &owner_user_id,
                    &self.mission_control_view,
                    observed_at,
                    &self.conversation_link,
                )?
            }
            Err(error) => return Err(error),
        };
        if stale_view {
            mark_stale_mission_control_view(&mut view)?;
        }
        match self.router.refresh_app_home(&owner_user_id, &view) {
            Ok(()) => self.last_app_home_revision = Some(revision),
            Err(error) => {
                // Retain the last successful revision so the same projection
                // remains eligible for a bounded retry.
                self.next_app_home_refresh_check = Instant::now() + live_retry_delay(&error);
            }
        }
        Ok(())
    }

    fn materialize_pending_fork(
        &mut self,
        runtime: &mut HubRuntime,
        source_attachment_id: &RadioId,
    ) -> Result<(), RadioError> {
        let Some((source_ref, fork_ref, fork_generation)) = self
            .services
            .get(source_attachment_id)
            .and_then(HubRadioService::pending_thread_fork)
        else {
            return Ok(());
        };
        Self::materialize_pending_fork_route(
            runtime,
            source_attachment_id,
            &source_ref,
            &fork_ref,
            fork_generation,
            |conversation_id, request_id, text| {
                self.router
                    .post_mission_control_root(conversation_id, request_id, text)
            },
        )?;
        self.services
            .get_mut(source_attachment_id)
            .expect("pending fork source service remains present")
            .acknowledge_thread_fork_projection(&source_ref, &fork_ref, fork_generation)?;
        Ok(())
    }

    fn materialize_pending_fork_route<F>(
        runtime: &mut HubRuntime,
        source_attachment_id: &RadioId,
        source_ref: &OpaqueRef,
        fork_ref: &OpaqueRef,
        fork_generation: u64,
        mut post_root: F,
    ) -> Result<(), RadioError>
    where
        F: FnMut(&RadioId, &RadioId, &str) -> Result<RadioId, RadioError>,
    {
        let source_thread_id = RadioId::new(source_ref.as_str().to_owned())?;
        let fork_thread_id = RadioId::new(fork_ref.as_str().to_owned())?;
        let source_attachment = runtime
            .state
            .provider_attachment(source_attachment_id)
            .filter(|attachment| {
                matches!(
                    &attachment.target,
                    HubAttachmentTarget::Attached { codex_thread_id }
                        if codex_thread_id == &source_thread_id
                )
            })
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "fork source attachment no longer selects its source thread",
                )
            })?;
        runtime
            .state
            .thread(&source_thread_id)
            .filter(|route| {
                route.project_id == source_attachment.project_id
                    && route.environment_id == source_attachment.environment_id
                    && route.driver_route_id == *source_attachment_id
                    && route.lifecycle == ThreadLifecycle::Active
            })
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "fork source route no longer matches its Slack attachment",
                )
            })?;

        if let Some(route) = runtime.state.thread(&fork_thread_id) {
            let attachment = runtime
                .state
                .provider_attachment(&route.driver_route_id)
                .filter(|attachment| {
                    attachment.provider_attachment_id != *source_attachment_id
                        && attachment.project_id == source_attachment.project_id
                        && attachment.environment_id == source_attachment.environment_id
                        && attachment.provider_registration_id
                            == source_attachment.provider_registration_id
                        && attachment.conversation_id == source_attachment.conversation_id
                        && attachment.principal_id == source_attachment.principal_id
                        && matches!(
                            &attachment.target,
                            HubAttachmentTarget::Attached { codex_thread_id }
                                if codex_thread_id == &fork_thread_id
                        )
                })
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Conflict,
                        false,
                        "persisted fork route does not match its Slack attachment",
                    )
                })?;
            if route.project_id != source_attachment.project_id
                || route.environment_id != source_attachment.environment_id
                || route.thread_generation != fork_generation
                || route.lifecycle != ThreadLifecycle::Active
                || attachment.provider_thread_id == source_attachment.provider_thread_id
            {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "persisted fork route contradicts the pending fork",
                ));
            }
            return Ok(());
        }

        let project = runtime
            .state
            .project(&source_attachment.project_id)
            .filter(|project| {
                project.provider_registration_id == source_attachment.provider_registration_id
                    && project.conversation_id == source_attachment.conversation_id
                    && project
                        .authorized_principals
                        .contains(&source_attachment.principal_id)
            })
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "fork source project authorization is unavailable",
                )
            })?;
        let registration = runtime
            .state
            .provider(&source_attachment.provider_registration_id)
            .filter(|registration| registration.provider_kind.as_str() == "slack")
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "fork Slack provider registration is unavailable",
                )
            })?;
        let request_digest = Digest::of_json(&serde_json::json!({
            "kind": "spacesuit-slack-fork-root-v1",
            "sourceAttachmentId": source_attachment_id,
            "sourceThreadId": &source_thread_id,
            "forkThreadId": &fork_thread_id,
            "forkGeneration": fork_generation,
        }))
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "fork root identity cannot be canonicalized",
            )
        })?;
        let request_id = RadioId::new(format!(
            "fork-root:{}",
            request_digest
                .as_str()
                .strip_prefix("sha256:")
                .expect("Digest uses the canonical sha256 prefix")
        ))?;
        let provider_thread_id = post_root(
            &project.conversation_id,
            &request_id,
            "The forked task is ready. Reply here to continue it. This task shares the source environment's workspace and Codex storage.",
        )?;
        let candidate = ProviderRouteCandidate {
            provider: ProviderIdentity::slack(
                registration.installation_id,
                registration.tenant_id,
                registration.application_id,
            ),
            owner_user_id: source_attachment.principal_id.clone(),
            conversation_id: source_attachment.conversation_id.clone(),
            provider_thread_id: provider_thread_id.clone(),
            is_new_root: true,
        };
        let environment = runtime
            .state
            .environment(&source_attachment.environment_id)
            .filter(|environment| environment.project_id == source_attachment.project_id)
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "fork source environment is unavailable",
                )
            })?;
        let fork_attachment = HubProviderAttachment {
            input_after: None,
            provider_attachment_id: deterministic_attachment_id(
                &source_attachment.provider_registration_id,
                &candidate,
            )?,
            project_id: source_attachment.project_id.clone(),
            environment_id: source_attachment.environment_id.clone(),
            provider_registration_id: source_attachment.provider_registration_id.clone(),
            conversation_id: source_attachment.conversation_id.clone(),
            provider_thread_id,
            principal_id: source_attachment.principal_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: environment.route_generation,
            },
        };
        let mut next = runtime.state.clone();
        next.attach_existing_provider_root(fork_attachment, fork_thread_id, fork_generation)?;
        runtime.commit(next)?;
        harden_state_files(runtime.store.root()).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                true,
                "fork routing state permissions could not be restricted",
            )
        })?;
        Ok(())
    }

    fn reject_lifecycle_delivery(
        &self,
        state: &HubState,
        project: &HubProjectRoute,
        delivery: &SlackHubLifecycleDelivery,
        observed_at: RadioTimestamp,
        message: &str,
    ) -> Result<(), RadioError> {
        self.present_lifecycle_rejection(state, project, delivery, observed_at, message, true)
    }

    fn reject_resume_delivery(
        &self,
        project: &HubProjectRoute,
        delivery: &SlackHubResumeDelivery,
    ) -> Result<(), RadioError> {
        match self.router.post_thread_notice(
            &project.conversation_id,
            &delivery.provider_thread_id,
            &delivery.delivery_id,
            "This task cannot be resumed in this project or environment. Verify that the Codex thread ID identifies an active task here, then try again.",
        ) {
            Ok(_) => self.router.acknowledge(&delivery.delivery_id),
            Err(error) if error.retryable => Err(error),
            Err(_) => self.router.acknowledge(&delivery.delivery_id),
        }
    }

    fn present_lifecycle_rejection(
        &self,
        state: &HubState,
        project: &HubProjectRoute,
        delivery: &SlackHubLifecycleDelivery,
        observed_at: RadioTimestamp,
        message: &str,
        acknowledge_delivery: bool,
    ) -> Result<(), RadioError> {
        let envelope = lifecycle_rejection_presentation(state, project, delivery, message)?;
        match self.router.present_lifecycle(&envelope, observed_at, None) {
            Ok(_) if acknowledge_delivery => self.router.acknowledge(&delivery.delivery_id),
            Ok(_) => Ok(()),
            Err(error) if error.retryable => Err(error),
            Err(_) if acknowledge_delivery => self.router.acknowledge(&delivery.delivery_id),
            Err(_) => Ok(()),
        }
    }

    fn drive_one_lifecycle(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        let job_id = runtime
            .state
            .lifecycle_jobs()
            .find(|job| {
                (job.result.is_none() || job.recovery_pending() || job.presentation_pending())
                    && self
                        .lifecycle_retry_after
                        .get(&job.job_id)
                        .is_none_or(|retry| retry <= &Instant::now())
            })
            .map(|job| job.job_id.clone());
        if let Some(job_id) = job_id {
            self.drive_lifecycle_job(runtime, config, &job_id, observed_at)?;
        }
        Ok(())
    }

    fn drive_lifecycle_job(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        job_id: &RadioId,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        let job = runtime
            .state
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub lifecycle job is unavailable",
                )
            })?;
        if job.result.is_none()
            || (job.action == HubLifecycleAction::Delete && job.recovery_pending())
        {
            self.drive_lifecycle_controller(runtime, config, &job)?;
        }
        let job = runtime
            .state
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub lifecycle job disappeared",
                )
            })?;
        if job.action == HubLifecycleAction::Restart && job.recovery_pending() {
            if let Err(error) = self.recover_lifecycle_job(runtime, config, &job, &observed_at) {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
                return Ok(());
            }
            self.lifecycle_retry_after.remove(&job.job_id);
        }
        let job = runtime
            .state
            .lifecycle_job(job_id)
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub lifecycle job disappeared",
                )
            })?;
        if job.presentation_pending() {
            let requires_services = matches!(
                job.result.as_ref(),
                Some(HubLifecycleResult::Controller {
                    receipt,
                    recovery_complete: true,
                }) if matches!(receipt.outcome, RuntimeControllerOutcome::Started | RuntimeControllerOutcome::Restarted)
            );
            if !requires_services
                || environment_attachments_recovered(
                    &runtime.state,
                    &job.environment_id,
                    |attachment_id| self.services.contains_key(attachment_id),
                )
            {
                self.deliver_lifecycle_result(runtime, &job, observed_at)?;
            }
        }
        Ok(())
    }

    fn drive_lifecycle_controller(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        job: &HubLifecycleJob,
    ) -> Result<(), RadioError> {
        if !pending_lifecycle_controller_work_is_authorized(&runtime.state, job) {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Rejected,
                },
            );
        }
        if self.runtime_controller_job_in_flight.is_some()
            || self.runtime_controller_probe_in_flight
        {
            return Ok(());
        }
        if job.controller_outcome_unknown {
            // Reconcile the original admitted request, never a new request
            // built from a later inventory revision. Its durable cycle was
            // recorded only after the live worker released the route.
            if lifecycle_fences_environment(job.action) {
                self.suspend_environment_services(&runtime.state, &job.environment_id);
            }
            return self.dispatch_lifecycle_request(runtime, job);
        }
        let Some(capability_snapshot) = self.fresh_runtime_controller_capability().cloned() else {
            self.schedule_runtime_controller_capability_probe(&runtime.state, Some(job), None);
            return Ok(());
        };
        let Some(capability) = controller_capability_for_lifecycle_job(&capability_snapshot, job)
        else {
            let failure = if job.controller_outcome_unknown {
                RuntimeControllerClientErrorCode::OutcomeUnknown
            } else {
                RuntimeControllerClientErrorCode::Rejected
            };
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure { failure },
            );
        };
        if !job.controller_outcome_unknown
            && !lifecycle_capability_matches_accepted_job(&capability, job)?
        {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Rejected,
                },
            );
        }
        if !job.controller_outcome_unknown && job.controller_cycles >= MAX_HUB_LIFECYCLE_CYCLES {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            );
        }
        let mut job = job.clone();
        if !job.controller_outcome_unknown {
            if lifecycle_fences_environment(job.action)
                && runtime.state.environment(&job.environment_id).is_some()
            {
                let mut next = runtime.state.clone();
                next.fence_lifecycle_environment(&job.job_id)?;
                if next != runtime.state {
                    runtime.commit(next)?;
                }
                // This executes on the live worker after its previous route I/O.
                // Stop/Delete terminate remaining work through runtime shutdown;
                // only restarting running compute retains the task-drain requirement.
                if job.action == HubLifecycleAction::Restart
                    && job.controller_capability_running
                    && !self.environment_quiescent(
                        &runtime.state,
                        &config.state_root,
                        &job.environment_id,
                    )?
                {
                    return Ok(());
                }
                self.suspend_environment_services(&runtime.state, &job.environment_id);
            }
            let mut next = runtime.state.clone();
            next.record_lifecycle_controller_cycle(&job.job_id)?;
            runtime.commit(next)?;
            job = runtime
                .state
                .lifecycle_job(&job.job_id)
                .cloned()
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "durably fenced lifecycle job disappeared",
                    )
                })?;
        } else if lifecycle_fences_environment(job.action) {
            // A durably recorded Controller cycle is written only after the
            // live worker released the route, so recovery may replay its exact
            // idempotency key without reopening the old route.
            self.suspend_environment_services(&runtime.state, &job.environment_id);
        }
        self.dispatch_lifecycle_request(runtime, &job)
    }

    fn dispatch_lifecycle_request(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
    ) -> Result<(), RadioError> {
        let request = job.mutation_request()?;
        let worker_request = RuntimeControllerWorkerRequest::Runtime {
            job_id: job.job_id.clone(),
            request,
        };
        match self.runtime_controller.try_send(worker_request) {
            Ok(()) => {
                self.runtime_controller_job_in_flight = Some(job.job_id.clone());
                Ok(())
            }
            Err(RuntimeControllerWorkerSendError::Full) => {
                self.reopen_lifecycle_after_local_dispatch_failure(runtime, job)
            }
            Err(RuntimeControllerWorkerSendError::Disconnected) => {
                self.runtime_controller_capability = None;
                self.reopen_lifecycle_after_local_dispatch_failure(runtime, job)
            }
        }
    }

    fn reopen_lifecycle_after_local_dispatch_failure(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
    ) -> Result<(), RadioError> {
        if job.controller_outcome_unknown {
            self.lifecycle_retry_after.insert(
                job.job_id.clone(),
                Instant::now() + APP_HOME_REFRESH_INTERVAL,
            );
            return Ok(());
        }
        let mut next = runtime.state.clone();
        next.reopen_lifecycle_for_retry(
            &job.job_id,
            crate::HubLifecycleRetryProof::ClientNotSent(
                RuntimeControllerClientErrorCode::Unavailable,
            ),
        )?;
        runtime.commit(next)?;
        self.lifecycle_retry_after.insert(
            job.job_id.clone(),
            Instant::now() + APP_HOME_REFRESH_INTERVAL,
        );
        Ok(())
    }

    fn environment_quiescent(
        &self,
        state: &HubState,
        state_root: &Path,
        environment_id: &RadioId,
    ) -> Result<bool, RadioError> {
        for attachment in state
            .provider_attachments()
            .filter(|attachment| &attachment.environment_id == environment_id)
        {
            if let Some(service) = self.services.get(&attachment.provider_attachment_id) {
                if !service.is_quiescent_for_environment_restart() {
                    return Ok(false);
                }
                continue;
            }
            let state_store = RadioStateStore::open(
                state_root
                    .join("controllers")
                    .join(attachment.provider_attachment_id.as_str())
                    .join("state"),
            )?;
            match state_store.read()? {
                Some(core) if !core.is_quiescent_for_environment_restart() => return Ok(false),
                None if matches!(attachment.target, HubAttachmentTarget::Attached { .. }) => {
                    return Ok(false);
                }
                Some(_) | None => {}
            }
        }
        Ok(true)
    }

    fn recover_lifecycle_job(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        job: &HubLifecycleJob,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        if !job.recovery_pending() {
            return Ok(());
        }
        let attachments = runtime
            .state
            .provider_attachments()
            .filter(|attachment| attachment.environment_id == job.environment_id)
            .cloned()
            .collect::<Vec<_>>();
        let mut recovered = Vec::with_capacity(attachments.len());
        for attachment in attachments {
            if attachment.provider_registration_id != self.provider_registration_id {
                return Err(radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "lifecycle recovery cannot cross provider registrations",
                ));
            }
            let attachment_id = attachment.provider_attachment_id.clone();
            reconcile_persisted_hub_thread(
                &mut runtime.state,
                &runtime.store,
                &config.state_root,
                &attachment_id,
            )?;
            let attachment = runtime
                .state
                .provider_attachment(&attachment_id)
                .cloned()
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "Hub attachment disappeared during lifecycle recovery",
                    )
                })?;
            let binding =
                persisted_attachment_binding_with_readiness(&runtime.state, &attachment, false)?;
            let (policy, owner_user_id) = hub_route_notifications(&runtime.state, &attachment_id)?;
            let provider = self
                .router
                .route_port(attachment_id.clone(), policy, owner_user_id)?;
            let mut service = open_hub_radio_service_with_recovery(
                &config.state_root,
                &config.secrets_root,
                &runtime.state,
                binding,
                provider,
                Some(observed_at),
                Arc::clone(&runtime.pending_display_budget),
            )?;
            service.recover_with_store(&mut runtime.state, &runtime.store, observed_at.clone())?;
            recovered.push((attachment_id, service));
        }

        let mut next = runtime.state.clone();
        next.complete_lifecycle_recovery(&job.job_id)?;
        runtime.commit(next)?;
        for (attachment_id, service) in recovered {
            self.services.insert(attachment_id.clone(), service);
            self.retry_after.remove(&attachment_id);
            self.retry_started_at.remove(&attachment_id);
        }
        Ok(())
    }

    fn persist_lifecycle_receipt(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
        receipt: RuntimeControllerReceipt,
    ) -> Result<(), RadioError> {
        if job.action == HubLifecycleAction::Delete {
            let pending = matches!(
                receipt.outcome,
                RuntimeControllerOutcome::Pending | RuntimeControllerOutcome::Uncertain
            );
            persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::Controller {
                    receipt: Box::new(receipt),
                    recovery_complete: false,
                },
            )?;
            if pending {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + APP_HOME_REFRESH_INTERVAL,
                );
            } else {
                self.lifecycle_retry_after.remove(&job.job_id);
            }
            return Ok(());
        }
        if should_retry_lifecycle_receipt(receipt.outcome, receipt.retryable, job.controller_cycles)
        {
            if receipt.outcome == RuntimeControllerOutcome::Failed {
                let mut next = runtime.state.clone();
                next.reopen_lifecycle_for_retry(
                    &job.job_id,
                    crate::HubLifecycleRetryProof::ControllerFailed(&receipt),
                )?;
                runtime.commit(next)?;
            }
            self.lifecycle_retry_after.insert(
                job.job_id.clone(),
                Instant::now() + APP_HOME_REFRESH_INTERVAL,
            );
            return Ok(());
        }
        self.lifecycle_retry_after.remove(&job.job_id);
        persist_lifecycle_result(
            runtime,
            job,
            HubLifecycleResult::Controller {
                receipt: Box::new(receipt),
                recovery_complete: false,
            },
        )
    }

    fn persist_lifecycle_client_error(
        lifecycle_retry_after: &mut BTreeMap<RadioId, Instant>,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
        failure: RuntimeControllerClientErrorCode,
        retryable: bool,
    ) -> Result<(), RadioError> {
        if job.action == HubLifecycleAction::Delete && job.controller_outcome_unknown {
            persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
                },
            )?;
            lifecycle_retry_after.insert(
                job.job_id.clone(),
                Instant::now() + APP_HOME_REFRESH_INTERVAL,
            );
            return Ok(());
        }
        if failure == RuntimeControllerClientErrorCode::OutcomeUnknown {
            lifecycle_retry_after.remove(&job.job_id);
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure { failure },
            );
        }
        if retryable && job.controller_cycles < MAX_HUB_LIFECYCLE_CYCLES {
            let mut next = runtime.state.clone();
            next.reopen_lifecycle_for_retry(
                &job.job_id,
                crate::HubLifecycleRetryProof::ClientNotSent(failure),
            )?;
            runtime.commit(next)?;
            lifecycle_retry_after.insert(
                job.job_id.clone(),
                Instant::now() + APP_HOME_REFRESH_INTERVAL,
            );
            return Ok(());
        }
        lifecycle_retry_after.remove(&job.job_id);
        persist_lifecycle_result(runtime, job, HubLifecycleResult::ClientFailure { failure })
    }

    fn deliver_lifecycle_result(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
        observed_at: RadioTimestamp,
    ) -> Result<(), RadioError> {
        let envelope = lifecycle_presentation(&runtime.state, job)?;
        let mut next = runtime.state.clone();
        next.record_lifecycle_delivery_attempt(&job.job_id, true)?;
        runtime.commit(next)?;
        let receipt = match self.router.present_lifecycle(&envelope, observed_at, None) {
            Ok(receipt) => receipt,
            Err(error) if error.retryable => {
                self.lifecycle_retry_after.insert(
                    job.job_id.clone(),
                    Instant::now() + live_retry_delay(&error),
                );
                return Ok(());
            }
            Err(_) => {
                let mut next = runtime.state.clone();
                next.fail_lifecycle_delivery(&job.job_id)?;
                runtime.commit(next)?;
                self.lifecycle_retry_after.remove(&job.job_id);
                return Ok(());
            }
        };
        let Some(provider_message_id) = receipt.provider_message_id else {
            self.lifecycle_retry_after.insert(
                job.job_id.clone(),
                Instant::now()
                    + live_retry_delay(&radio_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack lifecycle presentation has no message identity",
                    )),
            );
            return Ok(());
        };
        let mut next = runtime.state.clone();
        next.complete_lifecycle_delivery(&job.job_id, provider_message_id)?;
        runtime.commit(next)?;
        self.lifecycle_retry_after.remove(&job.job_id);
        Ok(())
    }

    fn suspend_environment_services(&mut self, state: &HubState, environment_id: &RadioId) {
        let attachment_ids = state
            .provider_attachments()
            .filter(|attachment| &attachment.environment_id == environment_id)
            .map(|attachment| attachment.provider_attachment_id.clone())
            .collect::<BTreeSet<_>>();
        for attachment_id in &attachment_ids {
            self.remove_service(attachment_id);
            self.retry_after.remove(attachment_id);
            self.retry_started_at.remove(attachment_id);
        }
        self.router.discard_attachment_routes(&attachment_ids);
    }

    /// Apply a committed route revision without replacing the installation's
    /// shared Slack connection. Only services whose exact environment route is
    /// no longer eligible or has moved are dropped.
    fn reconcile_committed_routes(&mut self, state: &HubState) {
        self.native_tasks.reconcile(state);
        let eligible = state
            .provider_attachments()
            .filter(|attachment| {
                attachment.provider_registration_id == self.provider_registration_id
            })
            .filter_map(|attachment| {
                let ready = state.environment_ready(&attachment.environment_id);
                let drains_fenced_work = !ready
                    && environment_is_draining_for_restart(state, &attachment.environment_id);
                if !ready && !drains_fenced_work {
                    return None;
                }
                let binding =
                    persisted_attachment_binding_with_readiness(state, attachment, ready).ok()?;
                let (notification_policy, owner_user_id) =
                    hub_route_notifications(state, &attachment.provider_attachment_id).ok()?;
                Some((
                    attachment.provider_attachment_id.clone(),
                    (binding, notification_policy, owner_user_id),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        let reset = self
            .services
            .iter()
            .filter(|(attachment_id, service)| {
                eligible
                    .get(*attachment_id)
                    .is_none_or(|(binding, _, owner_user_id)| {
                        !service.matches_committed_route(state, binding, owner_user_id)
                    })
            })
            .map(|(attachment_id, _)| attachment_id.clone())
            .collect::<BTreeSet<_>>();
        for attachment_id in &reset {
            self.remove_service(attachment_id);
            self.retry_after.remove(attachment_id);
            self.retry_started_at.remove(attachment_id);
        }
        self.refresh_notification_policies(state);
        let eligible_ids = eligible.keys().cloned().collect::<BTreeSet<_>>();
        self.router
            .reconcile_attachment_routes(&eligible_ids, &reset);
        self.retry_after
            .retain(|attachment_id, _| eligible_ids.contains(attachment_id));
        self.retry_started_at
            .retain(|attachment_id, _| eligible_ids.contains(attachment_id));
        self.lifecycle_retry_after.retain(|job_id, _| {
            state.lifecycle_job(job_id).is_some() || state.creation_job(job_id).is_some()
        });
        self.runtime_controller_capability = None;
        self.next_runtime_controller_health_check = Instant::now();
    }

    fn ensure_persisted_services(&mut self, runtime: &mut HubRuntime, config: &HubConfig) {
        let attachment = runtime.state.provider_attachments().find_map(|attachment| {
            let ready = runtime.state.environment_ready(&attachment.environment_id);
            let drains_fenced_work = !ready
                && environment_is_draining_for_restart(&runtime.state, &attachment.environment_id);
            (attachment.provider_registration_id == self.provider_registration_id
                && runtime
                    .state
                    .creation_for_root(
                        &attachment.provider_registration_id,
                        &attachment.conversation_id,
                        &attachment.provider_thread_id,
                    )
                    .is_none_or(|job| {
                        matches!(
                            job.progress,
                            HubCreationProgress::Connecting | HubCreationProgress::Ready
                        )
                    })
                && (ready || drains_fenced_work)
                && !self
                    .services
                    .contains_key(&attachment.provider_attachment_id)
                && self
                    .retry_after
                    .get(&attachment.provider_attachment_id)
                    .is_none_or(|retry| retry <= &Instant::now()))
            .then(|| (attachment.clone(), ready))
        });
        if let Some((attachment, require_ready)) = attachment
            && let Ok(binding) = persisted_attachment_binding_with_readiness(
                &runtime.state,
                &attachment,
                require_ready,
            )
        {
            self.ensure_service(runtime, config, binding, require_ready);
        }
    }

    fn ensure_service(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        binding: RadioBinding,
        require_ready: bool,
    ) {
        if self.services.contains_key(&binding.binding_id)
            || self
                .retry_after
                .get(&binding.binding_id)
                .is_some_and(|retry| retry > &Instant::now())
        {
            return;
        }
        self.retry_after.remove(&binding.binding_id);
        let attachment_id = binding.binding_id.clone();
        let failed_binding = binding.clone();
        let draining =
            environment_is_draining_for_restart(&runtime.state, &binding.target.environment_id);
        let result = reconcile_persisted_hub_thread(
            &mut runtime.state,
            &runtime.store,
            &config.state_root,
            &attachment_id,
        )
        .and_then(|()| {
            let attachment = runtime
                .state
                .provider_attachment(&attachment_id)
                .ok_or_else(|| {
                    radio_error(
                        RadioErrorCode::Binding,
                        false,
                        "Hub Radio attachment disappeared before service restore",
                    )
                })?;
            persisted_attachment_binding_with_readiness(&runtime.state, attachment, require_ready)
        })
        .and_then(|binding| {
            hub_route_notifications(&runtime.state, &attachment_id)
                .map(|notifications| (binding, notifications))
        })
        .and_then(|(binding, (policy, owner_user_id))| {
            self.router
                .route_port(attachment_id.clone(), policy, owner_user_id)
                .map(|provider| (binding, provider))
        })
        .and_then(|(binding, provider)| {
            open_hub_radio_service_with_recovery(
                &config.state_root,
                &config.secrets_root,
                &runtime.state,
                binding,
                provider,
                Some(&current_radio_timestamp()?),
                Arc::clone(&runtime.pending_display_budget),
            )
        })
        .and_then(|mut service| {
            let recovered = service.recover_with_store(
                &mut runtime.state,
                &runtime.store,
                current_radio_timestamp()?,
            );
            match recovered {
                Ok(_) => Ok((service, None)),
                Err(error) if draining && retryable_lifecycle_publication(&error) => {
                    Ok((service, Some(error)))
                }
                Err(error) => Err(error),
            }
        });
        match result {
            Ok((service, publication_error)) => {
                self.retry_started_at.remove(&attachment_id);
                if let Some(error) = publication_error {
                    self.retry_after.insert(
                        attachment_id.clone(),
                        Instant::now() + live_retry_delay(&error),
                    );
                }
                self.services.insert(attachment_id, service);
            }
            Err(error) => {
                if schedule_or_fence_failed_service(
                    runtime,
                    &mut self.retry_after,
                    &mut self.retry_started_at,
                    &failed_binding,
                    &error,
                ) {
                    self.suspend_environment_services(
                        &runtime.state,
                        &failed_binding.target.environment_id,
                    );
                }
            }
        }
    }
}

#[cfg(unix)]
fn schedule_or_fence_failed_service(
    runtime: &mut HubRuntime,
    retry_after: &mut BTreeMap<RadioId, Instant>,
    retry_started_at: &mut BTreeMap<RadioId, Instant>,
    binding: &RadioBinding,
    error: &RadioError,
) -> bool {
    let now = Instant::now();
    if error.code == RadioErrorCode::DriverSession && !error.is_thread_request_rejected() {
        let retry_started = retry_started_at
            .entry(binding.binding_id.clone())
            .or_insert(now);
        if error.retryable
            && now.saturating_duration_since(*retry_started) < ENVIRONMENT_SESSION_RECOVERY_WINDOW
        {
            retry_after.insert(binding.binding_id.clone(), now + live_retry_delay(error));
            return false;
        }
        retry_started_at.remove(&binding.binding_id);
        if fence_unreachable_environment(runtime, binding).is_ok_and(|changed| changed) {
            retry_after.remove(&binding.binding_id);
            return true;
        }
    }
    retry_started_at.remove(&binding.binding_id);
    retry_after.insert(binding.binding_id.clone(), now + live_retry_delay(error));
    false
}

#[cfg(unix)]
fn fence_unreachable_environment(
    runtime: &mut HubRuntime,
    binding: &RadioBinding,
) -> Result<bool, RadioError> {
    let Some(route) = runtime
        .state
        .environment(&binding.target.environment_id)
        .filter(|route| {
            route.project_id == binding.target.project_id
                && route.environment_generation == binding.target.environment_generation
                && route.app_server_instance_id == binding.target.stable_app_server_id
                && route.app_server_process_generation
                    == binding.target.app_server_process_generation
        })
        .cloned()
    else {
        return Ok(false);
    };
    if !runtime.state.environment_ready(&route.environment_id) {
        return Ok(false);
    }
    let mut next = runtime.state.clone();
    if !next.mark_environment_unavailable(
        &route.project_id,
        &route.environment_id,
        route.route_generation,
    )? {
        return Ok(false);
    }
    runtime.commit(next)?;
    Ok(true)
}

#[cfg(unix)]
fn has_ready_environment_route(state: &HubState) -> bool {
    state
        .environment_routes()
        .any(|route| state.environment_ready(&route.environment_id))
}

#[cfg(unix)]
fn slack_connection_required(state: &HubState) -> bool {
    state.mode().enabled()
        && (state.pending_project_setups().next().is_some()
            || state
                .provider_registrations()
                .any(|registration| registration.provider_kind.as_str() == "slack"))
}

#[cfg(unix)]
fn pending_lifecycle_controller_work_is_authorized(
    state: &HubState,
    job: &HubLifecycleJob,
) -> bool {
    if state.lifecycle_job(&job.job_id) != Some(job) {
        return false;
    }
    if job.controller_cycles > 0 && job.controller_outcome_unknown {
        // The immutable admitted request, including its original Controller
        // fences and idempotency key, owns recovery after inventory/route drift.
        return state.project(&job.project_id).is_some()
            && state
                .environment(&job.environment_id)
                .is_none_or(|route| route.project_id == job.project_id);
    }
    if job.result.is_some() {
        return false;
    }
    if job.creation_idempotency_key.is_some() {
        return job.action == HubLifecycleAction::Delete
            && state.project(&job.project_id).is_some()
            && state
                .environment(&job.environment_id)
                .is_none_or(|route| route.project_id == job.project_id);
    }
    let Some(environment) = state.environment(&job.environment_id) else {
        return false;
    };
    environment.project_id == job.project_id
        && Some(environment.environment_generation) == job.expected_environment_generation
        && Some(environment.app_server_process_generation)
            == job.expected_app_server_process_generation
}

#[cfg(unix)]
fn environment_is_draining_for_restart(state: &HubState, environment_id: &RadioId) -> bool {
    !state.environment_ready(environment_id)
        && state.lifecycle_jobs().any(|job| {
            &job.environment_id == environment_id
                && job.result.is_none()
                && !job.controller_outcome_unknown
                && job.action == HubLifecycleAction::Restart
                && job.controller_capability_running
                && pending_lifecycle_controller_work_is_authorized(state, job)
        })
}

#[cfg(unix)]
fn retryable_lifecycle_publication(error: &RadioError) -> bool {
    error.retryable
        && matches!(
            error.code,
            RadioErrorCode::ProviderUnavailable
                | RadioErrorCode::ProviderRateLimit
                | RadioErrorCode::ProviderDelivery
        )
}

#[cfg(unix)]
fn lifecycle_environment_has_active_work(state: &HubState, environment_id: &RadioId) -> bool {
    state
        .lifecycle_jobs()
        .any(|job| &job.environment_id == environment_id && job.blocks_environment_cleanup())
}

#[cfg(unix)]
fn runtime_controller_probe_is_authorized(
    state: &HubState,
    lifecycle_job: Option<&HubLifecycleJob>,
    demanded_environment: Option<&HubEnvironmentRoute>,
) -> bool {
    lifecycle_job.is_some_and(|job| pending_lifecycle_controller_work_is_authorized(state, job))
        || demanded_environment.is_some_and(|environment| {
            state.environment(&environment.environment_id) == Some(environment)
                && state.project(&environment.project_id).is_some()
                && !state.environment_cleanup_pending(&environment.environment_id)
        })
}

#[cfg(unix)]
fn app_home_refresh_is_requested(state: &HubState, last_revision: Option<&Digest>) -> bool {
    has_ready_environment_route(state) || last_revision.is_some()
}

#[cfg(unix)]
fn environment_attachments_recovered(
    state: &HubState,
    environment_id: &RadioId,
    mut recovered: impl FnMut(&RadioId) -> bool,
) -> bool {
    state
        .provider_attachments()
        .filter(|attachment| &attachment.environment_id == environment_id)
        .all(|attachment| recovered(&attachment.provider_attachment_id))
}

#[cfg(unix)]
const fn lifecycle_fences_environment(action: HubLifecycleAction) -> bool {
    matches!(
        action,
        HubLifecycleAction::Stop | HubLifecycleAction::Restart | HubLifecycleAction::Delete
    )
}

#[cfg(unix)]
fn should_retry_lifecycle_receipt(
    outcome: RuntimeControllerOutcome,
    retryable: Option<bool>,
    controller_cycles: u8,
) -> bool {
    matches!(
        outcome,
        RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
    ) && retryable == Some(true)
        && controller_cycles < MAX_HUB_LIFECYCLE_CYCLES
}

#[cfg(unix)]
fn new_hub_lifecycle_job(
    project: &HubProjectRoute,
    capability: &HubLifecycleCapability,
    delivery: &SlackHubLifecycleDelivery,
) -> Result<HubLifecycleJob, RadioError> {
    let rejected = || {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "the requested lifecycle action is unavailable for this environment",
        )
    };
    let (
        runtime_id,
        project_id,
        environment_id,
        profile_id,
        profile_generation,
        creation_idempotency_key,
        running,
    ) = match capability {
        HubLifecycleCapability::Registered(value) => {
            if (delivery.action == HubLifecycleAction::Restart && !value.restart_supported)
                || (delivery.action == HubLifecycleAction::Delete && !value.delete_supported)
            {
                return Err(rejected());
            }
            (
                RadioId::new(value.runtime_id.as_str())?,
                RadioId::new(value.project_id.as_str())?,
                RadioId::new(value.environment_id.as_str())?,
                Some(RadioId::new(value.profile_id.as_str())?),
                Some(value.profile_generation),
                None,
                value.running,
            )
        }
        HubLifecycleCapability::Unfinished(value) => {
            if delivery.action != HubLifecycleAction::Delete {
                return Err(rejected());
            }
            (
                RadioId::new(value.runtime_id.as_str())?,
                RadioId::new(value.project_id.as_str())?,
                RadioId::new(value.environment_id.as_ref().ok_or_else(rejected)?.as_str())?,
                None,
                None,
                Some(RadioId::new(value.creation_idempotency_key.as_str())?),
                false,
            )
        }
    };
    if project_id != project.project_id
        || delivery
            .environment_id
            .as_ref()
            .is_some_and(|id| id != &environment_id)
    {
        return Err(rejected());
    }
    Ok(HubLifecycleJob {
        job_id: delivery.job_id.clone(),
        controller_contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
        project_id: project.project_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        content_digest: delivery.content_digest.clone(),
        action: delivery.action,
        runtime_id,
        environment_id,
        profile_id,
        profile_generation,
        expected_environment_generation: capability.environment_generation(),
        expected_app_server_process_generation: capability.app_server_process_generation(),
        creation_idempotency_key,
        controller_capability_running: running,
        controller_capability_revision: capability.revision()?,
        controller_cycles: 0,
        controller_outcome_unknown: false,
        result: None,
        delivery_attempts: 0,
        delivery_unknown: false,
        provider_message_id: None,
    })
}

#[cfg(unix)]
fn accept_lifecycle_ingress<F>(
    runtime: &mut HubRuntime,
    project: &HubProjectRoute,
    capability: &HubLifecycleCapability,
    delivery: &SlackHubLifecycleDelivery,
    acknowledge: F,
) -> Result<RadioId, RadioError>
where
    F: FnOnce(&HubRuntime) -> Result<(), RadioError>,
{
    let job = new_hub_lifecycle_job(project, capability, delivery)?;
    let job_id = job.job_id.clone();
    let environment_id = job.environment_id.clone();
    let mut next = runtime.state.clone();
    if next.lifecycle_job(&job_id).is_none()
        && let HubLifecycleCapability::Registered(current) = capability
        && let Some(mut route) = next.environment(&environment_id).cloned()
        && (route.environment_generation != current.environment_generation
            || route.app_server_process_generation != current.app_server_process_generation)
    {
        // Refresh observations from the authenticated Controller in this same
        // commit. This does not change SSH authority or make an unavailable
        // environment ready, and an in-flight operation is never rewritten.
        let ready = next.environment_ready(&environment_id);
        let previous = route.route_generation;
        route.route_generation = previous.checked_add(1).ok_or_else(|| {
            radio_error(
                RadioErrorCode::Conflict,
                false,
                "Hub route revision is exhausted",
            )
        })?;
        route.environment_generation = current.environment_generation;
        route.app_server_process_generation = current.app_server_process_generation;
        next.bind_environment(Some(previous), route)?;
        if !ready {
            next.mark_environment_unavailable(&project.project_id, &environment_id, previous + 1)?;
        }
    }
    if next.accept_lifecycle_job(job)? {
        if matches!(
            delivery.action,
            HubLifecycleAction::Stop | HubLifecycleAction::Delete
        ) && next.environment(&environment_id).is_some()
        {
            next.fence_lifecycle_environment(&job_id)?;
        }
        runtime.commit(next)?;
        harden_state_files(runtime.store.root()).map_err(|_| {
            radio_error(
                RadioErrorCode::Storage,
                true,
                "Hub lifecycle ingress permissions could not be restricted",
            )
        })?;
    }
    acknowledge(runtime)?;
    Ok(job_id)
}

#[cfg(unix)]
fn persist_lifecycle_result(
    runtime: &mut HubRuntime,
    job: &HubLifecycleJob,
    result: HubLifecycleResult,
) -> Result<(), RadioError> {
    let mut next = runtime.state.clone();
    next.complete_lifecycle_controller(&job.job_id, result)?;
    runtime.commit(next)?;
    Ok(())
}

#[cfg(unix)]
fn lifecycle_presentation(
    state: &HubState,
    job: &HubLifecycleJob,
) -> Result<ProviderOutboundEnvelope, RadioError> {
    let project = state.project(&job.project_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "lifecycle project is unavailable",
        )
    })?;
    let registration = state
        .provider(&project.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "lifecycle provider is unavailable",
            )
        })?;
    let (text, succeeded) = match job.result.as_ref() {
        Some(HubLifecycleResult::Controller {
            receipt,
            recovery_complete,
        }) => match receipt.outcome {
            RuntimeControllerOutcome::Deleted => (
                format!(
                    "Environment `{}` was deleted. Its workspace files, Codex history, and contained tasks were permanently removed.",
                    job.environment_id
                ),
                true,
            ),
            RuntimeControllerOutcome::Pending => {
                return Err(radio_error(
                    RadioErrorCode::InvalidState,
                    true,
                    "Delete cleanup is still pending",
                ));
            }
            RuntimeControllerOutcome::StoppedRetained => (
                format!(
                    "Environment `{}` compute stopped; workspace and Codex state were retained.",
                    job.environment_id
                ),
                true,
            ),
            RuntimeControllerOutcome::Started if *recovery_complete => (
                format!(
                    "Environment `{}` compute started and its agent session is ready.",
                    job.environment_id
                ),
                true,
            ),
            RuntimeControllerOutcome::Restarted if *recovery_complete => (
                format!(
                    "Environment `{}` compute restarted and its agent session is ready.",
                    job.environment_id
                ),
                true,
            ),
            RuntimeControllerOutcome::Started | RuntimeControllerOutcome::Restarted => {
                return Err(radio_error(
                    RadioErrorCode::InvalidState,
                    true,
                    "lifecycle recovery is not complete",
                ));
            }
            RuntimeControllerOutcome::Failed
                if job.action == HubLifecycleAction::Restart
                    && receipt.error_code == Some(RuntimeControllerErrorCode::Forbidden) =>
            {
                (
                    format!(
                        "Environment `{}` cannot restart remotely. Run `spacesuit launch` locally to restart it with fresh network admission.",
                        job.environment_id
                    ),
                    false,
                )
            }
            RuntimeControllerOutcome::Observed
            | RuntimeControllerOutcome::Recreated
            | RuntimeControllerOutcome::Failed
            | RuntimeControllerOutcome::Uncertain => (
                format!(
                    "Environment `{}` lifecycle operation failed.",
                    job.environment_id
                ),
                false,
            ),
        },
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        }) if job.action == HubLifecycleAction::Stop
            && job.controller_cycles == 0
            && !job.controller_outcome_unknown =>
        {
            (
                format!(
                    "Stop was not completed for environment `{}`. Active work or current environment authority could not be verified, so no compute-stop request was sent. Refresh Projects and retry Stop after checking the affected tasks.",
                    job.environment_id
                ),
                false,
            )
        }
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        }) => (
            format!(
                "The lifecycle change for environment `{}` was rejected. Finish or interrupt active work, verify the environment is registered, then retry.",
                job.environment_id
            ),
            false,
        ),
        Some(HubLifecycleResult::ClientFailure { .. }) => (
            format!(
                "Remote lifecycle control for environment `{}` is unavailable.",
                job.environment_id
            ),
            false,
        ),
        None => {
            return Err(radio_error(
                RadioErrorCode::InvalidState,
                false,
                "lifecycle result is not ready",
            ));
        }
    };
    let presentation = if succeeded {
        OutboundPresentation::Receipt {
            text: BoundedText::new(text)?,
        }
    } else {
        OutboundPresentation::Rejection {
            text: BoundedText::new(text)?,
        }
    };
    let provider = registration.identity();
    ProviderOutboundEnvelope::new(
        job.derived_id("presentation")?,
        job.job_id.clone(),
        None,
        job.derived_id("correlation")?,
        ProviderConversation::private(
            provider,
            project.conversation_id.clone(),
            job.provider_thread_id.clone(),
        ),
        presentation,
        if succeeded {
            NotificationHint::Normal
        } else {
            NotificationHint::Attention
        },
    )
}

#[cfg(unix)]
fn lifecycle_rejection_presentation(
    state: &HubState,
    project: &HubProjectRoute,
    delivery: &SlackHubLifecycleDelivery,
    message: &str,
) -> Result<ProviderOutboundEnvelope, RadioError> {
    let registration = state
        .provider(&project.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "lifecycle provider is unavailable",
            )
        })?;
    let derived_id = |purpose: &'static str| {
        let digest = Digest::of_json(&serde_json::json!({
            "kind": "spacesuit-hub-lifecycle-rejection-v1",
            "purpose": purpose,
            "jobId": &delivery.job_id,
        }))
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "lifecycle rejection identity is not canonical",
            )
        })?;
        RadioId::new(format!("hub-{purpose}:{}", &digest.as_str()[7..]))
    };
    ProviderOutboundEnvelope::new(
        derived_id("rejection-presentation")?,
        delivery.job_id.clone(),
        None,
        derived_id("rejection-correlation")?,
        ProviderConversation::private(
            registration.identity(),
            project.conversation_id.clone(),
            delivery.provider_thread_id.clone(),
        ),
        OutboundPresentation::Rejection {
            text: BoundedText::new(message)?,
        },
        NotificationHint::Attention,
    )
}

/// Shared identity/shape admission for every owner surface. Target resolution,
/// expiry and single-use checks remain in the existing workflow authorities.
#[cfg(unix)]
fn authorize_provider_owner_request(
    state: &HubState,
    request: &ProviderInteractionRequest,
) -> Result<(), RadioError> {
    request.validate()?;
    let mut registrations = state.provider_registrations().filter(|registration| {
        registration.identity() == request.principal.provider
            && registration.owner_user_id == request.principal.user_id
    });
    if registrations.next().is_none() || registrations.next().is_some() {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Provider owner request does not match one registered owner",
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn authorize_slack_app_home(
    state: &HubState,
    provider_registration_id: &RadioId,
    request: &ProviderHomeOpened,
) -> Result<(), RadioError> {
    let registration = state.provider(provider_registration_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Slack App Home provider is not registered",
        )
    })?;
    let provider = registration.identity();
    if request.provider != provider || request.owner_user_id != registration.owner_user_id {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack App Home request is not from the registered owner",
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn mission_control_navigation_principal_matches(
    state: &HubState,
    provider_registration_id: &RadioId,
    request: &ProviderNavigationRequest,
) -> bool {
    mission_control_principal_matches(
        state,
        provider_registration_id,
        &request.provider,
        &request.owner_user_id,
    )
}

#[cfg(unix)]
fn mission_control_principal_matches(
    state: &HubState,
    provider_registration_id: &RadioId,
    provider: &ProviderIdentity,
    owner_user_id: &RadioId,
) -> bool {
    state
        .provider(provider_registration_id)
        .is_some_and(|registration| {
            registration.provider_kind == provider.provider_kind
                && owner_user_id == &registration.owner_user_id
                && provider == &registration.identity()
        })
}

#[cfg(unix)]
fn creation_session_ready(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    job: &HubCreationJob,
) -> bool {
    state.creation_target_ready(job)
        && job
            .provider_attachment_id
            .as_ref()
            .and_then(|id| state.provider_attachment(id))
            .is_some_and(|attachment| {
                persisted_attachment_binding(state, attachment).is_ok_and(|binding| {
                    services
                        .get(&attachment.provider_attachment_id)
                        .is_some_and(|service| {
                            service.matches_committed_route(state, &binding, &job.principal_id)
                                && service.has_current_pending_route(state)
                        })
                })
            })
}

#[cfg(unix)]
fn creation_owns_attachment(state: &HubState, attachment_id: &RadioId) -> bool {
    state
        .creation_jobs()
        .any(|job| job.provider_attachment_id.as_ref() == Some(attachment_id))
}

#[cfg(unix)]
fn creation_ready_marker(job: &HubCreationJob) -> Result<String, RadioError> {
    Digest::of_json(&json!({"job": job.job_id, "digest": job.content_digest,
        "provider": job.provider, "channel": job.conversation_id, "root": job.provider_thread_id}))
    .map(|digest| format!("spacesuit-ready-{}", digest.as_str()))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Integrity,
            false,
            "Ready publication identity is invalid",
        )
    })
}

#[cfg(unix)]
fn creation_root_text(state: &HubState, job: &HubCreationJob, progress: &str) -> String {
    use spacesuit_core::environment::{DEFAULT_ENVIRONMENT_INSTANCE, EnvironmentInstanceId};
    let session = match &job.target {
        HubCreationTarget::Fresh { request } => request
            .session_name
            .as_ref()
            .map_or(DEFAULT_ENVIRONMENT_INSTANCE, EnvironmentInstanceId::as_str),
        HubCreationTarget::Reuse { environment_id, .. } => state
            .environment(environment_id)
            .and_then(|route| route.session_name.as_ref())
            .map_or("session name unavailable", EnvironmentInstanceId::as_str),
    };
    format!("{} · {session}\n\n{progress}", job.project_id)
}

#[cfg(unix)]
fn creation_progress_text(job: &HubCreationJob) -> String {
    if job.ready_publication_pending() {
        return "Ready publication is unconfirmed. Input is pending while the Slack update is checked.".to_owned();
    }
    if matches!(
        job.ready_delivery,
        Some(HubCreationReadyDelivery::Rejected { .. })
    ) && job.progress == HubCreationProgress::Ready
    {
        return "Slack could not publish Ready. Task input is closed. Check the Slack connection."
            .to_owned();
    }
    let progress = match job.progress {
        HubCreationProgress::Queued => {
            "Starting - waiting to prepare the selected environment. Wait for Ready before sending your first message."
        }
        HubCreationProgress::Admitted | HubCreationProgress::Preparing => {
            "Starting - preparing the environment. Wait for Ready before sending your first message."
        }
        HubCreationProgress::Connecting => {
            "Starting - connecting the environment session. Wait for Ready before sending your first message."
        }
        HubCreationProgress::Ready => SLACK_CREATION_READY_TEXT,
        HubCreationProgress::Failed => {
            "Creation failed. No task message was sent. Correct the reported cause, then launch the selected environment again or remove it."
        }
        HubCreationProgress::Uncertain => {
            "The creation outcome is uncertain. No task message was sent. Check the selected environment before launching again or removing it."
        }
    }.to_owned();
    if matches!(
        job.progress,
        HubCreationProgress::Failed | HubCreationProgress::Uncertain
    ) && let Some(RuntimeControllerRemoteReceipt::Fresh(receipt)) = job.receipt.as_deref()
        && let Some(diagnostic) = &receipt.diagnostic
    {
        if receipt.error_code == Some(RuntimeControllerErrorCode::Conflict) {
            return diagnostic.clone();
        }
        return format!("{progress} {diagnostic}");
    }
    progress
}

#[cfg(unix)]
fn creation_launcher_claims(
    provider: &RadioId,
    owner: &RadioId,
    project: Option<&RadioId>,
) -> Result<Vec<u8>, RadioError> {
    serde_json::to_vec(&json!({"provider": provider, "owner": owner, "project": project})).map_err(
        |_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "creation launcher cannot be encoded",
            )
        },
    )
}

#[cfg(unix)]
fn creation_launcher_authenticates(
    key: &MissionControlCorrelationKey,
    provider: &RadioId,
    owner_user_id: &RadioId,
    launcher_correlation: &RadioId,
    project: Option<&RadioId>,
    observed_at: &RadioTimestamp,
) -> Result<bool, RadioError> {
    Ok(key
        .authenticates(
            launcher_correlation,
            MissionControlCorrelationPurpose::Creation,
            MissionControlStaticAction::OpenCreation,
            &creation_launcher_claims(provider, owner_user_id, project)?,
            observed_at,
        )
        .unwrap_or(false))
}

#[cfg(unix)]
fn creation_selection_digest(
    launcher_correlation: &RadioId,
    selection: &ProviderCreationSelection,
) -> Result<Digest, RadioError> {
    Digest::of_json(&json!({"launcher": launcher_correlation, "selection": selection})).map_err(
        |_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "creation selection cannot be canonicalized",
            )
        },
    )
}

#[cfg(unix)]
fn creation_project_claims(
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
) -> Result<Vec<u8>, RadioError> {
    serde_json::to_vec(&json!({
        "provider": registration.provider_registration_id, "installation": registration.installation_id,
        "tenant": registration.tenant_id, "application": registration.application_id,
        "owner": registration.owner_user_id, "project": project.project_id,
        "registration": project.project_channel_registration_id, "channel": project.conversation_id,
    })).map_err(|_| radio_error(RadioErrorCode::Integrity, false, "creation project cannot be encoded"))
}

#[cfg(unix)]
#[derive(Clone, Serialize)]
enum SelectedCreationTarget {
    Reuse(HubEnvironmentRoute),
    Fresh {
        runtime_id: HostControlId,
        template: spacesuit_core::runtime_control::RuntimeProjectCapability,
    },
}

#[cfg(unix)]
impl SelectedCreationTarget {
    fn claims(
        &self,
        registration: &HubProviderRegistration,
        project: &HubProjectRoute,
    ) -> Result<Vec<u8>, RadioError> {
        serde_json::to_vec(
            &json!({"project": creation_project_claims(registration, project)?, "target": self}),
        )
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "creation target cannot be encoded",
            )
        })
    }

    fn admit(
        &self,
        key: HostControlId,
        source: &ProviderCreationSource,
        session_name: Option<spacesuit_core::environment::EnvironmentInstanceId>,
    ) -> Result<HubCreationTarget, RadioError> {
        Ok(match self {
            Self::Reuse(environment) => HubCreationTarget::Reuse {
                environment_id: environment.environment_id.clone(),
                route_revision: HubState::creation_route_revision(environment)?,
            },
            Self::Fresh {
                runtime_id,
                template,
            } => HubCreationTarget::Fresh {
                request: Box::new(CreateFreshRequest {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    operation: CreateFreshOperation::CreateFreshEnvironment,
                    runtime_id: runtime_id.clone(),
                    project_id: template.project_id.clone(),
                    template_id: template.template_id.clone(),
                    template_revision: template.template_revision.clone(),
                    idempotency_key: key,
                    session_name,
                    source_ref: creation_source_ref(source)?,
                }),
            },
        })
    }
}

#[cfg(unix)]
fn creation_session_name(
    value: &str,
) -> Result<Option<spacesuit_core::environment::EnvironmentInstanceId>, RadioError> {
    if value.is_empty() {
        return Ok(None);
    }
    spacesuit_core::environment::EnvironmentInstanceId::new(value)
        .map(Some)
        .map_err(|_| radio_error(
            RadioErrorCode::Malformed,
            false,
            "Use 1–64 lowercase letters, digits, dots, underscores or hyphens; start with a letter or digit.",
        ))
}

#[cfg(unix)]
fn creation_source_ref(
    source: &ProviderCreationSource,
) -> Result<Option<WorkspaceRef>, RadioError> {
    let (kind, value) = match source {
        ProviderCreationSource::Configured => return Ok(None),
        ProviderCreationSource::Branch(value) => (WorkspaceRefKind::Branch, value),
        ProviderCreationSource::PullRequest(value) => (WorkspaceRefKind::PullRequest, value),
    };
    WorkspaceRef::new(kind, value.clone())
        .map(Some)
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Malformed,
                false,
                "Enter a valid branch name or pull request number.",
            )
        })
}

#[cfg(unix)]
struct CreationProjection {
    selection: ProviderCreationSelection,
    project: Option<HubProjectRoute>,
    target: Option<SelectedCreationTarget>,
    projects: Vec<MissionControlCreationChoice>,
    targets: Vec<MissionControlCreationChoice>,
    previous: Option<RadioId>,
    next: Option<RadioId>,
    page_label: String,
    shared_tasks: Vec<MissionControlCreationExistingTask>,
    shared_previous: Option<RadioId>,
    shared_next: Option<RadioId>,
    shared_page_label: String,
    configured_source: Option<String>,
    notice: Option<&'static str>,
}

#[cfg(unix)]
impl CreationProjection {
    fn view(&self) -> MissionControlCreationView<'_> {
        MissionControlCreationView {
            selection: &self.selection,
            projects: MissionControlCreationPage {
                choices: &self.projects,
                previous: None,
                next: None,
                label: "",
            },
            targets: MissionControlCreationPage {
                choices: &self.targets,
                previous: self.previous.as_ref(),
                next: self.next.as_ref(),
                label: &self.page_label,
            },
            shared_tasks: matches!(self.target, Some(SelectedCreationTarget::Reuse(_))).then_some(
                MissionControlCreationTaskPage {
                    tasks: &self.shared_tasks,
                    previous: self.shared_previous.as_ref(),
                    next: self.shared_next.as_ref(),
                    label: &self.shared_page_label,
                },
            ),
            configured_source: self.configured_source.as_deref(),
            notice: self.notice,
            can_submit: self.project.is_some() && self.target.is_some(),
        }
    }
}

#[cfg(unix)]
fn creation_targets(
    state: &HubState,
    project: &HubProjectRoute,
    mode: ProviderCreationMode,
    capability: Option<&RuntimeControllerCapabilitySnapshot>,
) -> Vec<SelectedCreationTarget> {
    match mode {
        ProviderCreationMode::Reuse => state
            .environment_routes()
            .filter(|environment| {
                environment.project_id == project.project_id
                    && state.environment_ready(&environment.environment_id)
            })
            .cloned()
            .map(SelectedCreationTarget::Reuse)
            .collect(),
        ProviderCreationMode::Fresh => capability
            .map(|capability| {
                capability
                    .projects
                    .iter()
                    .filter(|template| {
                        template.available
                            && template.project_id.as_str() == project.project_id.as_str()
                    })
                    .cloned()
                    .map(|template| SelectedCreationTarget::Fresh {
                        runtime_id: capability.runtime_id.clone(),
                        template,
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn creation_projection(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    provider_id: &RadioId,
    selection: &ProviderCreationSelection,
    launcher: &RadioId,
    page_token: Option<&RadioId>,
    observed_at: &RadioTimestamp,
    capability: Option<&RuntimeControllerCapabilitySnapshot>,
) -> Result<CreationProjection, RadioError> {
    let registration = state.provider(provider_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Creation provider is unavailable.",
        )
    })?;
    let issued_at = mission_control_correlation_issued_at(launcher)?;
    let mut selected_project = None;
    let mut projects = Vec::new();
    for project in state.project_routes().filter(|project| {
        &project.provider_registration_id == provider_id
            && project
                .authorized_principals
                .contains(&registration.owner_user_id)
    }) {
        let claims = creation_project_claims(registration, project)?;
        let selected = selection.project.as_ref().is_some_and(|token| {
            key.authenticates(
                token,
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationProject,
                &claims,
                observed_at,
            )
            .unwrap_or(false)
        });
        if selected {
            selected_project = Some(project.clone());
        }
        projects.push(MissionControlCreationChoice {
            label: project
                .display_name
                .as_deref()
                .unwrap_or(project.project_id.as_str())
                .chars()
                .take(75)
                .collect(),
            value: key.issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationProject,
                &claims,
                &issued_at,
            )?,
            selected,
            description: None,
        });
    }
    let mut normalized = selection.clone();
    normalized.project = projects
        .iter()
        .find(|choice| choice.selected)
        .map(|choice| choice.value.clone());
    normalized.target = None;
    if normalized.mode == ProviderCreationMode::Reuse {
        normalized.source = ProviderCreationSource::Configured;
        normalized.session_name.clear();
    }
    let mut projection = CreationProjection {
        selection: normalized,
        project: selected_project,
        target: None,
        projects,
        targets: Vec::new(),
        previous: None,
        next: None,
        page_label: String::new(),
        shared_tasks: Vec::new(),
        shared_previous: None,
        shared_next: None,
        shared_page_label: String::new(),
        configured_source: None,
        notice: None,
    };
    let Some(project) = projection.project.as_ref() else {
        projection.notice = Some("Choose a project to create a task.");
        return Ok(projection);
    };
    let targets = creation_targets(state, project, selection.mode, capability);
    let catalog = serde_json::to_value(&targets).map_err(|_| {
        radio_error(
            RadioErrorCode::Integrity,
            false,
            "creation choices cannot be encoded",
        )
    })?;
    let revision = Digest::of_json(&catalog).map_err(|_| {
        radio_error(
            RadioErrorCode::Integrity,
            false,
            "creation choices cannot be canonicalized",
        )
    })?;
    let page_claims = |page: usize| {
        serde_json::to_vec(&json!({
            "kind": "targets",
            "project": creation_project_claims(registration, project)?, "mode": selection.mode,
            "source": projection.selection.source, "sessionName": projection.selection.session_name,
            "revision": revision, "page": page,
        }))
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "creation page cannot be encoded",
            )
        })
    };
    let page_count = targets.len().div_ceil(8).max(1);
    let mut selected_target_index = None;
    for (index, target) in targets.iter().enumerate() {
        if selection.target.as_ref().is_some_and(|token| {
            key.authenticates(
                token,
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationTarget,
                &target.claims(registration, project).unwrap_or_default(),
                observed_at,
            )
            .unwrap_or(false)
        }) {
            selected_target_index = Some(index);
        }
    }
    let page = if let Some(token) = page_token {
        let mut selected = None;
        for page in 0..page_count {
            if key.authenticates(
                token,
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::PageCreation,
                &page_claims(page)?,
                observed_at,
            )? {
                selected = Some(page);
            }
        }
        selected.ok_or_else(|| {
            radio_error(
                RadioErrorCode::Authority,
                false,
                "Creation choices changed. Refresh the form.",
            )
        })?
    } else {
        selected_target_index.unwrap_or(0) / 8
    };
    if page > 0 {
        projection.previous = Some(key.issue(
            MissionControlCorrelationPurpose::Creation,
            MissionControlStaticAction::PageCreation,
            &page_claims(page - 1)?,
            &issued_at,
        )?);
    }
    if page + 1 < page_count {
        projection.next = Some(key.issue(
            MissionControlCorrelationPurpose::Creation,
            MissionControlStaticAction::PageCreation,
            &page_claims(page + 1)?,
            &issued_at,
        )?);
    }
    let start = page * 8;
    for (index, target) in targets.iter().enumerate().skip(start).take(8) {
        let selected = selected_target_index == Some(index);
        let (label, description) = match target {
            SelectedCreationTarget::Reuse(environment) => (
                environment
                    .environment_id
                    .as_str()
                    .chars()
                    .take(75)
                    .collect(),
                Some("Shares files with existing tasks".to_owned()),
            ),
            SelectedCreationTarget::Fresh {
                runtime_id,
                template,
                ..
            } => (
                format!(
                    "{} · {}",
                    runtime_id.as_str(),
                    template.template_id.as_str()
                )
                .chars()
                .take(75)
                .collect(),
                Some("Independent workspace and Codex history".to_owned()),
            ),
        };
        let value = key.issue(
            MissionControlCorrelationPurpose::Creation,
            MissionControlStaticAction::SelectCreationTarget,
            &target.claims(registration, project)?,
            &issued_at,
        )?;
        if selected {
            projection.target = Some(target.clone());
            projection.selection.target = Some(value.clone());
            if let SelectedCreationTarget::Fresh { template, .. } = target {
                projection.configured_source = template.configured_ref.as_ref().map(|source| {
                    format!("{:?}: {}", source.kind(), source.value())
                        .chars()
                        .take(256)
                        .collect()
                });
            }
        }
        projection.targets.push(MissionControlCreationChoice {
            label,
            value,
            description,
            selected,
        });
    }
    if targets.is_empty() {
        projection.notice = Some(match selection.mode {
            ProviderCreationMode::Fresh => {
                "Fresh is unavailable. Check the host's Fresh registration and worker, then refresh this form. You can also explicitly choose Reuse."
            }
            ProviderCreationMode::Reuse => "This project has no ready environment to reuse.",
        });
    } else {
        projection.page_label = format!(
            "Choices {}–{} of {}",
            start + 1,
            (start + 8).min(targets.len()),
            targets.len()
        );
    }
    Ok(projection)
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn creation_view_projection(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    key: &MissionControlCorrelationKey,
    provider_id: &RadioId,
    selection: &ProviderCreationSelection,
    launcher: &RadioId,
    page_token: Option<&RadioId>,
    observed_at: &RadioTimestamp,
    capability: Option<&RuntimeControllerCapabilitySnapshot>,
) -> Result<CreationProjection, RadioError> {
    let mut projection = creation_projection(
        state,
        key,
        provider_id,
        selection,
        launcher,
        None,
        observed_at,
        capability,
    )?;
    let registration = state
        .provider(provider_id)
        .expect("projection checked provider");
    if let (Some(project), Some(target @ SelectedCreationTarget::Reuse(environment))) =
        (projection.project.as_ref(), projection.target.as_ref())
    {
        // Read the same current, in-memory task facts as Home. Nothing in this
        // read-only chooser asks a provider or an app-server for history.
        let snapshot = mission_control_snapshot(
            state,
            services,
            key,
            provider_id,
            &registration.owner_user_id,
            observed_at,
            capability,
        )?;
        let project_tasks = snapshot
            .projects
            .into_iter()
            .find(|candidate| candidate.project_id == project.project_id)
            .expect("selected project belongs to owner snapshot");
        let agents = project_tasks
            .agents
            .into_iter()
            .filter(|agent| agent.environment_id == environment.environment_id)
            .collect::<Vec<_>>();
        let blanks = project_tasks
            .blank_tasks
            .into_iter()
            .filter(|task| task.environment_id.as_ref() == Some(&environment.environment_id))
            .collect::<Vec<_>>();
        let revision = Digest::of_json(&json!({ "agents": agents, "blankTasks": blanks }))
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::Integrity,
                    false,
                    "Shared task choices cannot be encoded.",
                )
            })?;
        let target_claims = target.claims(registration, project)?;
        let claims = |page: usize| {
            serde_json::to_vec(&json!({
                "kind": "shared-tasks", "target": target_claims,
                "revision": revision, "page": page,
            }))
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::Integrity,
                    false,
                    "Shared task page cannot be encoded.",
                )
            })
        };
        let count = agents.len() + blanks.len();
        let page_count = count.div_ceil(8).max(1);
        let mut shared_page = page_token.is_none().then_some(0);
        if let Some(token) = page_token {
            for page in 0..page_count {
                if key.authenticates(
                    token,
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::PageCreation,
                    &claims(page)?,
                    observed_at,
                )? {
                    shared_page = Some(page);
                    break;
                }
            }
        }
        if let Some(page) = shared_page {
            let issued_at = mission_control_correlation_issued_at(launcher)?;
            let issue = |page| {
                key.issue(
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::PageCreation,
                    &claims(page)?,
                    &issued_at,
                )
            };
            projection.shared_previous = (page > 0).then(|| issue(page - 1)).transpose()?;
            projection.shared_next = (page + 1 < page_count)
                .then(|| issue(page + 1))
                .transpose()?;
            projection.shared_tasks = agents
                .iter()
                .map(|agent| MissionControlCreationExistingTask {
                    title: agent
                        .title
                        .as_deref()
                        .or(agent.objective.as_deref())
                        .filter(|title| !title.trim().is_empty())
                        .unwrap_or("Untitled task")
                        .chars()
                        .take(180)
                        .collect(),
                    detail: task_state_label(agent).to_owned(),
                })
                .chain(blanks.iter().map(|task| {
                    MissionControlCreationExistingTask {
                        title: "New task".to_owned(),
                        detail: match task.state {
                            MissionControlBlankTaskState::Starting => "Starting",
                            MissionControlBlankTaskState::Ready => {
                                "Ready · waiting for the first message"
                            }
                            MissionControlBlankTaskState::Failed => "Failed",
                            MissionControlBlankTaskState::Unavailable => "Unavailable",
                        }
                        .to_owned(),
                    }
                }))
                .skip(page * 8)
                .take(8)
                .collect();
            projection.shared_page_label = if count == 0 {
                String::new()
            } else {
                format!(
                    "Tasks {}–{} of {count}",
                    page * 8 + 1,
                    ((page + 1) * 8).min(count)
                )
            };
            return Ok(projection);
        }
    }
    // Target pages have a different signed purpose claim. A stale task page
    // cannot silently become a target page or widen the selected environment.
    if page_token.is_some() {
        projection = creation_projection(
            state,
            key,
            provider_id,
            selection,
            launcher,
            page_token,
            observed_at,
            capability,
        )?;
        if projection.target.is_some() {
            return creation_view_projection(
                state,
                services,
                key,
                provider_id,
                &projection.selection,
                launcher,
                None,
                observed_at,
                capability,
            );
        }
    }
    Ok(projection)
}

#[cfg(unix)]
fn notification_policy_claims(
    state: &HubState,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    selection: ProjectPreference,
) -> Result<Vec<u8>, RadioError> {
    serde_json::to_vec(&json!({
        "kind": match selection {
            ProjectPreference::Notifications(_) => "spacesuit-project-notification-policy-v1",
            ProjectPreference::ShowSlackProgress(_) => "spacesuit-project-slack-progress-v1",
        },
        "providerRegistrationId": registration.provider_registration_id,
        "providerKind": registration.provider_kind,
        "installationId": registration.installation_id,
        "tenantId": registration.tenant_id,
        "applicationId": registration.application_id,
        "ownerUserId": registration.owner_user_id,
        "projectId": project.project_id,
        "projectChannelRegistrationId": project.project_channel_registration_id,
        "conversationId": project.conversation_id,
        "notificationControlRevision": state.notification_control_revision(),
        "policy": selection,
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Project notification authority cannot be encoded",
        )
    })
}

#[cfg(unix)]
fn notification_policy_choices(
    state: &HubState,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    owner_user_id: &RadioId,
    key: &MissionControlCorrelationKey,
    observed_at: &RadioTimestamp,
) -> Result<Option<Vec<MissionControlNotificationChoice>>, RadioError> {
    if !state.mode().enabled()
        || state.mode().panic_locked()
        || owner_user_id != &registration.owner_user_id
        || project.provider_registration_id != registration.provider_registration_id
        || !project.authorized_principals.contains(owner_user_id)
    {
        return Ok(None);
    }
    ProjectPreference::choices()
        .map(|selection| {
            Ok(MissionControlNotificationChoice {
                selection,
                correlation: key.issue(
                    MissionControlCorrelationPurpose::NotificationPolicy,
                    MissionControlStaticAction::SetNotificationPolicy,
                    &notification_policy_claims(state, registration, project, selection)?,
                    observed_at,
                )?,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

#[cfg(unix)]
fn authorize_mission_control_notification_policy(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    request: &ProviderNotificationRequest,
    observed_at: &RadioTimestamp,
) -> Result<(RadioId, ProjectPreference), RadioError> {
    if !state.mode().enabled()
        || state.mode().panic_locked()
        || !mission_control_principal_matches(
            state,
            provider_registration_id,
            &request.provider,
            &request.owner_user_id,
        )
    {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Project notification control is not from the enabled installation owner",
        ));
    }
    let registration = state
        .provider(provider_registration_id)
        .expect("authenticated project notification provider exists");
    let mut selected = None;
    for project in state.project_routes().filter(|project| {
        &project.provider_registration_id == provider_registration_id
            && project
                .authorized_principals
                .contains(&request.owner_user_id)
    }) {
        for selection in ProjectPreference::choices() {
            if !key.authenticates(
                &request.route_correlation,
                MissionControlCorrelationPurpose::NotificationPolicy,
                MissionControlStaticAction::SetNotificationPolicy,
                &notification_policy_claims(state, registration, project, selection)?,
                observed_at,
            )? {
                continue;
            }
            if selected
                .replace((project.project_id.clone(), selection))
                .is_some()
            {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "Project notification control is ambiguous",
                ));
            }
        }
    }
    selected.ok_or_else(|| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Project notification control is stale expired or unauthorized",
        )
    })
}

#[cfg(unix)]
fn mark_stale_mission_control_view(view: &mut serde_json::Value) -> Result<(), RadioError> {
    if let Some(blocks) = view
        .get_mut("blocks")
        .and_then(serde_json::Value::as_array_mut)
    {
        blocks.insert(1.min(blocks.len()), json!({
            "type": "context",
            "elements": [{"type": "plain_text", "text":
                "Work changed or this page expired. Showing the current Needs you list; select a task again."}],
        }));
    }
    crate::slack_render::validate_slack_app_home(view)
}

#[cfg(unix)]
fn authorize_mission_control_navigation(
    state: &HubState,
    snapshot: &MissionControlSnapshot,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    current_view: &MissionControlViewState,
    request: &ProviderNavigationRequest,
    observed_at: &RadioTimestamp,
) -> Result<MissionControlViewState, RadioError> {
    let registration = state.provider(provider_registration_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Slack Mission Control provider is not registered",
        )
    })?;
    let provider = registration.identity();
    if request.provider != provider || request.owner_user_id != registration.owner_user_id {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control navigation is not from the registered owner",
        ));
    }
    let source = current_view.intent();
    let mut selected = None;
    for target in mission_control_navigation_intents(snapshot, source.clone())? {
        let claims = mission_control_navigation_claims(
            provider_registration_id,
            &request.owner_user_id,
            source.clone(),
            target.clone(),
        )?;
        if !key.authenticates(
            &request.route_correlation,
            MissionControlCorrelationPurpose::Navigation,
            MissionControlStaticAction::Navigate,
            &claims,
            observed_at,
        )? {
            continue;
        }
        if selected
            .replace(MissionControlViewState::from_intent(target))
            .is_some()
        {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Slack Mission Control navigation is ambiguous",
            ));
        }
    }
    selected.ok_or_else(|| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control navigation is stale forged or unauthorized",
        )
    })
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
struct AuthorizedEnvironmentChoice {
    project: HubProjectRoute,
    environment_id: RadioId,
    lifecycle_capability: Option<HubLifecycleCapability>,
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
enum HubLifecycleCapability {
    Registered(RuntimeControllerEnvironmentCapability),
    Unfinished(Box<spacesuit_core::runtime_control::FreshReceipt>),
}

#[cfg(unix)]
impl HubLifecycleCapability {
    fn environment_generation(&self) -> Option<u64> {
        match self {
            Self::Registered(value) => Some(value.environment_generation),
            Self::Unfinished(_) => None,
        }
    }

    fn app_server_process_generation(&self) -> Option<u64> {
        match self {
            Self::Registered(value) => Some(value.app_server_process_generation),
            Self::Unfinished(_) => None,
        }
    }

    fn revision(&self) -> Result<Digest, RadioError> {
        match self {
            Self::Registered(value) => controller_environment_capability_revision(value),
            Self::Unfinished(value) => crate::hub_state::unfinished_launch_revision(
                &RadioId::new(value.runtime_id.as_str())?,
                &RadioId::new(value.project_id.as_str())?,
                &RadioId::new(
                    value
                        .environment_id
                        .as_ref()
                        .ok_or_else(|| {
                            radio_error(
                                RadioErrorCode::Authority,
                                false,
                                "unfinished launch has no environment identity",
                            )
                        })?
                        .as_str(),
                )?,
                &RadioId::new(value.creation_idempotency_key.as_str())?,
            ),
        }
    }
}

#[cfg(unix)]
fn unfinished_launch_for_environment<'a>(
    snapshot: &'a RuntimeControllerCapabilitySnapshot,
    project: &RadioId,
    environment: &RadioId,
) -> Option<&'a spacesuit_core::runtime_control::FreshReceipt> {
    snapshot.unfinished_launch.as_ref().filter(|receipt| {
        receipt.runtime_id == snapshot.runtime_id
            && receipt.project_id.as_str() == project.as_str()
            && receipt
                .environment_id
                .as_ref()
                .is_some_and(|id| id.as_str() == environment.as_str())
            && receipt.outcome != spacesuit_core::runtime_control::FreshOutcome::Created
    })
}

#[cfg(unix)]
fn unfinished_lifecycle_claims(
    state: &HubState,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    receipt: &spacesuit_core::runtime_control::FreshReceipt,
    owner: &RadioId,
) -> Result<Vec<u8>, RadioError> {
    let environment = RadioId::new(
        receipt
            .environment_id
            .as_ref()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "unfinished launch has no environment identity",
                )
            })?
            .as_str(),
    )?;
    serde_json::to_vec(&json!({
        "providerRegistrationId": &registration.provider_registration_id,
        "installationId": &registration.installation_id,
        "tenantId": &registration.tenant_id,
        "applicationId": &registration.application_id,
        "projectId": &project.project_id,
        "projectChannelRegistrationId": &project.project_channel_registration_id,
        "conversationId": &project.conversation_id,
        "ownerUserId": owner,
        "controllerCapabilityRevision": HubLifecycleCapability::Unfinished(Box::new(receipt.clone())).revision()?,
        "lifecycle": mission_control_lifecycle_claim(state, &environment)?,
        "runtimeControllerContractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
    })).map_err(|_| radio_error(RadioErrorCode::Authority, false, "unfinished launch claim cannot be encoded"))
}

#[cfg(unix)]
fn mission_control_lifecycle_claim(
    state: &HubState,
    environment_id: &RadioId,
) -> Result<String, RadioError> {
    let Some(job) = state
        .lifecycle_jobs()
        .filter(|job| &job.environment_id == environment_id)
        .last()
    else {
        return Ok("none".to_owned());
    };
    let value = serde_json::to_value(job).map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Mission Control lifecycle claim cannot be encoded",
        )
    })?;
    Digest::of_json(&value)
        .map(|digest| digest.as_str().to_owned())
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Authority,
                false,
                "Mission Control lifecycle claim cannot be canonicalized",
            )
        })
}

#[cfg(unix)]
fn environment_control_claims(
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    environment: &HubEnvironmentRoute,
    owner_user_id: &RadioId,
) -> Result<Vec<u8>, RadioError> {
    serde_json::to_vec(&json!({
        "providerRegistrationId": &registration.provider_registration_id,
        "providerKind": &registration.provider_kind,
        "installationId": &registration.installation_id,
        "tenantId": &registration.tenant_id,
        "applicationId": &registration.application_id,
        "projectId": &project.project_id,
        "projectChannelRegistrationId": &project.project_channel_registration_id,
        "conversationId": &project.conversation_id,
        "ownerUserId": owner_user_id,
        "environmentId": &environment.environment_id,
        "appServerInstanceId": &environment.app_server_instance_id,
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Mission Control route claim cannot be encoded",
        )
    })
}

#[cfg(unix)]
fn controller_capability_for_environment<'a>(
    snapshot: &'a RuntimeControllerCapabilitySnapshot,
    environment: &HubEnvironmentRoute,
) -> Option<&'a RuntimeControllerEnvironmentCapability> {
    snapshot.environments.iter().find(|capability| {
        capability.runtime_id == snapshot.runtime_id
            && capability.project_id.as_str() == environment.project_id.as_str()
            && capability.environment_id.as_str() == environment.environment_id.as_str()
    })
}

#[cfg(unix)]
fn controller_capability_for_lifecycle_job(
    snapshot: &RuntimeControllerCapabilitySnapshot,
    job: &HubLifecycleJob,
) -> Option<HubLifecycleCapability> {
    if snapshot.runtime_id.as_str() != job.runtime_id.as_str() {
        return None;
    }
    if let Some(key) = &job.creation_idempotency_key {
        return unfinished_launch_for_environment(snapshot, &job.project_id, &job.environment_id)
            .filter(|receipt| receipt.creation_idempotency_key.as_str() == key.as_str())
            .cloned()
            .map(|receipt| HubLifecycleCapability::Unfinished(Box::new(receipt)));
    }
    snapshot
        .environments
        .iter()
        .find(|capability| {
            capability.runtime_id.as_str() == job.runtime_id.as_str()
                && capability.project_id.as_str() == job.project_id.as_str()
                && capability.environment_id.as_str() == job.environment_id.as_str()
                && Some(capability.profile_id.as_str())
                    == job.profile_id.as_ref().map(RadioId::as_str)
                && Some(capability.profile_generation) == job.profile_generation
        })
        .cloned()
        .map(HubLifecycleCapability::Registered)
}

#[cfg(unix)]
fn lifecycle_capability_matches_accepted_job(
    capability: &HubLifecycleCapability,
    job: &HubLifecycleJob,
) -> Result<bool, RadioError> {
    let allowed = match capability {
        HubLifecycleCapability::Registered(value) => {
            value.running == job.controller_capability_running
                && (job.action != HubLifecycleAction::Restart || value.restart_supported)
                && (job.action != HubLifecycleAction::Delete || value.delete_supported)
        }
        HubLifecycleCapability::Unfinished(value) => {
            job.action == HubLifecycleAction::Delete
                && job
                    .creation_idempotency_key
                    .as_ref()
                    .is_some_and(|key| key.as_str() == value.creation_idempotency_key.as_str())
        }
    };
    Ok(allowed
        && capability.environment_generation() == job.expected_environment_generation
        && capability.app_server_process_generation() == job.expected_app_server_process_generation
        && capability.revision()? == job.controller_capability_revision)
}

#[cfg(unix)]
fn controller_environment_capability_revision(
    capability: &RuntimeControllerEnvironmentCapability,
) -> Result<Digest, RadioError> {
    crate::hub_state::runtime_controller_capability_revision(capability)
}

#[cfg(unix)]
fn environment_lifecycle_claims(
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    environment: &HubEnvironmentRoute,
    capability: &RuntimeControllerEnvironmentCapability,
    owner_user_id: &RadioId,
) -> Result<Vec<u8>, RadioError> {
    let environment_claims =
        environment_control_claims(registration, project, environment, owner_user_id)?;
    serde_json::to_vec(&json!({
        "environmentClaims": Digest::of_bytes(&environment_claims),
        "runtimeId": &capability.runtime_id,
        "runtimeControllerContractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Mission Control lifecycle claim cannot be encoded",
        )
    })
}

#[cfg(unix)]
fn environment_chooser_correlation(
    key: &MissionControlCorrelationKey,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    environment: &HubEnvironmentRoute,
    owner_user_id: &RadioId,
    observed_at: &RadioTimestamp,
) -> Result<RadioId, RadioError> {
    key.issue(
        MissionControlCorrelationPurpose::Environment,
        MissionControlStaticAction::SelectEnvironment,
        &environment_control_claims(registration, project, environment, owner_user_id)?,
        observed_at,
    )
}

#[cfg(unix)]
fn environment_lifecycle_correlation(
    key: &MissionControlCorrelationKey,
    claims: &[u8],
    action: HubLifecycleAction,
    observed_at: &RadioTimestamp,
) -> Result<RadioId, RadioError> {
    let action = match action {
        HubLifecycleAction::Stop => MissionControlStaticAction::StopEnvironment,
        HubLifecycleAction::Restart => MissionControlStaticAction::RestartEnvironment,
        HubLifecycleAction::Delete => MissionControlStaticAction::DeleteEnvironment,
    };
    key.issue(
        MissionControlCorrelationPurpose::Environment,
        action,
        claims,
        observed_at,
    )
}

#[cfg(unix)]
fn authorize_creation_reuse_launcher(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    provider: &ProviderIdentity,
    owner_user_id: &RadioId,
    launcher_correlation: &RadioId,
    observed_at: &RadioTimestamp,
) -> Result<AuthorizedEnvironmentChoice, RadioError> {
    authorize_mission_control_environment_target(
        state,
        key,
        None,
        provider,
        owner_user_id,
        launcher_correlation,
        MissionControlStaticAction::SelectEnvironment,
        true,
        observed_at,
    )
}

#[cfg(unix)]
fn authorize_mission_control_lifecycle_control(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    runtime_controller_capability: Option<&RuntimeControllerCapabilitySnapshot>,
    request: &ProviderLifecycleControl,
    observed_at: &RadioTimestamp,
) -> Result<AuthorizedEnvironmentChoice, RadioError> {
    let action = match request.action {
        HubLifecycleAction::Stop => MissionControlStaticAction::StopEnvironment,
        HubLifecycleAction::Restart => MissionControlStaticAction::RestartEnvironment,
        HubLifecycleAction::Delete => MissionControlStaticAction::DeleteEnvironment,
    };
    authorize_mission_control_environment_target(
        state,
        key,
        runtime_controller_capability,
        &request.provider,
        &request.owner_user_id,
        &request.route_correlation,
        action,
        false,
        observed_at,
    )
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn authorize_mission_control_environment_target(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    runtime_controller_capability: Option<&RuntimeControllerCapabilitySnapshot>,
    provider: &crate::ProviderIdentity,
    owner_user_id: &RadioId,
    correlation: &RadioId,
    action: MissionControlStaticAction,
    require_ready: bool,
    observed_at: &RadioTimestamp,
) -> Result<AuthorizedEnvironmentChoice, RadioError> {
    let registration = state
        .provider_registrations()
        .find(|registration| {
            registration.provider_kind == provider.provider_kind
                && registration.installation_id == provider.installation_id
                && registration.tenant_id == provider.tenant_id
                && registration.application_id == provider.application_id
                && registration.owner_user_id == *owner_user_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Authority,
                false,
                "Slack Mission Control environment action is not from the registered owner",
            )
        })?;
    let mut selected = None;
    for project in state.project_routes().filter(|project| {
        project.provider_registration_id == registration.provider_registration_id
            && project.authorized_principals.contains(owner_user_id)
    }) {
        if action == MissionControlStaticAction::DeleteEnvironment
            && let Some(receipt) = runtime_controller_capability
                .and_then(|snapshot| snapshot.unfinished_launch.as_ref())
            && receipt.project_id.as_str() == project.project_id.as_str()
            && let Some(id) = &receipt.environment_id
        {
            let environment_id = RadioId::new(id.as_str())?;
            if state
                .environment(&environment_id)
                .is_none_or(|route| route.project_id == project.project_id)
                && !state
                    .lifecycle_jobs()
                    .any(|job| job.environment_id == environment_id && !job.presentation_terminal())
                && key.authenticates(
                    correlation,
                    MissionControlCorrelationPurpose::Environment,
                    action,
                    &unfinished_lifecycle_claims(
                        state,
                        registration,
                        project,
                        receipt,
                        owner_user_id,
                    )?,
                    observed_at,
                )?
            {
                selected = Some(AuthorizedEnvironmentChoice {
                    project: project.clone(),
                    environment_id,
                    lifecycle_capability: Some(HubLifecycleCapability::Unfinished(Box::new(
                        receipt.clone(),
                    ))),
                });
            }
        }
        for environment in state.environment_routes().filter(|environment| {
            environment.project_id == project.project_id
                && (!require_ready || state.environment_ready(&environment.environment_id))
        }) {
            let (claims, lifecycle_capability) = match action {
                MissionControlStaticAction::SelectEnvironment => {
                    environment_control_claims(registration, project, environment, owner_user_id)
                        .map(|claims| (claims, None))?
                }
                MissionControlStaticAction::StopEnvironment
                | MissionControlStaticAction::RestartEnvironment
                | MissionControlStaticAction::DeleteEnvironment => {
                    if state.lifecycle_jobs().any(|job| {
                        job.environment_id == environment.environment_id
                            && !job.presentation_terminal()
                    }) {
                        continue;
                    }
                    let capability = runtime_controller_capability
                        .and_then(|snapshot| {
                            controller_capability_for_environment(snapshot, environment)
                        })
                        .cloned();
                    let Some(capability) = capability else {
                        continue;
                    };
                    if (action == MissionControlStaticAction::DeleteEnvironment
                        && !capability.delete_supported)
                        || (runtime_controller_capability.is_some()
                            && action == MissionControlStaticAction::RestartEnvironment
                            && !capability.restart_supported)
                    {
                        continue;
                    }
                    let claims = environment_lifecycle_claims(
                        registration,
                        project,
                        environment,
                        &capability,
                        owner_user_id,
                    )?;
                    (claims, Some(HubLifecycleCapability::Registered(capability)))
                }
                _ => {
                    return Err(radio_error(
                        RadioErrorCode::Authority,
                        false,
                        "Slack Mission Control environment action is invalid",
                    ));
                }
            };
            if !key.authenticates(
                correlation,
                MissionControlCorrelationPurpose::Environment,
                action,
                &claims,
                observed_at,
            )? {
                continue;
            }
            if selected.is_some() {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "Slack Mission Control environment correlation is ambiguous",
                ));
            }
            selected = Some(AuthorizedEnvironmentChoice {
                project: project.clone(),
                environment_id: environment.environment_id.clone(),
                lifecycle_capability,
            });
        }
    }
    selected.ok_or_else(|| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control environment action is stale or unauthorized",
        )
    })
}

#[cfg(unix)]
fn mission_control_static_action(
    action: &ProviderAgentAction,
) -> Result<MissionControlStaticAction, RadioError> {
    match action {
        ProviderAgentAction::Dispatch(InboundAction::Status) => {
            Ok(MissionControlStaticAction::Status)
        }
        ProviderAgentAction::Dispatch(InboundAction::ForkThread) => {
            Ok(MissionControlStaticAction::Fork)
        }
        ProviderAgentAction::Dispatch(InboundAction::ListModels) => {
            Ok(MissionControlStaticAction::Models)
        }
        ProviderAgentAction::Dispatch(InboundAction::ArchiveThread) => {
            Ok(MissionControlStaticAction::Archive)
        }
        _ => Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control action has no static route authority",
        )),
    }
}

#[cfg(unix)]
fn agent_control_claims(
    state: &HubState,
    attachment: &HubProviderAttachment,
    thread: &crate::HubThreadRoute,
) -> Result<Vec<u8>, RadioError> {
    let registration = state
        .provider(&attachment.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Mission Control provider route is missing",
            )
        })?;
    let project = state
        .project(&attachment.project_id)
        .filter(|project| {
            project.provider_registration_id == attachment.provider_registration_id
                && project.conversation_id == attachment.conversation_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Mission Control project route is missing",
            )
        })?;
    let environment = state
        .environment(&attachment.environment_id)
        .filter(|environment| environment.project_id == attachment.project_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Mission Control environment route is stale",
            )
        })?;
    if thread.project_id != attachment.project_id
        || thread.environment_id != attachment.environment_id
        || thread.driver_route_id != attachment.provider_attachment_id
        || attachment.target
            != (HubAttachmentTarget::Attached {
                codex_thread_id: thread.codex_thread_id.clone(),
            })
    {
        return Err(radio_error(
            RadioErrorCode::Binding,
            false,
            "Mission Control attachment route is crossed",
        ));
    }
    serde_json::to_vec(&json!({
        "providerRegistrationId": &registration.provider_registration_id,
        "providerKind": &registration.provider_kind,
        "installationId": &registration.installation_id,
        "tenantId": &registration.tenant_id,
        "applicationId": &registration.application_id,
        "projectId": &project.project_id,
        "projectChannelRegistrationId": &project.project_channel_registration_id,
        "conversationId": &project.conversation_id,
        "ownerUserId": &registration.owner_user_id,
        "environmentId": &environment.environment_id,
        "appServerInstanceId": &environment.app_server_instance_id,
        "providerAttachmentId": &attachment.provider_attachment_id,
        "providerThreadId": &attachment.provider_thread_id,
        "attachmentPrincipalId": &attachment.principal_id,
        "attachmentTarget": &attachment.target,
        "codexThreadId": &thread.codex_thread_id,
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Mission Control route claim cannot be encoded",
        )
    })
}

#[cfg(unix)]
fn authorize_mission_control_agent_control(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    key: &MissionControlCorrelationKey,
    request: &impl ProviderAgentControlSource,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
    let cores = services
        .values()
        .filter(|service| service.has_current_pending_route(state))
        .map(|service| {
            (
                service.provider_attachment_id(),
                service.service.controller().core(),
            )
        })
        .collect::<Vec<_>>();
    authorize_mission_control_agent_control_with_key(state, &cores, key, request, observed_at)
}

#[cfg(unix)]
fn authorize_mission_control_agent_control_with_key(
    state: &HubState,
    cores: &[(&RadioId, &RadioCore)],
    key: &MissionControlCorrelationKey,
    request: &impl ProviderAgentControlSource,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
    let request = request.provider_control();
    let provider_attachment_id =
        if let Some(correlation) = request.action.steer_interaction_correlation_ref() {
            if request.route_correlation.is_some() {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "Slack Mission Control steer contains raw route authority",
                ));
            }
            unique_mission_control_core(cores, |core| {
                core.authorizes_pending_steer_interaction(correlation, observed_at)
            })?
        } else if let Some(correlation) = request.action.interrupt_interaction_correlation_ref() {
            if request.route_correlation.is_some() {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "Slack Mission Control interrupt contains raw route authority",
                ));
            }
            unique_mission_control_core(cores, |core| {
                core.authorizes_pending_interrupt_interaction(correlation, observed_at)
            })?
        } else if let Some((correlation, kind)) = request.action.pending_owner_interaction() {
            if request.route_correlation.is_some() {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "Slack Mission Control pending request contains raw route authority",
                ));
            }
            unique_mission_control_core(cores, |core| {
                if matches!(request.action, ProviderAgentAction::OpenQuestion { .. }) {
                    core.owner_request_launcher(correlation, kind, observed_at)
                } else {
                    core.authorized_pending_owner_interaction(correlation, kind, observed_at)
                }
                .is_some()
            })?
        } else {
            if request.action.is_active_turn_control() {
                return Err(radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "Slack Mission Control active-turn control has no current correlation",
                ));
            }
            let correlation = request.route_correlation.as_ref().ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Slack Mission Control agent action has no route",
                )
            })?;
            let action = mission_control_static_action(&request.action)?;
            let mut selected = None;
            for thread in state.thread_routes() {
                let Some(attachment) = state.provider_attachment(&thread.driver_route_id) else {
                    continue;
                };
                let Ok(claims) = agent_control_claims(state, attachment, thread) else {
                    continue;
                };
                if key.authenticates(
                    correlation,
                    MissionControlCorrelationPurpose::Agent,
                    action,
                    &claims,
                    observed_at,
                )? && selected
                    .replace(attachment.provider_attachment_id.clone())
                    .is_some()
                {
                    return Err(radio_error(
                        RadioErrorCode::Conflict,
                        false,
                        "Slack Mission Control correlation is ambiguous",
                    ));
                }
            }
            selected.ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Authority,
                    false,
                    "Slack Mission Control correlation is stale forged or unauthorized",
                )
            })?
        };
    let attachment = state
        .provider_attachment(&provider_attachment_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack Mission Control agent attachment is not registered",
            )
        })?;
    let registration = state
        .provider(&attachment.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack Mission Control agent provider is not registered",
            )
        })?;
    let provider = registration.identity();
    let project = state
        .project(&attachment.project_id)
        .filter(|project| {
            project.provider_registration_id == registration.provider_registration_id
                && project.conversation_id == attachment.conversation_id
                && project
                    .authorized_principals
                    .contains(&request.owner_user_id)
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Authority,
                false,
                "Slack Mission Control agent project is not authorized for this owner",
            )
        })?;
    if request.provider != provider
        || request.owner_user_id != registration.owner_user_id
        || request.owner_user_id != attachment.principal_id
        || project.provider_registration_id != attachment.provider_registration_id
    {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control agent action is not from the registered owner",
        ));
    }
    let binding = persisted_attachment_binding(state, attachment)?;
    if !state.environment_ready(&attachment.environment_id) {
        return Err(radio_error(
            RadioErrorCode::Binding,
            false,
            "Slack Mission Control agent environment is unavailable",
        ));
    }
    if request.action.is_active_turn_control() {
        let core = cores
            .iter()
            .find_map(|(attachment_id, core)| {
                (*attachment_id == &provider_attachment_id).then_some(*core)
            })
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "Slack Mission Control active-turn service is unavailable",
                )
            })?;
        let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target else {
            return Err(radio_error(
                RadioErrorCode::StaleTurn,
                false,
                "Slack Mission Control active-turn attachment is not attached",
            ));
        };
        let thread = state.thread(codex_thread_id).ok_or_else(|| {
            radio_error(
                RadioErrorCode::StaleTurn,
                false,
                "Slack Mission Control active-turn thread route is unavailable",
            )
        })?;
        if thread.driver_route_id != provider_attachment_id
            || thread.thread_generation != core.thread_generation()
            || thread.radio_fence != binding.radio_fence
            || !core
                .binding()
                .same_route_across_runtime_replacement(&binding)
        {
            return Err(radio_error(
                RadioErrorCode::StaleTurn,
                false,
                "Slack Mission Control active-turn authority changed",
            ));
        }
    }
    Ok(binding)
}

#[cfg(all(unix, test))]
fn authorize_mission_control_agent_control_with_cores(
    state: &HubState,
    cores: &[(&RadioId, &RadioCore)],
    request: &impl ProviderAgentControlSource,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
    authorize_mission_control_agent_control_with_key(
        state,
        cores,
        &MissionControlCorrelationKey::from_bytes([0_u8; 32]),
        request,
        observed_at,
    )
}

#[cfg(unix)]
fn unique_mission_control_core(
    cores: &[(&RadioId, &RadioCore)],
    mut authorizes: impl FnMut(&RadioCore) -> bool,
) -> Result<RadioId, RadioError> {
    let mut matches = cores
        .iter()
        .filter(|(_, core)| authorizes(core))
        .map(|(provider_attachment_id, _)| (*provider_attachment_id).clone());
    let selected = matches.next().ok_or_else(|| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control correlation is stale forged or already consumed",
        )
    })?;
    if matches.next().is_some() {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Slack Mission Control correlation is ambiguous",
        ));
    }
    Ok(selected)
}

#[cfg(unix)]
fn mission_control_snapshot(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    owner_user_id: &RadioId,
    observed_at: &RadioTimestamp,
    runtime_controller_capability: Option<&RuntimeControllerCapabilitySnapshot>,
) -> Result<MissionControlSnapshot, RadioError> {
    let registration = state.provider(provider_registration_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Mission Control provider registration is unavailable",
        )
    })?;
    let mut threads_per_environment = BTreeMap::<RadioId, usize>::new();
    for thread in state.thread_routes() {
        *threads_per_environment
            .entry(thread.environment_id.clone())
            .or_default() += 1;
    }
    let projects = state
        .project_routes()
        .filter(|project| {
            &project.provider_registration_id == provider_registration_id
                && project.authorized_principals.contains(owner_user_id)
        })
        .map(|project| -> Result<MissionControlProject, RadioError> {
            let mut environment_ids = state
                .environment_routes()
                .filter(|environment| environment.project_id == project.project_id)
                .map(|environment| environment.environment_id.clone())
                .collect::<BTreeSet<_>>();
            environment_ids.extend(state.lifecycle_jobs().filter(|job| job.project_id == project.project_id
                && job.action == HubLifecycleAction::Delete && !job.presentation_terminal()).map(|job| job.environment_id.clone()));
            let unfinished = runtime_controller_capability.and_then(|snapshot| snapshot.unfinished_launch.as_ref())
                .filter(|receipt| receipt.project_id.as_str() == project.project_id.as_str());
            if let Some(id) = unfinished.and_then(|receipt| receipt.environment_id.as_ref()) {
                environment_ids.insert(RadioId::new(id.as_str())?);
            }
            let environments = environment_ids
                .into_iter()
                .map(
                    |environment_id| -> Result<MissionControlEnvironment, RadioError> {
                        let unfinished = unfinished.filter(|receipt| receipt.environment_id.as_ref().is_some_and(|id| id.as_str() == environment_id.as_str()));
                        let deleting = state.lifecycle_jobs().find(|job| job.environment_id == environment_id
                            && job.action == HubLifecycleAction::Delete && !job.presentation_terminal());
                        let stop_pending = state.lifecycle_jobs().any(|job| {
                            job.environment_id == environment_id
                                && job.action == HubLifecycleAction::Stop
                                && pending_lifecycle_controller_work_is_authorized(state, job)
                        });
                        let lifecycle_busy = state.lifecycle_jobs().any(|job| {
                            job.environment_id == environment_id && !job.presentation_terminal()
                        });
                        let stopped = state
                            .lifecycle_jobs()
                            .filter(|job| job.environment_id == environment_id)
                            .last()
                            .is_some_and(|job| {
                                matches!(
                                    job.result.as_ref(),
                                    Some(HubLifecycleResult::Controller {
                                        receipt,
                                        ..
                                    }) if receipt.outcome == RuntimeControllerOutcome::StoppedRetained
                                )
                            });
                        let environment_state = if let Some(job) = deleting {
                            if matches!(&job.result, Some(HubLifecycleResult::ClientFailure { .. }))
                                || matches!(&job.result, Some(HubLifecycleResult::Controller { receipt, .. }) if receipt.outcome == RuntimeControllerOutcome::Uncertain) {
                                MissionControlEnvironmentState::DeleteUncertain
                            } else { MissionControlEnvironmentState::DeletePending }
                        } else if stop_pending {
                            MissionControlEnvironmentState::StopPending
                        } else if stopped && !state.environment_ready(&environment_id) {
                            MissionControlEnvironmentState::Stopped
                        } else if unfinished.is_some() || state.environment(&environment_id).is_none()
                            || !state.environment_ready(&environment_id)
                        {
                            MissionControlEnvironmentState::Unavailable
                        } else {
                            MissionControlEnvironmentState::Available
                        };
                        let current_environment = state.environment(&environment_id);
                        let lifecycle_capability = current_environment.and_then(|environment|
                            runtime_controller_capability.and_then(|snapshot|
                                controller_capability_for_environment(snapshot, environment)));
                        let lifecycle_registered = lifecycle_capability.is_some() || unfinished.is_some();
                        let (stop_correlation, restart_correlation, delete_correlation) =
                            match (current_environment, lifecycle_capability) {
                                    (Some(environment), Some(capability))
                                        if !lifecycle_busy => {
                                        let lifecycle_claims = environment_lifecycle_claims(
                                            registration,
                                            project,
                                            environment,
                                                                capability,
                                            owner_user_id,
                                        )?;
                                        let stop = (environment_state
                                            != MissionControlEnvironmentState::Stopped)
                                            .then(|| {
                                                environment_lifecycle_correlation(
                                                    key,
                                                    &lifecycle_claims,
                                                    HubLifecycleAction::Stop,
                                                    observed_at,
                                                )
                                            })
                                            .transpose()?;
                                        let restart = capability
                                            .restart_supported
                                            .then(|| {
                                                environment_lifecycle_correlation(
                                                    key,
                                                    &lifecycle_claims,
                                                    HubLifecycleAction::Restart,
                                                    observed_at,
                                                )
                                            })
                                            .transpose()?;
                                        let delete = capability.delete_supported.then(|| environment_lifecycle_correlation(
                                            key, &lifecycle_claims, HubLifecycleAction::Delete, observed_at)).transpose()?;
                                        (stop, restart, delete)
                                    }
                                    (_, None) if !lifecycle_busy => {
                                        let delete = unfinished
                                            .map(|receipt| {
                                                let claims = unfinished_lifecycle_claims(state, registration, project, receipt, owner_user_id)?;
                                                environment_lifecycle_correlation(key, &claims, HubLifecycleAction::Delete, observed_at)
                                            }).transpose()?;
                                        (None, None, delete)
                                    }
                                    _ => (None, None, None),
                                };
                        Ok(MissionControlEnvironment {
                            is_default: project.default_environment_id.as_ref()
                                == Some(&environment_id),
                            chooser_correlation: if environment_state
                                == MissionControlEnvironmentState::Available
                            {
                                state
                                    .environment(&environment_id)
                                    .map(|environment| {
                                        environment_chooser_correlation(
                                            key,
                                            registration,
                                            project,
                                            environment,
                                            owner_user_id,
                                            observed_at,
                                        )
                                    })
                                    .transpose()?
                            } else {
                                None
                            },
                            lifecycle_registered,
                            stop_correlation,
                            restart_correlation,
                            delete_correlation,
                            environment_id,
                            state: environment_state,
                        })
                    },
                )
                .collect::<Result<Vec<_>, RadioError>>()?;
            let environment_count = environments.len();
            let mut live_environments = BTreeSet::new();
            let mut last_update: Option<RadioTimestamp> = None;
            for attachment in state
                .provider_attachments()
                .filter(|attachment| attachment.project_id == project.project_id)
            {
                if let Some(service) = services.get(&attachment.provider_attachment_id) {
                    live_environments.insert(attachment.environment_id.clone());
                    if let Some(observed_at) = service.mission_control_last_update()
                        && last_update
                            .as_ref()
                            .is_none_or(|current| observed_at.instant() > current.instant())
                    {
                        last_update = Some(observed_at.clone());
                    }
                }
            }
            let mut threads = MissionControlThreadCounts::default();
            let mut agents = Vec::new();
            for thread in state.thread_routes().filter(|thread| {
                thread.project_id == project.project_id
                    && thread.lifecycle == ThreadLifecycle::Active
            }) {
                let service = services.get(&thread.driver_route_id);
                let thread_state = service.map_or(
                    MissionControlThreadState::Unavailable,
                    HubRadioService::mission_control_state,
                );
                threads.record(thread_state);
                let summary = service.and_then(HubRadioService::mission_control_agent);
                let attachment = state
                    .provider_attachment(&thread.driver_route_id)
                    .ok_or_else(|| {
                        radio_error(
                            RadioErrorCode::Binding,
                            false,
                            "Mission Control attachment route is unavailable",
                        )
                    })?;
                let claims = agent_control_claims(state, attachment, thread)?;
                agents.push(MissionControlAgent {
                    status_correlation: key.issue(
                        MissionControlCorrelationPurpose::Agent,
                        MissionControlStaticAction::Status,
                        &claims,
                        observed_at,
                    )?,
                    fork_correlation: key.issue(
                        MissionControlCorrelationPurpose::Agent,
                        MissionControlStaticAction::Fork,
                        &claims,
                        observed_at,
                    )?,
                    models_correlation: key.issue(
                        MissionControlCorrelationPurpose::Agent,
                        MissionControlStaticAction::Models,
                        &claims,
                        observed_at,
                    )?,
                    archive_correlation: key.issue(
                        MissionControlCorrelationPurpose::Agent,
                        MissionControlStaticAction::Archive,
                        &claims,
                        observed_at,
                    )?,
                    steer_interaction_correlation_ref: service.and_then(|service| {
                        service.mission_control_steer_interaction_correlation(observed_at)
                    }),
                    interrupt_interaction_correlation_ref: service.and_then(|service| {
                        service.mission_control_interrupt_interaction_correlation(observed_at)
                    }),
                    pending_request_count: service.map_or(0, |service| {
                        let pending = service.service.controller().core().pending_owner_requests();
                        pending.questions + pending.approvals
                    }),
                    pending_requests: service.filter(|service| {
                        state.environment_ready(&thread.environment_id)
                            && service.has_current_pending_route(state)
                            && service.service.controller().core().thread_generation() == thread.thread_generation
                            && persisted_attachment_binding(state, attachment).is_ok_and(|binding| service.service.controller().core().binding() == &binding)
                    }).map_or_else(Vec::new, |service| service.mission_control_pending_requests(observed_at)),
                    environment_id: thread.environment_id.clone(),
                    codex_thread_id: thread.codex_thread_id.clone(),
                    shared_environment: threads_per_environment
                        .get(&thread.environment_id)
                        .is_some_and(|count| *count > 1),
                    title: summary.as_ref().and_then(|value| value.title.clone()),
                    attention: service.map_or(MissionControlAttention::None, HubRadioService::mission_control_attention),
                    state: match thread_state {
                        MissionControlThreadState::Working => MissionControlAgentState::Working,
                        MissionControlThreadState::Idle => MissionControlAgentState::Idle,
                        MissionControlThreadState::Waiting => MissionControlAgentState::Waiting,
                        MissionControlThreadState::Failed => MissionControlAgentState::Failed,
                        MissionControlThreadState::ReplyReady => MissionControlAgentState::ReplyReady,
                        MissionControlThreadState::Completed => MissionControlAgentState::Completed,
                        MissionControlThreadState::Unavailable => {
                            MissionControlAgentState::Unavailable
                        }
                    },
                    objective: summary.as_ref().and_then(|value| value.objective.clone()),
                    current_step: summary
                        .as_ref()
                        .and_then(|value| value.current_step.clone()),
                    blocker: service.and_then(|route| route.service.history_status()).map(str::to_owned)
                        .or_else(|| summary.as_ref().and_then(|value| value.blocker.clone())),
                    latest: summary.as_ref().and_then(|value| value.latest.clone()),
                    next_step: summary.as_ref().and_then(|value| value.next_step.clone()),
                    model: summary.as_ref().and_then(|value| value.model.clone()),
                    effort: summary.as_ref().and_then(|value| value.effort.clone()),
                    updated_at: summary.and_then(|value| value.updated_at),
                });
            }
            Ok(MissionControlProject {
                project_id: project.project_id.clone(),
                display_name: project
                    .display_name
                    .clone()
                    .unwrap_or_else(|| "Registered project".to_owned()),
                environment_count,
                environments,
                last_update,
                live_session_count: live_environments.len(),
                notification_policy: project.notification_policy,
                show_slack_progress: state.shows_slack_progress(&project.project_id),
                notification_choices: notification_policy_choices(
                    state, registration, project, owner_user_id, key, observed_at,
                )?,
                threads,
                agents,
                blank_tasks: mission_control_blank_tasks(state, services, project),
            })
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    Ok(MissionControlSnapshot {
        radio_enabled: state.mode().enabled(),
        notification_control_revision: state.notification_control_revision(),
        runtime_controller_available: runtime_controller_capability.is_some(),
        projects,
    })
}

#[cfg(unix)]
fn mission_control_blank_tasks(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    project: &HubProjectRoute,
) -> Vec<MissionControlBlankTask> {
    let mut blank = state
        .creation_jobs()
        .filter(|job| job.project_id == project.project_id && state.creation_authority_current(job))
        .map(|job| MissionControlBlankTask {
            destination_id: job.job_id.clone(),
            environment_id: job.environment_id.clone(),
            state: if matches!(
                job.ready_delivery,
                Some(
                    HubCreationReadyDelivery::ReplyAttempted
                        | HubCreationReadyDelivery::Rejected { .. }
                )
            ) {
                MissionControlBlankTaskState::Unavailable
            } else {
                match job.progress {
                    HubCreationProgress::Failed => MissionControlBlankTaskState::Failed,
                    HubCreationProgress::Uncertain => MissionControlBlankTaskState::Unavailable,
                    _ => MissionControlBlankTaskState::Starting,
                }
            },
            detail: creation_progress_text(job),
            updated_at: Some(job.admitted_at.clone()),
        })
        .collect::<Vec<_>>();
    for attachment in state.provider_attachments().filter(|attachment| {
        attachment.project_id == project.project_id
            && matches!(attachment.target, HubAttachmentTarget::Reserved { .. })
            && !state.creation_jobs().any(|job| {
                job.provider_attachment_id.as_ref() == Some(&attachment.provider_attachment_id)
            })
    }) {
        let ready = persisted_attachment_binding(state, attachment).is_ok_and(|binding| {
            services
                .get(&attachment.provider_attachment_id)
                .is_some_and(|service| {
                    service.matches_committed_route(state, &binding, &attachment.principal_id)
                        && service.has_current_pending_route(state)
                })
        });
        let available = state.environment_ready(&attachment.environment_id);
        blank.push(MissionControlBlankTask { destination_id: attachment.provider_attachment_id.clone(), environment_id: Some(attachment.environment_id.clone()),
            state: if ready { MissionControlBlankTaskState::Ready } else if available { MissionControlBlankTaskState::Starting } else { MissionControlBlankTaskState::Unavailable },
            detail: if ready { "Reply in the task thread with your first message." } else if available { "Connecting the environment session. Wait for Ready before sending your first message." } else { "The environment is unavailable. Restore it before sending your first message." }.to_owned(), updated_at: None });
    }
    blank
}

#[cfg(unix)]
fn hub_route_notifications(
    state: &HubState,
    provider_attachment_id: &RadioId,
) -> Result<(ProjectNotificationPolicy, RadioId), RadioError> {
    let attachment = state
        .provider_attachment(provider_attachment_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub notification route has no provider attachment",
            )
        })?;
    let project = state
        .project(&attachment.project_id)
        .filter(|project| {
            project.provider_registration_id == attachment.provider_registration_id
                && project.conversation_id == attachment.conversation_id
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub notification route has no exact project",
            )
        })?;
    let provider = state
        .provider(&attachment.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Hub notification route has no provider registration",
            )
        })?;
    Ok((project.notification_policy, provider.owner_user_id.clone()))
}

#[cfg(unix)]
fn persisted_attachment_binding(
    state: &HubState,
    attachment: &HubProviderAttachment,
) -> Result<RadioBinding, RadioError> {
    persisted_attachment_binding_with_readiness(state, attachment, true)
}

#[cfg(unix)]
fn persisted_attachment_binding_with_readiness(
    state: &HubState,
    attachment: &HubProviderAttachment,
    require_ready: bool,
) -> Result<RadioBinding, RadioError> {
    let registration = state
        .provider(&attachment.provider_registration_id)
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "persisted Slack attachment provider is missing",
            )
        })?;
    let candidate = ProviderRouteCandidate {
        provider: registration.identity(),
        owner_user_id: attachment.principal_id.clone(),
        conversation_id: attachment.conversation_id.clone(),
        provider_thread_id: attachment.provider_thread_id.clone(),
        is_new_root: false,
    };
    binding_for_attachment_with_readiness(
        state,
        &registration.provider_registration_id,
        &candidate,
        attachment,
        require_ready,
    )
}

#[cfg(unix)]
fn reconcile_persisted_hub_thread(
    state: &mut HubState,
    store: &dyn HubStateAccess,
    state_root: &Path,
    provider_attachment_id: &RadioId,
) -> Result<(), RadioError> {
    let controller_state = RadioStateStore::open(
        state_root
            .join("controllers")
            .join(provider_attachment_id.as_str())
            .join("state"),
    )?;
    let Some(mut core) = controller_state.read()? else {
        return Ok(());
    };
    if creation_owns_attachment(state, provider_attachment_id) && !core.is_unused_reservation() {
        return Err(radio_error(
            RadioErrorCode::Integrity,
            false,
            "unsettled creation cannot adopt persisted task work",
        ));
    }
    let attachment = state
        .provider_attachment(provider_attachment_id)
        .cloned()
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "persisted Radio controller has no Hub attachment",
            )
        })?;
    let expected_binding = persisted_attachment_binding_with_readiness(state, &attachment, false)?;
    if reconcile_persisted_core_tombstone(state, &attachment, &expected_binding, &mut core)? {
        controller_state.write(&core)?;
    }
    finalize_hub_thread(
        state,
        store,
        provider_attachment_id,
        core.binding(),
        core.thread_generation(),
    )
}

#[cfg(unix)]
fn reconcile_persisted_core_tombstone(
    state: &HubState,
    attachment: &HubProviderAttachment,
    expected_binding: &RadioBinding,
    core: &mut RadioCore,
) -> Result<bool, RadioError> {
    let HubAttachmentTarget::Attached { codex_thread_id } = &attachment.target else {
        return Ok(false);
    };
    if core
        .binding()
        .codex_thread_ref
        .as_ref()
        .map(OpaqueRef::as_str)
        != Some(codex_thread_id.as_str())
    {
        return Ok(false);
    }
    if !core
        .binding()
        .same_route_across_runtime_replacement(expected_binding)
    {
        return Err(radio_error(
            RadioErrorCode::PlanDrift,
            false,
            "Hub tombstone does not match its persisted Radio route",
        ));
    }
    let route = state.thread(codex_thread_id).ok_or_else(|| {
        radio_error(
            RadioErrorCode::Binding,
            false,
            "Hub Radio attachment has no Codex thread route",
        )
    })?;
    if !route.lifecycle.is_terminal()
        || (route.thread_generation <= core.thread_generation()
            && route.lifecycle <= core.thread_lifecycle())
    {
        return Ok(false);
    }
    if route.thread_generation < core.thread_generation() {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Hub thread tombstone is behind persisted Radio state",
        ));
    }
    if route.thread_generation == core.thread_generation() {
        core.apply_thread_tombstone(route.lifecycle, route.thread_generation)
    } else {
        core.initialize_thread_tombstone(route.lifecycle, route.thread_generation)?;
        Ok(true)
    }
}

#[cfg(unix)]
fn current_radio_timestamp() -> Result<RadioTimestamp, RadioError> {
    RadioTimestamp::new(jiff::Timestamp::now().to_string())
}

#[cfg(unix)]
fn app_home_revision(
    snapshot: &MissionControlSnapshot,
    view: &MissionControlViewState,
    observed_at: &RadioTimestamp,
    task_links: &[MissionControlTaskLink<'_>],
    blank_task_links: &[MissionControlBlankTaskLink<'_>],
) -> Result<Digest, RadioError> {
    let snapshot_revision = mission_control_revision(snapshot)?;
    Digest::of_json(&json!({
        "snapshotRevision": snapshot_revision,
        "blankTaskLinks": blank_task_links.iter().map(|link| json!({"project": link.project_id, "destination": link.destination_id, "url": link.url})).collect::<Vec<_>>(),
        "taskLinks": task_links.iter().map(|link| json!({
            "project": link.project_id, "thread": link.codex_thread_id, "url": link.url,
        })).collect::<Vec<_>>(),
        "view": view,
        "correlationRefreshEpoch": mission_control_correlation_refresh_epoch(observed_at),
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Integrity,
            false,
            "Mission Control projection revision cannot be canonicalized",
        )
    })
}

#[cfg(unix)]
fn mission_control_navigation_claims(
    provider_registration_id: &RadioId,
    owner_user_id: &RadioId,
    source: MissionControlNavigationIntent<'_>,
    target: MissionControlNavigationIntent<'_>,
) -> Result<Vec<u8>, RadioError> {
    serde_json::to_vec(&json!({
        "kind": "spacesuit-mission-control-navigation-v1",
        "providerRegistrationId": provider_registration_id,
        "ownerUserId": owner_user_id,
        "source": source,
        "target": target,
    }))
    .map_err(|_| {
        radio_error(
            RadioErrorCode::Authority,
            false,
            "Mission Control navigation claim cannot be encoded",
        )
    })
}

#[cfg(unix)]
fn mission_control_conversation_attachment<'a>(
    state: &'a HubState,
    provider_registration_id: &RadioId,
    view: &MissionControlViewState,
) -> Option<&'a HubProviderAttachment> {
    let MissionControlViewState::Thread {
        project_id,
        codex_thread_id,
        ..
    } = view
    else {
        return None;
    };
    let provider = state.provider(provider_registration_id)?;
    let thread = state.thread(codex_thread_id).filter(|thread| {
        thread.project_id == *project_id && thread.lifecycle == ThreadLifecycle::Active
    })?;
    let attachment = state
        .provider_attachment(&thread.driver_route_id)
        .filter(|attachment| {
            attachment.provider_registration_id == *provider_registration_id
                && attachment.principal_id == provider.owner_user_id
        })?;
    // Validate the current generation and full attachment route, not a label.
    agent_control_claims(state, attachment, thread).ok()?;
    Some(attachment)
}

#[cfg(unix)]
fn mission_control_visible_attachments<'a>(
    state: &'a HubState,
    snapshot: &MissionControlSnapshot,
    provider_registration_id: &RadioId,
    view: &MissionControlViewState,
) -> Result<Vec<&'a HubProviderAttachment>, RadioError> {
    let mut attachments = visible_mission_control_tasks(snapshot, &view.intent())?
        .into_iter()
        .filter_map(|(project, task)| {
            mission_control_conversation_attachment(
                state,
                provider_registration_id,
                &MissionControlViewState::Thread {
                    project_id: project.project_id.clone(),
                    codex_thread_id: task.codex_thread_id.clone(),
                    request_page: 0,
                },
            )
        })
        .collect::<Vec<_>>();
    attachments.extend(
        visible_mission_control_blank_tasks(snapshot, &view.intent())?
            .into_iter()
            .filter_map(|(project, blank)| {
                state
                    .provider_attachment(&blank.destination_id)
                    .filter(|attachment| {
                        attachment.project_id == project.project_id
                            && &attachment.provider_registration_id == provider_registration_id
                            && matches!(attachment.target, HubAttachmentTarget::Reserved { .. })
                    })
            }),
    );
    Ok(attachments)
}

#[cfg(unix)]
fn render_current_mission_control_view(
    snapshot: &MissionControlSnapshot,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    owner_user_id: &RadioId,
    view: &MissionControlViewState,
    observed_at: &RadioTimestamp,
    conversation_links: &MissionControlConversationLink,
) -> Result<serde_json::Value, RadioError> {
    let task_links = conversation_links.links();
    let blank_task_links = conversation_links.blank_links();
    let source = view.intent();
    let intents = mission_control_navigation_intents(snapshot, source.clone())?;
    let navigation = intents
        .iter()
        .cloned()
        .map(|target| {
            Ok(MissionControlNavigation {
                intent: target.clone(),
                opaque_value: key.issue(
                    MissionControlCorrelationPurpose::Navigation,
                    MissionControlStaticAction::Navigate,
                    &mission_control_navigation_claims(
                        provider_registration_id,
                        owner_user_id,
                        source.clone(),
                        target,
                    )?,
                    observed_at,
                )?,
            })
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    let creation_project = match view {
        MissionControlViewState::Project { project_id, .. }
        | MissionControlViewState::Thread { project_id, .. } => Some(project_id),
        _ => None,
    };
    let new_task_correlation = snapshot
        .radio_enabled
        .then(|| {
            key.issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::OpenCreation,
                &creation_launcher_claims(
                    provider_registration_id,
                    owner_user_id,
                    creation_project,
                )?,
                observed_at,
            )
        })
        .transpose()?;
    render_slack_app_home(
        snapshot,
        MissionControlView {
            intent: source.clone(),
            navigation: &navigation,
            conversation_url: task_links.iter().find(|link| matches!(&source,
                MissionControlNavigationIntent::Thread { project_id, codex_thread_id, .. }
                    if *project_id == link.project_id && *codex_thread_id == link.codex_thread_id
            )).map(|link| link.url),
            observed_at,
            task_links: &task_links,
            blank_task_links: &blank_task_links,
            new_task_correlation: new_task_correlation.as_ref(),
        },
    )
}

#[cfg(unix)]
fn live_retry_delay(error: &RadioError) -> Duration {
    Duration::from_secs(
        error
            .retry_after_seconds()
            .unwrap_or(if error.retryable { 5 } else { 30 })
            .max(1),
    )
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentAvailabilityBody {
    project_id: RadioId,
    environment_id: RadioId,
    expected_route_generation: u64,
    expected_environment_generation: u64,
    // Controller effects can confirm the fence of their own admitted Hub job.
    // Native callers without such a job retain ordinary conflict checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    runtime_request_id: Option<RadioId>,
}

#[cfg(unix)]
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct EnvironmentUnregisterBody {
    project_id: RadioId,
    environment_id: RadioId,
    expected_route_generation: Option<u64>,
    expected_environment_generation: u64,
    expected_credential_ref: RadioId,
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
struct HubEnvironmentCleanup {
    request: EnvironmentUnregisterBody,
    attachment_ids: Vec<RadioId>,
    fail_stop_on_error: bool,
}

#[cfg(unix)]
trait HubStateAccess: Send {
    fn root(&self) -> &Path;
    fn read(&self) -> Result<Option<HubState>, RadioError>;
    fn write(&self, state: &HubState) -> Result<(), RadioError>;
}

#[cfg(unix)]
impl HubStateAccess for HubStateStore {
    fn root(&self) -> &Path {
        self.root()
    }

    fn read(&self) -> Result<Option<HubState>, RadioError> {
        self.read()
    }

    fn write(&self, state: &HubState) -> Result<(), RadioError> {
        self.write(state)
    }
}

#[cfg(unix)]
impl<T: HubStateAccess + ?Sized> HubStateAccess for Box<T> {
    fn root(&self) -> &Path {
        (**self).root()
    }

    fn read(&self) -> Result<Option<HubState>, RadioError> {
        (**self).read()
    }

    fn write(&self, state: &HubState) -> Result<(), RadioError> {
        (**self).write(state)
    }
}

#[cfg(unix)]
enum HubStateRequest {
    Read {
        response: SyncSender<Result<(HubState, u64), RadioError>>,
    },
    Commit {
        expected: Box<HubState>,
        next: Box<HubState>,
        response: SyncSender<Result<u64, RadioError>>,
    },
}

#[cfg(unix)]
struct HubCleanupResult {
    cleanup: HubEnvironmentCleanup,
    result: Result<(), HubRuntimeError>,
}

#[cfg(unix)]
enum HubOwnerEvent {
    Admin(AdminConnection),
    State(HubStateRequest),
    Cleanup(HubCleanupResult),
    ListenerFailed,
}

#[cfg(unix)]
struct PendingHubCleanup {
    stream: AdminConnection,
    cleanup: HubEnvironmentCleanup,
}

#[cfg(unix)]
struct HubCoreStateClient {
    root: PathBuf,
    requests: SyncSender<HubOwnerEvent>,
    expected: RefCell<Option<HubState>>,
}

#[cfg(unix)]
impl HubCoreStateClient {
    fn new(root: PathBuf, requests: SyncSender<HubOwnerEvent>) -> Self {
        Self {
            root,
            requests,
            expected: RefCell::new(None),
        }
    }

    fn request<T>(
        &self,
        build: impl FnOnce(SyncSender<Result<T, RadioError>>) -> HubStateRequest,
    ) -> Result<T, RadioError> {
        let (sender, receiver) = mpsc::sync_channel(1);
        self.requests
            .send(HubOwnerEvent::State(build(sender)))
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "Hub state owner is unavailable",
                )
            })?;
        receiver.recv().map_err(|_| {
            radio_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                "Hub state owner stopped before replying",
            )
        })?
    }
}

#[cfg(unix)]
impl HubStateAccess for HubCoreStateClient {
    fn root(&self) -> &Path {
        &self.root
    }

    fn read(&self) -> Result<Option<HubState>, RadioError> {
        let (state, _) = self.request(|response| HubStateRequest::Read { response })?;
        *self.expected.borrow_mut() = Some(state.clone());
        Ok(Some(state))
    }

    fn write(&self, state: &HubState) -> Result<(), RadioError> {
        let expected = self.expected.borrow().clone().ok_or_else(|| {
            radio_error(
                RadioErrorCode::InvalidState,
                false,
                "Hub live state has no owner snapshot",
            )
        })?;
        self.request(|response| HubStateRequest::Commit {
            expected: Box::new(expected),
            next: Box::new(state.clone()),
            response,
        })?;
        *self.expected.borrow_mut() = Some(state.clone());
        Ok(())
    }
}

#[cfg(unix)]
struct HubRuntime {
    _owner_lease: Option<HubOwnerLease>,
    state: HubState,
    store: Box<dyn HubStateAccess>,
    state_root: PathBuf,
    secrets: HubSecretStore,
    ssh_credentials: HubSshCredentialStore,
    mission_control_correlations: MissionControlCorrelationKey,
    pending_display_budget: Arc<PendingDisplayBudget>,
}

#[cfg(unix)]
impl HubRuntime {
    fn register_setup_connection(
        &mut self,
        setup: &HubProjectSetup,
        connection: &mut SlackConnection,
    ) -> Result<HubProviderRegistration, RadioError> {
        let identity = connection.observed_provider_identity()?;
        connection.accepted_capabilities(&identity)?;
        let mut next = self.state.clone();
        let provider = next.reconcile_setup_provider(&setup.project_id, &identity)?;
        self.secrets
            .copy_slack(&setup.credential_ref, &provider.credential_ref)
            .map_err(|_| {
                radio_error(
                    RadioErrorCode::Storage,
                    true,
                    "Slack credential reconciliation failed",
                )
            })?;
        self.store.write(&next)?;
        self.state = next;
        Ok(provider)
    }

    fn open(config: &HubConfig) -> Result<Self, HubRuntimeError> {
        ensure_private_directory(&config.state_root)?;
        ensure_private_directory(&config.secrets_root)?;
        let store = HubStateStore::open(&config.state_root)?;
        let owner_lease = store.acquire_owner_lease()?;
        let state = match store.read()? {
            Some(state) => state,
            None => {
                let state = HubState::new();
                store.write(&state)?;
                state
            }
        };
        harden_state_files(&config.state_root)?;
        let ssh_credentials = HubSshCredentialStore::open(&config.secrets_root)?;
        let mission_control_correlations =
            load_or_create_mission_control_correlation_key(&config.secrets_root)?;
        Ok(Self {
            _owner_lease: Some(owner_lease),
            state,
            store: Box::new(store),
            state_root: config.state_root.clone(),
            secrets: HubSecretStore(config.secrets_root.clone()),
            ssh_credentials,
            mission_control_correlations,
            pending_display_budget: PendingDisplayBudget::new(),
        })
    }

    fn open_live(
        config: &HubConfig,
        state_client: HubCoreStateClient,
    ) -> Result<Self, HubRuntimeError> {
        let state = state_client
            .read()?
            .ok_or_else(|| HubRuntimeError::new("HUB_STORAGE", "Hub owner has no durable state"))?;
        let ssh_credentials = HubSshCredentialStore::open(&config.secrets_root)?;
        let mission_control_correlations =
            load_or_create_mission_control_correlation_key(&config.secrets_root)?;
        Ok(Self {
            _owner_lease: None,
            state,
            store: Box::new(state_client),
            state_root: config.state_root.clone(),
            secrets: HubSecretStore(config.secrets_root.clone()),
            ssh_credentials,
            mission_control_correlations,
            pending_display_budget: PendingDisplayBudget::new(),
        })
    }

    fn commit(&mut self, next: HubState) -> Result<(), RadioError> {
        self.store.write(&next)?;
        self.state = next;
        Ok(())
    }

    fn change_notification_policy(
        &mut self,
        provider_registration_id: &RadioId,
        request: &ProviderNotificationRequest,
        observed_at: &RadioTimestamp,
    ) -> Result<RadioId, RadioError> {
        let (project_id, selection) = authorize_mission_control_notification_policy(
            &self.state,
            &self.mission_control_correlations,
            provider_registration_id,
            request,
            observed_at,
        )?;
        let mut next = self.state.clone();
        next.set_project_preference(&project_id, selection)?;
        // Even an unchanged selection validates the expected complete state at
        // the owner. Its notification revision and policy remain unchanged.
        self.commit(next)?;
        Ok(project_id)
    }

    fn status(&self) -> Result<HubStatus, HubRuntimeError> {
        if self.store.read()?.as_ref() != Some(&self.state) {
            return Err(HubRuntimeError::new(
                "HUB_STORAGE",
                "Hub durable state is unavailable or inconsistent",
            ));
        }
        let mode = self.state.mode();
        Ok(HubStatus {
            ready: true,
            enabled: mode.enabled(),
            panic_locked: mode.panic_locked(),
            provider_count: self.state.provider_count(),
            project_count: self.state.project_count(),
            environment_count: self.state.environment_count(),
            thread_count: self.state.thread_count(),
            attachment_count: self.state.attachment_count(),
            outbox_count: self.state.outbox_count(),
        })
    }

    fn begin_environment_unregister(
        &mut self,
        body: &[u8],
    ) -> Result<HubEnvironmentCleanup, HubRuntimeError> {
        let request: EnvironmentUnregisterBody = decode_body(body)?;
        if request.expected_environment_generation == 0 {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "environment generation cannot be zero",
            ));
        }
        let mut next = self.state.clone();
        let attachment_ids = next
            .provider_attachments()
            .filter(|attachment| attachment.environment_id == request.environment_id)
            .map(|attachment| attachment.provider_attachment_id.clone())
            .collect::<Vec<_>>();
        if let Some(route) = next.environment(&request.environment_id)
            && (route.environment_generation != request.expected_environment_generation
                || request.expected_route_generation != Some(route.route_generation)
                || route.session.credential_ref != request.expected_credential_ref
                || next.environment_ready(&request.environment_id))
        {
            return Err(HubRuntimeError::new(
                "HUB_CONFLICT",
                "environment route must be exact and unavailable before removal",
            ));
        }
        let fail_stop_on_error = next.environment(&request.environment_id).is_some();
        if fail_stop_on_error
            && let Some(expected_route_generation) = request.expected_route_generation
            && next.begin_environment_cleanup(
                &request.project_id,
                &request.environment_id,
                expected_route_generation,
                &request.expected_credential_ref,
            )?
        {
            self.store.write(&next)?;
            self.state = next.clone();
            harden_state_files(&self.state_root)?;
        }
        let mut validated = next;
        validated.unregister_environment(
            &request.project_id,
            &request.environment_id,
            request.expected_route_generation,
            &request.expected_credential_ref,
        )?;
        Ok(HubEnvironmentCleanup {
            request,
            attachment_ids,
            fail_stop_on_error,
        })
    }

    /// Consume the Controller's existing public connection facts. Private
    /// session credentials remain in this Hub; creation alone is not Ready.
    fn bind_created_environment(
        &mut self,
        next: &mut HubState,
        receipt: &RuntimeControllerRemoteReceipt,
        session_name: Option<spacesuit_core::environment::EnvironmentInstanceId>,
    ) -> Result<(), RadioError> {
        use spacesuit_core::runtime_control::FreshOutcome;
        let RuntimeControllerRemoteReceipt::Fresh(receipt) = receipt else {
            return Ok(());
        };
        if receipt.outcome != FreshOutcome::Created {
            return Ok(());
        }
        let malformed = || {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "created environment connection facts are incomplete",
            )
        };
        let environment_id = RadioId::new(
            receipt
                .environment_id
                .as_ref()
                .ok_or_else(malformed)?
                .as_str()
                .to_owned(),
        )?;
        let project_id = RadioId::new(receipt.project_id.as_str().to_owned())?;
        let environment_generation = receipt.environment_generation.ok_or_else(malformed)?;
        let process_generation = receipt
            .app_server_process_generation
            .ok_or_else(malformed)?;
        let facts = receipt.connection.as_ref().ok_or_else(malformed)?;
        let previous = next.environment(&environment_id).cloned();
        if let Some(route) = &previous {
            if route.project_id != project_id {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "created environment belongs to another project",
                ));
            }
            if route.environment_generation == environment_generation
                && route.app_server_process_generation == process_generation
                && route.plan_fingerprint == facts.plan_fingerprint
                && route.session.host.as_str() == facts.ssh_host
                && route.session.port == facts.ssh_port
                && route.session.user.as_str() == facts.ssh_user.as_str()
                && session_name
                    .as_ref()
                    .is_none_or(|name| route.session_name.as_ref() == Some(name))
            {
                return next.bind_environment(Some(route.route_generation), route.clone());
            }
        }
        let credential_ref = RadioId::new(format!(
            "environment-{environment_id}-generation-{environment_generation}"
        ))?;
        let (returned_ref, key) = self
            .ssh_credentials
            .prepare_identity(&credential_ref, true)?;
        if returned_ref != credential_ref
            || facts.session_public_key.as_deref() != Some(key.as_str())
        {
            return Err(radio_error(
                RadioErrorCode::Binding,
                false,
                "created environment session identity differs from the Hub identity",
            ));
        }
        let host = RadioId::new(facts.ssh_host.clone())?;
        self.ssh_credentials.install_known_host(
            &credential_ref,
            &host,
            facts.ssh_port,
            &facts.ssh_host_public_key,
        )?;
        self.ssh_credentials.ensure_complete(&credential_ref)?;
        let expected = previous.as_ref().map(|route| route.route_generation);
        let route_generation = expected.unwrap_or(0).checked_add(1).ok_or_else(malformed)?;
        next.bind_environment(
            expected,
            HubEnvironmentRoute {
                project_id,
                environment_id: environment_id.clone(),
                session_name: session_name.or_else(|| {
                    previous
                        .as_ref()
                        .and_then(|route| route.session_name.clone())
                }),
                route_generation,
                environment_generation,
                app_server_instance_id: RadioId::new(format!("app-server-{environment_id}"))?,
                app_server_process_generation: process_generation,
                plan_fingerprint: facts.plan_fingerprint.clone(),
                driver_compatibility: crate::accepted_driver_compatibility(
                    &facts.codex_release,
                    &facts.codex_digest,
                    match facts.architecture {
                        spacesuit_core::operations::TargetArchitecture::Amd64 => {
                            crate::DriverArchitecture::LinuxAmd64
                        }
                        spacesuit_core::operations::TargetArchitecture::Arm64 => {
                            crate::DriverArchitecture::LinuxArm64
                        }
                    },
                )?,
                session: HubEnvironmentSessionRoute {
                    host,
                    port: facts.ssh_port,
                    user: RadioId::new(facts.ssh_user.as_str().to_owned())?,
                    credential_ref,
                },
            },
        )
    }

    fn finish_environment_unregister(
        &mut self,
        cleanup: &HubEnvironmentCleanup,
    ) -> Result<(), HubRuntimeError> {
        let request = &cleanup.request;
        let result = (|| {
            let mut next = self.state.clone();
            next.unregister_environment(
                &request.project_id,
                &request.environment_id,
                request.expected_route_generation,
                &request.expected_credential_ref,
            )?;
            self.store.write(&next)?;
            self.state = next;
            harden_state_files(&self.state_root)
        })();
        result.map_err(|error: HubRuntimeError| {
            if cleanup.fail_stop_on_error {
                error.fail_stop()
            } else {
                error
            }
        })
    }

    fn record_project_setup_failure(
        &mut self,
        project: &RadioId,
        failure: &RadioError,
    ) -> Result<(), RadioError> {
        let failure = match failure.code {
            RadioErrorCode::ProviderUnauthorized => HubProjectSetupFailure::Credentials,
            RadioErrorCode::Authority | RadioErrorCode::Identity => {
                HubProjectSetupFailure::Authority
            }
            RadioErrorCode::QueueFull => HubProjectSetupFailure::Capacity,
            _ => HubProjectSetupFailure::Channel,
        };
        let mut next = self.state.clone();
        next.fail_project_setup(project, failure);
        self.store.write(&next)?;
        self.state = next;
        Ok(())
    }

    fn apply(
        &mut self,
        action: AdminAction,
        body: &[u8],
    ) -> Result<(HubAdminResult, bool, bool), HubRuntimeError> {
        if body.len() > MAX_HUB_ADMIN_BODY_BYTES {
            return Err(HubRuntimeError::new(
                "HUB_LIMIT",
                "Hub admin body exceeds its bound",
            ));
        }
        if action.expects_body() == body.is_empty() {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "Hub admin body does not match the action",
            ));
        }
        if matches!(action, AdminAction::Status) {
            return Ok((
                HubAdminResult::Status {
                    status: self.status()?,
                },
                false,
                false,
            ));
        }
        if matches!(action, AdminAction::Shutdown) {
            return Ok((accepted(action), true, false));
        }
        if matches!(action, AdminAction::InstallSlackCredentials) {
            let credentials: SlackCredentialBody = decode_body(body)?;
            SlackCredentials::new(credentials.app_token.clone(), credentials.bot_token.clone())?;
            let changed = self.secrets.install_slack(&credentials)?;
            return Ok((accepted(action), false, changed));
        }
        if matches!(action, AdminAction::EnsureEnvironmentCredential) {
            let request: EnvironmentCredentialBody = decode_body(body)?;
            let retained = request.retained
                || self
                    .state
                    .environment_routes()
                    .any(|route| route.session.credential_ref == request.credential_ref);
            let (mut credential_ref, mut public_key) = self
                .ssh_credentials
                .prepare_identity(&request.credential_ref, retained)?;
            if let Some(host) = request.known_host {
                match self.ssh_credentials.install_known_host(
                    &credential_ref,
                    &host.host,
                    host.port,
                    &host.host_public_key,
                ) {
                    Ok(()) => {}
                    Err(error) if error.code == RadioErrorCode::Conflict => {
                        credential_ref =
                            crate::environment_credential_replacement_ref(&credential_ref)?;
                        public_key = self.ssh_credentials.ensure_identity(&credential_ref)?;
                        self.ssh_credentials.install_known_host(
                            &credential_ref,
                            &host.host,
                            host.port,
                            &host.host_public_key,
                        )?;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            return Ok((
                HubAdminResult::EnvironmentCredential {
                    credential_ref,
                    public_key,
                },
                false,
                false,
            ));
        }
        if matches!(action, AdminAction::RetireEnvironmentCredential) {
            let request: EnvironmentCredentialRetirementBody = decode_body(body)?;
            let exact_route =
                self.state
                    .environment(&request.environment_id)
                    .is_some_and(|route| {
                        route.project_id == request.project_id
                            && route.route_generation == request.expected_route_generation
                            && route.environment_generation
                                == request.expected_environment_generation
                            && route.session.credential_ref == request.active_credential_ref
                    });
            let retired_is_unreferenced =
                request.retired_credential_ref != request.active_credential_ref
                    && !self.state.environment_routes().any(|route| {
                        route.session.credential_ref == request.retired_credential_ref
                    });
            if !exact_route || !retired_is_unreferenced {
                return Err(HubRuntimeError::new(
                    "HUB_CONFLICT",
                    "retired environment credential is stale or still referenced",
                ));
            }
            self.ssh_credentials
                .remove_identity(&request.retired_credential_ref)?;
            return Ok((accepted(action), false, false));
        }
        if matches!(action, AdminAction::UnregisterEnvironment) {
            let cleanup = self.begin_environment_unregister(body)?;
            perform_environment_cleanup(&self.state_root, &self.secrets.0, &cleanup).map_err(
                |error| {
                    if cleanup.fail_stop_on_error {
                        error.fail_stop()
                    } else {
                        error
                    }
                },
            )?;
            self.finish_environment_unregister(&cleanup)?;
            return Ok((accepted(action), false, false));
        }
        if matches!(action, AdminAction::InstallEnvironmentKnownHost) {
            let request: EnvironmentKnownHostBody = decode_body(body)?;
            self.ssh_credentials.install_known_host(
                &request.credential_ref,
                &request.host,
                request.port,
                &request.host_public_key,
            )?;
            return Ok((accepted(action), false, false));
        }
        if matches!(action, AdminAction::GetEnvironment) {
            let request: EnvironmentIdBody = decode_body(body)?;
            return Ok((
                HubAdminResult::EnvironmentRoute {
                    route: self
                        .state
                        .environment(&request.environment_id)
                        .cloned()
                        .map(Box::new),
                },
                false,
                false,
            ));
        }
        if matches!(action, AdminAction::GetProjectSetup) {
            let request: ProjectIdBody = decode_body(body)?;
            return Ok((
                HubAdminResult::ProjectSetup {
                    setup: self
                        .state
                        .project_setup(&request.project_id)
                        .cloned()
                        .map(Box::new),
                },
                false,
                false,
            ));
        }
        if matches!(action, AdminAction::EnsureProjectSetup) {
            let request: ProjectSetupBody = decode_body(body)?;
            if !self.secrets.contains(&request.credential_ref)? {
                return Err(HubRuntimeError::new(
                    "HUB_CREDENTIAL",
                    "configured Slack credential is not installed",
                ));
            }
            let mut next = self.state.clone();
            next.request_project_setup(
                request.project_id.clone(),
                request.credential_ref,
                request.owner_user_id,
                request.channel_name.as_deref(),
            )?;
            self.store.write(&next)?;
            self.state = next;
            return Ok((
                HubAdminResult::ProjectSetup {
                    setup: self
                        .state
                        .project_setup(&request.project_id)
                        .cloned()
                        .map(Box::new),
                },
                false,
                true,
            ));
        }
        if matches!(
            action,
            AdminAction::ConfigureCollaboration | AdminAction::GetCollaboration
        ) {
            let project_id = if matches!(action, AdminAction::ConfigureCollaboration) {
                let request: crate::CollaborationRegistration = decode_body(body)?;
                let project_id = request.project_id.clone();
                let mut next = self.state.clone();
                next.configure_collaboration(request)?;
                self.commit(next)?;
                project_id
            } else {
                decode_body::<ProjectIdBody>(body)?.project_id
            };
            let metadata = self.state.collaboration();
            let project = metadata.and_then(|m| m.projects.get(&project_id));
            let enabled = self.state.mode().enabled()
                && self.state.project(&project_id).is_some()
                && project.is_some_and(|p| p.configuration.enabled);
            let generation = project.map_or(0, |p| p.generation);
            let ready_environments = metadata.map_or(0, |m| {
                m.environments
                    .values()
                    .filter(|e| {
                        e.project_id == project_id
                            && e.ready
                            && e.configuration_generation == generation
                            && enabled
                            && self.state.environment_ready(&e.environment_id)
                    })
                    .count()
            });
            let cleanup_pending = metadata.map_or(0, |m| {
                m.environments
                    .values()
                    .filter(|e| e.project_id == project_id && e.cleanup_pending)
                    .count()
            }) + usize::from(project.is_some_and(|p| p.cleanup_pending));
            return Ok((
                HubAdminResult::Collaboration {
                    radio_enabled: self.state.mode().enabled(),
                    generation,
                    enabled,
                    ready_environments,
                    cleanup_pending,
                    pending_files: metadata.map_or(0, |m| {
                        m.files
                            .iter()
                            .filter(|f| f.project_id == project_id)
                            .count()
                    }),
                    binding_ready: project.is_some_and(|p| p.binding.is_some()),
                    setup_phase: project.and_then(|p| p.setup.as_ref().map(|s| s.phase)),
                    reconciliation_pending: project.is_some_and(|p| p.reconciliation.pending),
                    reconciliation_pages: project.map_or(0, |p| p.reconciliation.pages_completed),
                    failure: project.and_then(|p| {
                        p.setup
                            .as_ref()
                            .and_then(|s| s.failure)
                            .or(p.reconciliation.failure)
                    }),
                    unsupported_retained_state: metadata.is_some_and(|m| !m.supported()),
                    worker_running: metadata.is_some_and(|m| m.worker_release.is_some()),
                },
                false,
                false,
            ));
        }
        let mut next = self.state.clone();
        match action {
            AdminAction::SetCollaborationPayload => {
                next.set_collaboration_payload(decode_body(body)?)?;
            }
            AdminAction::Enable => next.local_enable(),
            AdminAction::EnableForLaunch => next.enable_for_launch()?,
            AdminAction::Disable => next.local_disable(),
            AdminAction::Panic => next.local_panic(),
            AdminAction::RegisterProvider => {
                let registration: HubProviderRegistration = decode_body(body)?;
                if !self.secrets.contains(&registration.credential_ref)? {
                    return Err(HubRuntimeError::new(
                        "HUB_CREDENTIAL",
                        "provider credential is not installed",
                    ));
                }
                if next
                    .provider(&registration.provider_registration_id)
                    .is_none_or(|current| current != &registration)
                {
                    next.register_provider(registration)?;
                }
            }
            AdminAction::RegisterProjectChannel => {
                let route = decode_body::<HubProjectRoute>(body)?;
                if next
                    .project(&route.project_id)
                    .is_none_or(|current| current != &route)
                {
                    next.register_project(route)?;
                }
            }
            AdminAction::SetProjectNotificationPolicy => {
                let request: ProjectNotificationPolicyBody = decode_body(body)?;
                next.set_notification_policy(&request.project_id, request.policy)?;
            }
            AdminAction::RegisterCollaborationEnvironment => {
                next.register_collaboration_environment(decode_body(body)?)?;
            }
            AdminAction::DetachProjectChannel => {
                let request: ProjectIdBody = decode_body(body)?;
                next.detach_project(&request.project_id)?;
            }
            AdminAction::RegisterEnvironment => {
                match decode_body::<EnvironmentRegistrationBody>(body)? {
                    EnvironmentRegistrationBody::Native(request) => {
                        self.ssh_credentials
                            .ensure_complete(&request.route.session.credential_ref)?;
                        next.bind_environment(request.expected_route_generation, request.route)?;
                    }
                    EnvironmentRegistrationBody::Runtime(request) => {
                        let receipt =
                            RuntimeControllerRemoteReceipt::Fresh(Box::new(request.receipt));
                        receipt.validate().map_err(|_| {
                            HubRuntimeError::new("HUB_PROTOCOL", "invalid launch receipt")
                        })?;
                        self.bind_created_environment(&mut next, &receipt, request.session_name)?;
                    }
                }
            }
            AdminAction::MarkEnvironmentUnavailable => {
                let request: EnvironmentAvailabilityBody = decode_body(body)?;
                let route = next.environment(&request.environment_id).ok_or_else(|| {
                    HubRuntimeError::new("HUB_BINDING", "environment route is missing")
                })?;
                if route.environment_generation != request.expected_environment_generation {
                    return Err(HubRuntimeError::new(
                        "HUB_CONFLICT",
                        "environment generation is stale",
                    ));
                }
                let own_fence = environment_availability_is_fenced(&next, &request)
                    && request.runtime_request_id.as_ref().is_some_and(|key| {
                        next.lifecycle_jobs().any(|job| {
                            job.project_id == request.project_id
                                && job.environment_id == request.environment_id
                                && job.action == HubLifecycleAction::Stop
                                && job.result.is_none()
                                && job.mutation_request().is_ok_and(|mutation| {
                                    mutation.idempotency_key.as_str() == key.as_str()
                                        && mutation.expected_environment_generation
                                            == Some(request.expected_environment_generation)
                                })
                        })
                    });
                if !own_fence {
                    next.mark_environment_unavailable(
                        &request.project_id,
                        &request.environment_id,
                        request.expected_route_generation,
                    )?;
                }
            }
            AdminAction::SetDefaultEnvironment => {
                let request: DefaultEnvironmentBody = decode_body(body)?;
                next.set_default_environment(&request.project_id, &request.environment_id)?;
            }
            AdminAction::Status
            | AdminAction::Shutdown
            | AdminAction::InstallSlackCredentials
            | AdminAction::EnsureEnvironmentCredential
            | AdminAction::RetireEnvironmentCredential
            | AdminAction::InstallEnvironmentKnownHost
            | AdminAction::GetEnvironment
            | AdminAction::EnsureProjectSetup
            | AdminAction::GetProjectSetup
            | AdminAction::ConfigureCollaboration
            | AdminAction::GetCollaboration
            | AdminAction::UnregisterEnvironment => {
                unreachable!("handled above")
            }
        }
        self.store.write(&next)?;
        self.state = next;
        harden_state_files(&self.state_root)?;
        Ok((accepted(action), false, false))
    }
}

#[cfg(unix)]
fn accepted(action: AdminAction) -> HubAdminResult {
    HubAdminResult::Accepted {
        action: action.name().to_owned(),
    }
}

#[cfg(unix)]
fn decode_body<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T, HubRuntimeError> {
    decode_strict_json(body)
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub admin body is not strict JSON"))
}

#[cfg(unix)]
struct HubSecretStore(PathBuf);

/// The verified child receives this root only from its trusted supervisor.
/// Agent/IPC requests select an opaque credential reference, never a path.
#[cfg(unix)]
pub fn load_collaboration_credentials(
    secrets_root: &Path,
    credential_ref: &str,
) -> Result<SlackCredentials, RadioError> {
    let denied = || {
        radio_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "collaboration credential is unavailable",
        )
    };
    if !secrets_root.is_absolute() {
        return Err(denied());
    }
    let metadata = fs::symlink_metadata(secrets_root).map_err(|_| denied())?;
    use std::os::unix::fs::MetadataExt;
    if !metadata.is_dir() || metadata.file_type().is_symlink() || metadata.mode() & 0o077 != 0 {
        return Err(denied());
    }
    HubSecretStore(secrets_root.to_owned())
        .load_slack(&RadioId::new(credential_ref.to_owned())?)
        .map_err(|_| denied())
}

#[cfg(unix)]
impl HubSecretStore {
    fn same_slack(&self, first: &RadioId, second: &RadioId) -> Result<bool, HubRuntimeError> {
        let first = self.load_slack_body(first)?;
        let second = self.load_slack_body(second)?;
        Ok(first.app_token == second.app_token && first.bot_token == second.bot_token)
    }
    fn copy_slack(&self, source: &RadioId, destination: &RadioId) -> Result<(), HubRuntimeError> {
        if source == destination {
            return Ok(());
        }
        let mut credentials = self.load_slack_body(source)?;
        credentials.credential_ref = destination.clone();
        self.install_slack(&credentials)?;
        Ok(())
    }
    fn path(&self, credential_ref: &RadioId) -> PathBuf {
        self.0
            .join(format!("credential-{}.json", credential_ref.as_str()))
    }

    fn contains(&self, credential_ref: &RadioId) -> Result<bool, HubRuntimeError> {
        safe_regular_or_missing(&self.path(credential_ref))
    }

    fn install_slack(&self, credentials: &SlackCredentialBody) -> Result<bool, HubRuntimeError> {
        let mut bytes = Zeroizing::new(serde_json::to_vec(credentials).map_err(|_| {
            HubRuntimeError::new("HUB_SECRET", "Slack credentials cannot be encoded")
        })?);
        let path = self.path(&credentials.credential_ref);
        if safe_regular_or_missing(&path)? {
            let mut current = Zeroizing::new(Vec::new());
            let mut file = fs::File::open(&path).map_err(|_| {
                HubRuntimeError::new("HUB_SECRET", "Slack credential cannot be read")
            })?;
            if file
                .metadata()
                .map_err(|_| {
                    HubRuntimeError::new("HUB_SECRET", "Slack credential cannot be inspected")
                })?
                .len()
                > MAX_HUB_ADMIN_BODY_BYTES as u64
            {
                return Err(HubRuntimeError::new(
                    "HUB_LIMIT",
                    "Slack credential exceeds its bound",
                ));
            }
            file.read_to_end(&mut current).map_err(|_| {
                HubRuntimeError::new("HUB_SECRET", "Slack credential cannot be read")
            })?;
            if current.as_slice() == bytes.as_slice() {
                return Ok(false);
            }
        }
        replace_private_file(&path, &bytes)?;
        bytes.zeroize();
        Ok(true)
    }

    fn load_slack(&self, credential_ref: &RadioId) -> Result<SlackCredentials, HubRuntimeError> {
        let credentials = self.load_slack_body(credential_ref)?;
        Ok(SlackCredentials::new(
            credentials.app_token.clone(),
            credentials.bot_token.clone(),
        )?)
    }

    fn load_slack_body(
        &self,
        credential_ref: &RadioId,
    ) -> Result<SlackCredentialBody, HubRuntimeError> {
        let path = self.path(credential_ref);
        if !safe_regular_or_missing(&path)? {
            return Err(HubRuntimeError::new(
                "HUB_CREDENTIAL",
                "Slack credential is not installed",
            ));
        }
        let mut file = fs::File::open(&path).map_err(|_| {
            HubRuntimeError::new("HUB_CREDENTIAL", "Slack credential cannot be read")
        })?;
        if file
            .metadata()
            .map_err(|_| {
                HubRuntimeError::new("HUB_CREDENTIAL", "Slack credential cannot be inspected")
            })?
            .len()
            > MAX_HUB_ADMIN_BODY_BYTES as u64
        {
            return Err(HubRuntimeError::new(
                "HUB_LIMIT",
                "Slack credential exceeds its bound",
            ));
        }
        let mut bytes = Zeroizing::new(Vec::new());
        file.read_to_end(&mut bytes).map_err(|_| {
            HubRuntimeError::new("HUB_CREDENTIAL", "Slack credential cannot be read")
        })?;
        let credentials: SlackCredentialBody = decode_body(&bytes)?;
        if &credentials.credential_ref != credential_ref {
            return Err(HubRuntimeError::new(
                "HUB_INTEGRITY",
                "Slack credential identity does not match its reference",
            ));
        }
        SlackCredentials::new(credentials.app_token.clone(), credentials.bot_token.clone())?;
        Ok(credentials)
    }
}

#[cfg(unix)]
fn load_or_create_mission_control_correlation_key(
    secrets_root: &Path,
) -> Result<MissionControlCorrelationKey, HubRuntimeError> {
    const FILE_NAME: &str = "mission-control-correlation-v1.key";
    let path = secrets_root.join(FILE_NAME);
    if safe_regular_or_missing(&path)? {
        return load_mission_control_correlation_key(&path);
    }
    let generated = MissionControlCorrelationKey::generate().map_err(HubRuntimeError::from)?;
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    use std::os::unix::fs::OpenOptionsExt as _;
    options.mode(0o600);
    match options.open(&path) {
        Ok(mut file) => {
            file.write_all(generated.as_bytes())
                .and_then(|()| file.sync_all())
                .map_err(|_| {
                    HubRuntimeError::new(
                        "HUB_SECRET",
                        "Mission Control correlation key cannot be stored",
                    )
                })?;
            set_private_mode(&path, 0o600)?;
            Ok(generated)
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            load_mission_control_correlation_key(&path)
        }
        Err(_) => Err(HubRuntimeError::new(
            "HUB_SECRET",
            "Mission Control correlation key cannot be created",
        )),
    }
}

#[cfg(unix)]
fn load_mission_control_correlation_key(
    path: &Path,
) -> Result<MissionControlCorrelationKey, HubRuntimeError> {
    use std::os::unix::fs::PermissionsExt as _;
    let metadata = fs::symlink_metadata(path).map_err(|_| {
        HubRuntimeError::new(
            "HUB_SECRET",
            "Mission Control correlation key cannot be inspected",
        )
    })?;
    if !metadata.is_file()
        || metadata.file_type().is_symlink()
        || metadata.permissions().mode() & 0o777 != 0o600
    {
        return Err(HubRuntimeError::new(
            "HUB_INTEGRITY",
            "Mission Control correlation key is unsafe",
        ));
    }
    let mut bytes = Zeroizing::new(fs::read(path).map_err(|_| {
        HubRuntimeError::new(
            "HUB_SECRET",
            "Mission Control correlation key cannot be read",
        )
    })?);
    if bytes.len() != 32 {
        return Err(HubRuntimeError::new(
            "HUB_INTEGRITY",
            "Mission Control correlation key has an invalid length",
        ));
    }
    let mut key = [0_u8; 32];
    key.copy_from_slice(&bytes);
    bytes.zeroize();
    Ok(MissionControlCorrelationKey::from_bytes(key))
}

#[cfg(unix)]
fn safe_regular_or_missing(path: &Path) -> Result<bool, HubRuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(HubRuntimeError::new(
            "HUB_INTEGRITY",
            "Hub path is not a safe regular file",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(HubRuntimeError::new(
            "HUB_IO",
            "Hub path cannot be inspected",
        )),
    }
}

#[cfg(unix)]
fn ensure_private_directory(path: &Path) -> Result<(), HubRuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => {
            return Err(HubRuntimeError::new(
                "HUB_INTEGRITY",
                "Hub directory path is unsafe",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir_all(path)
            .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub directory cannot be created"))?,
        Err(_) => {
            return Err(HubRuntimeError::new(
                "HUB_IO",
                "Hub directory cannot be inspected",
            ));
        }
    }
    set_private_mode(path, 0o700)
}

#[cfg(unix)]
fn replace_private_file(path: &Path, bytes: &[u8]) -> Result<(), HubRuntimeError> {
    use std::fs::OpenOptions;

    let parent = path
        .parent()
        .ok_or_else(|| HubRuntimeError::new("HUB_SECRET", "Hub secret path has no parent"))?;
    ensure_private_directory(parent)?;
    let stage = path.with_extension("json.new");
    remove_safe_file(&stage)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let outcome = (|| {
        let mut file = options.open(&stage).map_err(|_| {
            HubRuntimeError::new("HUB_SECRET", "Hub secret stage cannot be created")
        })?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| HubRuntimeError::new("HUB_SECRET", "Hub secret cannot be written"))?;
        safe_regular_or_missing(path)?;
        fs::rename(&stage, path)
            .map_err(|_| HubRuntimeError::new("HUB_SECRET", "Hub secret cannot be published"))?;
        // After publication, any failure must stop this owner. A restarted Hub
        // will load the newly canonical secret instead of continuing on an old
        // in-memory provider connection after reporting an uncertain update.
        set_private_mode(path, 0o600).map_err(HubRuntimeError::fail_stop)?;
        fs::File::open(parent)
            .and_then(|directory| directory.sync_all())
            .map_err(|_| {
                HubRuntimeError::new("HUB_SECRET", "Hub secret cannot be hardened").fail_stop()
            })
    })();
    if outcome.is_err() {
        let _ = remove_safe_file(&stage);
    }
    outcome
}

#[cfg(unix)]
fn remove_safe_file(path: &Path) -> Result<(), HubRuntimeError> {
    if !safe_regular_or_missing(path)? {
        return Ok(());
    }
    fs::remove_file(path).map_err(|_| HubRuntimeError::new("HUB_IO", "Hub file cannot be removed"))
}

#[cfg(unix)]
fn harden_state_files(root: &Path) -> Result<(), HubRuntimeError> {
    for name in ["hub-state.json", "hub-state.lock", "hub-owner.lock"] {
        let path = root.join(name);
        if safe_regular_or_missing(&path)? {
            set_private_mode(&path, 0o600)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_private_mode(path: &Path, mode: u32) -> Result<(), HubRuntimeError> {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub path permissions cannot be set"))
}

pub fn run_hub(config: HubConfig) -> Result<(), HubRuntimeError> {
    run_hub_with_signals(config, true)
}

#[cfg(unix)]
fn remove_safe_directory(path: &Path) -> Result<(), HubRuntimeError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {
            fs::remove_dir_all(path)
                .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub directory cannot be removed"))
        }
        Ok(_) => Err(HubRuntimeError::new(
            "HUB_INTEGRITY",
            "Hub directory path is unsafe",
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(HubRuntimeError::new(
            "HUB_IO",
            "Hub directory cannot be inspected",
        )),
    }
}

#[cfg(unix)]
fn perform_environment_cleanup(
    state_root: &Path,
    secrets_root: &Path,
    cleanup: &HubEnvironmentCleanup,
) -> Result<(), HubRuntimeError> {
    for attachment_id in &cleanup.attachment_ids {
        remove_safe_directory(&state_root.join("controllers").join(attachment_id.as_str()))?;
        HubContentKeyStore::open(secrets_root, attachment_id)?.delete()?;
    }
    HubSshCredentialStore::open(secrets_root)?
        .remove_identity(&cleanup.request.expected_credential_ref)?;
    Ok(())
}

#[cfg(unix)]
fn run_hub_with_signals(config: HubConfig, register_signals: bool) -> Result<(), HubRuntimeError> {
    use std::os::unix::{fs::FileTypeExt as _, net::UnixListener};

    let mut runtime = HubRuntime::open(&config)?;
    if let Some(parent) = config.socket.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub socket parent cannot be created"))?;
    }
    match fs::symlink_metadata(&config.socket) {
        Ok(metadata) if metadata.file_type().is_socket() => {
            if std::os::unix::net::UnixStream::connect(&config.socket).is_ok() {
                return Err(HubRuntimeError::new(
                    "HUB_ALREADY_RUNNING",
                    "Hub admin socket is already active",
                ));
            }
            fs::remove_file(&config.socket).map_err(|_| {
                HubRuntimeError::new("HUB_IO", "stale Hub socket cannot be removed")
            })?;
        }
        Ok(_) => {
            return Err(HubRuntimeError::new(
                "HUB_INTEGRITY",
                "Hub socket path is unsafe",
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => {
            return Err(HubRuntimeError::new(
                "HUB_IO",
                "Hub socket path cannot be inspected",
            ));
        }
    }
    let listener = UnixListener::bind(&config.socket)
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub admin socket cannot be bound"))?;
    let _socket_guard = SocketGuard(config.socket.clone());
    set_private_mode(&config.socket, 0o600)?;

    let stopping = Arc::new(AtomicBool::new(false));
    let state_revision = Arc::new(AtomicU64::new(1));
    let live_configuration_revision = Arc::new(AtomicU64::new(1));
    let live_observed_revision = Arc::new(AtomicU64::new(0));
    let provider_connection_dirty = Arc::new(AtomicBool::new(false));
    let (owner_event_sender, owner_event_receiver) = mpsc::sync_channel(8);
    let _private_control = config
        .private_control
        .clone()
        .map(|control| {
            HubControlListener::start(
                control,
                config.runtime_controller.clone(),
                owner_event_sender.clone(),
            )
        })
        .transpose()?;
    if register_signals {
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            signal_hook::flag::register(signal, Arc::clone(&stopping)).map_err(|_| {
                HubRuntimeError::new("HUB_SIGNAL", "Hub shutdown handler cannot be installed")
            })?;
        }
    }
    let listener_stopping = Arc::clone(&stopping);
    let listener_events = owner_event_sender.clone();
    let listener_worker = thread::Builder::new()
        .name("spacesuit-radio-admin-listener".to_owned())
        .spawn(move || {
            loop {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if listener_stopping.load(Ordering::SeqCst) {
                            break;
                        }
                        if listener_events
                            .send(HubOwnerEvent::Admin(AdminConnection::Local(stream)))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(_) => {
                        let _ = listener_events.send(HubOwnerEvent::ListenerFailed);
                        break;
                    }
                }
            }
        })
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub admin listener cannot be started"))?;
    let live_worker = {
        let worker_config = config.clone();
        let worker_stopping = Arc::clone(&stopping);
        let worker_state_revision = Arc::clone(&state_revision);
        let worker_configuration_revision = Arc::clone(&live_configuration_revision);
        let worker_observed_revision = Arc::clone(&live_observed_revision);
        let worker_provider_connection_dirty = Arc::clone(&provider_connection_dirty);
        let state_requests = owner_event_sender.clone();
        match thread::Builder::new()
            .name("spacesuit-radio-live-io".to_owned())
            .spawn(move || {
                run_live_worker(
                    worker_config,
                    state_requests,
                    Arc::clone(&worker_state_revision),
                    Arc::clone(&worker_configuration_revision),
                    Arc::clone(&worker_observed_revision),
                    Arc::clone(&worker_provider_connection_dirty),
                    Arc::clone(&worker_stopping),
                );
                // A failed live worker has no remaining provider or agent
                // I/O. Release any quiescence waiter and terminate the Hub
                // so its container restart policy can recover the worker.
                worker_observed_revision.store(
                    worker_configuration_revision.load(Ordering::SeqCst),
                    Ordering::SeqCst,
                );
                worker_stopping.store(true, Ordering::SeqCst);
            }) {
            Ok(worker) => worker,
            Err(_) => {
                stopping.store(true, Ordering::SeqCst);
                drop(owner_event_receiver);
                let _ = UnixStream::connect(&config.socket);
                let _ = listener_worker.join();
                return Err(HubRuntimeError::new(
                    "HUB_IO",
                    "Hub live I/O worker cannot be started",
                ));
            }
        }
    };
    let live_thread = live_worker.thread().clone();
    let (cleanup_sender, cleanup_receiver) = mpsc::sync_channel::<HubEnvironmentCleanup>(1);
    let cleanup_events = owner_event_sender.clone();
    let cleanup_state_root = config.state_root.clone();
    let cleanup_secrets_root = config.secrets_root.clone();
    let cleanup_worker = match thread::Builder::new()
        .name("spacesuit-radio-cleanup".to_owned())
        .spawn(move || {
            while let Ok(cleanup) = cleanup_receiver.recv() {
                let result = perform_environment_cleanup(
                    &cleanup_state_root,
                    &cleanup_secrets_root,
                    &cleanup,
                );
                if cleanup_events
                    .send(HubOwnerEvent::Cleanup(HubCleanupResult { cleanup, result }))
                    .is_err()
                {
                    break;
                }
            }
        }) {
        Ok(worker) => worker,
        Err(_) => {
            stopping.store(true, Ordering::SeqCst);
            state_revision.fetch_add(1, Ordering::SeqCst);
            live_thread.unpark();
            drop(owner_event_receiver);
            let _ = UnixStream::connect(&config.socket);
            let _ = listener_worker.join();
            let _ = live_worker.join();
            return Err(HubRuntimeError::new(
                "HUB_IO",
                "Hub cleanup worker cannot be started",
            ));
        }
    };
    drop(owner_event_sender);
    let mut listener_failed = false;
    let mut environment_live_fences = BTreeMap::new();
    let mut pending_cleanup = None::<PendingHubCleanup>;
    while !stopping.load(Ordering::SeqCst) {
        match owner_event_receiver.recv_timeout(Duration::from_secs(1)) {
            Ok(HubOwnerEvent::Admin(mut stream)) => {
                stream.configure_io();
                let controller_only = stream.controller_only();
                if let Ok(outcome) = serve_admin(
                    &mut stream,
                    controller_only,
                    &mut runtime,
                    &state_revision,
                    &live_configuration_revision,
                    &provider_connection_dirty,
                    Some(live_observed_revision.as_ref()),
                    &mut environment_live_fences,
                    &stopping,
                    true,
                    pending_cleanup.is_some(),
                ) {
                    if let Some(cleanup) = outcome.cleanup {
                        match cleanup_sender.try_send(cleanup.clone()) {
                            Ok(()) => {
                                pending_cleanup = Some(PendingHubCleanup { stream, cleanup });
                            }
                            Err(_) => {
                                let error = HubRuntimeError::new(
                                    "HUB_IO",
                                    "Hub cleanup worker is unavailable",
                                )
                                .fail_stop();
                                let _ = write_admin_response(
                                    &mut stream,
                                    &HubAdminResponse::failure(&error),
                                );
                                stopping.store(true, Ordering::SeqCst);
                            }
                        }
                    } else if outcome.shutdown {
                        stopping.store(true, Ordering::SeqCst);
                    }
                }
                live_thread.unpark();
            }
            Ok(HubOwnerEvent::State(request)) => {
                apply_live_state_request(request, &mut runtime, &state_revision, &stopping);
            }
            Ok(HubOwnerEvent::Cleanup(completed)) => {
                let Some(mut pending) = pending_cleanup.take() else {
                    stopping.store(true, Ordering::SeqCst);
                    continue;
                };
                let state_before = runtime.state.clone();
                let outcome = if completed.cleanup != pending.cleanup {
                    Err(HubRuntimeError::new(
                        "HUB_CONFLICT",
                        "Hub cleanup worker returned a crossed result",
                    )
                    .fail_stop())
                } else {
                    completed
                        .result
                        .map_err(|error| {
                            if pending.cleanup.fail_stop_on_error {
                                error.fail_stop()
                            } else {
                                error
                            }
                        })
                        .and_then(|()| runtime.finish_environment_unregister(&pending.cleanup))
                };
                let state_changed = runtime.state != state_before;
                if state_changed {
                    state_revision.fetch_add(1, Ordering::SeqCst);
                    live_configuration_revision.fetch_add(1, Ordering::SeqCst);
                }
                let response = match outcome {
                    Ok(()) => {
                        HubAdminResponse::success(accepted(AdminAction::UnregisterEnvironment))
                    }
                    Err(error) => {
                        if error.requires_fail_stop() || state_changed {
                            stopping.store(true, Ordering::SeqCst);
                        }
                        HubAdminResponse::failure(&error)
                    }
                };
                let _ = write_admin_response(&mut pending.stream, &response);
                live_thread.unpark();
            }
            Ok(HubOwnerEvent::ListenerFailed) => {
                listener_failed = true;
                stopping.store(true, Ordering::SeqCst);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                listener_failed = true;
                stopping.store(true, Ordering::SeqCst);
            }
        }
    }
    state_revision.fetch_add(1, Ordering::SeqCst);
    live_thread.unpark();
    let cleanup_was_pending = pending_cleanup.is_some();
    if let Some(mut pending) = pending_cleanup {
        let error = HubRuntimeError::new("HUB_UNAVAILABLE", "Hub stopped during cleanup");
        let _ = write_admin_response(&mut pending.stream, &HubAdminResponse::failure(&error));
    }
    drop(cleanup_sender);
    drop(owner_event_receiver);
    let _ = UnixStream::connect(&config.socket);
    let _ = listener_worker.join();
    let _ = live_worker.join();
    if !cleanup_was_pending {
        let _ = cleanup_worker.join();
    }
    if listener_failed {
        Err(HubRuntimeError::new(
            "HUB_IO",
            "Hub admin socket accept failed",
        ))
    } else {
        Ok(())
    }
}

#[cfg(unix)]
fn apply_live_state_request(
    request: HubStateRequest,
    runtime: &mut HubRuntime,
    revision: &AtomicU64,
    stopping: &AtomicBool,
) {
    match request {
        HubStateRequest::Read { response } => {
            let result = if stopping.load(Ordering::SeqCst) {
                Err(radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "Hub committed state is unavailable while the owner is stopping",
                ))
            } else {
                Ok((runtime.state.clone(), revision.load(Ordering::SeqCst)))
            };
            let _ = response.send(result);
        }
        HubStateRequest::Commit {
            expected,
            next,
            response,
        } => {
            let result = if stopping.load(Ordering::SeqCst) {
                Err(radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "Hub state owner is stopping",
                ))
            } else if runtime.state != *expected {
                Err(radio_error(
                    RadioErrorCode::Conflict,
                    true,
                    "Hub live state changed while external I/O was in progress",
                ))
            } else {
                match runtime.store.write(&next) {
                    Ok(()) => {
                        runtime.state = *next;
                        let next_revision = revision.fetch_add(1, Ordering::SeqCst) + 1;
                        match harden_state_files(&runtime.state_root) {
                            Ok(()) => Ok(next_revision),
                            Err(_) => {
                                stopping.store(true, Ordering::SeqCst);
                                Err(radio_error(
                                    RadioErrorCode::Storage,
                                    false,
                                    "Hub state permissions cannot be hardened",
                                ))
                            }
                        }
                    }
                    Err(error) => {
                        // Atomic publication can succeed before cleanup or
                        // lock release fails. Resolve that uncertainty from
                        // the actual store before a client can read the owner
                        // snapshot or submit another compare-and-swap.
                        if let Ok(Some(recovered)) = runtime.store.read()
                            && (recovered == *next || recovered == runtime.state)
                            && harden_state_files(&runtime.state_root).is_ok()
                        {
                            if recovered != runtime.state {
                                runtime.state = recovered;
                                revision.fetch_add(1, Ordering::SeqCst);
                            }
                            Err(error)
                        } else {
                            stopping.store(true, Ordering::SeqCst);
                            Err(radio_error(
                                RadioErrorCode::Storage,
                                false,
                                "Hub committed state cannot be verified after a write failure",
                            ))
                        }
                    }
                }
            };
            let _ = response.send(result);
        }
    }
}

#[cfg(unix)]
fn run_live_worker(
    config: HubConfig,
    state_requests: SyncSender<HubOwnerEvent>,
    state_revision: Arc<AtomicU64>,
    live_configuration_revision: Arc<AtomicU64>,
    live_observed_revision: Arc<AtomicU64>,
    provider_connection_dirty: Arc<AtomicBool>,
    stopping: Arc<AtomicBool>,
) {
    let state_client = HubCoreStateClient::new(config.state_root.clone(), state_requests);
    let Ok(mut runtime) = HubRuntime::open_live(&config, state_client) else {
        return;
    };
    // Force one synchronized read after startup. An admin mutation may land
    // between `open_live`'s initial read and this worker entering its loop.
    let mut observed_state_revision = 0;
    let mut observed_configuration_revision = 0;
    let mut live = None::<HubLiveSlack>;
    let mut collaboration =
        collaboration::Collaboration::new(Arc::clone(&live_configuration_revision));
    let mut next_live_retry = Instant::now();
    while !stopping.load(Ordering::SeqCst) {
        if provider_connection_dirty.swap(false, Ordering::SeqCst) {
            live = None;
            next_live_retry = Instant::now();
        }
        let current_state_revision = state_revision.load(Ordering::SeqCst);
        let current_configuration_revision = live_configuration_revision.load(Ordering::SeqCst);
        if current_state_revision != observed_state_revision
            || current_configuration_revision != observed_configuration_revision
        {
            let Ok(Some(current)) = runtime.store.read() else {
                return;
            };
            if current != runtime.state {
                runtime.state = current;
            }
            if current_configuration_revision != observed_configuration_revision
                && let Some(active) = live.as_mut()
            {
                active.reconcile_committed_routes(&runtime.state);
            }
            observed_state_revision = current_state_revision;
            observed_configuration_revision = current_configuration_revision;
            live_observed_revision.store(current_configuration_revision, Ordering::SeqCst);
        }
        if slack_connection_required(&runtime.state) {
            if live.is_none() && Instant::now() >= next_live_retry {
                match HubLiveSlack::open(&mut runtime, &config, Arc::clone(&stopping)) {
                    Ok(Some(value)) => live = Some(value),
                    Ok(None) => next_live_retry = Instant::now() + Duration::from_secs(5),
                    Err(error) => {
                        next_live_retry = Instant::now() + live_retry_delay(&error);
                        if !error.retryable {
                            let project = runtime
                                .state
                                .pending_project_setups()
                                .next()
                                .map(|setup| setup.project_id.clone());
                            if let Some(project) = project {
                                let _ = runtime.record_project_setup_failure(&project, &error);
                            }
                        }
                    }
                }
            }
            if let Some(active) = live.as_mut()
                && let Err(error) = active.step(&mut runtime, &config)
            {
                // Route, projection, and downstream failures must not replace
                // the installation-wide push connection. Socket disconnects
                // are reconnected in place by `HubLiveSlack::step`; keep the
                // router and unaffected environment services alive here.
                thread::park_timeout(live_retry_delay(&error));
            }
        } else {
            live = None;
        }
        let _ = collaboration.step(
            &mut runtime,
            live.as_mut(),
            &config,
            observed_configuration_revision,
        );
        let connection_required = slack_connection_required(&runtime.state);
        if !connection_required {
            live = None;
        }
        if live.is_none() {
            if connection_required {
                let wait = next_live_retry.saturating_duration_since(Instant::now());
                thread::park_timeout(
                    collaboration
                        .wait_bound()
                        .map_or(wait, |bound| wait.min(bound)),
                );
            } else {
                if let Some(wait) = collaboration.wait_bound() {
                    thread::park_timeout(wait);
                } else {
                    thread::park();
                }
            }
        }
    }
}

#[cfg(not(unix))]
fn run_hub_with_signals(
    _config: HubConfig,
    _register_signals: bool,
) -> Result<(), HubRuntimeError> {
    Err(HubRuntimeError::new(
        "HUB_UNSUPPORTED",
        "Radio Hub runs in its Linux system container",
    ))
}

#[cfg(unix)]
struct SocketGuard(PathBuf);

#[cfg(unix)]
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(unix)]
struct AdminServeOutcome {
    shutdown: bool,
    cleanup: Option<HubEnvironmentCleanup>,
}

#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn serve_admin<S: Read + Write>(
    stream: &mut S,
    controller_only: bool,
    runtime: &mut HubRuntime,
    state_revision: &AtomicU64,
    live_configuration_revision: &AtomicU64,
    provider_connection_dirty: &AtomicBool,
    live_observed_revision: Option<&AtomicU64>,
    environment_live_fences: &mut BTreeMap<EnvironmentAvailabilityBody, u64>,
    stopping: &AtomicBool,
    defer_unregister: bool,
    cleanup_in_progress: bool,
) -> Result<AdminServeOutcome, HubRuntimeError> {
    let header = read_frame(stream, MAX_ADMIN_HEADER_BYTES)?;
    let mut body = read_frame(stream, MAX_HUB_ADMIN_BODY_BYTES)?;
    let request: Result<AdminHeader, _> = decode_strict_json(&header);
    let requested_action = request.as_ref().ok().map(|request| request.action);
    let availability_request = matches!(
        requested_action,
        Some(AdminAction::MarkEnvironmentUnavailable)
    )
    .then(|| decode_body::<EnvironmentAvailabilityBody>(&body).ok())
    .flatten();
    let unregister_request = matches!(requested_action, Some(AdminAction::UnregisterEnvironment))
        .then(|| decode_body::<EnvironmentUnregisterBody>(&body).ok())
        .flatten();
    environment_live_fences
        .retain(|request, _| environment_availability_is_fenced(&runtime.state, request));
    let state_before = runtime.state.clone();
    let mut deferred_cleanup = None;
    let mut outcome = request
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub admin header is not strict JSON"))
        .and_then(|request| {
            if controller_only && HubControlAction::parse(request.action.name()).is_none() {
                return Err(HubRuntimeError::new(
                    "HUB_ACTION",
                    "Hub action requires local owner administration",
                ));
            }
            if availability_request.as_ref().is_some_and(|availability| {
                lifecycle_environment_has_active_work(&runtime.state, &availability.environment_id)
            }) {
                return Err(HubRuntimeError::new(
                    "HUB_BUSY",
                    "Hub lifecycle work is still active",
                ));
            }
            if matches!(request.action, AdminAction::UnregisterEnvironment)
                && !live_revision_is_quiescent(live_configuration_revision, live_observed_revision)
            {
                return Err(HubRuntimeError::new(
                    "HUB_BUSY",
                    "Hub live routes are still quiescing",
                ));
            }
            if matches!(request.action, AdminAction::UnregisterEnvironment) && defer_unregister {
                if cleanup_in_progress {
                    return Err(HubRuntimeError::new(
                        "HUB_BUSY",
                        "Hub environment cleanup is already active",
                    ));
                }
                deferred_cleanup = Some(runtime.begin_environment_unregister(&body)?);
                Ok((accepted(request.action), false, false))
            } else if cleanup_in_progress
                && matches!(
                    request.action,
                    AdminAction::EnsureEnvironmentCredential
                        | AdminAction::InstallEnvironmentKnownHost
                )
            {
                Err(HubRuntimeError::new(
                    "HUB_BUSY",
                    "Hub environment credential cleanup is active",
                ))
            } else {
                runtime.apply(request.action, &body)
            }
        });
    body.zeroize();
    let state_changed = runtime.state != state_before;
    if state_changed {
        state_revision.fetch_add(1, Ordering::SeqCst);
    }
    if outcome
        .as_ref()
        .is_ok_and(|(_, _, provider_connection_changed)| *provider_connection_changed)
    {
        provider_connection_dirty.store(true, Ordering::SeqCst);
    }
    let mark_live_revision = if outcome.is_ok()
        && live_observed_revision.is_some()
        && let Some(request) = availability_request.as_ref()
    {
        Some(
            *environment_live_fences
                .entry(request.clone())
                .or_insert_with(|| live_configuration_revision.fetch_add(1, Ordering::SeqCst) + 1),
        )
    } else {
        None
    };
    if state_changed
        && requested_action.is_some_and(AdminAction::reconfigures_live_runtime)
        && mark_live_revision.is_none()
    {
        // Publish persisted admin changes before attempting the response. A
        // disconnected caller must not leave the live worker on stale state.
        live_configuration_revision.fetch_add(1, Ordering::SeqCst);
    }
    if outcome
        .as_ref()
        .is_err_and(|error| error.requires_fail_stop())
        || (outcome.is_err() && state_changed)
    {
        // The durable write succeeded, so the owner publishes that fact and
        // exits instead of accepting another mutation from a stale snapshot.
        stopping.store(true, Ordering::SeqCst);
    }
    let unregister_waits_for_quiescence = outcome.is_ok()
        && deferred_cleanup.is_none()
        && unregister_request.as_ref().is_some_and(|request| {
            runtime
                .state
                .environment_cleanup_pending(&request.environment_id)
        });
    if outcome.is_ok()
        && (matches!(
            requested_action,
            Some(AdminAction::MarkEnvironmentUnavailable)
        ) || unregister_waits_for_quiescence)
        && (mark_live_revision.is_some_and(|required| {
            live_observed_revision.is_some_and(|observed| {
                observed.load(Ordering::SeqCst)
                    < required.max(live_configuration_revision.load(Ordering::SeqCst))
            })
        }) || !live_revision_is_quiescent(live_configuration_revision, live_observed_revision))
    {
        outcome = Err(HubRuntimeError::new(
            "HUB_BUSY",
            "Hub live routes are still quiescing",
        ));
    }
    environment_live_fences
        .retain(|request, _| environment_availability_is_fenced(&runtime.state, request));
    if outcome.is_ok()
        && let Some(cleanup) = deferred_cleanup
    {
        return Ok(AdminServeOutcome {
            shutdown: false,
            cleanup: Some(cleanup),
        });
    }
    let (response, shutdown) = match outcome {
        Ok((result, shutdown, _)) => (HubAdminResponse::success(result), shutdown),
        Err(error) => (HubAdminResponse::failure(&error), false),
    };
    write_admin_response(stream, &response)?;
    Ok(AdminServeOutcome {
        shutdown,
        cleanup: None,
    })
}

#[cfg(unix)]
fn write_admin_response(
    stream: &mut impl Write,
    response: &HubAdminResponse,
) -> Result<(), HubRuntimeError> {
    let bytes = serde_json::to_vec(&response)
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub response cannot be encoded"))?;
    write_frame(stream, &bytes, MAX_ADMIN_RESPONSE_BYTES)
}

#[cfg(unix)]
fn environment_availability_is_fenced(
    state: &HubState,
    request: &EnvironmentAvailabilityBody,
) -> bool {
    !state.environment_ready(&request.environment_id)
        && state
            .environment(&request.environment_id)
            .is_some_and(|route| {
                route.project_id == request.project_id
                    && route.route_generation == request.expected_route_generation
                    && route.environment_generation == request.expected_environment_generation
            })
}

#[cfg(unix)]
fn live_revision_is_quiescent(
    live_configuration_revision: &AtomicU64,
    live_observed_revision: Option<&AtomicU64>,
) -> bool {
    live_observed_revision.is_none_or(|observed| {
        observed.load(Ordering::SeqCst) >= live_configuration_revision.load(Ordering::SeqCst)
    })
}

pub fn invoke_hub_admin(
    socket: &Path,
    action: &str,
    body: &[u8],
) -> Result<HubAdminResponse, HubRuntimeError> {
    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        if !socket.is_absolute() || action.len() > 64 || body.len() > MAX_HUB_ADMIN_BODY_BYTES {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "Hub admin request is outside its bound",
            ));
        }
        let parsed_action = AdminAction::parse(action)?;
        if parsed_action.expects_body() == body.is_empty() {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "Hub admin body does not match the action",
            ));
        }
        let header = serde_json::to_vec(&AdminHeader {
            action: parsed_action,
        })
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub header cannot be encoded"))?;
        let mut stream = UnixStream::connect(socket)
            .map_err(|_| HubRuntimeError::new("HUB_UNAVAILABLE", "Hub is unavailable"))?;
        let read_timeout = if matches!(parsed_action, AdminAction::UnregisterEnvironment) {
            ADMIN_UNREGISTER_READ_TIMEOUT
        } else {
            ADMIN_IO_TIMEOUT
        };
        stream.set_read_timeout(Some(read_timeout)).ok();
        stream.set_write_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
        write_frame(&mut stream, &header, MAX_ADMIN_HEADER_BYTES)?;
        write_frame(&mut stream, body, MAX_HUB_ADMIN_BODY_BYTES)?;
        let response = read_frame(&mut stream, MAX_ADMIN_RESPONSE_BYTES)?;
        let response: HubAdminResponse = decode_strict_json(&response)
            .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub response is not strict JSON"))?;
        response.validate()?;
        Ok(response)
    }
    #[cfg(not(unix))]
    {
        let _ = (socket, action, body);
        Err(HubRuntimeError::new(
            "HUB_UNSUPPORTED",
            "Hub administration occurs inside its Linux system container",
        ))
    }
}

/// Execute one bounded administrative request directly against retained Hub
/// state while holding the same exclusive owner lease as the long-lived Hub.
/// This is used only when no Hub process is available to serve its socket.
pub fn invoke_hub_admin_once(
    config: &HubConfig,
    action: &str,
    body: &[u8],
) -> Result<HubAdminResponse, HubRuntimeError> {
    #[cfg(unix)]
    {
        if body.len() > MAX_HUB_ADMIN_BODY_BYTES {
            return Err(HubRuntimeError::new(
                "HUB_LIMIT",
                "Hub admin body exceeds its bound",
            ));
        }
        let action = AdminAction::parse(action)?;
        if action.expects_body() == body.is_empty() {
            return Err(HubRuntimeError::new(
                "HUB_PROTOCOL",
                "Hub admin body does not match the action",
            ));
        }
        let header = serde_json::to_vec(&AdminHeader { action })
            .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub header cannot be encoded"))?;
        let mut exchange = Cursor::new(Vec::new());
        write_frame(&mut exchange, &header, MAX_ADMIN_HEADER_BYTES)?;
        write_frame(&mut exchange, body, MAX_HUB_ADMIN_BODY_BYTES)?;
        let response_offset = exchange.position();
        exchange.set_position(0);

        let mut runtime = HubRuntime::open(config)?;
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let stopping = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        serve_admin(
            &mut exchange,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            None,
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )?;
        exchange.set_position(response_offset);
        let response = read_frame(&mut exchange, MAX_ADMIN_RESPONSE_BYTES)?;
        let response: HubAdminResponse = decode_strict_json(&response)
            .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub response is not strict JSON"))?;
        response.validate()?;
        Ok(response)
    }
    #[cfg(not(unix))]
    {
        let _ = (config, action, body);
        Err(HubRuntimeError::new(
            "HUB_UNSUPPORTED",
            "Hub administration occurs inside its Linux system container",
        ))
    }
}

#[cfg(unix)]
fn write_frame(
    stream: &mut impl Write,
    bytes: &[u8],
    maximum: usize,
) -> Result<(), HubRuntimeError> {
    hub_control::write_frame(stream, bytes, maximum).map_err(frame_error)
}

#[cfg(unix)]
fn read_frame(stream: &mut impl Read, maximum: usize) -> Result<Vec<u8>, HubRuntimeError> {
    hub_control::read_frame(stream, maximum).map_err(frame_error)
}

#[cfg(unix)]
fn frame_error(error: std::io::Error) -> HubRuntimeError {
    if error.kind() == std::io::ErrorKind::InvalidData {
        HubRuntimeError::new("HUB_LIMIT", "Hub protocol frame exceeds its bound")
    } else {
        HubRuntimeError::new("HUB_IO", "Hub protocol frame I/O failed")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use serde_json::Value;
    use spacesuit_agent_session::{
        Digest as SessionDigest, FrameReader, FrameWriter, Operation, SessionHello, SessionRequest,
    };
    use spacesuit_core::configuration::Digest;
    use std::io::{self, Cursor};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    use crate::{
        ActionSource, ActiveTurn, CodexDriverPort, DriverCommandEnvelope, DriverEvent,
        DriverEventEnvelope, DriverPreflightRejection, DriverRouteBinding,
        ExistingDriverThreadBinding, InboundAction, JobState, NewDriverThreadBinding,
        ProviderInboundEnvelope, RemotePrincipal, SlackAuthIdentity,
        SlackMissionControlAgentAction, SlackMissionControlAgentControl, TurnTarget,
        slack_transport::{
            classify_test_hub_resume, normalize_test_socket_message, test_slack_installation_id,
        },
    };

    pub(super) fn root(name: &str) -> PathBuf {
        // Leave room for socket filenames under macOS's long temporary root.
        let digest = Digest::of_bytes(name.as_bytes());
        std::env::temp_dir().join(format!(
            "ss-hub-{}-{}",
            std::process::id(),
            &digest.as_str()[7..23]
        ))
    }

    pub(super) fn config(name: &str) -> HubConfig {
        let root = root(name);
        let _ = fs::remove_dir_all(&root);
        HubConfig::new(
            root.join("state"),
            root.join("secrets"),
            root.join("run/hub.sock"),
        )
        .unwrap()
    }

    struct MemoryAdminStream {
        input: Cursor<Vec<u8>>,
        output: Vec<u8>,
    }

    impl MemoryAdminStream {
        fn request(action: AdminAction, body: &[u8]) -> Self {
            let mut input = Vec::new();
            let header = serde_json::to_vec(&AdminHeader { action }).unwrap();
            write_frame(&mut input, &header, MAX_ADMIN_HEADER_BYTES).unwrap();
            write_frame(&mut input, body, MAX_HUB_ADMIN_BODY_BYTES).unwrap();
            Self {
                input: Cursor::new(input),
                output: Vec::new(),
            }
        }

        fn response(self) -> HubAdminResponse {
            let mut output = Cursor::new(self.output);
            let bytes = read_frame(&mut output, MAX_ADMIN_RESPONSE_BYTES).unwrap();
            decode_strict_json(&bytes).unwrap()
        }
    }

    impl Read for MemoryAdminStream {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.input.read(buffer)
        }
    }

    impl Write for MemoryAdminStream {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.output.write(buffer)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    struct FailOneWriteStateStore {
        root: PathBuf,
        state: Arc<Mutex<Option<HubState>>>,
        writes: AtomicUsize,
        fail_on_write: usize,
    }

    impl HubStateAccess for FailOneWriteStateStore {
        fn root(&self) -> &Path {
            &self.root
        }

        fn read(&self) -> Result<Option<HubState>, RadioError> {
            self.state.lock().map(|state| state.clone()).map_err(|_| {
                radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "test Hub state lock is unavailable",
                )
            })
        }

        fn write(&self, state: &HubState) -> Result<(), RadioError> {
            let write = self.writes.fetch_add(1, Ordering::SeqCst) + 1;
            if write == self.fail_on_write {
                return Err(radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "test Hub state write failed",
                ));
            }
            *self.state.lock().map_err(|_| {
                radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "test Hub state lock is unavailable",
                )
            })? = Some(state.clone());
            Ok(())
        }
    }

    struct RestartProbeDriver {
        route: DriverRouteBinding,
        accepts_dispatch: bool,
        dispatches: Arc<AtomicUsize>,
    }

    impl RestartProbeDriver {
        fn new(route: DriverRouteBinding, accepts_dispatch: bool) -> (Self, Arc<AtomicUsize>) {
            let dispatches = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    route,
                    accepts_dispatch,
                    dispatches: Arc::clone(&dispatches),
                },
                dispatches,
            )
        }
    }

    impl CodexDriverPort for RestartProbeDriver {
        fn request_user_input_qualified(&self) -> bool {
            true
        }

        fn route_binding(&self) -> &DriverRouteBinding {
            &self.route
        }

        fn dispatch(
            &mut self,
            envelope: DriverCommandEnvelope,
        ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
            self.dispatches.fetch_add(1, Ordering::SeqCst);
            assert!(
                self.accepts_dispatch,
                "restart recovery must not dispatch or replay queued work"
            );
            let thread_ref = envelope
                .binding
                .thread_ref()
                .cloned()
                .unwrap_or_else(|| OpaqueRef::new("codex-thread-restart-probe").unwrap());
            let turn_generation = envelope.expected_thread_generation + 1;
            let turn = TurnTarget::new(
                OpaqueRef::new("codex-turn-restart-probe").unwrap(),
                turn_generation,
            )
            .unwrap();
            Ok(vec![
                DriverEventEnvelope::new_thread(
                    envelope.command_id,
                    0,
                    &self.route,
                    thread_ref,
                    turn_generation,
                    DriverEvent::Accepted { turn },
                    RadioTimestamp::new("2026-08-30T18:00:00Z").unwrap(),
                )
                .unwrap(),
            ])
        }

        fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
            Ok(None)
        }

        fn restore_after_app_server_restart(
            &mut self,
            _thread_ref: Option<&OpaqueRef>,
            _thread_generation: u64,
            _recovery_command_id: Option<&RadioId>,
            _owned_active: Option<&TurnTarget>,
        ) -> Result<bool, RadioError> {
            Ok(false)
        }
    }

    fn credentials() -> Vec<u8> {
        br#"{"credentialRef":"slack-credential","appToken":"xapp-1234567890123456","botToken":"xoxb-1234567890123456"}"#.to_vec()
    }

    #[test]
    fn project_setup_restart_after_channel_creation_and_relaunch_finish_one_registration() {
        let test_name = "automatic-project-setup";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        runtime
            .apply(AdminAction::InstallSlackCredentials, &credentials())
            .unwrap();
        runtime.apply(AdminAction::EnableForLaunch, &[]).unwrap();
        let request = json!({"projectId": "project-1", "credentialRef": "slack-credential", "ownerUserId": "UOWNER", "channelName": "Project ${project.name} & Review"});
        apply_json(&mut runtime, AdminAction::EnsureProjectSetup, &request).unwrap();
        // Intent survives a process restart before any provider call.
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = RadioId::new("project-1").unwrap();
        let setup = runtime.state.project_setup(&project).unwrap().clone();
        assert!(!setup.ready);
        assert_eq!(
            setup.channel_name.as_deref(),
            Some("project-project-1-review")
        );
        assert!(slack_connection_required(&runtime.state));
        let channel = json!({"id": "CSETUP", "name": "project-project-1-review",
            "creator": "UBOT", "is_private": true, "is_ext_shared": false, "is_shared": false,
            "is_archived": false, "is_member": true, "shared_team_ids": ["T123"]});
        let (mut connection, server) = crate::slack_transport::project_setup_test_connection(vec![
            ("conversations.list", json!({"ok": true, "channels": []})),
            (
                "conversations.create",
                json!({"ok": true, "channel": channel.clone()}),
            ),
            (
                "conversations.invite",
                json!({"ok": false, "error": "ratelimited"}),
            ),
        ]);
        let provider = runtime
            .register_setup_connection(&setup, &mut connection)
            .unwrap();
        let live = |connection| HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider.provider_registration_id.clone(),
            router: HubSlackRouter::new(connection),
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(config.state_root.join("unused-controller.sock"))
                    .unwrap(),
            )
            .unwrap(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let mut first = live(connection);
        first.drive_one_project_setup(&mut runtime).unwrap();
        assert!(runtime.state.project(&project).is_none());
        let saved = runtime.store.read().unwrap().unwrap();
        assert_eq!(
            saved
                .project_setup(&project)
                .unwrap()
                .conversation_id
                .as_ref()
                .map(RadioId::as_str),
            Some("CSETUP")
        );
        assert!(!saved.project_setup(&project).unwrap().ready);
        assert!(first.setup_retry_after[&project] > Instant::now() + Duration::from_secs(5));
        server.join().unwrap();
        drop(first);
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut responses = Vec::new();
        for _ in 0..2 {
            responses.extend([
                (
                    "conversations.info",
                    json!({"ok": true, "channel": channel.clone()}),
                ),
                (
                    "conversations.invite",
                    json!({"ok": false, "error": "already_in_channel"}),
                ),
                (
                    "conversations.info",
                    json!({"ok": true, "channel": channel.clone()}),
                ),
                (
                    "conversations.members",
                    json!({"ok": true, "members": ["UBOT", "UOWNER"]}),
                ),
            ]);
        }
        let (connection, server) = crate::slack_transport::project_setup_test_connection(responses);
        let mut resumed = live(connection);
        resumed.drive_one_project_setup(&mut runtime).unwrap();
        let route = runtime.state.project(&project).unwrap().clone();
        assert!(runtime.state.project_setup(&project).unwrap().ready);
        assert_eq!(
            route.authorized_principals,
            BTreeSet::from([RadioId::new("UOWNER").unwrap()])
        );
        apply_json(&mut runtime, AdminAction::EnsureProjectSetup, &request).unwrap();
        resumed.drive_one_project_setup(&mut runtime).unwrap();
        assert_eq!(runtime.state.project(&project).unwrap(), &route);
        assert_eq!(runtime.state.provider_registrations().count(), 1);
        assert_eq!(runtime.store.read().unwrap().unwrap(), runtime.state);
        assert_eq!(server.join().unwrap().len(), 8);
        drop(resumed);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    thread_local! {
        pub(super) static SERVICE_OPEN_ATTEMPTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn one_shot_admin_returns_typed_failures_and_releases_the_owner_lease() {
        let test_name = "one-shot-admin";
        let config = config(test_name);
        let body = serde_json::to_vec(&project()).unwrap();

        let response = invoke_hub_admin_once(&config, "register-project-channel", &body).unwrap();
        assert!(!response.ok);
        assert_eq!(response.error.unwrap().code, "RAD_AUTHORITY");

        let response = invoke_hub_admin_once(
            &config,
            "register-project-channel",
            &vec![b' '; MAX_HUB_ADMIN_BODY_BYTES],
        )
        .unwrap();
        assert!(!response.ok);
        assert_eq!(response.error.unwrap().code, "HUB_PROTOCOL");

        let runtime = HubRuntime::open(&config).unwrap();
        assert!(runtime.status().unwrap().ready);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn controller_endpoint_dispatches_status_but_rejects_owner_authority() {
        // TC-SEC-BACKEND-KUBERNETES-001: authenticated Controller authority
        // reaches the same handlers without gaining local owner operations.
        let test_name = "controller-action-boundary";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let before = runtime.state.clone();
        let revision = AtomicU64::new(1);
        let dirty = AtomicBool::new(false);
        let stopping = AtomicBool::new(false);
        for (action, body) in [
            (AdminAction::Status, Vec::new()),
            (AdminAction::Shutdown, Vec::new()),
            (AdminAction::Enable, Vec::new()),
            (AdminAction::InstallSlackCredentials, credentials()),
        ] {
            let mut stream = MemoryAdminStream::request(action, &body);
            let outcome = serve_admin(
                &mut stream,
                true,
                &mut runtime,
                &revision,
                &revision,
                &dirty,
                None,
                &mut BTreeMap::new(),
                &stopping,
                false,
                false,
            )
            .unwrap();
            assert!(!outcome.shutdown);
            assert!(outcome.cleanup.is_none());
            let response = stream.response();
            if matches!(action, AdminAction::Status) {
                assert!(response.ok);
                assert!(
                    matches!(response.result, Some(HubAdminResult::Status { status }) if status.ready)
                );
            } else {
                assert!(!response.ok);
                assert_eq!(response.error.unwrap().code, "HUB_ACTION");
            }
            assert_eq!(runtime.state, before);
            assert_eq!(revision.load(Ordering::SeqCst), 1);
            assert!(!dirty.load(Ordering::SeqCst));
            assert!(!stopping.load(Ordering::SeqCst));
        }
        for header in [
            br#"{"action":"unknown"}"#.as_slice(),
            br#"{"action":"status","extra":true}"#.as_slice(),
            br#"{"action":"status","action":"status"}"#.as_slice(),
        ] {
            let mut wire = Vec::new();
            write_frame(&mut wire, header, MAX_ADMIN_HEADER_BYTES).unwrap();
            write_frame(&mut wire, &[], MAX_HUB_ADMIN_BODY_BYTES).unwrap();
            let mut stream = MemoryAdminStream {
                input: Cursor::new(wire),
                output: Vec::new(),
            };
            serve_admin(
                &mut stream,
                true,
                &mut runtime,
                &revision,
                &revision,
                &dirty,
                None,
                &mut BTreeMap::new(),
                &stopping,
                false,
                false,
            )
            .unwrap();
            let response = stream.response();
            assert!(!response.ok);
            assert_eq!(response.error.unwrap().code, "HUB_PROTOCOL");
            assert_eq!(runtime.state, before);
        }
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn secret_only_reconfiguration_replaces_provider_connection_without_advancing_state() {
        let test_name = "secret-only-live-reconfiguration";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut stream =
            MemoryAdminStream::request(AdminAction::InstallSlackCredentials, &credentials());

        let outcome = serve_admin(
            &mut stream,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();

        assert!(!outcome.shutdown);
        assert_eq!(state_revision.load(Ordering::SeqCst), 1);
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 1);
        assert_eq!(live_observed_revision.load(Ordering::SeqCst), 1);
        assert!(provider_connection_dirty.load(Ordering::SeqCst));
        assert!(!stopping.load(Ordering::SeqCst));
        assert_eq!(
            stream.response(),
            HubAdminResponse::success(accepted(AdminAction::InstallSlackCredentials))
        );

        provider_connection_dirty.store(false, Ordering::SeqCst);
        let mut exact_retry =
            MemoryAdminStream::request(AdminAction::InstallSlackCredentials, &credentials());
        serve_admin(
            &mut exact_retry,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();
        assert!(!provider_connection_dirty.load(Ordering::SeqCst));

        let changed = br#"{"credentialRef":"slack-credential","appToken":"xapp-1234567890123456-changed","botToken":"xoxb-1234567890123456-changed"}"#;
        let mut replacement =
            MemoryAdminStream::request(AdminAction::InstallSlackCredentials, changed);
        serve_admin(
            &mut replacement,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();
        assert!(provider_connection_dirty.load(Ordering::SeqCst));

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn owner_publishes_durable_state_then_fails_stopped_when_hardening_fails() {
        let test_name = "owner-hardening-failure";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let unsafe_state_root = root(test_name).join("unsafe-state-root");
        fs::create_dir_all(unsafe_state_root.join("hub-state.json")).unwrap();
        runtime.state_root = unsafe_state_root;
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut stream = MemoryAdminStream::request(AdminAction::Enable, &[]);

        serve_admin(
            &mut stream,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();

        assert!(runtime.state.mode().enabled());
        assert_eq!(runtime.store.read().unwrap(), Some(runtime.state.clone()));
        assert_eq!(state_revision.load(Ordering::SeqCst), 2);
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 2);
        assert!(!provider_connection_dirty.load(Ordering::SeqCst));
        assert!(stopping.load(Ordering::SeqCst));
        let response = stream.response();
        assert!(!response.ok);
        assert_eq!(response.error.unwrap().code, "HUB_INTEGRITY");

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn environment_fence_busy_retry_does_not_stop_the_owner() {
        let test_name = "environment-fence-busy-retry";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = project();
        let environment = environment();
        let mut next = runtime.state.clone();
        next.register_provider(provider()).unwrap();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        runtime.commit(next).unwrap();
        let body = serde_json::to_vec(&EnvironmentAvailabilityBody {
            runtime_request_id: None,
            project_id: project.project_id,
            environment_id: environment.environment_id,
            expected_route_generation: environment.route_generation,
            expected_environment_generation: environment.environment_generation,
        })
        .unwrap();
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut first = MemoryAdminStream::request(AdminAction::MarkEnvironmentUnavailable, &body);

        serve_admin(
            &mut first,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();

        let first_response = first.response();
        assert!(!first_response.ok);
        assert_eq!(first_response.error.unwrap().code, "HUB_BUSY");
        assert!(!stopping.load(Ordering::SeqCst));
        assert_eq!(state_revision.load(Ordering::SeqCst), 2);
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 2);

        live_observed_revision.store(2, Ordering::SeqCst);
        let mut retry = MemoryAdminStream::request(AdminAction::MarkEnvironmentUnavailable, &body);
        serve_admin(
            &mut retry,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();

        assert_eq!(
            retry.response(),
            HubAdminResponse::success(accepted(AdminAction::MarkEnvironmentUnavailable))
        );
        assert!(!stopping.load(Ordering::SeqCst));
        assert_eq!(state_revision.load(Ordering::SeqCst), 2);
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 2);

        // Model a route fenced by the live lifecycle path, which has no local
        // Mark request recorded. The first local Mark must still force one
        // live drop before its exact retry can succeed.
        environment_live_fences.clear();
        let mut idempotent =
            MemoryAdminStream::request(AdminAction::MarkEnvironmentUnavailable, &body);
        serve_admin(
            &mut idempotent,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();
        let idempotent_response = idempotent.response();
        assert!(!idempotent_response.ok);
        assert_eq!(idempotent_response.error.unwrap().code, "HUB_BUSY");
        assert_eq!(state_revision.load(Ordering::SeqCst), 2);
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 3);
        assert!(!provider_connection_dirty.load(Ordering::SeqCst));

        live_observed_revision.store(3, Ordering::SeqCst);
        let mut idempotent_retry =
            MemoryAdminStream::request(AdminAction::MarkEnvironmentUnavailable, &body);
        serve_admin(
            &mut idempotent_retry,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();
        assert_eq!(
            idempotent_retry.response(),
            HubAdminResponse::success(accepted(AdminAction::MarkEnvironmentUnavailable))
        );
        assert_eq!(live_configuration_revision.load(Ordering::SeqCst), 3);

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn live_worker_reobserves_retained_route_fence_after_owner_restart() {
        // TC-INT-RADIO-001: exercise real worker/owner synchronization across
        // both sides of route-fence observation. Radio is disabled so this
        // test makes no claim about draining active downstream sessions.
        let test_name = "live-worker-route-fence-restart";
        let config = config(test_name);
        let environment = environment();
        let unrelated = secondary_environment();
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        next.bind_environment(None, unrelated.clone()).unwrap();
        next.set_default_environment(&environment.project_id, &environment.environment_id)
            .unwrap();
        runtime.commit(next).unwrap();
        let mut binding = select_provider_binding_with_store(
            &mut runtime.state,
            &runtime.store,
            &candidate("owner-1", "worker-restart-thread", true),
        )
        .unwrap();
        binding.codex_thread_ref = Some(OpaqueRef::new("worker-restart-codex-thread").unwrap());
        finalize_hub_thread(
            &mut runtime.state,
            &runtime.store,
            &binding.binding_id,
            &binding,
            1,
        )
        .unwrap();
        let mut next = runtime.state.clone();
        next.local_disable();
        runtime.commit(next).unwrap();
        let retained_thread = runtime
            .state
            .thread(&RadioId::new("worker-restart-codex-thread").unwrap())
            .unwrap()
            .clone();
        let retained_attachment = runtime
            .state
            .provider_attachment(&binding.binding_id)
            .unwrap()
            .clone();
        drop(runtime);

        let body = serde_json::to_vec(&EnvironmentAvailabilityBody {
            runtime_request_id: None,
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            expected_route_generation: environment.route_generation,
            expected_environment_generation: environment.environment_generation,
        })
        .unwrap();
        let mut durable_fence = None;
        // Lose the owner before observation, then after observation. The third
        // lifetime proves the accepted retry still requires a fresh worker.
        for observe_before_restart in [false, true, true] {
            let mut runtime = HubRuntime::open(&config).unwrap();
            if let Some(expected) = &durable_fence {
                assert_eq!(&runtime.state, expected);
            }
            let state_revision = Arc::new(AtomicU64::new(1));
            let configuration_revision = Arc::new(AtomicU64::new(1));
            let observed_revision = Arc::new(AtomicU64::new(0));
            let provider_dirty = Arc::new(AtomicBool::new(false));
            let stopping = Arc::new(AtomicBool::new(false));
            let (sender, requests) = mpsc::sync_channel(8);
            let (worker_done, finished) = mpsc::sync_channel(1);
            let worker = {
                let config = config.clone();
                let state_revision = Arc::clone(&state_revision);
                let configuration_revision = Arc::clone(&configuration_revision);
                let observed_revision = Arc::clone(&observed_revision);
                let provider_dirty = Arc::clone(&provider_dirty);
                let stopping = Arc::clone(&stopping);
                thread::spawn(move || {
                    run_live_worker(
                        config,
                        sender,
                        state_revision,
                        configuration_revision,
                        observed_revision,
                        provider_dirty,
                        stopping,
                    );
                    let _ = worker_done.send(());
                })
            };
            let HubOwnerEvent::State(initial @ HubStateRequest::Read { .. }) =
                requests.recv_timeout(Duration::from_secs(5)).unwrap()
            else {
                panic!("live startup must read its state from the owner");
            };
            apply_live_state_request(initial, &mut runtime, &state_revision, &stopping);
            let HubOwnerEvent::State(pending @ HubStateRequest::Read { .. }) =
                requests.recv_timeout(Duration::from_secs(5)).unwrap()
            else {
                panic!("live worker must synchronize after startup");
            };
            let mut fences = BTreeMap::new();
            let mut mark = |runtime: &mut HubRuntime| {
                let mut request =
                    MemoryAdminStream::request(AdminAction::MarkEnvironmentUnavailable, &body);
                serve_admin(
                    &mut request,
                    false,
                    runtime,
                    &state_revision,
                    &configuration_revision,
                    &provider_dirty,
                    Some(&observed_revision),
                    &mut fences,
                    &stopping,
                    false,
                    false,
                )
                .unwrap();
                request.response()
            };
            assert_eq!(mark(&mut runtime).error.unwrap().code, "HUB_BUSY");
            assert_eq!(observed_revision.load(Ordering::SeqCst), 0);
            assert_eq!(configuration_revision.load(Ordering::SeqCst), 2);
            assert!(!runtime.state.environment_ready(&environment.environment_id));
            assert!(runtime.state.environment_ready(&unrelated.environment_id));
            assert_eq!(
                runtime.state.environment(&environment.environment_id),
                Some(&environment)
            );
            assert_eq!(
                runtime.state.environment(&unrelated.environment_id),
                Some(&unrelated)
            );
            assert_eq!(
                runtime.state.thread(&retained_thread.codex_thread_id),
                Some(&retained_thread)
            );
            assert_eq!(
                runtime.state.provider_attachment(&binding.binding_id),
                Some(&retained_attachment)
            );
            assert_eq!(runtime.store.read().unwrap().as_ref(), Some(&runtime.state));
            if let Some(expected) = &durable_fence {
                assert_eq!(&runtime.state, expected);
            } else {
                durable_fence = Some(runtime.state.clone());
            }

            if observe_before_restart {
                apply_live_state_request(pending, &mut runtime, &state_revision, &stopping);
                let deadline = Instant::now() + Duration::from_secs(5);
                while observed_revision.load(Ordering::SeqCst) != 2 && Instant::now() < deadline {
                    worker.thread().unpark();
                    match requests.recv_timeout(Duration::from_millis(10)) {
                        Ok(HubOwnerEvent::State(read @ HubStateRequest::Read { .. })) => {
                            apply_live_state_request(
                                read,
                                &mut runtime,
                                &state_revision,
                                &stopping,
                            );
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        _ => panic!("a disabled live worker must only read owner state"),
                    }
                }
                assert_eq!(observed_revision.load(Ordering::SeqCst), 2);
                assert_eq!(
                    mark(&mut runtime),
                    HubAdminResponse::success(accepted(AdminAction::MarkEnvironmentUnavailable))
                );
                assert_eq!(runtime.state, *durable_fence.as_ref().unwrap());
            } else {
                // Drop the actual pending response, not a simulated observed
                // revision: owner loss must make the blocked worker exit.
                drop(pending);
            }
            drop(requests);
            drop(runtime);
            // Owner shutdown publishes a revision and wakes its worker. With
            // the owner channel gone, the next real state read fails closed.
            state_revision.fetch_add(1, Ordering::SeqCst);
            worker.thread().unpark();
            finished
                .recv_timeout(Duration::from_secs(5))
                .expect("owner loss must release the live worker");
            worker.join().unwrap();
            assert_eq!(
                observed_revision.load(Ordering::SeqCst),
                if observe_before_restart { 2 } else { 0 }
            );
        }
        let runtime = HubRuntime::open(&config).unwrap();
        assert_eq!(runtime.state, durable_fence.unwrap());
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn retryable_controller_receipts_consume_a_bounded_controller_cycle() {
        assert!(should_retry_lifecycle_receipt(
            RuntimeControllerOutcome::Failed,
            Some(true),
            MAX_HUB_LIFECYCLE_CYCLES - 1,
        ));
        assert!(should_retry_lifecycle_receipt(
            RuntimeControllerOutcome::Uncertain,
            Some(true),
            1,
        ));
        assert!(!should_retry_lifecycle_receipt(
            RuntimeControllerOutcome::Failed,
            Some(true),
            MAX_HUB_LIFECYCLE_CYCLES,
        ));
        assert!(!should_retry_lifecycle_receipt(
            RuntimeControllerOutcome::Failed,
            Some(false),
            1,
        ));
        assert!(!should_retry_lifecycle_receipt(
            RuntimeControllerOutcome::Restarted,
            None,
            1,
        ));
    }

    #[test]
    fn lifecycle_ingress_is_durable_before_provider_acknowledgement() {
        for (cached_generation, ready) in [(1, true), (5, true), (1, false), (5, false)] {
            let test_name = "lifecycle-durable-before-ack";
            let config = config(test_name);
            let mut runtime = HubRuntime::open(&config).unwrap();
            let project = project();
            let mut environment = environment();
            environment.environment_generation = cached_generation;
            environment.app_server_process_generation = cached_generation;
            let profile = lifecycle_capability(1);
            let mut next = runtime.state.clone();
            next.local_enable();
            next.register_provider(provider()).unwrap();
            next.register_project(project.clone()).unwrap();
            next.bind_environment(None, environment.clone()).unwrap();
            if !ready {
                next.mark_environment_unavailable(
                    &project.project_id,
                    &environment.environment_id,
                    1,
                )
                .unwrap();
            }
            runtime.commit(next).unwrap();

            let delivery =
                SlackHubLifecycleDelivery {
                    delivery_id: RadioId::new("delivery-durable-before-ack").unwrap(),
                    job_id: RadioId::new("job-durable-before-ack").unwrap(),
                    provider_thread_id: RadioId::new("thread-durable-before-ack").unwrap(),
                    principal_id: RadioId::new("owner-1").unwrap(),
                    is_new_root: true,
                    expected_environment_generation: Some(environment.environment_generation),
                    expected_app_server_process_generation: Some(
                        environment.app_server_process_generation,
                    ),
                    controller_capability_revision: Some(
                        controller_environment_capability_revision(
                            &controller_environment_capability(&environment, &profile, ready),
                        )
                        .unwrap(),
                    ),
                    content_digest: Digest::of_text("durable-before-ack"),
                    action: HubLifecycleAction::Stop,
                    environment_id: Some(environment.environment_id.clone()),
                };
            let mut capability = controller_environment_capability(&environment, &profile, ready);
            capability.environment_generation = 3;
            capability.app_server_process_generation = 3;
            let acknowledged = std::cell::Cell::new(false);
            let job_id = accept_lifecycle_ingress(
                &mut runtime,
                &project,
                &HubLifecycleCapability::Registered(capability.clone()),
                &delivery,
                |durable| {
                    let persisted = durable.store.read().unwrap().unwrap();
                    let request = persisted
                        .lifecycle_job(&delivery.job_id)
                        .unwrap()
                        .mutation_request()
                        .unwrap();
                    assert_eq!(request.expected_environment_generation, Some(3));
                    assert_eq!(
                        persisted
                            .lifecycle_job(&delivery.job_id)
                            .unwrap()
                            .expected_app_server_process_generation,
                        Some(3)
                    );
                    assert_eq!(
                        persisted
                            .environment(&environment.environment_id)
                            .unwrap()
                            .environment_generation,
                        3
                    );
                    assert!(!persisted.environment_ready(&environment.environment_id));
                    assert!(!durable.state.environment_ready(&environment.environment_id));
                    acknowledged.set(true);
                    Ok(())
                },
            )
            .unwrap();
            assert!(acknowledged.get());
            assert_eq!(job_id, delivery.job_id);

            let duplicate_acknowledged = std::cell::Cell::new(false);
            accept_lifecycle_ingress(
                &mut runtime,
                &project,
                &HubLifecycleCapability::Registered(capability.clone()),
                &delivery,
                |durable| {
                    let persisted = durable.store.read().unwrap().unwrap();
                    assert_eq!(
                        persisted
                            .lifecycle_jobs()
                            .filter(|job| job.job_id == delivery.job_id)
                            .count(),
                        1
                    );
                    duplicate_acknowledged.set(true);
                    Ok(())
                },
            )
            .unwrap();
            assert!(duplicate_acknowledged.get());

            drop(runtime);
            fs::remove_dir_all(root(test_name)).unwrap();
        }
    }

    #[test]
    fn unsupported_restart_is_rejected_before_lifecycle_persistence_and_acknowledgement() {
        let test_name = "unsupported-restart-before-ack";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = project();
        let environment = environment();
        let profile = lifecycle_capability(1);
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        runtime.commit(next).unwrap();

        let capability = controller_environment_capability(&environment, &profile, true);
        let mut unsupported = capability.clone();
        unsupported.restart_supported = false;
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-unsupported-restart").unwrap(),
            job_id: RadioId::new("job-unsupported-restart").unwrap(),
            provider_thread_id: RadioId::new("thread-unsupported-restart").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: false,
            expected_environment_generation: None,
            expected_app_server_process_generation: None,
            controller_capability_revision: None,
            content_digest: Digest::of_text("unsupported-restart"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(environment.environment_id),
        };
        let acknowledged = std::cell::Cell::new(false);

        let error = accept_lifecycle_ingress(
            &mut runtime,
            &project,
            &HubLifecycleCapability::Registered(unsupported.clone()),
            &delivery,
            |_| {
                acknowledged.set(true);
                Ok(())
            },
        )
        .unwrap_err();

        assert_eq!(error.code, RadioErrorCode::Authority);
        assert!(!acknowledged.get());
        assert!(runtime.state.lifecycle_job(&delivery.job_id).is_none());
        assert!(
            runtime
                .store
                .read()
                .unwrap()
                .unwrap()
                .lifecycle_job(&delivery.job_id)
                .is_none()
        );

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn outcome_unknown_controller_result_is_durably_fenced_without_replay() {
        let test_name = "outcome-unknown-controller-result";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = project();
        let environment = environment();
        let profile = lifecycle_capability(1);
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        runtime.commit(next).unwrap();

        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-outcome-unknown").unwrap(),
            job_id: RadioId::new("job-outcome-unknown").unwrap(),
            provider_thread_id: RadioId::new("thread-outcome-unknown").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: false,
            expected_environment_generation: Some(environment.environment_generation),
            expected_app_server_process_generation: Some(environment.app_server_process_generation),
            controller_capability_revision: Some(
                controller_environment_capability_revision(&controller_environment_capability(
                    &environment,
                    &profile,
                    true,
                ))
                .unwrap(),
            ),
            content_digest: Digest::of_text("outcome-unknown"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(environment.environment_id.clone()),
        };
        let capability = controller_environment_capability(&environment, &profile, true);
        let job = new_hub_lifecycle_job(
            &project,
            &HubLifecycleCapability::Registered(capability.clone()),
            &delivery,
        )
        .unwrap();
        let mut next = runtime.state.clone();
        assert!(next.accept_lifecycle_job(job.clone()).unwrap());
        next.record_lifecycle_controller_cycle(&job.job_id).unwrap();
        runtime.commit(next).unwrap();
        let durable_job = runtime.state.lifecycle_job(&job.job_id).unwrap().clone();
        assert!(durable_job.controller_outcome_unknown);
        assert!(!runtime.state.environment_ready(&job.environment_id));

        let mut retry_after = BTreeMap::from([(job.job_id.clone(), Instant::now())]);
        HubLiveSlack::persist_lifecycle_client_error(
            &mut retry_after,
            &mut runtime,
            &durable_job,
            RuntimeControllerClientErrorCode::OutcomeUnknown,
            true,
        )
        .unwrap();
        assert!(!retry_after.contains_key(&job.job_id));
        drop(runtime);

        let runtime = HubRuntime::open(&config).unwrap();
        let persisted = runtime.state.lifecycle_job(&job.job_id).unwrap();
        assert_eq!(persisted.controller_cycles, 1);
        assert!(persisted.controller_outcome_unknown);
        assert!(matches!(
            persisted.result,
            Some(HubLifecycleResult::ClientFailure {
                failure: RuntimeControllerClientErrorCode::OutcomeUnknown,
            })
        ));
        assert!(persisted.presentation_pending());
        assert!(!runtime.state.environment_ready(&job.environment_id));
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn owner_restart_recovers_nonquiescent_radio_without_replaying_queued_work() {
        let test_name = "nonquiescent-owner-restart";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        let project = project();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment()).unwrap();
        next.set_default_environment(
            &RadioId::new("project-1").unwrap(),
            &RadioId::new("environment-1").unwrap(),
        )
        .unwrap();
        runtime.commit(next).unwrap();

        let route_candidate = candidate("owner-1", "restart-provider-thread", true);
        let binding = select_provider_binding_with_store(
            &mut runtime.state,
            &runtime.store,
            &route_candidate,
        )
        .unwrap();
        let controller_root = config
            .state_root
            .join("controllers")
            .join(binding.binding_id.as_str());
        let state_path = controller_root.join("state");
        let spool_path = controller_root.join("spool");
        let staging_path = controller_root.join("attachments");
        fs::create_dir_all(&staging_path).unwrap();
        let content_keys =
            HubContentKeyStore::open(&config.secrets_root, &binding.binding_id).unwrap();
        let (driver, initial_dispatches) =
            RestartProbeDriver::new(restart_probe_route(&binding, 1), true);
        let mut controller = RadioController::create(
            RadioCore::new(binding.clone()),
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &content_keys, true).unwrap(),
            &staging_path,
            driver,
        )
        .unwrap();
        controller
            .ingest(
                restart_probe_ingress(&binding, "restart-active", "2026-08-30T18:00:00Z"),
                RadioTimestamp::new("2026-08-30T18:00:02Z").unwrap(),
            )
            .unwrap();
        let active = controller
            .pump(RadioTimestamp::new("2026-08-30T18:00:03Z").unwrap())
            .unwrap();
        assert_eq!(active.len(), 1);
        assert!(matches!(
            active[0].presentation,
            OutboundPresentation::ActiveTurn { .. }
        ));
        let active_binding = controller.core().binding().clone();
        finalize_hub_thread(
            &mut runtime.state,
            &runtime.store,
            &binding.binding_id,
            &active_binding,
            controller.core().thread_generation(),
        )
        .unwrap();
        controller
            .ingest(
                waiting_file_ingress(&active_binding, "restart-queued", "2026-08-30T18:00:01Z"),
                RadioTimestamp::new("2026-08-30T18:00:04Z").unwrap(),
            )
            .unwrap();
        assert!(!controller.core().is_quiescent_for_environment_restart());
        assert_eq!(
            controller
                .core()
                .queued_job_ids()
                .cloned()
                .collect::<Vec<_>>(),
            vec![RadioId::new("job-restart-queued").unwrap()]
        );
        let pending_before_restart = controller.core().pending_outbound().count();
        assert_eq!(initial_dispatches.load(Ordering::SeqCst), 1);
        drop(controller);

        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-owner-restart").unwrap(),
            job_id: RadioId::new("job-owner-restart").unwrap(),
            provider_thread_id: route_candidate.provider_thread_id.clone(),
            principal_id: route_candidate.owner_user_id.clone(),
            is_new_root: false,
            expected_environment_generation: None,
            expected_app_server_process_generation: None,
            controller_capability_revision: None,
            content_digest: Digest::of_text("owner-restart"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(RadioId::new("environment-1").unwrap()),
        };
        let profile = lifecycle_capability(1);
        let capability = controller_environment_capability(&environment(), &profile, true);
        let job = new_hub_lifecycle_job(
            &project,
            &HubLifecycleCapability::Registered(capability.clone()),
            &delivery,
        )
        .unwrap();
        let mut next = runtime.state.clone();
        assert!(next.accept_lifecycle_job(job.clone()).unwrap());
        runtime.commit(next).unwrap();

        let persisted = RadioStateStore::open(&state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(!persisted.is_quiescent_for_environment_restart());
        assert!(lifecycle_fences_environment(HubLifecycleAction::Restart));
        assert!(lifecycle_fences_environment(HubLifecycleAction::Stop));

        let mut next = runtime.state.clone();
        next.record_lifecycle_controller_cycle(&job.job_id).unwrap();
        let durable_job = next.lifecycle_job(&job.job_id).unwrap().clone();
        let request = durable_job.mutation_request().unwrap();
        next.apply_lifecycle_receipt(
            &job.job_id,
            RuntimeControllerReceipt {
                contract_version:
                    spacesuit_core::runtime_control::RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                idempotency_key: request.idempotency_key,
                outcome: RuntimeControllerOutcome::Restarted,
                runtime_id: request.runtime_id,
                project_id: request.project_id,
                environment_id: request.environment_id,
                environment_generation: Some(2),
                app_server_process_generation: Some(2),
                running: Some(true),
                retained_workspace: Some(true),
                retained_codex_home: Some(true),
                ownership_fingerprint: Some(Digest::of_text("restart-ownership")),
                error_code: None,
                retryable: None,
            },
        )
        .unwrap();
        runtime.commit(next).unwrap();

        let environment = runtime
            .state
            .environment(&RadioId::new("environment-1").unwrap())
            .unwrap();
        assert_eq!(environment.route_generation, 2);
        assert_eq!(environment.environment_generation, 2);
        assert_eq!(environment.app_server_process_generation, 2);
        let thread = runtime
            .state
            .thread(&RadioId::new("codex-thread-restart-probe").unwrap())
            .unwrap();
        assert_eq!(thread.environment_route_generation, 2);
        assert_eq!(thread.route_generation, 2);

        let attachment = runtime
            .state
            .provider_attachment(&binding.binding_id)
            .unwrap()
            .clone();
        let replacement_binding =
            persisted_attachment_binding_with_readiness(&runtime.state, &attachment, false)
                .unwrap();
        let (recovery_driver, recovery_dispatches) =
            RestartProbeDriver::new(restart_probe_route(&replacement_binding, 2), false);
        let (recovered, attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &content_keys, false).unwrap(),
            &staging_path,
            recovery_driver,
            &replacement_binding,
            &RadioTimestamp::new("2026-08-30T18:00:05Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(
            &attention[..],
            [ProviderOutboundEnvelope {
                presentation: OutboundPresentation::Failure { text },
                notification_hint: NotificationHint::Attention,
                ..
            }] if text.as_str().contains("outcome is uncertain")
        ));
        let attention_id = attention[0].presentation_id.clone();
        assert_eq!(
            recovered
                .core()
                .job(&RadioId::new("job-restart-active").unwrap())
                .unwrap()
                .state,
            JobState::Interrupted
        );
        assert_eq!(
            recovered
                .core()
                .queued_job_ids()
                .cloned()
                .collect::<Vec<_>>(),
            vec![RadioId::new("job-restart-queued").unwrap()]
        );
        assert!(recovered.core().active_turn().is_none());
        assert_eq!(recovered.core().binding().target.environment_generation, 2);
        assert_eq!(
            recovered
                .core()
                .binding()
                .target
                .app_server_process_generation,
            2
        );
        assert_eq!(
            recovered.core().pending_outbound().count(),
            pending_before_restart + 1
        );
        assert!(
            recovered
                .core()
                .pending_outbound_by_id(&attention_id)
                .is_some()
        );
        assert_eq!(recovery_dispatches.load(Ordering::SeqCst), 0);
        drop(recovered);

        let (retry_driver, retry_dispatches) =
            RestartProbeDriver::new(restart_probe_route(&replacement_binding, 3), false);
        let (retried, repeated_attention) = RadioController::restore_after_app_server_restart(
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &content_keys, false).unwrap(),
            &staging_path,
            retry_driver,
            &replacement_binding,
            &RadioTimestamp::new("2026-08-30T18:00:06Z").unwrap(),
        )
        .unwrap();
        assert!(repeated_attention.is_empty());
        assert_eq!(
            retried.core().pending_outbound().count(),
            pending_before_restart + 1
        );
        assert!(
            retried
                .core()
                .pending_outbound_by_id(&attention_id)
                .is_some()
        );
        assert_eq!(retry_dispatches.load(Ordering::SeqCst), 0);
        drop(retried);

        let mut next = runtime.state.clone();
        next.complete_lifecycle_recovery(&job.job_id).unwrap();
        runtime.commit(next).unwrap();
        assert!(
            runtime
                .state
                .environment_ready(&RadioId::new("environment-1").unwrap())
        );
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    pub(super) fn provider() -> HubProviderRegistration {
        HubProviderRegistration {
            provider_registration_id: RadioId::new("provider-1").unwrap(),
            provider_kind: RadioId::new("slack").unwrap(),
            installation_id: test_slack_installation_id(
                &RadioId::new("tenant-1").unwrap(),
                &RadioId::new("application-1").unwrap(),
            ),
            tenant_id: RadioId::new("tenant-1").unwrap(),
            application_id: RadioId::new("application-1").unwrap(),
            owner_user_id: RadioId::new("owner-1").unwrap(),
            credential_ref: RadioId::new("slack-credential").unwrap(),
        }
    }

    fn raw_slack_provider() -> HubProviderRegistration {
        let mut registration = provider();
        registration.installation_id = test_slack_installation_id(
            &RadioId::new("tenant-1").unwrap(),
            &RadioId::new("application-1").unwrap(),
        );
        registration
    }

    fn raw_slack_candidate(owner: &str, thread: &str, is_new_root: bool) -> ProviderRouteCandidate {
        let mut value = candidate(owner, thread, is_new_root);
        value.provider = ProviderIdentity::slack(
            test_slack_installation_id(
                &RadioId::new("tenant-1").unwrap(),
                &RadioId::new("application-1").unwrap(),
            ),
            RadioId::new("tenant-1").unwrap(),
            RadioId::new("application-1").unwrap(),
        );
        value
    }

    pub(super) fn project() -> HubProjectRoute {
        HubProjectRoute {
            project_id: RadioId::new("project-1").unwrap(),
            display_name: Some("Project One".to_owned()),
            project_channel_registration_id: RadioId::new("channel-route-1").unwrap(),
            provider_registration_id: RadioId::new("provider-1").unwrap(),
            conversation_id: RadioId::new("channel-1").unwrap(),
            default_environment_id: None,
            notification_policy: crate::ProjectNotificationPolicy::NeedsAttention,
            authorized_principals: [RadioId::new("owner-1").unwrap()].into(),
        }
    }

    pub(super) fn environment() -> HubEnvironmentRoute {
        HubEnvironmentRoute {
            project_id: RadioId::new("project-1").unwrap(),
            environment_id: RadioId::new("environment-1").unwrap(),
            session_name: Some(spacesuit_core::environment::EnvironmentInstanceId::default()),
            route_generation: 1,
            environment_generation: 1,
            app_server_instance_id: RadioId::new("app-server-1").unwrap(),
            app_server_process_generation: 1,
            plan_fingerprint: Digest::of_text("plan"),
            driver_compatibility: crate::AcceptedDriverCompatibility::new(
                "0.150.0",
                Digest::of_text("runtime"),
                crate::DriverArchitecture::LinuxAmd64,
                crate::RequestUserInputCapability::UnsupportedFailVisible,
            )
            .unwrap(),
            session: crate::HubEnvironmentSessionRoute {
                host: RadioId::new("environment.internal").unwrap(),
                port: 22,
                user: RadioId::new("spacesuit").unwrap(),
                credential_ref: RadioId::new("ssh-credential-1").unwrap(),
            },
        }
    }

    fn secondary_environment() -> HubEnvironmentRoute {
        let mut route = environment();
        route.environment_id = RadioId::new("environment-2").unwrap();
        route.app_server_instance_id = RadioId::new("app-server-2").unwrap();
        route.session.host = RadioId::new("environment-2.internal").unwrap();
        route.session.credential_ref = RadioId::new("ssh-credential-2").unwrap();
        route
    }

    fn environment_choice_request(
        correlation: RadioId,
        owner: &str,
        delivery: &str,
    ) -> SlackNewTaskRequest {
        SlackNewTaskRequest {
            delivery_id: RadioId::new(delivery).unwrap(),
            provider: crate::ProviderIdentity::slack(
                test_slack_installation_id(
                    &RadioId::new("tenant-1").unwrap(),
                    &RadioId::new("application-1").unwrap(),
                ),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            owner_user_id: RadioId::new(owner).unwrap(),
            launcher_correlation: correlation,
            action: SlackNewTaskAction::Open {
                context: ProviderCreationContext::Environment,
                trigger_id: Zeroizing::new("trigger".to_owned()),
            },
        }
    }

    fn restart_probe_route(
        binding: &RadioBinding,
        connection_generation: u64,
    ) -> DriverRouteBinding {
        DriverRouteBinding::new(
            binding.binding_id.clone(),
            binding.target.project_id.clone(),
            binding.target.environment_id.clone(),
            binding.target.environment_generation,
            RadioId::new("agent-session-restart-probe").unwrap(),
            connection_generation,
            binding.target.stable_app_server_id.clone(),
            binding.target.app_server_process_generation,
            binding.target.plan_fingerprint.clone(),
            binding.target.driver_compatibility_key.clone(),
        )
        .unwrap()
    }

    fn waiting_file_ingress(
        binding: &RadioBinding,
        suffix: &str,
        at: &str,
    ) -> ProviderInboundEnvelope {
        let mut input = restart_probe_ingress(binding, suffix, at);
        input.action = InboundAction::message(
            input.action.text().cloned(),
            vec![crate::InboundAttachment::text_fixture()],
        )
        .unwrap();
        input
    }

    fn restart_probe_ingress(
        binding: &RadioBinding,
        suffix: &str,
        provider_timestamp: &str,
    ) -> ProviderInboundEnvelope {
        let text = format!("restart probe {suffix}");
        ProviderInboundEnvelope::new(
            RadioId::new(format!("job-{suffix}")).unwrap(),
            RadioId::new(format!("delivery-{suffix}")).unwrap(),
            RadioId::new(format!("message-{suffix}")).unwrap(),
            RadioId::new(format!("correlation-{suffix}")).unwrap(),
            RadioTimestamp::new(provider_timestamp).unwrap(),
            RadioTimestamp::new("2026-08-30T18:00:02Z").unwrap(),
            RemotePrincipal::owner(binding.provider.clone(), binding.owner_user_id.clone()),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::OrdinaryMessage,
            InboundAction::message(Some(BoundedText::new(text.clone()).unwrap()), Vec::new())
                .unwrap(),
            Digest::of_text(&text),
        )
        .unwrap()
    }

    fn lifecycle_capability(generation: u64) -> RuntimeControllerEnvironmentCapability {
        RuntimeControllerEnvironmentCapability {
            project_id: HostControlId::new("project-1").unwrap(),
            runtime_id: HostControlId::new("local-runtime").unwrap(),
            profile_id: HostControlId::new("profile-project-1").unwrap(),
            profile_generation: generation,
            environment_id: HostControlId::new("environment-1").unwrap(),
            environment_generation: 1,
            app_server_process_generation: 1,
            running: true,
            restart_supported: true,
            delete_supported: false,
        }
    }

    fn controller_environment_capability(
        environment: &HubEnvironmentRoute,
        profile: &RuntimeControllerEnvironmentCapability,
        running: bool,
    ) -> RuntimeControllerEnvironmentCapability {
        RuntimeControllerEnvironmentCapability {
            runtime_id: spacesuit_core::host_control::Id::new(profile.runtime_id.as_str()).unwrap(),
            project_id: spacesuit_core::host_control::Id::new(environment.project_id.as_str())
                .unwrap(),
            environment_id: spacesuit_core::host_control::Id::new(
                environment.environment_id.as_str(),
            )
            .unwrap(),
            profile_id: spacesuit_core::host_control::Id::new(profile.profile_id.as_str()).unwrap(),
            profile_generation: profile.profile_generation,
            environment_generation: environment.environment_generation,
            app_server_process_generation: environment.app_server_process_generation,
            running,
            restart_supported: true,
            delete_supported: false,
        }
    }

    fn controller_capability_snapshot(
        environment: &HubEnvironmentRoute,
        profile: &RuntimeControllerEnvironmentCapability,
        running: bool,
    ) -> RuntimeControllerCapabilitySnapshot {
        RuntimeControllerCapabilitySnapshot {
            unfinished_launch: None,
            projects: Vec::new(),
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: spacesuit_core::host_control::Id::new(profile.runtime_id.as_str()).unwrap(),
            installation_quota: spacesuit_core::runtime_control::RuntimeControllerQuota {
                max_environments: 8,
                max_running_environments: 8,
            },
            environments: vec![controller_environment_capability(
                environment,
                profile,
                running,
            )],
        }
    }

    #[test]
    fn unavailable_lifecycle_selector_renders_a_deterministic_rejection() {
        let mut state = HubState::new();
        let provider = provider();
        let project = project();
        state.register_provider(provider).unwrap();
        state.register_project(project.clone()).unwrap();
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-lifecycle-rejection").unwrap(),
            job_id: RadioId::new("job-lifecycle-rejection").unwrap(),
            provider_thread_id: RadioId::new("thread-lifecycle-rejection").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: false,
            expected_environment_generation: None,
            expected_app_server_process_generation: None,
            controller_capability_revision: None,
            content_digest: Digest::of_text("lifecycle-rejection"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(RadioId::new("environment-missing").unwrap()),
        };

        let first = lifecycle_rejection_presentation(
            &state,
            &project,
            &delivery,
            "Environment is unavailable.",
        )
        .unwrap();
        let retry = lifecycle_rejection_presentation(
            &state,
            &project,
            &delivery,
            "Environment is unavailable.",
        )
        .unwrap();
        assert_eq!(first, retry);
        assert!(matches!(
            first.presentation,
            OutboundPresentation::Rejection { ref text }
                if text.as_str() == "Environment is unavailable."
        ));
    }

    pub(super) fn resume_session_frame(header: Value, body: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        FrameWriter::new(&mut bytes)
            .write(
                &header,
                body,
                body.len() as u64,
                spacesuit_agent_session::RESPONSE_BODY_MAX,
            )
            .unwrap();
        bytes
    }

    fn resume_session_reply(request: u64, body: Option<Value>) -> Vec<u8> {
        let body = body.map(|value| serde_json::to_vec(&value).unwrap());
        let bytes = body.as_deref().unwrap_or_default();
        resume_session_frame(
            serde_json::json!({
                "kind": "session-response",
                "requestId": format!("request-{request}"),
                "outcome": "succeeded",
                "bodyLength": bytes.len(),
                "contentDigest": (!bytes.is_empty()).then(|| SessionDigest::of(bytes)),
            }),
            bytes,
        )
    }

    pub(super) fn resume_session_input(
        identity: &AgentSessionIdentity,
        codex_thread_id: &RadioId,
    ) -> Vec<u8> {
        let mut input = resume_session_frame(
            serde_json::json!({
                "kind": "session-accepted",
                "contractVersion": spacesuit_agent_session::CONTRACT_VERSION,
                "identity": identity,
                "connectionGeneration": 7,
            }),
            &[],
        );
        input.extend(resume_session_reply(1, None));
        input.extend(resume_session_reply(
            2,
            Some(serde_json::json!({
                "id": "spacesuit-radio-1",
                "result": {
                    "userAgent": "codex_cli_rs/0.150.0",
                    "codexHome": "/workspace/.codex",
                    "platformFamily": "unix",
                    "platformOs": "linux",
                },
            })),
        ));
        input.extend(resume_session_reply(3, None));
        input.extend(resume_session_reply(4, None));
        input.extend(resume_session_reply(
            5,
            Some(serde_json::json!({
                "id": "spacesuit-radio-2",
                "result": {
                    "config": {
                        "model": "gpt-test",
                        "model_reasoning_effort": "high",
                        "approval_policy": "never",
                        "sandbox_mode": "danger-full-access",
                    },
                    "origins": {},
                },
            })),
        ));
        input.extend(resume_session_reply(6, None));
        input.extend(resume_session_reply(
            7,
            Some(serde_json::json!({
                "id": "spacesuit-radio-3",
                "result": {
                    "data": [
                        {
                            "id": codex_thread_id.as_str(),
                            "name": "Existing thread",
                            "updatedAt": 1_788_134_400,
                        },
                        {
                            "id": "codex-thread-unrelated",
                            "name": "Unrelated thread",
                            "updatedAt": 1_788_134_399,
                        },
                    ],
                    "nextCursor": null,
                },
            })),
        ));
        input.extend(resume_session_reply(8, None));
        input.extend(resume_session_reply(
            9,
            Some(serde_json::json!({
                "id": "spacesuit-radio-4",
                "result": {"data": [], "nextCursor": null},
            })),
        ));
        input
    }

    #[derive(Clone, Default)]
    pub(super) struct CapturedSessionOutput(Arc<Mutex<Vec<u8>>>);

    impl Write for CapturedSessionOutput {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl CapturedSessionOutput {
        fn app_server_sends(&self) -> Vec<Value> {
            let bytes = self.0.lock().unwrap().clone();
            let mut reader = FrameReader::new(Cursor::new(bytes));
            let _: SessionHello = reader.read_header().unwrap().unwrap();
            let mut sends = Vec::new();
            while let Some(request) = reader.read_header::<SessionRequest>().unwrap() {
                let body = reader
                    .read_body(
                        request.body_length,
                        spacesuit_agent_session::REQUEST_BODY_MAX,
                    )
                    .unwrap();
                if request.operation == Operation::AppServerSend {
                    sends.push(serde_json::from_slice(&body).unwrap());
                }
            }
            sends
        }
    }

    pub(super) fn scripted_session_input(
        identity: &AgentSessionIdentity,
        app_server_results: Vec<Value>,
    ) -> Vec<u8> {
        let mut input = resume_session_frame(
            serde_json::json!({
                "kind": "session-accepted",
                "contractVersion": spacesuit_agent_session::CONTRACT_VERSION,
                "identity": identity,
                "connectionGeneration": 9,
            }),
            &[],
        );
        input.extend(resume_session_reply(1, None));
        input.extend(resume_session_reply(
            2,
            Some(serde_json::json!({
                "id": "spacesuit-radio-1",
                "result": {
                    "userAgent": "codex_cli_rs/0.150.0",
                    "codexHome": "/workspace/.codex",
                    "platformFamily": "unix",
                    "platformOs": "linux",
                },
            })),
        ));
        input.extend(resume_session_reply(3, None));
        input.extend(resume_session_reply(4, None));
        input.extend(resume_session_reply(
            5,
            Some(serde_json::json!({
                "id": "spacesuit-radio-2",
                "result": {
                    "config": {
                        "model": "gpt-test",
                        "model_reasoning_effort": "high",
                        "approval_policy": "never",
                        "sandbox_mode": "danger-full-access",
                    },
                    "origins": {},
                },
            })),
        ));
        let mut session_request = 6;
        for (index, result) in app_server_results.into_iter().enumerate() {
            input.extend(resume_session_reply(session_request, None));
            input.extend(resume_session_reply(
                session_request + 1,
                Some(serde_json::json!({
                    "id": format!("spacesuit-radio-{}", index + 3),
                    "result": result,
                })),
            ));
            session_request += 2;
        }
        input
    }

    pub(super) fn idle_thread(thread: &str) -> Value {
        serde_json::json!({
            "thread": {"id": thread, "status": {"type": "idle"}, "turns": []},
        })
    }

    pub(super) fn resumed_thread(thread: &str) -> Value {
        serde_json::json!({
            "thread": {"id": thread, "status": {"type": "idle"}, "turns": []},
            "model": "gpt-test",
            "reasoningEffort": "high",
            "cwd": "/workspace",
            "approvalPolicy": "never",
            "sandbox": {"type": "dangerFullAccess"},
        })
    }

    pub(super) fn scripted_driver(
        binding: &RadioBinding,
        compatibility: crate::AcceptedDriverCompatibility,
        results: Vec<Value>,
        result_staging_root: PathBuf,
    ) -> (NativeCodexDriver, CapturedSessionOutput) {
        let (driver, output, _) =
            scripted_driver_with_events(binding, compatibility, results, result_staging_root);
        (driver, output)
    }

    fn scripted_driver_with_events(
        binding: &RadioBinding,
        compatibility: crate::AcceptedDriverCompatibility,
        results: Vec<Value>,
        result_staging_root: PathBuf,
    ) -> (NativeCodexDriver, CapturedSessionOutput, StopSessionInput) {
        fs::create_dir_all(
            result_staging_root
                .parent()
                .expect("scripted result staging has a parent"),
        )
        .unwrap();
        let identity = AgentSessionIdentity::new(
            Identifier::new(binding.target.project_id.as_str()).unwrap(),
            Identifier::new(binding.target.environment_id.as_str()).unwrap(),
            Identifier::new(binding.target.stable_app_server_id.as_str()).unwrap(),
            binding.target.environment_generation,
        )
        .unwrap();
        let pending = PendingDriverRouteBinding::new(
            binding.binding_id.clone(),
            binding.target.project_id.clone(),
            binding.target.environment_id.clone(),
            binding.target.environment_generation,
            environment().session.credential_ref,
            binding.target.stable_app_server_id.clone(),
            binding.target.app_server_process_generation,
            binding.target.plan_fingerprint.clone(),
            compatibility.digest().unwrap(),
        )
        .unwrap();
        let output = CapturedSessionOutput::default();
        let input = StopSessionInput(Arc::new(Mutex::new(Cursor::new(scripted_session_input(
            &identity, results,
        )))));
        let driver = NativeCodexDriver::connect_environment_session(
            input.clone(),
            output.clone(),
            identity,
            pending,
            compatibility,
            Box::<MappedAttachmentResolver>::default(),
            result_staging_root,
        )
        .unwrap();
        (driver, output, input)
    }

    pub(super) fn existing_driver_binding(
        driver: &NativeCodexDriver,
        binding: &RadioBinding,
    ) -> DriverBinding {
        DriverBinding::Existing(
            ExistingDriverThreadBinding::from_new(
                NewDriverThreadBinding::new(driver.route_binding().clone(), binding.radio_fence)
                    .unwrap(),
                binding.codex_thread_ref.clone().unwrap(),
                1,
            )
            .unwrap(),
        )
    }

    pub(super) fn slack_identity() -> SlackAuthIdentity {
        SlackAuthIdentity {
            team_id: RadioId::new("tenant-1").unwrap(),
            bot_user_id: RadioId::new("bot-user-1").unwrap(),
            bot_id: RadioId::new("bot-1").unwrap(),
        }
    }

    fn slack_message_frame(
        delivery_id: &str,
        message_id: &str,
        provider_thread_id: &str,
        text: &str,
        app_mention: bool,
    ) -> String {
        serde_json::json!({
            "type": "events_api",
            "envelope_id": delivery_id,
            "payload": {
                "api_app_id": "application-1",
                "team_id": "tenant-1",
                "event": {
                    "type": if app_mention { "app_mention" } else { "message" },
                    "user": "owner-1",
                    "channel": "channel-1",
                    "thread_ts": provider_thread_id,
                    "ts": message_id,
                    "text": text,
                },
            },
        })
        .to_string()
    }

    pub(super) fn assert_exact_thread_resume_requests(
        output: &CapturedSessionOutput,
        thread: &str,
    ) {
        let requests = output
            .app_server_sends()
            .into_iter()
            .filter(|request| {
                matches!(
                    request.get("method").and_then(Value::as_str),
                    Some("thread/read" | "thread/resume" | "turn/start")
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            requests
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "turn/start"]
        );
        assert!(
            requests
                .iter()
                .all(|request| request["params"]["threadId"] == thread)
        );
    }

    pub(super) fn install_environment_credential_for(
        config: &HubConfig,
        credential_ref: &RadioId,
        host: &RadioId,
    ) {
        let directory = config
            .secrets_root
            .join("environment-ssh")
            .join(credential_ref.as_str());
        fs::create_dir(&directory).unwrap();
        set_private_mode(&directory, 0o700).unwrap();
        for (name, value) in [
            ("id_ed25519", "test-private-key".to_owned()),
            ("id_ed25519.pub", ssh_public_key()),
            (
                "known_hosts",
                format!("[{}]:22 {}\n", host.as_str(), ssh_public_key()),
            ),
        ] {
            fs::write(directory.join(name), value).unwrap();
            set_private_mode(&directory.join(name), 0o600).unwrap();
        }
    }

    #[test]
    fn raw_slack_fork_materializes_a_distinct_root_that_continues_only_the_fork() {
        let test_name = "raw-slack-fork-distinct-root";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(raw_slack_provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let environment = environment();
        state.bind_environment(None, environment.clone()).unwrap();
        state
            .set_default_environment(&project.project_id, &environment.environment_id)
            .unwrap();

        let source_thread = RadioId::new("019c1234-1234-7000-8000-123456789abc").unwrap();
        let fork_thread = RadioId::new("019c1234-1234-7000-8000-fedcbafedcba").unwrap();
        let source_candidate = raw_slack_candidate("owner-1", "provider-root-source-fork", false);
        let source_attachment = HubProviderAttachment {
            input_after: None,
            provider_attachment_id: deterministic_attachment_id(
                &project.provider_registration_id,
                &source_candidate,
            )
            .unwrap(),
            project_id: project.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            provider_registration_id: project.provider_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            provider_thread_id: source_candidate.provider_thread_id.clone(),
            principal_id: source_candidate.owner_user_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: environment.route_generation,
            },
        };
        state
            .attach_existing_provider_root(source_attachment.clone(), source_thread.clone(), 1)
            .unwrap();
        runtime.commit(state).unwrap();
        let source_binding = persisted_attachment_binding(
            &runtime.state,
            runtime
                .state
                .provider_attachment(&source_attachment.provider_attachment_id)
                .unwrap(),
        )
        .unwrap();
        let (mut source_driver, source_output) = scripted_driver(
            &source_binding,
            environment.driver_compatibility.clone(),
            vec![
                idle_thread(source_thread.as_str()),
                resumed_thread(source_thread.as_str()),
                resumed_thread(fork_thread.as_str()),
            ],
            config.state_root.join("scripted-source-results"),
        );
        let fork_frame = slack_message_frame(
            "delivery-raw-fork",
            "1700000001.000001",
            source_candidate.provider_thread_id.as_str(),
            "<@bot-user-1> /fork",
            true,
        );
        let fork_ingress = normalize_test_socket_message(
            &fork_frame,
            &slack_identity(),
            &RadioId::new("application-1").unwrap(),
            &source_binding.provider_route(),
            RadioTimestamp::new("2026-08-30T20:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(fork_ingress.action, InboundAction::ForkThread));
        let source_driver_binding = existing_driver_binding(&source_driver, &source_binding);
        let fork_events = source_driver
            .dispatch(
                DriverCommandEnvelope::new(
                    RadioId::new("command-raw-fork").unwrap(),
                    RadioId::new("idempotency-raw-fork").unwrap(),
                    0,
                    source_driver_binding,
                    DriverCommand::ForkThread,
                )
                .unwrap(),
            )
            .unwrap();
        let [fork_event] = fork_events.as_slice() else {
            panic!("expected one fork event");
        };
        let DriverEvent::ThreadResult {
            operation: crate::DriverThreadOperation::Fork,
            state: crate::DriverOperationState::Applied,
            thread_ref: applied_fork,
            thread_generation: 1,
        } = &fork_event.event
        else {
            panic!("expected an applied fork event");
        };
        assert_eq!(applied_fork.as_str(), fork_thread.as_str());
        let mut source_core = RadioCore::new(source_binding.clone());
        source_core
            .apply_thread_fork(applied_fork.clone(), 1)
            .unwrap();
        assert_eq!(
            source_core.last_thread_fork(),
            Some((
                source_binding.codex_thread_ref.as_ref().unwrap(),
                &OpaqueRef::new(fork_thread.as_str()).unwrap(),
            ))
        );
        let source_requests = source_output.app_server_sends();
        assert_eq!(
            source_requests
                .iter()
                .filter_map(|request| request["method"].as_str())
                .filter(|method| method.starts_with("thread/"))
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "thread/fork"]
        );
        assert_eq!(
            source_requests
                .iter()
                .find(|request| request["method"] == "thread/fork")
                .unwrap()["params"]["threadId"],
            source_thread.as_str()
        );

        let fork_provider_root = RadioId::new("provider-root-materialized-fork").unwrap();
        let mut posted_root = None;
        HubLiveSlack::materialize_pending_fork_route(
            &mut runtime,
            &source_attachment.provider_attachment_id,
            source_binding.codex_thread_ref.as_ref().unwrap(),
            &OpaqueRef::new(fork_thread.as_str()).unwrap(),
            1,
            |conversation_id, _request_id, _text| {
                assert_eq!(conversation_id, &project.conversation_id);
                posted_root = Some(fork_provider_root.clone());
                Ok(fork_provider_root.clone())
            },
        )
        .unwrap();
        assert_eq!(posted_root.as_ref(), Some(&fork_provider_root));
        assert_ne!(
            fork_provider_root, source_attachment.provider_thread_id,
            "a fork must never reuse its source Slack root"
        );
        let fork_route = runtime.state.thread(&fork_thread).unwrap();
        let fork_attachment = runtime
            .state
            .provider_attachment(&fork_route.driver_route_id)
            .unwrap();
        assert_eq!(fork_attachment.provider_thread_id, fork_provider_root);
        assert_ne!(
            fork_attachment.provider_attachment_id,
            source_attachment.provider_attachment_id
        );

        let fork_binding = persisted_attachment_binding(&runtime.state, fork_attachment).unwrap();
        let (mut fork_driver, fork_output) = scripted_driver(
            &fork_binding,
            environment.driver_compatibility.clone(),
            vec![
                idle_thread(fork_thread.as_str()),
                resumed_thread(fork_thread.as_str()),
                serde_json::json!({
                    "turn": {"id": "019c1234-1234-7000-8000-111111111111"},
                }),
            ],
            config.state_root.join("scripted-fork-results"),
        );
        let continuation_frame = slack_message_frame(
            "delivery-fork-continuation",
            "1700000002.000002",
            fork_provider_root.as_str(),
            "continue the fork",
            false,
        );
        let continuation = normalize_test_socket_message(
            &continuation_frame,
            &slack_identity(),
            &RadioId::new("application-1").unwrap(),
            &fork_binding.provider_route(),
            RadioTimestamp::new("2026-08-30T20:01:00Z").unwrap(),
        )
        .unwrap();
        let InboundAction::Message {
            text: Some(continuation_text),
            attachments: None,
        } = continuation.action
        else {
            panic!("expected an ordinary continuation");
        };
        let fork_driver_binding = existing_driver_binding(&fork_driver, &fork_binding);
        fork_driver
            .dispatch(
                DriverCommandEnvelope::new(
                    RadioId::new("command-fork-continuation").unwrap(),
                    RadioId::new("idempotency-fork-continuation").unwrap(),
                    0,
                    fork_driver_binding,
                    DriverCommand::resume(Some(continuation_text), vec![]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        assert_exact_thread_resume_requests(&fork_output, fork_thread.as_str());
        assert!(fork_output.app_server_sends().iter().all(|request| {
            request["params"].get("threadId").is_none()
                || request["params"]["threadId"] != source_thread.as_str()
        }));

        drop(fork_driver);
        drop(source_driver);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn slack_root_resumes_exact_unattached_thread_in_the_default_environment() {
        let config = config("resume-unattached-thread-default-environment");
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let default_environment = environment();
        state
            .bind_environment(None, default_environment.clone())
            .unwrap();
        state
            .set_default_environment(&project.project_id, &default_environment.environment_id)
            .unwrap();
        let codex_thread_id = RadioId::new("codex-thread-existing-other").unwrap();
        runtime.commit(state).unwrap();
        install_environment_credential_for(
            &config,
            &default_environment.session.credential_ref,
            &default_environment.session.host,
        );
        let state = &runtime.state;
        let project = state.project(&project.project_id).unwrap().clone();
        let delivery = SlackHubResumeDelivery {
            delivery_id: RadioId::new("delivery-resume-other").unwrap(),
            provider_thread_id: RadioId::new("provider-root-resume-other").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: true,
            codex_thread_id,
        };

        let context = hub_resume_context(state, &project, &delivery).unwrap();
        assert_eq!(
            context.environment.environment_id,
            default_environment.environment_id
        );
        assert_eq!(
            context.attachment.environment_id,
            default_environment.environment_id
        );
        let identity = AgentSessionIdentity::new(
            Identifier::new(project.project_id.as_str()).unwrap(),
            Identifier::new(default_environment.environment_id.as_str()).unwrap(),
            Identifier::new(default_environment.app_server_instance_id.as_str()).unwrap(),
            default_environment.environment_generation,
        )
        .unwrap();
        TEST_HUB_RESUME_SESSION_INPUT.with(|input| {
            assert!(
                input
                    .borrow_mut()
                    .replace(resume_session_input(&identity, &delivery.codex_thread_id))
                    .is_none()
            );
        });

        let observation = inspect_hub_resume_thread(&runtime, &context, &delivery).unwrap();
        assert_eq!(
            observation,
            HubResumeThreadObservation {
                codex_thread_id: delivery.codex_thread_id.clone(),
                thread_generation: 1,
                state: DriverThreadState::Active,
            }
        );
        let (next, binding) = apply_hub_resume_observation(
            &runtime.state,
            &project,
            &delivery,
            &context,
            &observation,
        )
        .unwrap();

        assert_eq!(
            binding.target.environment_id,
            default_environment.environment_id
        );
        assert_eq!(
            binding.codex_thread_ref.as_ref().map(OpaqueRef::as_str),
            Some(delivery.codex_thread_id.as_str())
        );
        let resumed_attachment = next
            .provider_attachment(&context.attachment.provider_attachment_id)
            .unwrap();
        assert_eq!(
            resumed_attachment.environment_id,
            default_environment.environment_id
        );
        assert!(matches!(
            &resumed_attachment.target,
            HubAttachmentTarget::Attached { codex_thread_id }
                if codex_thread_id == &delivery.codex_thread_id
        ));
        assert_eq!(next.provider_attachments().count(), 1);
        assert_eq!(
            next.thread(&delivery.codex_thread_id)
                .map(|thread| &thread.environment_id),
            Some(&default_environment.environment_id)
        );

        drop(runtime);
        fs::remove_dir_all(root("resume-unattached-thread-default-environment")).unwrap();
    }

    #[test]
    fn raw_explicit_resume_continues_only_in_the_reserved_non_default_environment() {
        let config = config("resume-unattached-thread-selected-environment");
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(raw_slack_provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let primary = environment();
        let secondary = secondary_environment();
        state.bind_environment(None, primary.clone()).unwrap();
        state.bind_environment(None, secondary.clone()).unwrap();
        state
            .set_default_environment(&project.project_id, &primary.environment_id)
            .unwrap();
        let root_candidate =
            raw_slack_candidate("owner-1", "provider-root-selected-environment", false);
        let attachment = HubProviderAttachment {
            input_after: None,
            provider_attachment_id: deterministic_attachment_id(
                &project.provider_registration_id,
                &root_candidate,
            )
            .unwrap(),
            project_id: project.project_id.clone(),
            environment_id: secondary.environment_id.clone(),
            provider_registration_id: project.provider_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            provider_thread_id: root_candidate.provider_thread_id.clone(),
            principal_id: RadioId::new("owner-1").unwrap(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: secondary.route_generation,
            },
        };
        state
            .reserve_provider_attachment(attachment.clone())
            .unwrap();
        runtime.commit(state).unwrap();
        install_environment_credential_for(
            &config,
            &secondary.session.credential_ref,
            &secondary.session.host,
        );
        let codex_thread_id = RadioId::new("codex-thread-official-secondary").unwrap();
        let resume_frame = slack_message_frame(
            "delivery-resume-secondary",
            "message-resume-secondary",
            root_candidate.provider_thread_id.as_str(),
            &format!("<@bot-user-1> /resume {codex_thread_id}"),
            true,
        );
        let (raw_candidate, delivery) = classify_test_hub_resume(
            &resume_frame,
            &slack_identity(),
            &RadioId::new("application-1").unwrap(),
        )
        .unwrap();
        assert_eq!(raw_candidate, root_candidate);

        let project = runtime.state.project(&project.project_id).unwrap().clone();
        let context = hub_resume_context(&runtime.state, &project, &delivery).unwrap();
        assert_eq!(context.environment.environment_id, secondary.environment_id);
        assert_eq!(context.attachment, attachment);
        let identity = AgentSessionIdentity::new(
            Identifier::new(project.project_id.as_str()).unwrap(),
            Identifier::new(secondary.environment_id.as_str()).unwrap(),
            Identifier::new(secondary.app_server_instance_id.as_str()).unwrap(),
            secondary.environment_generation,
        )
        .unwrap();
        TEST_HUB_RESUME_SESSION_INPUT.with(|input| {
            assert!(
                input
                    .borrow_mut()
                    .replace(resume_session_input(&identity, &delivery.codex_thread_id))
                    .is_none()
            );
        });
        let observation = inspect_hub_resume_thread(&runtime, &context, &delivery).unwrap();
        let (next, binding) = apply_hub_resume_observation(
            &runtime.state,
            &project,
            &delivery,
            &context,
            &observation,
        )
        .unwrap();
        assert_eq!(binding.target.environment_id, secondary.environment_id);
        assert_eq!(
            binding.codex_thread_ref.as_ref().map(OpaqueRef::as_str),
            Some(delivery.codex_thread_id.as_str())
        );
        assert_eq!(next.attachment_count(), 1);
        assert!(matches!(
            next.provider_attachment(&attachment.provider_attachment_id)
                .unwrap()
                .target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id == &delivery.codex_thread_id
        ));

        runtime.commit(next).unwrap();
        assert_eq!(
            runtime
                .state
                .project(&project.project_id)
                .unwrap()
                .default_environment_id
                .as_ref(),
            Some(&primary.environment_id)
        );
        assert_eq!(
            runtime
                .state
                .thread(&delivery.codex_thread_id)
                .map(|thread| &thread.environment_id),
            Some(&secondary.environment_id)
        );
        let (mut driver, output) = scripted_driver(
            &binding,
            secondary.driver_compatibility.clone(),
            vec![
                idle_thread(delivery.codex_thread_id.as_str()),
                resumed_thread(delivery.codex_thread_id.as_str()),
                serde_json::json!({
                    "turn": {"id": "019c1234-1234-7000-8000-222222222222"},
                }),
            ],
            config.state_root.join("scripted-secondary-results"),
        );
        let continuation_frame = slack_message_frame(
            "delivery-resume-secondary-continuation",
            "1700000003.000003",
            root_candidate.provider_thread_id.as_str(),
            "continue in the selected environment",
            false,
        );
        let continuation = normalize_test_socket_message(
            &continuation_frame,
            &slack_identity(),
            &RadioId::new("application-1").unwrap(),
            &binding.provider_route(),
            RadioTimestamp::new("2026-08-30T21:00:00Z").unwrap(),
        )
        .unwrap();
        let InboundAction::Message {
            text: Some(continuation_text),
            attachments: None,
        } = continuation.action
        else {
            panic!("expected an ordinary continuation");
        };
        let driver_binding = existing_driver_binding(&driver, &binding);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    RadioId::new("command-selected-environment-continuation").unwrap(),
                    RadioId::new("idempotency-selected-environment-continuation").unwrap(),
                    0,
                    driver_binding,
                    DriverCommand::resume(Some(continuation_text), vec![]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(binding.target.environment_id, secondary.environment_id);
        assert_ne!(binding.target.environment_id, primary.environment_id);
        assert_exact_thread_resume_requests(&output, delivery.codex_thread_id.as_str());

        drop(driver);
        drop(runtime);
        fs::remove_dir_all(root("resume-unattached-thread-selected-environment")).unwrap();
    }

    fn ssh_public_key() -> String {
        let mut wire = Vec::new();
        wire.extend_from_slice(&11_u32.to_be_bytes());
        wire.extend_from_slice(b"ssh-ed25519");
        wire.extend_from_slice(&32_u32.to_be_bytes());
        wire.extend_from_slice(&[7_u8; 32]);
        format!("ssh-ed25519 {}", STANDARD.encode(wire))
    }

    fn install_environment_credential(config: &HubConfig) {
        let directory = config.secrets_root.join("environment-ssh/ssh-credential-1");
        fs::create_dir(&directory).unwrap();
        set_private_mode(&directory, 0o700).unwrap();
        for (name, value) in [
            ("id_ed25519", "test-private-key".to_owned()),
            ("id_ed25519.pub", ssh_public_key()),
            (
                "known_hosts",
                format!("[environment.internal]:22 {}\n", ssh_public_key()),
            ),
        ] {
            fs::write(directory.join(name), value).unwrap();
            set_private_mode(&directory.join(name), 0o600).unwrap();
        }
    }

    #[test]
    fn app_home_is_owner_scoped_and_uses_only_registered_route_facts() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        let mut other_owner_project = project();
        other_owner_project.project_id = RadioId::new("project-2").unwrap();
        other_owner_project.project_channel_registration_id =
            RadioId::new("channel-route-2").unwrap();
        other_owner_project.conversation_id = RadioId::new("channel-2").unwrap();
        other_owner_project.authorized_principals = [RadioId::new("owner-2").unwrap()].into();
        state.register_project(other_owner_project).unwrap();
        state.bind_environment(None, environment()).unwrap();
        state
            .set_default_environment(
                &RadioId::new("project-1").unwrap(),
                &RadioId::new("environment-1").unwrap(),
            )
            .unwrap();
        let mut stopped_environment = environment();
        stopped_environment.environment_id = RadioId::new("environment-stopped").unwrap();
        stopped_environment.app_server_instance_id = RadioId::new("app-server-stopped").unwrap();
        stopped_environment.session.credential_ref =
            RadioId::new("ssh-credential-stopped").unwrap();
        state.bind_environment(None, stopped_environment).unwrap();

        state
            .reserve_provider_attachment(HubProviderAttachment {
                input_after: None,
                provider_attachment_id: RadioId::new("attachment-1").unwrap(),
                project_id: RadioId::new("project-1").unwrap(),
                environment_id: RadioId::new("environment-1").unwrap(),
                provider_registration_id: RadioId::new("provider-1").unwrap(),
                conversation_id: RadioId::new("channel-1").unwrap(),
                provider_thread_id: RadioId::new("provider-thread-1").unwrap(),
                principal_id: RadioId::new("owner-1").unwrap(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: 1,
                },
            })
            .unwrap();
        state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                RadioId::new("codex-thread-1").unwrap(),
                RadioId::new("attachment-1").unwrap(),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(
                &RadioId::new("attachment-1").unwrap(),
                &RadioId::new("codex-thread-1").unwrap(),
                1,
            )
            .unwrap();
        state
            .mark_environment_unavailable(
                &RadioId::new("project-1").unwrap(),
                &RadioId::new("environment-stopped").unwrap(),
                1,
            )
            .unwrap();
        let request = ProviderHomeOpened {
            delivery_id: RadioId::new("delivery-home").unwrap(),
            provider: crate::ProviderIdentity::slack(
                test_slack_installation_id(
                    &RadioId::new("tenant-1").unwrap(),
                    &RadioId::new("application-1").unwrap(),
                ),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            owner_user_id: RadioId::new("owner-1").unwrap(),
        };
        let provider_id = RadioId::new("provider-1").unwrap();
        let correlation_key = MissionControlCorrelationKey::from_bytes([7_u8; 32]);
        authorize_slack_app_home(&state, &provider_id, &request).unwrap();

        let snapshot = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &correlation_key,
            &provider_id,
            &request.owner_user_id,
            &RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap(),
            None,
        )
        .unwrap();
        assert!(snapshot.radio_enabled);
        assert_eq!(snapshot.projects.len(), 1);
        assert_eq!(snapshot.projects[0].environment_count, 2);
        assert_eq!(snapshot.projects[0].live_session_count, 0);
        assert_eq!(snapshot.projects[0].threads.unavailable, 1);
        assert!(!snapshot.projects[0].agents[0].shared_environment);
        assert!(snapshot.projects[0].environments.iter().any(|environment| {
            environment.environment_id.as_str() == "environment-1"
                && environment.is_default
                && environment.state == MissionControlEnvironmentState::Available
        }));
        assert!(snapshot.projects[0].environments.iter().any(|environment| {
            environment.environment_id.as_str() == "environment-stopped"
                && !environment.is_default
                && environment.state == MissionControlEnvironmentState::Unavailable
        }));
        let demanded_environment = state
            .environment(&RadioId::new("environment-1").unwrap())
            .unwrap();
        assert!(runtime_controller_probe_is_authorized(
            &state,
            None,
            Some(demanded_environment)
        ));

        let mut crossed_owner = request.clone();
        crossed_owner.owner_user_id = RadioId::new("owner-2").unwrap();
        assert_eq!(
            authorize_slack_app_home(&state, &provider_id, &crossed_owner)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        let mut crossed_installation = request;
        crossed_installation.provider = crate::ProviderIdentity::slack(
            RadioId::new("installation-2").unwrap(),
            RadioId::new("tenant-1").unwrap(),
            RadioId::new("application-1").unwrap(),
        );
        assert_eq!(
            authorize_slack_app_home(&state, &provider_id, &crossed_installation)
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
    }

    #[test]
    fn unfinished_environment_can_be_deleted_by_its_authorized_owner() {
        for retained_route in [None, Some(false), Some(true)] {
            check_unfinished_environment_deletion(retained_route);
        }
    }

    fn check_unfinished_environment_deletion(retained_route: Option<bool>) {
        let mut state = HubState::new();
        state.local_enable();
        let provider = provider();
        let project = project();
        state.register_provider(provider.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        let key = MissionControlCorrelationKey::from_bytes([12; 32]);
        let owner = RadioId::new("owner-1").unwrap();
        let now = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let mut capability =
            controller_capability_snapshot(&environment(), &lifecycle_capability(1), false);
        if let Some(ready) = retained_route {
            let route = environment();
            state.bind_environment(None, route.clone()).unwrap();
            if !ready {
                state
                    .mark_environment_unavailable(
                        &route.project_id,
                        &route.environment_id,
                        route.route_generation,
                    )
                    .unwrap();
            }
        }
        capability.environments.clear();
        capability.unfinished_launch = Some(
            serde_json::from_value(json!({
                "contractVersion": RUNTIME_CONTROLLER_CONTRACT_VERSION,
                "operation": "create-fresh-environment", "idempotencyKey": "creation-1",
                "runtimeId": "local-runtime", "projectId": "project-1",
                "outcome": "pending", "creationIdempotencyKey": "creation-1", "operationId": "launch-operation-1",
                "environmentId": "environment-1"
            }))
            .unwrap(),
        );
        capability.validate().unwrap();
        let snapshot = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &now,
            Some(&capability),
        )
        .unwrap();
        let partial = &snapshot.projects[0].environments[0];
        assert_eq!(partial.state, MissionControlEnvironmentState::Unavailable);
        assert!(partial.chooser_correlation.is_none());
        assert!(partial.stop_correlation.is_none());
        assert!(partial.restart_correlation.is_none());
        let control = ProviderLifecycleControl {
            delivery_id: RadioId::new("partial-delete-delivery").unwrap(),
            job_id: RadioId::new("partial-delete-job").unwrap(),
            provider: provider.identity(),
            owner_user_id: owner.clone(),
            route_correlation: partial.delete_correlation.clone().unwrap(),
            action: HubLifecycleAction::Delete,
            content_digest: Digest::of_text("delete"),
        };
        let selected = authorize_mission_control_lifecycle_control(
            &state,
            &key,
            Some(&capability),
            &control,
            &now,
        )
        .unwrap();
        let selected_capability = selected.lifecycle_capability.unwrap();
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: control.delivery_id.clone(),
            job_id: control.job_id.clone(),
            provider_thread_id: RadioId::new("partial-delete-thread").unwrap(),
            principal_id: owner,
            is_new_root: false,
            expected_environment_generation: None,
            expected_app_server_process_generation: None,
            controller_capability_revision: Some(selected_capability.revision().unwrap()),
            content_digest: control.content_digest.clone(),
            action: HubLifecycleAction::Delete,
            environment_id: Some(selected.environment_id),
        };
        let job = new_hub_lifecycle_job(&project, &selected_capability, &delivery).unwrap();
        state.accept_lifecycle_job(job.clone()).unwrap();
        if retained_route.is_some() {
            state.fence_lifecycle_environment(&job.job_id).unwrap();
        }
        let directory = root("unfinished-environment-delete");
        let store = HubStateStore::open(&directory).unwrap();
        store.write(&state).unwrap();
        state = store.read().unwrap().unwrap();
        assert!(pending_lifecycle_controller_work_is_authorized(
            &state, &job
        ));
        let request = job.mutation_request().unwrap();
        assert_eq!(
            request.creation_idempotency_key.as_ref().unwrap().as_str(),
            "creation-1"
        );
        assert_eq!(request.retain_state, Some(false));
        assert!(request.expected_environment_generation.is_none());
        for action in [HubLifecycleAction::Stop, HubLifecycleAction::Restart] {
            let mut crossed = control.clone();
            crossed.action = action;
            assert!(
                authorize_mission_control_lifecycle_control(
                    &state,
                    &key,
                    Some(&capability),
                    &crossed,
                    &now
                )
                .is_err()
            );
        }
        let mut foreign = control.clone();
        foreign.owner_user_id = RadioId::new("another-owner").unwrap();
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                Some(&capability),
                &foreign,
                &now
            )
            .is_err()
        );
        capability
            .unfinished_launch
            .as_mut()
            .unwrap()
            .creation_idempotency_key = HostControlId::new("another-creation").unwrap();
        assert!(controller_capability_for_lifecycle_job(&capability, &job).is_none());
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        if retained_route.is_some() {
            let route = environment();
            state
                .mark_environment_unavailable(
                    &route.project_id,
                    &route.environment_id,
                    route.route_generation,
                )
                .unwrap();
            state
                .begin_environment_cleanup(
                    &route.project_id,
                    &route.environment_id,
                    route.route_generation,
                    &route.session.credential_ref,
                )
                .unwrap();
            state
                .unregister_environment(
                    &route.project_id,
                    &route.environment_id,
                    Some(route.route_generation),
                    &route.session.credential_ref,
                )
                .unwrap();
        }
        store.write(&state).unwrap();
        state = store.read().unwrap().unwrap();
        assert!(state.environment(&job.environment_id).is_none());
        assert!(state.project(&job.project_id).is_some());
        assert!(pending_lifecycle_controller_work_is_authorized(
            &state,
            state.lifecycle_job(&job.job_id).unwrap()
        ));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn lifecycle_controls_keep_action_and_permissions_without_cached_revision_agreement() {
        let mut state = HubState::new();
        state.local_enable();
        let provider = provider();
        let project = project();
        let environment = environment();
        state.register_provider(provider.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        state.bind_environment(None, environment.clone()).unwrap();

        let key = MissionControlCorrelationKey::from_bytes([12_u8; 32]);
        let owner = RadioId::new("owner-1").unwrap();
        let observed_at = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let unregistered = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &observed_at,
            None,
        )
        .unwrap();
        let unregistered_environment = &unregistered.projects[0].environments[0];
        assert!(!unregistered_environment.lifecycle_registered);
        assert!(unregistered_environment.stop_correlation.is_none());
        assert!(unregistered_environment.restart_correlation.is_none());

        let unavailable = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &observed_at,
            None,
        )
        .unwrap();
        let unavailable_environment = &unavailable.projects[0].environments[0];
        assert!(!unavailable_environment.lifecycle_registered);
        assert!(unavailable_environment.stop_correlation.is_none());
        assert!(unavailable_environment.restart_correlation.is_none());

        let profile = lifecycle_capability(1);
        let mut controller_capability =
            controller_capability_snapshot(&environment, &profile, true);
        controller_capability.environments[0].delete_supported = true;
        let available = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &observed_at,
            Some(&controller_capability),
        )
        .unwrap();
        let available_environment = &available.projects[0].environments[0];
        let stop = available_environment.stop_correlation.clone().unwrap();
        let restart = available_environment.restart_correlation.clone().unwrap();
        let delete = available_environment.delete_correlation.clone().unwrap();
        let mut stop_only_capability = controller_capability.clone();
        stop_only_capability.environments[0].restart_supported = false;
        stop_only_capability.environments[0].delete_supported = false;
        let stop_only = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &observed_at,
            Some(&stop_only_capability),
        )
        .unwrap();
        let stop_only_environment = &stop_only.projects[0].environments[0];
        assert!(stop_only_environment.stop_correlation.is_some());
        assert!(stop_only_environment.restart_correlation.is_none());
        assert!(stop_only_environment.delete_correlation.is_none());
        let request = |action, route_correlation: RadioId, suffix: &str| ProviderLifecycleControl {
            delivery_id: RadioId::new(format!("delivery-lifecycle-{suffix}")).unwrap(),
            job_id: RadioId::new(format!("job-lifecycle-{suffix}")).unwrap(),
            provider: crate::ProviderIdentity::slack(
                provider.installation_id.clone(),
                provider.tenant_id.clone(),
                provider.application_id.clone(),
            ),
            owner_user_id: owner.clone(),
            route_correlation,
            action,
            content_digest: Digest::of_text(suffix),
        };
        for exact in [
            request(HubLifecycleAction::Stop, stop.clone(), "stop"),
            request(HubLifecycleAction::Restart, restart.clone(), "restart"),
            request(HubLifecycleAction::Delete, delete.clone(), "delete"),
        ] {
            let choice = authorize_mission_control_lifecycle_control(
                &state,
                &key,
                Some(&controller_capability),
                &exact,
                &observed_at,
            )
            .unwrap();
            assert_eq!(choice.project.project_id, project.project_id);
            assert_eq!(choice.environment_id, environment.environment_id);
        }
        let delete_request = request(
            HubLifecycleAction::Delete,
            delete.clone(),
            "delete-withdrawn",
        );
        for capability in [None, Some(&stop_only_capability)] {
            assert!(
                authorize_mission_control_lifecycle_control(
                    &state,
                    &key,
                    capability,
                    &delete_request,
                    &observed_at
                )
                .is_err()
            );
        }
        let before = state.clone();
        let mut crossed_owner = delete_request.clone();
        crossed_owner.owner_user_id = RadioId::new("another-owner").unwrap();
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                Some(&controller_capability),
                &crossed_owner,
                &observed_at
            )
            .is_err()
        );
        let expired_at = RadioTimestamp::new("2026-08-31T01:00:00Z").unwrap();
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                Some(&controller_capability),
                &delete_request,
                &expired_at
            )
            .is_err()
        );
        assert_eq!(state, before);
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                Some(&stop_only_capability),
                &request(
                    HubLifecycleAction::Restart,
                    restart.clone(),
                    "restart-not-supported",
                ),
                &observed_at,
            )
            .is_err()
        );
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                None,
                &request(HubLifecycleAction::Stop, stop.clone(), "demand-stop"),
                &observed_at,
            )
            .is_err()
        );
        for crossed in [
            request(HubLifecycleAction::Restart, stop.clone(), "crossed-stop"),
            request(HubLifecycleAction::Stop, restart.clone(), "crossed-restart"),
            request(HubLifecycleAction::Delete, stop.clone(), "crossed-delete"),
            request(
                HubLifecycleAction::Stop,
                delete.clone(),
                "crossed-delete-stop",
            ),
        ] {
            assert!(
                authorize_mission_control_lifecycle_control(
                    &state,
                    &key,
                    Some(&controller_capability),
                    &crossed,
                    &observed_at,
                )
                .is_err()
            );
        }
        assert!(
            authorize_mission_control_lifecycle_control(
                &state,
                &key,
                None,
                &request(HubLifecycleAction::Restart, stop.clone(), "demand-crossed"),
                &observed_at,
            )
            .is_err()
        );

        controller_capability.environments[0].profile_generation = 2;
        controller_capability.environments[0].environment_generation = 3;
        controller_capability.environments[0].app_server_process_generation = 3;
        for retained in [
            request(HubLifecycleAction::Stop, stop.clone(), "stale-stop"),
            request(HubLifecycleAction::Delete, delete, "stale-delete"),
            request(
                HubLifecycleAction::Restart,
                restart.clone(),
                "stale-restart",
            ),
        ] {
            assert!(
                authorize_mission_control_lifecycle_control(
                    &state,
                    &key,
                    Some(&controller_capability),
                    &retained,
                    &observed_at,
                )
                .is_ok()
            );
        }

        let refreshed_profile = lifecycle_capability(2);
        let refreshed_controller_capability =
            controller_capability_snapshot(&environment, &refreshed_profile, true);
        let refreshed = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider.provider_registration_id,
            &owner,
            &observed_at,
            Some(&refreshed_controller_capability),
        )
        .unwrap();
        let refreshed_environment = &refreshed.projects[0].environments[0];
        assert!(refreshed_environment.stop_correlation.is_some());
        assert!(refreshed_environment.restart_correlation.is_some());
        for (action, correlation) in [
            (HubLifecycleAction::Stop, stop),
            (HubLifecycleAction::Restart, restart),
        ] {
            assert!(
                authorize_mission_control_lifecycle_control(
                    &state,
                    &key,
                    Some(&refreshed_controller_capability),
                    &request(action, correlation, "retained-view"),
                    &observed_at,
                )
                .is_ok()
            );
        }
    }

    #[test]
    fn persisted_attachment_rebases_to_current_realization_of_the_same_app_server() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-rebase-1").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-rebase-1").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
                input_after: None,
                provider_attachment_id: attachment_id.clone(),
                project_id: RadioId::new("project-1").unwrap(),
                environment_id: RadioId::new("environment-1").unwrap(),
                provider_registration_id: RadioId::new("provider-1").unwrap(),
                conversation_id: RadioId::new("channel-1").unwrap(),
                provider_thread_id: RadioId::new("provider-thread-rebase-1").unwrap(),
                principal_id: RadioId::new("owner-1").unwrap(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: 1,
                },
            })
            .unwrap();
        state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id.clone(),
                attachment_id.clone(),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(&attachment_id, &codex_thread_id, 1)
            .unwrap();
        let attachment = state.provider_attachment(&attachment_id).unwrap().clone();
        let original = persisted_attachment_binding(&state, &attachment).unwrap();

        let mut refreshed = environment();
        refreshed.route_generation = 2;
        refreshed.plan_fingerprint = Digest::of_text("refreshed-plan");
        refreshed.driver_compatibility = crate::AcceptedDriverCompatibility::new(
            "0.151.0",
            Digest::of_text("refreshed-runtime"),
            crate::DriverArchitecture::LinuxAmd64,
            crate::RequestUserInputCapability::UnsupportedFailVisible,
        )
        .unwrap();
        state.bind_environment(Some(1), refreshed).unwrap();

        let current = persisted_attachment_binding(&state, &attachment).unwrap();
        assert!(original.same_route_across_runtime_replacement(&current));
        assert_ne!(
            original.target.plan_fingerprint,
            current.target.plan_fingerprint
        );
        assert_ne!(
            original.target.driver_compatibility_key,
            current.target.driver_compatibility_key
        );
        let mut core = RadioCore::new(original);
        assert!(core.rebase_runtime_target(current.target.clone()).unwrap());
        assert_eq!(core.binding(), &current);
        assert!(core.workload_admission_open());
    }

    #[test]
    fn mission_control_thread_navigation_survives_volatile_updates_and_rejects_invalid_targets() {
        let mut state = HubState::new();
        state.local_enable();
        let provider = provider();
        let project = project();
        state.register_provider(provider.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-navigation").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-navigation").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
                input_after: None,
                provider_attachment_id: attachment_id.clone(),
                project_id: project.project_id.clone(),
                environment_id: RadioId::new("environment-1").unwrap(),
                provider_registration_id: provider.provider_registration_id.clone(),
                conversation_id: project.conversation_id.clone(),
                provider_thread_id: RadioId::new("provider-thread-navigation").unwrap(),
                principal_id: provider.owner_user_id.clone(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: 1,
                },
            })
            .unwrap();
        state
            .bind_thread(
                project.project_id.clone(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id.clone(),
                attachment_id.clone(),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(&attachment_id, &codex_thread_id, 1)
            .unwrap();

        let owner = provider.owner_user_id.clone();
        let provider_registration_id = provider.provider_registration_id.clone();
        let key = MissionControlCorrelationKey::from_bytes([13_u8; 32]);
        let observed_at = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let snapshot = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &key,
            &provider_registration_id,
            &owner,
            &observed_at,
            None,
        )
        .unwrap();
        let source = MissionControlNavigationIntent::Project {
            project_id: &project.project_id,
            environment_after: None,
            task_after: None,
        };
        let target = mission_control_navigation_intents(&snapshot, source.clone())
            .unwrap()
            .into_iter()
            .find(|intent| {
                matches!(
                    intent,
                    MissionControlNavigationIntent::Thread {
                        codex_thread_id: current,
                        ..
                    } if *current == &codex_thread_id
                )
            })
            .unwrap();
        let route_correlation = key
            .issue(
                MissionControlCorrelationPurpose::Navigation,
                MissionControlStaticAction::Navigate,
                &mission_control_navigation_claims(
                    &provider_registration_id,
                    &owner,
                    source,
                    target,
                )
                .unwrap(),
                &observed_at,
            )
            .unwrap();
        let request = ProviderNavigationRequest {
            delivery_id: RadioId::new("delivery-navigation").unwrap(),
            request_id: RadioId::new("request-navigation").unwrap(),
            provider: crate::ProviderIdentity::slack(
                provider.installation_id.clone(),
                provider.tenant_id.clone(),
                provider.application_id.clone(),
            ),
            owner_user_id: owner.clone(),
            route_correlation: route_correlation.clone(),
            content_digest: Digest::of_text("navigation"),
        };
        let mut refreshed = snapshot.clone();
        let agent = &mut refreshed.projects[0].agents[0];
        agent.state = MissionControlAgentState::Working;
        agent.current_step = Some("A newer volatile status".to_owned());
        agent.updated_at = Some(RadioTimestamp::new("2026-08-30T01:00:01Z").unwrap());
        assert_ne!(
            mission_control_revision(&snapshot).unwrap(),
            mission_control_revision(&refreshed).unwrap()
        );
        let selected = authorize_mission_control_navigation(
            &state,
            &refreshed,
            &key,
            &provider_registration_id,
            &MissionControlViewState::Project {
                project_id: project.project_id.clone(),
                environment_after: None,
                task_after: None,
            },
            &request,
            &observed_at,
        )
        .unwrap();
        assert!(matches!(
            selected,
            MissionControlViewState::Thread {
                ref project_id,
                codex_thread_id: ref selected_thread,
                request_page: 0,
            } if project_id == &project.project_id && selected_thread == &codex_thread_id
        ));
        let demanded_environment = state
            .environment(&RadioId::new("environment-1").unwrap())
            .unwrap();
        assert!(runtime_controller_probe_is_authorized(
            &state,
            None,
            Some(demanded_environment)
        ));

        let attachment =
            mission_control_conversation_attachment(&state, &provider_registration_id, &selected)
                .unwrap()
                .clone();
        assert_eq!(attachment.provider_attachment_id, attachment_id);
        assert!(
            mission_control_conversation_attachment(
                &state,
                &RadioId::new("wrong-provider").unwrap(),
                &selected,
            )
            .is_none()
        );
        assert!(
            mission_control_conversation_attachment(
                &state,
                &provider_registration_id,
                &MissionControlViewState::Overview,
            )
            .is_none()
        );
        assert!(
            mission_control_conversation_attachment(
                &state,
                &provider_registration_id,
                &MissionControlViewState::Thread {
                    project_id: RadioId::new("wrong-project").unwrap(),
                    codex_thread_id: codex_thread_id.clone(),
                    request_page: 0,
                },
            )
            .is_none()
        );

        // Explicit selection reads once; refresh and a URL-button click reuse
        // only the exact current attachment. Removal must invalidate the view.
        let mut link = MissionControlConversationLink::default();
        link.resolve(&attachment, Instant::now(), |target| {
            assert_eq!(target, &attachment);
            Ok("https://example.slack.com/archives/C123/p123456000001".to_owned())
        });
        assert!(!link.retain(&[&attachment]));
        link.resolve(&attachment, Instant::now(), |_| {
            panic!("cached link was fetched again")
        });
        assert_eq!(link.links().len(), 1);
        assert_ne!(
            app_home_revision(
                &snapshot,
                &selected,
                &observed_at,
                &link.links(),
                &link.blank_links()
            )
            .unwrap(),
            app_home_revision(&snapshot, &selected, &observed_at, &[], &[]).unwrap(),
        );
        let mut crossed = attachment.clone();
        crossed.provider_thread_id = RadioId::new("another-root").unwrap();
        assert!(link.retain(&[&crossed]));
        assert!(link.links().is_empty());

        // Lookup failure remains visible and does not permit target switching
        // to bypass the provider's retry deadline.
        link.resolve(&attachment, Instant::now(), |_| {
            Err(radio_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                "provider unavailable",
            ))
        });
        assert!(link.links().is_empty());
        let deadline = link.retry_after.unwrap();
        link.retain(&[]);
        link.resolve(&crossed, deadline - Duration::from_millis(1), |_| {
            panic!("lookup ignored backoff")
        });
        link.resolve(&crossed, deadline, |_| Ok("recovered-link".to_owned()));
        assert_eq!(link.links()[0].url, "recovered-link");
        assert!(link.retain(&[]));
        assert!(link.links().is_empty());

        // A missing root affects only that task. Other visible exact targets
        // still resolve in the same requested view.
        link.resolve(&attachment, Instant::now(), |_| {
            Err(radio_error(
                RadioErrorCode::ProviderUnavailable,
                false,
                "root missing",
            ))
        });
        assert!(link.retry_after.is_none());
        link.resolve(&crossed, Instant::now(), |_| {
            Ok("healthy-task-link".to_owned())
        });
        assert_eq!(link.links()[0].url, "healthy-task-link");
        link.retain(&[]);

        let mut removed = refreshed.clone();
        removed.projects[0].agents.clear();
        assert_eq!(
            authorize_mission_control_navigation(
                &state,
                &removed,
                &key,
                &provider_registration_id,
                &MissionControlViewState::Project {
                    project_id: project.project_id.clone(),
                    environment_after: None,
                    task_after: None,
                },
                &request,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );

        let mut crossed_target = refreshed.clone();
        crossed_target.projects[0].agents[0].codex_thread_id =
            RadioId::new("codex-thread-crossed").unwrap();
        assert_eq!(
            authorize_mission_control_navigation(
                &state,
                &crossed_target,
                &key,
                &provider_registration_id,
                &MissionControlViewState::Project {
                    project_id: project.project_id.clone(),
                    environment_after: None,
                    task_after: None,
                },
                &request,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );

        let mut crossed_owner = request.clone();
        crossed_owner.owner_user_id = RadioId::new("owner-2").unwrap();
        assert_eq!(
            authorize_mission_control_navigation(
                &state,
                &refreshed,
                &key,
                &provider_registration_id,
                &MissionControlViewState::Project {
                    project_id: project.project_id.clone(),
                    environment_after: None,
                    task_after: None,
                },
                &crossed_owner,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );

        assert_eq!(
            authorize_mission_control_navigation(
                &state,
                &refreshed,
                &key,
                &provider_registration_id,
                &MissionControlViewState::Overview,
                &request,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );

        let mut forged = request;
        forged.route_correlation = RadioId::new("mission-navigation-forged").unwrap();
        assert_eq!(
            authorize_mission_control_navigation(
                &state,
                &refreshed,
                &key,
                &provider_registration_id,
                &MissionControlViewState::Project {
                    project_id: project.project_id,
                    environment_after: None,
                    task_after: None,
                },
                &forged,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );
    }

    #[test]
    fn stalled_runtime_controller_io_does_not_block_the_caller_or_report_quiescence() {
        use std::os::unix::net::UnixListener;
        use std::sync::mpsc::RecvTimeoutError;

        let socket = root("stalled-runtime-controller").with_extension("sock");
        if let Some(parent) = socket.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let _ = fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let (accepted_sender, accepted_receiver) = mpsc::sync_channel(1);
        let (release_sender, release_receiver) = mpsc::sync_channel(1);
        let server = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            accepted_sender.send(()).unwrap();
            release_receiver.recv().unwrap();
            drop(stream);
        });

        let worker =
            RuntimeControllerWorker::start(RuntimeControllerClient::new(&socket).unwrap()).unwrap();
        worker
            .try_send(RuntimeControllerWorkerRequest::Capabilities)
            .unwrap();
        accepted_receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap();

        assert!(matches!(
            worker.results.try_recv(),
            Err(TryRecvError::Empty)
        ));
        // The Hub administration path remains responsive while the dedicated
        // Controller worker is stalled on external I/O.
        let hub_config = config("stalled-runtime-controller-admin");
        let mut runtime = HubRuntime::open(&hub_config).unwrap();
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut status = MemoryAdminStream::request(AdminAction::Status, &[]);
        let outcome = serve_admin(
            &mut status,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();
        assert!(!outcome.shutdown);
        assert!(status.response().ok);

        let (dropped_sender, dropped_receiver) = mpsc::sync_channel(1);
        let dropper = thread::spawn(move || {
            drop(worker);
            dropped_sender.send(()).unwrap();
        });
        assert!(matches!(
            dropped_receiver.recv_timeout(Duration::from_millis(100)),
            Err(RecvTimeoutError::Timeout)
        ));

        release_sender.send(()).unwrap();
        dropped_receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("Controller worker drop must finish after in-flight I/O ends");
        dropper.join().unwrap();
        server.join().unwrap();
        fs::remove_file(socket).unwrap();
        fs::remove_dir_all(root("stalled-runtime-controller-admin")).unwrap();
    }

    #[test]
    fn environment_chooser_preserves_current_owner_authority_across_observation_refresh() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let primary = environment();
        let secondary = secondary_environment();
        state.bind_environment(None, primary.clone()).unwrap();
        state.bind_environment(None, secondary.clone()).unwrap();
        state
            .set_environment_ready(&project.project_id, &primary.environment_id, false)
            .unwrap();

        let owner = RadioId::new("owner-1").unwrap();
        let correlation_key = MissionControlCorrelationKey::from_bytes([8_u8; 32]);
        let observed_at = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let snapshot = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &correlation_key,
            &project.provider_registration_id,
            &owner,
            &observed_at,
            None,
        )
        .unwrap();
        let projected = &snapshot.projects[0].environments;
        assert!(projected.iter().any(|environment| {
            environment.environment_id == primary.environment_id
                && environment.chooser_correlation.is_none()
        }));
        let secondary_correlation = projected
            .iter()
            .find(|environment| environment.environment_id == secondary.environment_id)
            .and_then(|environment| environment.chooser_correlation.clone())
            .unwrap();

        let request = environment_choice_request(
            secondary_correlation.clone(),
            "owner-1",
            "delivery-environment-choice",
        );
        let selected = authorize_creation_reuse_launcher(
            &state,
            &correlation_key,
            &request.provider,
            &request.owner_user_id,
            &request.launcher_correlation,
            &observed_at,
        )
        .unwrap();
        assert_eq!(selected.project.project_id, project.project_id);
        assert_eq!(selected.environment_id, secondary.environment_id);

        let forged = environment_choice_request(
            RadioId::new("environment-choice-forged").unwrap(),
            "owner-1",
            "delivery-environment-forged",
        );
        assert_eq!(
            authorize_creation_reuse_launcher(
                &state,
                &correlation_key,
                &forged.provider,
                &forged.owner_user_id,
                &forged.launcher_correlation,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );
        let crossed_owner = environment_choice_request(
            secondary_correlation.clone(),
            "owner-2",
            "delivery-environment-crossed-owner",
        );
        assert_eq!(
            authorize_creation_reuse_launcher(
                &state,
                &correlation_key,
                &crossed_owner.provider,
                &crossed_owner.owner_user_id,
                &crossed_owner.launcher_correlation,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );

        let mut advanced = secondary;
        advanced.route_generation = 2;
        advanced.environment_generation = 2;
        advanced.app_server_process_generation = 2;
        state.bind_environment(Some(1), advanced).unwrap();
        assert_eq!(
            authorize_creation_reuse_launcher(
                &state,
                &correlation_key,
                &request.provider,
                &request.owner_user_id,
                &request.launcher_correlation,
                &observed_at,
            )
            .unwrap()
            .environment_id,
            RadioId::new("environment-2").unwrap()
        );
    }

    #[test]
    fn static_mission_control_tokens_bind_action_owner_and_destination_across_reconnect() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-static-1").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-static-1").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
                input_after: None,
                provider_attachment_id: attachment_id.clone(),
                project_id: RadioId::new("project-1").unwrap(),
                environment_id: RadioId::new("environment-1").unwrap(),
                provider_registration_id: RadioId::new("provider-1").unwrap(),
                conversation_id: RadioId::new("channel-1").unwrap(),
                provider_thread_id: RadioId::new("provider-thread-static-1").unwrap(),
                principal_id: RadioId::new("owner-1").unwrap(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: 1,
                },
            })
            .unwrap();
        state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id.clone(),
                attachment_id.clone(),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(&attachment_id, &codex_thread_id, 1)
            .unwrap();
        let key = MissionControlCorrelationKey::from_bytes([11_u8; 32]);
        let observed_at = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let claims = agent_control_claims(
            &state,
            state.provider_attachment(&attachment_id).unwrap(),
            state.thread(&codex_thread_id).unwrap(),
        )
        .unwrap();
        let token = key
            .issue(
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Status,
                &claims,
                &observed_at,
            )
            .unwrap();
        let request = |owner: &str, provider: crate::ProviderIdentity, action: InboundAction| {
            SlackMissionControlAgentControl {
                delivery_id: RadioId::new("delivery-static").unwrap(),
                job_id: RadioId::new("job-static").unwrap(),
                message_id: RadioId::new("message-static").unwrap(),
                provider_timestamp: None,
                provider,
                owner_user_id: RadioId::new(owner).unwrap(),
                route_correlation: Some(token.clone()),
                action: SlackMissionControlAgentAction::Dispatch(action),
                content_digest: Digest::of_text("static"),
            }
        };
        let exact = request(
            "owner-1",
            crate::ProviderIdentity::slack(
                test_slack_installation_id(
                    &RadioId::new("tenant-1").unwrap(),
                    &RadioId::new("application-1").unwrap(),
                ),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            InboundAction::Status,
        );
        assert_eq!(
            authorize_mission_control_agent_control_with_key(
                &state,
                &[],
                &key,
                &exact,
                &observed_at,
            )
            .unwrap()
            .binding_id,
            attachment_id
        );
        for crossed in [
            request("owner-2", exact.provider.clone(), InboundAction::Status),
            request(
                "owner-1",
                crate::ProviderIdentity::slack(
                    RadioId::new("installation-2").unwrap(),
                    RadioId::new("tenant-1").unwrap(),
                    RadioId::new("application-1").unwrap(),
                ),
                InboundAction::Status,
            ),
            request("owner-1", exact.provider.clone(), InboundAction::ForkThread),
        ] {
            assert!(
                authorize_mission_control_agent_control_with_key(
                    &state,
                    &[],
                    &key,
                    &crossed,
                    &observed_at,
                )
                .is_err()
            );
        }

        let mut advanced = environment();
        advanced.route_generation = 2;
        advanced.app_server_process_generation = 2;
        advanced.plan_fingerprint = Digest::of_text("advanced-plan");
        advanced.driver_compatibility = crate::AcceptedDriverCompatibility::new(
            "0.151.0",
            Digest::of_text("advanced-runtime"),
            crate::DriverArchitecture::LinuxAmd64,
            crate::RequestUserInputCapability::UnsupportedFailVisible,
        )
        .unwrap();
        state.bind_environment(Some(1), advanced).unwrap();
        // A later turn or replacement Radio writer does not invalidate an
        // authenticated read-only control for this same selected task.
        let mut saved = serde_json::to_value(&state).unwrap();
        let route = saved["threads"]
            .as_object_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        route["threadGeneration"] = json!(3);
        route["radioFence"] = json!(2);
        state = serde_json::from_value(saved).unwrap();
        assert!(
            authorize_mission_control_agent_control_with_key(
                &state,
                &[],
                &key,
                &exact,
                &observed_at,
            )
            .is_ok()
        );
    }

    #[test]
    fn settings_options_preserve_server_order_and_use_only_the_current_models_efforts() {
        let model = |name: &str, efforts: &[&str]| crate::DriverModelOption {
            model_id: RadioId::new(name).unwrap(),
            display_name: BoundedText::new(name).unwrap(),
            efforts: efforts
                .iter()
                .map(|effort| RadioId::new(*effort).unwrap())
                .collect(),
            default_effort: Some(RadioId::new(efforts[0]).unwrap()),
            service_tiers: vec![],
            default_service_tier: None,
            is_default: false,
        };
        let models = vec![
            model("z-model", &["high", "low"]),
            model("a-model", &["low", "medium"]),
        ];
        let choices = settings_options(&models, None, crate::ActionKind::SetModel);
        assert_eq!(
            choices
                .iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            ["z-model", "a-model"]
        );
        let choices = settings_options(&models, Some("a-model"), crate::ActionKind::SetEffort);
        assert_eq!(
            choices
                .iter()
                .map(|(_, action)| action.clone())
                .collect::<Vec<_>>(),
            [
                InboundAction::SetEffort {
                    effort: RadioId::new("low").unwrap()
                },
                InboundAction::SetEffort {
                    effort: RadioId::new("medium").unwrap()
                },
            ]
        );
        for current in [None, Some("unavailable-model")] {
            assert!(settings_options(&models, current, crate::ActionKind::SetEffort).is_empty());
        }
    }

    #[test]
    fn native_settings_preserve_accepted_work_across_view_close_expiry_and_reconnect() {
        use std::io::BufRead;
        use std::net::TcpListener;
        let test_name = "native-settings-live";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let (state, core, binding, attachment_id, thread_id) = active_mission_control_context();
        runtime.commit(state).unwrap();
        let active = core.active_turn().unwrap().clone();
        let command_id = core
            .job(active.radio_job_id.as_ref().unwrap())
            .unwrap()
            .command_id
            .clone()
            .unwrap();
        let active_thread = json!({"thread": {
            "id": thread_id, "status": {"type": "active", "activeFlags": []},
            "turns": [{"id": active.turn_ref, "status": "inProgress"}],
        }});
        let mut resumed = resumed_thread(thread_id.as_str());
        resumed["thread"] = active_thread["thread"].clone();
        let catalog = json!({"data": [{
            "id": "picker-model", "model": "chosen-model", "displayName": "Chosen model",
            "supportedReasoningEfforts": [{"reasoningEffort": "high"}],
            "defaultReasoningEffort": "high", "serviceTiers": [],
            "defaultServiceTier": null, "isDefault": false,
        }], "nextCursor": null});
        let (mut driver, output) = scripted_driver(
            &binding,
            environment().driver_compatibility,
            vec![active_thread.clone(), resumed, active_thread, catalog],
            config.state_root.join("results"),
        );
        assert!(
            driver
                .restore_after_app_server_restart(
                    binding.codex_thread_ref.as_ref(),
                    core.thread_generation(),
                    Some(&command_id),
                    Some(
                        &TurnTarget::new(active.turn_ref.clone(), active.turn_generation).unwrap()
                    ),
                )
                .unwrap()
        );
        let initial_sends = output.app_server_sends().len();
        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        controller
            .accept_provider_capabilities(crate::AcceptedProviderCapabilities::slack(
                binding.provider.clone(),
            ))
            .unwrap();
        let issued_at = current_radio_timestamp().unwrap();
        let claims = agent_control_claims(
            &runtime.state,
            runtime.state.provider_attachment(&attachment_id).unwrap(),
            runtime.state.thread(&thread_id).unwrap(),
        )
        .unwrap();
        let route_correlation = runtime
            .mission_control_correlations
            .issue(
                MissionControlCorrelationPurpose::Agent,
                MissionControlStaticAction::Models,
                &claims,
                &issued_at,
            )
            .unwrap();
        let action = InboundAction::SetModel {
            model_id: RadioId::new("chosen-model").unwrap(),
        };
        let digest = controller.settings_authority_digest(&action, 0).unwrap();
        let choice = runtime
            .mission_control_correlations
            .issue(
                MissionControlCorrelationPurpose::Settings,
                MissionControlStaticAction::SetModel,
                digest.as_str().as_bytes(),
                &issued_at,
            )
            .unwrap();
        let view = SlackModalRef {
            view_id: RadioId::new("settings-view").unwrap(),
            hash: "view-hash".to_owned(),
        };
        let metadata = SlackSettingsMetadata {
            route_correlation,
            page: 0,
        };
        let request = SlackSettingsRequest {
            delivery_id: RadioId::new("settings-delivery").unwrap(),
            provider: binding.provider.clone(),
            owner_user_id: binding.owner_user_id.clone(),
            metadata: metadata.clone(),
            action: SlackSettingsAction::Select {
                view: view.clone(),
                action_kind: crate::ActionKind::SetModel,
                choice: choice.clone(),
                job_id: RadioId::new("settings-job").unwrap(),
                message_id: RadioId::new("settings-message").unwrap(),
                provider_timestamp: issued_at.clone(),
                content_digest: Digest::of_text("native selection event"),
            },
        };
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        http.set_nonblocking(true).unwrap();
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (_server, _) = socket.accept().unwrap();
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let port = router
            .route_port(
                attachment_id.clone(),
                ProjectNotificationPolicy::Off,
                binding.owner_user_id.clone(),
            )
            .unwrap();
        let service = HubRadioService {
            provider_attachment_id: attachment_id.clone(),
            service: RadioService::new(controller, port).unwrap(),
            settings_view: None,
        };
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider().provider_registration_id,
            router,
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(config.state_root.join("unused-controller.sock"))
                    .unwrap(),
            )
            .unwrap(),
            services: BTreeMap::from([(attachment_id.clone(), service)]),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let mut disabled = runtime.state.clone();
        disabled.local_panic();
        assert!(
            settings_binding(
                &disabled,
                &live.services,
                &runtime.mission_control_correlations,
                &binding.provider,
                &binding.owner_user_id,
                &metadata.route_correlation,
                &issued_at
            )
            .is_err()
        );
        assert_eq!(output.app_server_sends().len(), initial_sends);
        live.admit_settings(
            &mut runtime,
            &request,
            &binding,
            &choice,
            crate::ActionKind::SetModel,
        )
        .unwrap();
        let service = live.services.get_mut(&attachment_id).unwrap();
        let controller = service.service.controller();
        assert_eq!(controller.native_settings_revision(), 1);
        assert_eq!(controller.core().active_turn(), Some(&active));
        assert_eq!(
            controller
                .core()
                .job(&RadioId::new("settings-job").unwrap())
                .unwrap()
                .state,
            JobState::Authorized
        );
        let mut target = SettingsViewTarget {
            view: view.clone(),
            metadata: metadata.clone(),
            expires_at: mission_control_correlation_expiry(&metadata.route_correlation).unwrap(),
            rendered: Digest::of_text("initial"),
            accepted_job: Some(RadioId::new("settings-job").unwrap()),
        };
        target.rendered = settings_semantic_digest(service, &target).unwrap();
        service.settings_view = Some(target);
        live.refresh_settings_views(&runtime, &issued_at);
        assert_eq!(
            output.app_server_sends()[initial_sends..]
                .iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["model/list"]
        );
        assert!(matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));
        let close = SlackSettingsRequest {
            action: SlackSettingsAction::Close {
                view_id: view.view_id.clone(),
            },
            ..request.clone()
        };
        live.handle_settings(&mut runtime, &close, &issued_at)
            .unwrap();
        assert!(live.services[&attachment_id].settings_view.is_none());
        let expired = RadioTimestamp::new(
            (issued_at.instant() + jiff::SignedDuration::from_secs(601)).to_string(),
        )
        .unwrap();
        live.handle_settings(&mut runtime, &request, &expired)
            .unwrap();
        let controller = live.services[&attachment_id].service.controller();
        assert_eq!(controller.native_settings_revision(), 1);
        assert!(controller.has_unsettled_settings());
        assert_eq!(output.app_server_sends().len(), initial_sends + 1);
        assert_eq!(controller.core().pending_outbound().count(), 0);
        assert!(matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));

        let accepted_core = controller.core().snapshot_bytes().unwrap();
        let updates = std::thread::spawn(move || {
            for _ in 0..3 {
                let deadline = Instant::now() + Duration::from_secs(5);
                let (stream, _) = loop {
                    match http.accept() {
                        Ok(value) => break value,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < deadline,
                                "Settings retirement did not attempt its view update"
                            );
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(error) => panic!("{error}"),
                    }
                };
                // The listener is nonblocking; request reads must be blocking.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut reader = std::io::BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with("CONNECT slack.com:443 "));
                loop {
                    line.clear();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                }
                // No external traffic: failed presentation must still retire
                // the descriptor and preserve the accepted Settings job.
                reader.get_mut().write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
            }
        });
        let target = || SettingsViewTarget {
            view: view.clone(),
            metadata: metadata.clone(),
            expires_at: mission_control_correlation_expiry(&metadata.route_correlation).unwrap(),
            rendered: Digest::of_text("initial"),
            accepted_job: Some(RadioId::new("settings-job").unwrap()),
        };
        live.services.get_mut(&attachment_id).unwrap().settings_view = Some(target());
        live.refresh_settings_views(&runtime, &expired);
        assert!(live.services[&attachment_id].settings_view.is_none());
        live.services.get_mut(&attachment_id).unwrap().settings_view = Some(target());
        let removed = live.remove_service(&attachment_id).unwrap();
        assert!(removed.settings_view.is_none());
        assert_eq!(
            removed
                .service
                .controller()
                .core()
                .snapshot_bytes()
                .unwrap(),
            accepted_core
        );
        let refresh = SlackSettingsRequest {
            action: SlackSettingsAction::Refresh { view },
            ..request.clone()
        };
        live.handle_settings(&mut runtime, &refresh, &issued_at)
            .unwrap();
        updates.join().unwrap();
        assert!(live.services.is_empty());
        assert_eq!(output.app_server_sends().len(), initial_sends + 1);
        drop(live);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    fn active_mission_control_context() -> (HubState, RadioCore, RadioBinding, RadioId, RadioId) {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-control-1").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-control-1").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
                input_after: None,
                provider_attachment_id: attachment_id.clone(),
                project_id: RadioId::new("project-1").unwrap(),
                environment_id: RadioId::new("environment-1").unwrap(),
                provider_registration_id: RadioId::new("provider-1").unwrap(),
                conversation_id: RadioId::new("channel-1").unwrap(),
                provider_thread_id: RadioId::new("provider-thread-control-1").unwrap(),
                principal_id: RadioId::new("owner-1").unwrap(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: 1,
                },
            })
            .unwrap();
        state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id.clone(),
                attachment_id.clone(),
                None,
                1,
                1,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        state
            .finalize_provider_attachment(&attachment_id, &codex_thread_id, 1)
            .unwrap();
        let binding = persisted_attachment_binding(
            &state,
            state.provider_attachment(&attachment_id).unwrap(),
        )
        .unwrap();

        let mut core = RadioCore::new(binding.clone());
        core.ingest(restart_probe_ingress(
            &binding,
            "mission-control-active",
            "2026-08-30T01:00:00Z",
        ))
        .unwrap();
        let active_job = RadioId::new("job-mission-control-active").unwrap();
        assert_eq!(core.take_next_queued(), Some(active_job.clone()));
        core.assign_driver_command(
            &active_job,
            RadioId::new("command-mission-control-active").unwrap(),
        )
        .unwrap();
        core.register_driver_turn(
            binding.codex_thread_ref.clone().unwrap(),
            ActiveTurn {
                radio_job_id: Some(active_job),
                turn_ref: OpaqueRef::new("turn-mission-control-active").unwrap(),
                turn_generation: 2,
                app_server_process_generation: 1,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id.clone(),
                attachment_id.clone(),
                Some(1),
                2,
                2,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        (state, core, binding, attachment_id, codex_thread_id)
    }

    #[test]
    fn mission_control_active_turn_correlations_revalidate_exact_live_authority_without_mutation() {
        let (state, mut core, binding, attachment_id, codex_thread_id) =
            active_mission_control_context();
        let steer_correlation =
            OpaqueRef::new("radio-interaction-v1.steer-control-current").unwrap();
        let interrupt_correlation =
            OpaqueRef::new("radio-interaction-v1.interrupt-control-current").unwrap();
        core.register_pending_active_turn_controls(
            steer_correlation.clone(),
            interrupt_correlation.clone(),
            RadioTimestamp::new("2026-08-30T01:10:00Z").unwrap(),
        )
        .unwrap();

        let request =
            |owner: &str, suffix: &str, action: InboundAction| SlackMissionControlAgentControl {
                delivery_id: RadioId::new(format!("delivery-{suffix}")).unwrap(),
                job_id: RadioId::new(format!("job-{suffix}")).unwrap(),
                message_id: RadioId::new(format!("message-{suffix}")).unwrap(),
                provider_timestamp: None,
                provider: binding.provider.clone(),
                owner_user_id: RadioId::new(owner).unwrap(),
                route_correlation: None,
                action: SlackMissionControlAgentAction::Dispatch(action),
                content_digest: Digest::of_text(suffix),
            };
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();
        let before_authorization = core.snapshot_bytes().unwrap();
        let cores = [(&attachment_id, &core)];
        assert_eq!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &cores,
                &request(
                    "owner-1",
                    "valid-interrupt",
                    InboundAction::interactive_interrupt(interrupt_correlation.clone()),
                ),
                &observed_at,
            )
            .unwrap(),
            binding
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before_authorization);

        for rejected in [
            request(
                "owner-1",
                "forged-interrupt",
                InboundAction::interactive_interrupt(
                    OpaqueRef::new("radio-interaction-v1.forged-control-token").unwrap(),
                ),
            ),
            request(
                "owner-1",
                "crossed-action",
                InboundAction::interactive_steer(
                    BoundedText::new("wrong action").unwrap(),
                    interrupt_correlation.clone(),
                ),
            ),
            request(
                "owner-2",
                "crossed-owner",
                InboundAction::interactive_interrupt(interrupt_correlation.clone()),
            ),
        ] {
            assert_eq!(
                authorize_mission_control_agent_control_with_cores(
                    &state,
                    &cores,
                    &rejected,
                    &observed_at,
                )
                .unwrap_err()
                .code,
                RadioErrorCode::Authority
            );
        }
        assert_eq!(core.snapshot_bytes().unwrap(), before_authorization);
        assert_eq!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &cores,
                &request(
                    "owner-1",
                    "expired-interrupt",
                    InboundAction::interactive_interrupt(interrupt_correlation.clone()),
                ),
                &RadioTimestamp::new("2026-08-30T01:10:00Z").unwrap(),
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before_authorization);

        let mut advanced_state = state.clone();
        advanced_state
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                codex_thread_id,
                attachment_id.clone(),
                Some(2),
                3,
                3,
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
        assert_eq!(
            authorize_mission_control_agent_control_with_cores(
                &advanced_state,
                &cores,
                &request(
                    "owner-1",
                    "stale-thread-generation",
                    InboundAction::interactive_interrupt(interrupt_correlation.clone()),
                ),
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::StaleTurn
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before_authorization);
        let execution = request(
            "owner-1",
            "consume-interrupt",
            InboundAction::interactive_interrupt(interrupt_correlation.clone()),
        )
        .normalize(&binding.provider_route(), observed_at.clone())
        .unwrap();
        core.ingest(execution).unwrap();
        let before_replay = core.snapshot_bytes().unwrap();
        let cores = [(&attachment_id, &core)];
        assert_eq!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &cores,
                &request(
                    "owner-1",
                    "replayed-interrupt",
                    InboundAction::interactive_interrupt(interrupt_correlation),
                ),
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );
        assert_eq!(core.snapshot_bytes().unwrap(), before_replay);
    }

    // TC-ACC-RADIO-003: opening does not consume the request, and another
    // client's resolution retires its exact Home control.
    #[test]
    fn home_pending_controls_revalidate_owner_kind_route_expiry_and_resolution() {
        let (state, mut core, binding, attachment_id, codex_thread_id) =
            active_mission_control_context();
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();
        let expires_at = RadioTimestamp::new("2026-08-30T01:10:00Z").unwrap();
        let question = OpaqueRef::new("radio-interaction-v1.question-current").unwrap();
        let approval = OpaqueRef::new("radio-interaction-v1.approval-current").unwrap();
        let question_ref = OpaqueRef::new("question-request-1").unwrap();
        core.register_pending_request_user_input(
            question.clone(),
            question_ref.clone(),
            true,
            expires_at.clone(),
        )
        .unwrap();
        core.register_pending_inner_approval(
            approval.clone(),
            OpaqueRef::new("approval-request-1").unwrap(),
            expires_at.clone(),
        )
        .unwrap();
        let launcher = |kind, correlation: OpaqueRef| SlackMissionControlAgentControl {
            delivery_id: RadioId::new("home-pending-delivery").unwrap(),
            job_id: RadioId::new("home-pending-job").unwrap(),
            message_id: RadioId::new("home-pending-message").unwrap(),
            provider_timestamp: None,
            provider: binding.provider.clone(),
            owner_user_id: binding.owner_user_id.clone(),
            route_correlation: None,
            action: match kind {
                PendingOwnerRequestKind::Question => SlackMissionControlAgentAction::OpenQuestion {
                    trigger_id: Zeroizing::new("pending-modal-trigger".to_owned()),
                    interaction_correlation_ref: correlation,
                },
                PendingOwnerRequestKind::Approval => SlackMissionControlAgentAction::OpenApproval {
                    trigger_id: Zeroizing::new("pending-modal-trigger".to_owned()),
                    interaction_correlation_ref: correlation,
                },
            },
            content_digest: Digest::of_text("synthetic pending Home interaction"),
        };
        let before = core.snapshot_bytes().unwrap();
        for (kind, correlation) in [
            (PendingOwnerRequestKind::Question, &question),
            (PendingOwnerRequestKind::Approval, &approval),
        ] {
            let authorize = |state: &HubState,
                             core: &RadioCore,
                             request: &SlackMissionControlAgentControl,
                             at: &RadioTimestamp| {
                authorize_mission_control_agent_control_with_cores(
                    state,
                    &[(&attachment_id, core)],
                    request,
                    at,
                )
            };
            assert_eq!(
                authorize(
                    &state,
                    &core,
                    &launcher(kind, correlation.clone()),
                    &observed_at
                )
                .unwrap(),
                binding
            );
            assert_eq!(
                authorize(
                    &state,
                    &core,
                    &launcher(kind, correlation.clone()),
                    &expires_at
                )
                .is_ok(),
                kind == PendingOwnerRequestKind::Question
            );
            let mut crossed = launcher(kind, correlation.clone());
            crossed.owner_user_id = RadioId::new("other-owner").unwrap();
            assert!(authorize(&state, &core, &crossed, &observed_at).is_err());
            for provider in [
                crate::ProviderIdentity::slack(
                    RadioId::new("other-installation").unwrap(),
                    RadioId::new("tenant-1").unwrap(),
                    RadioId::new("application-1").unwrap(),
                ),
                crate::ProviderIdentity::slack(
                    test_slack_installation_id(
                        &RadioId::new("tenant-1").unwrap(),
                        &RadioId::new("application-1").unwrap(),
                    ),
                    RadioId::new("other-tenant").unwrap(),
                    RadioId::new("application-1").unwrap(),
                ),
                crate::ProviderIdentity::slack(
                    test_slack_installation_id(
                        &RadioId::new("tenant-1").unwrap(),
                        &RadioId::new("application-1").unwrap(),
                    ),
                    RadioId::new("tenant-1").unwrap(),
                    RadioId::new("other-application").unwrap(),
                ),
            ] {
                let mut crossed = launcher(kind, correlation.clone());
                crossed.provider = provider;
                assert!(authorize(&state, &core, &crossed, &observed_at).is_err());
            }
            let mut raw_route = launcher(kind, correlation.clone());
            raw_route.route_correlation = Some(RadioId::new("caller-supplied-route").unwrap());
            assert!(authorize(&state, &core, &raw_route, &observed_at).is_err());
            let mut advanced_state = state.clone();
            advanced_state
                .bind_thread(
                    RadioId::new("project-1").unwrap(),
                    RadioId::new("environment-1").unwrap(),
                    codex_thread_id.clone(),
                    attachment_id.clone(),
                    Some(2),
                    3,
                    3,
                    RadioFence::new(1).unwrap(),
                )
                .unwrap();
            assert!(
                authorize(
                    &advanced_state,
                    &core,
                    &launcher(kind, correlation.clone()),
                    &observed_at
                )
                .is_err()
            );
            let other_kind = if kind == PendingOwnerRequestKind::Question {
                PendingOwnerRequestKind::Approval
            } else {
                PendingOwnerRequestKind::Question
            };
            assert!(
                authorize(
                    &state,
                    &core,
                    &launcher(other_kind, correlation.clone()),
                    &observed_at
                )
                .is_err()
            );
        }
        assert_eq!(core.snapshot_bytes().unwrap(), before);
        assert_eq!(core.invalidate_resolved_server_request(&question_ref), 1);
        assert!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &[(&attachment_id, &core)],
                &launcher(PendingOwnerRequestKind::Question, question),
                &observed_at
            )
            .is_err()
        );
        assert!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &[(&attachment_id, &core)],
                &launcher(PendingOwnerRequestKind::Approval, approval.clone()),
                &observed_at
            )
            .is_ok()
        );
        let mut submission = launcher(PendingOwnerRequestKind::Approval, approval.clone());
        submission.action =
            SlackMissionControlAgentAction::Dispatch(InboundAction::InnerApprovalResponse {
                decision: crate::ApprovalDecision::Deny,
                interaction_correlation_ref: approval.clone(),
            });
        let exact = authorize_mission_control_agent_control_with_cores(
            &state,
            &[(&attachment_id, &core)],
            &submission,
            &observed_at,
        )
        .unwrap();
        core.ingest(
            submission
                .normalize(&exact.provider_route(), observed_at.clone())
                .unwrap(),
        )
        .unwrap();
        assert!(
            authorize_mission_control_agent_control_with_cores(
                &state,
                &[(&attachment_id, &core)],
                &launcher(PendingOwnerRequestKind::Approval, approval),
                &observed_at
            )
            .is_err()
        );
    }

    fn candidate(owner: &str, thread: &str, is_new_root: bool) -> ProviderRouteCandidate {
        ProviderRouteCandidate {
            provider: crate::ProviderIdentity::slack(
                test_slack_installation_id(
                    &RadioId::new("tenant-1").unwrap(),
                    &RadioId::new("application-1").unwrap(),
                ),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            owner_user_id: RadioId::new(owner).unwrap(),
            conversation_id: RadioId::new("channel-1").unwrap(),
            provider_thread_id: RadioId::new(thread).unwrap(),
            is_new_root,
        }
    }

    #[test]
    fn remote_pairing_requires_owned_ready_task_and_never_selects_default() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        state
            .bind_environment(None, secondary_environment())
            .unwrap();
        state
            .set_default_environment(&project.project_id, &RadioId::new("environment-2").unwrap())
            .unwrap();
        let owner = candidate("owner-1", "1712345.000001", false);
        let before = serde_json::to_vec(&state).unwrap();
        assert!(remote_pair_binding(&state, &project, &owner).is_err());
        assert_eq!(serde_json::to_vec(&state).unwrap(), before);
        let attachment = HubProviderAttachment {
            input_after: None,
            provider_attachment_id: RadioId::new("attachment-pair").unwrap(),
            project_id: project.project_id.clone(),
            environment_id: RadioId::new("environment-1").unwrap(),
            provider_registration_id: project.provider_registration_id.clone(),
            conversation_id: owner.conversation_id.clone(),
            provider_thread_id: owner.provider_thread_id.clone(),
            principal_id: owner.owner_user_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: 1,
            },
        };
        let mut reserved = state.clone();
        reserved
            .reserve_provider_attachment(attachment.clone())
            .unwrap();
        let blank = remote_pair_binding(&reserved, &project, &owner).unwrap();
        assert!(blank.codex_thread_ref.is_none());
        assert_eq!(blank.target.environment_id.as_str(), "environment-1");
        assert_eq!(reserved.thread_count(), 0);
        assert!(remote_pair_binding_is_current(&reserved, &blank));
        reserved
            .set_environment_ready(&project.project_id, &blank.target.environment_id, false)
            .unwrap();
        assert!(remote_pair_binding(&reserved, &project, &owner).is_err());
        state
            .attach_existing_provider_root(
                attachment,
                RadioId::new("codex-thread-pair").unwrap(),
                1,
            )
            .unwrap();
        let binding = remote_pair_binding(
            &state,
            &authorize_provider_project(&state, &owner).unwrap(),
            &owner,
        )
        .unwrap();
        assert_eq!(binding.target.environment_id.as_str(), "environment-1");
        // Pairing completion and interrupted-delivery notices recheck the exact owner route.
        assert!(remote_pair_binding_is_current(&state, &binding));
        let mut revoked = serde_json::to_value(&state).unwrap();
        revoked["projects"][project.project_id.as_str()]["authorizedPrincipals"] =
            serde_json::json!(["replacement-owner"]);
        let revoked: HubState = serde_json::from_value(revoked).unwrap();
        assert!(!remote_pair_binding_is_current(&revoked, &binding));
        let mut stale = binding.clone();
        stale.target.app_server_process_generation += 1;
        assert!(!remote_pair_binding_is_current(&state, &stale));
        assert_eq!(
            binding.codex_thread_ref.as_ref().unwrap().as_str(),
            "codex-thread-pair"
        );
        assert!(
            remote_pair_binding(
                &state,
                &project,
                &candidate("owner-1", "other-thread", false)
            )
            .is_err()
        );
        assert!(
            remote_pair_binding(
                &state,
                &project,
                &candidate("owner-1", "1712345.000001", true)
            )
            .is_err()
        );
        let mut authorized_colleague = project.clone();
        authorized_colleague
            .authorized_principals
            .insert(RadioId::new("colleague").unwrap());
        // Project membership alone never grants this owner's attachment.
        assert!(
            remote_pair_binding(
                &state,
                &authorized_colleague,
                &candidate("colleague", "1712345.000001", false)
            )
            .is_err()
        );
        assert!(
            authorize_provider_project(&state, &candidate("intruder", "1712345.000001", false))
                .is_err()
        );
        state
            .set_environment_ready(&project.project_id, &binding.target.environment_id, false)
            .unwrap();
        assert!(remote_pair_binding(&state, &project, &owner).is_err());
        assert!(!remote_pair_binding_is_current(&state, &binding));
        let receipt_id = RadioId::new("1712345.000002").unwrap();
        let digest = Digest::of_text("remote pairing request");
        assert!(
            state
                .remember_event(
                    &project.provider_registration_id,
                    &owner.conversation_id,
                    receipt_id.clone(),
                    digest.clone()
                )
                .unwrap()
        );
        assert!(
            !state
                .remember_event(
                    &project.provider_registration_id,
                    &owner.conversation_id,
                    receipt_id,
                    digest
                )
                .unwrap()
        );
        assert_eq!(state.outbox_count(), 0);
        assert_eq!(state.thread_count(), 1);
    }

    // TC-INT-RADIO-001: a rejected retained thread preserves its journal and
    // visible failure while another conversation remains eligible after restart.
    #[test]
    fn rejected_thread_recovery_preserves_durable_work_and_other_admission() {
        let test_name = "rejected-thread-recovery-isolation";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let (mut state, mut core, binding, attachment_id, thread_id) =
            active_mission_control_context();
        state
            .set_default_environment(&binding.target.project_id, &binding.target.environment_id)
            .unwrap();
        core.ingest(waiting_file_ingress(
            &binding,
            "recovery-queued",
            "2026-08-30T01:00:01Z",
        ))
        .unwrap();
        assert!(core.active_turn().is_some());
        assert_eq!(core.queued_job_ids().count(), 1);
        let saved_core = core.snapshot_bytes().unwrap();
        let radio_store = RadioStateStore::open(
            config
                .state_root
                .join("controllers")
                .join(attachment_id.as_str())
                .join("state"),
        )
        .unwrap();
        radio_store.write(&core).unwrap();
        runtime.commit(state).unwrap();
        let key = MissionControlCorrelationKey::from_bytes([17_u8; 32]);
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();

        for attempt in 0..2 {
            let before_failure = serde_json::to_vec(&runtime.state).unwrap();
            let mut retry_after = BTreeMap::new();
            let mut retry_started_at = BTreeMap::from([(
                attachment_id.clone(),
                Instant::now() - ENVIRONMENT_SESSION_RECOVERY_WINDOW,
            )]);
            assert!(!schedule_or_fence_failed_service(
                &mut runtime,
                &mut retry_after,
                &mut retry_started_at,
                &binding,
                &RadioError::rejected_thread_request(),
            ));
            assert_eq!(serde_json::to_vec(&runtime.state).unwrap(), before_failure);
            assert!(
                runtime
                    .state
                    .environment_ready(&binding.target.environment_id)
            );
            assert!(retry_after.contains_key(&attachment_id));
            assert!(retry_started_at.is_empty());
            assert_eq!(
                radio_store
                    .read()
                    .unwrap()
                    .unwrap()
                    .snapshot_bytes()
                    .unwrap(),
                saved_core
            );

            let snapshot = mission_control_snapshot(
                &runtime.state,
                &BTreeMap::new(),
                &key,
                &provider().provider_registration_id,
                &binding.owner_user_id,
                &observed_at,
                None,
            )
            .unwrap();
            let failed = snapshot.projects[0]
                .agents
                .iter()
                .find(|agent| agent.codex_thread_id == thread_id)
                .unwrap();
            assert_eq!(failed.state, MissionControlAgentState::Unavailable);
            let retained = persisted_attachment_binding(
                &runtime.state,
                runtime.state.provider_attachment(&attachment_id).unwrap(),
            )
            .unwrap();
            assert_eq!(retained.codex_thread_ref, binding.codex_thread_ref);

            let next = select_provider_binding_with_store(
                &mut runtime.state,
                &runtime.store,
                &candidate("owner-1", &format!("other-conversation-{attempt}"), true),
            )
            .unwrap();
            assert_eq!(next.target.environment_id, binding.target.environment_id);
            assert_ne!(next.binding_id, attachment_id);
            assert!(next.codex_thread_ref.is_none());
            let existing = select_provider_binding_with_store(
                &mut runtime.state,
                &runtime.store,
                &candidate("owner-1", &format!("other-conversation-{attempt}"), false),
            )
            .unwrap();
            assert_eq!(existing, next);
            drop(runtime);
            runtime = HubRuntime::open(&config).unwrap();
        }
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn failed_environment_session_gets_bounded_recovery_before_durable_fence() {
        let test_name = "failed-environment-session-fence";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        let environment = environment();
        state.bind_environment(None, environment.clone()).unwrap();
        runtime.commit(state).unwrap();
        let route = candidate("owner-1", "failed-environment-session", true);
        let binding = RadioBinding::new(
            RadioId::new("attachment-failed-environment-session").unwrap(),
            route.provider,
            route.owner_user_id,
            route.conversation_id,
            route.provider_thread_id,
            LocalBindingTarget {
                project_id: environment.project_id.clone(),
                environment_id: environment.environment_id.clone(),
                environment_generation: environment.environment_generation,
                stable_app_server_id: environment.app_server_instance_id.clone(),
                app_server_process_generation: environment.app_server_process_generation,
                plan_fingerprint: environment.plan_fingerprint.clone(),
                driver_compatibility_key: environment.driver_compatibility.digest().unwrap(),
            },
            None,
            RadioFence::new(1).unwrap(),
        )
        .unwrap();
        let mut retry_after = BTreeMap::from([(
            binding.binding_id.clone(),
            Instant::now() + Duration::from_secs(5),
        )]);
        let mut retry_started_at = BTreeMap::new();

        assert!(!schedule_or_fence_failed_service(
            &mut runtime,
            &mut retry_after,
            &mut retry_started_at,
            &binding,
            &radio_error(
                RadioErrorCode::DriverSession,
                true,
                "test environment session is unavailable",
            ),
        ));
        assert!(runtime.state.environment_ready(&environment.environment_id));
        assert!(retry_after.contains_key(&binding.binding_id));
        retry_started_at.insert(
            binding.binding_id.clone(),
            Instant::now() - ENVIRONMENT_SESSION_RECOVERY_WINDOW,
        );
        assert!(schedule_or_fence_failed_service(
            &mut runtime,
            &mut retry_after,
            &mut retry_started_at,
            &binding,
            &radio_error(
                RadioErrorCode::DriverSession,
                true,
                "test environment session is unavailable",
            ),
        ));
        assert!(retry_after.is_empty());
        assert!(retry_started_at.is_empty());
        assert!(!runtime.state.environment_ready(&environment.environment_id));
        assert!(!has_ready_environment_route(&runtime.state));
        drop(runtime);

        let restarted = HubRuntime::open(&config).unwrap();
        assert!(
            !restarted
                .state
                .environment_ready(&environment.environment_id)
        );
        drop(restarted);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn idle_provider_is_push_only_and_stopped_lifecycle_is_demand_driven() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        assert!(slack_connection_required(&state));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(!app_home_refresh_is_requested(&state, None));

        state.register_project(project()).unwrap();
        let environment = environment();
        state.bind_environment(None, environment.clone()).unwrap();
        assert!(has_ready_environment_route(&state));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(has_ready_environment_route(&state));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(runtime_controller_probe_is_authorized(
            &state,
            None,
            Some(&environment)
        ));

        state
            .mark_environment_unavailable(
                &environment.project_id,
                &environment.environment_id,
                environment.route_generation,
            )
            .unwrap();
        assert!(!has_ready_environment_route(&state));
        assert!(slack_connection_required(&state));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(runtime_controller_probe_is_authorized(
            &state,
            None,
            Some(&environment)
        ));
        assert!(!app_home_refresh_is_requested(&state, None));

        state
            .begin_environment_cleanup(
                &environment.project_id,
                &environment.environment_id,
                environment.route_generation,
                &environment.session.credential_ref,
            )
            .unwrap();
        assert!(!runtime_controller_probe_is_authorized(
            &state,
            None,
            Some(&environment)
        ));
        state
            .unregister_environment(
                &environment.project_id,
                &environment.environment_id,
                Some(environment.route_generation),
                &environment.session.credential_ref,
            )
            .unwrap();
        assert!(slack_connection_required(&state));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(!app_home_refresh_is_requested(&state, None));
    }

    // TC-INT-RADIO-001 / FR-RADIO-002-SLACK-SOCKET / FR-RADIO-007-LIFECYCLE:
    // exercise the live step, including real Socket Mode decoding, with counted
    // local downstream boundaries rather than only testing scheduling predicates.
    #[test]
    fn live_idle_steps_do_no_downstream_work_and_keep_accepting_provider_events() {
        use std::net::TcpListener;
        use std::os::unix::net::UnixListener;
        use tungstenite::{Message, WebSocket, protocol::Role};

        let test_name = "live-idle-downstream-counts";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let provider = raw_slack_provider();
        let environment = environment();
        let mut state = runtime.state.clone();
        state.local_enable();
        state.register_provider(provider.clone()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment.clone()).unwrap();
        state
            .attach_existing_provider_root(
                HubProviderAttachment {
                    input_after: None,
                    provider_attachment_id: RadioId::new("idle-attachment").unwrap(),
                    project_id: environment.project_id.clone(),
                    environment_id: environment.environment_id.clone(),
                    provider_registration_id: provider.provider_registration_id.clone(),
                    conversation_id: RadioId::new("channel-1").unwrap(),
                    provider_thread_id: RadioId::new("1700000000.000001").unwrap(),
                    principal_id: provider.owner_user_id.clone(),
                    target: HubAttachmentTarget::Reserved {
                        environment_route_generation: environment.route_generation,
                    },
                },
                RadioId::new("019c1234-1234-7000-8000-123456789abc").unwrap(),
                1,
            )
            .unwrap();
        state
            .mark_environment_unavailable(
                &environment.project_id,
                &environment.environment_id,
                environment.route_generation,
            )
            .unwrap();
        runtime.commit(state).unwrap();

        // Every HTTP method, including history, is forced through this local
        // listener. Nothing forwards the CONNECT request or reads token/content
        // bytes. An unexpected API call times out and remains countable here.
        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        http_proxy.set_nonblocking(true).unwrap();
        let take_http_attempts = || {
            let mut attempts = 0;
            while let Ok((connection, _)) = http_proxy.accept() {
                attempts += 1;
                drop(connection);
            }
            attempts
        };
        let controller_socket = config.state_root.join("c.sock");
        let controller = UnixListener::bind(&controller_socket).unwrap();
        controller.set_nonblocking(true).unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (server, _) = socket_listener.accept().unwrap();
        server.set_nodelay(true).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut pushed = WebSocket::from_raw_socket(server, Role::Server, None);
        let connection = SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        );
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider.provider_registration_id,
            router: HubSlackRouter::new(connection),
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(&controller_socket).unwrap(),
            )
            .unwrap(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        pushed
            .send(Message::Text(
                json!({
                    "type": "hello",
                    "connection_info": {"app_id": "application-1"},
                })
                .to_string()
                .into(),
            ))
            .unwrap();
        let initial_service_opens = SERVICE_OPEN_ATTEMPTS.get();

        for remove_route in [false, true] {
            if remove_route {
                let mut state = runtime.state.clone();
                state
                    .begin_environment_cleanup(
                        &environment.project_id,
                        &environment.environment_id,
                        environment.route_generation,
                        &environment.session.credential_ref,
                    )
                    .unwrap();
                state
                    .unregister_environment(
                        &environment.project_id,
                        &environment.environment_id,
                        Some(environment.route_generation),
                        &environment.session.credential_ref,
                    )
                    .unwrap();
                runtime.commit(state).unwrap();
                live.reconcile_committed_routes(&runtime.state);
                assert_eq!(runtime.state.environment_routes().count(), 0);
            }
            assert!(slack_connection_required(&runtime.state));
            let before = runtime.state.clone();
            for _ in 0..16 {
                // Make both deadlines due on every iteration so this cannot
                // pass merely by staying inside a polling/backoff interval.
                live.next_runtime_controller_health_check = Instant::now();
                live.next_app_home_refresh_check = Instant::now();
                live.step(&mut runtime, &config).unwrap();
            }
            assert_eq!(runtime.state, before);
            assert_eq!(take_http_attempts(), 0);
            assert_eq!(SERVICE_OPEN_ATTEMPTS.get(), initial_service_opens);
            assert!(live.services.is_empty());
            assert!(!live.runtime_controller_probe_in_flight);
            assert!(live.runtime_controller_job_in_flight.is_none());
            assert!(
                matches!(controller.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
            );

            pushed.send(Message::Ping(vec![1, 2, 3].into())).unwrap();
            live.step(&mut runtime, &config).unwrap();
            assert_eq!(pushed.read().unwrap(), Message::Pong(vec![1, 2, 3].into()));
        }

        // With no environment/profile, an actual authorized push is still
        // acknowledged. Its requested App Home projection is the first HTTP
        // attempt, which also proves the proxy counter is observing real I/O.
        pushed
            .send(Message::Text(
                json!({
                    "type": "events_api",
                    "envelope_id": "idle-owner-home",
                    "payload": {
                        "api_app_id": "application-1",
                        "team_id": "tenant-1",
                        "event": {"type": "app_home_opened", "user": "owner-1", "tab": "home"},
                    },
                })
                .to_string()
                .into(),
            ))
            .unwrap();
        live.step(&mut runtime, &config).unwrap();
        let acknowledgement: Value =
            serde_json::from_str(pushed.read().unwrap().to_text().unwrap()).unwrap();
        assert_eq!(acknowledgement, json!({"envelope_id": "idle-owner-home"}));
        assert_eq!(take_http_attempts(), 1);
        assert_eq!(SERVICE_OPEN_ATTEMPTS.get(), initial_service_opens);
        // Opening Home explicitly discovers the registered Fresh host even
        // when there is no retained environment. Idle steps above probe none.
        controller.set_nonblocking(false).unwrap();
        let (mut probe, _) = controller.accept().unwrap();
        probe
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let request: spacesuit_core::runtime_control::RuntimeControllerControlRequest =
            spacesuit_core::runtime_control::read_runtime_controller_frame(&mut probe).unwrap();
        assert!(matches!(
            request,
            spacesuit_core::runtime_control::RuntimeControllerControlRequest::Health
        ));
        drop(probe);
        drop(live);
        controller.set_nonblocking(true).unwrap();
        assert!(
            matches!(controller.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        drop(controller);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn exact_admitted_lifecycle_recovery_retains_controller_access_after_fencing() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let environment = environment();
        state.bind_environment(None, environment.clone()).unwrap();
        let profile = lifecycle_capability(1);
        let capability = controller_environment_capability(&environment, &profile, true);
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-controller-probe-fence").unwrap(),
            job_id: RadioId::new("job-controller-probe-fence").unwrap(),
            provider_thread_id: RadioId::new("thread-controller-probe-fence").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: false,
            expected_environment_generation: Some(environment.environment_generation),
            expected_app_server_process_generation: Some(environment.app_server_process_generation),
            controller_capability_revision: Some(
                controller_environment_capability_revision(&capability).unwrap(),
            ),
            content_digest: Digest::of_text("controller-probe-fence"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(environment.environment_id.clone()),
        };
        let job = new_hub_lifecycle_job(
            &project,
            &HubLifecycleCapability::Registered(capability.clone()),
            &delivery,
        )
        .unwrap();
        state.accept_lifecycle_job(job.clone()).unwrap();
        state.fence_lifecycle_environment(&job.job_id).unwrap();
        assert!(environment_is_draining_for_restart(
            &state,
            &job.environment_id
        ));
        let persisted_root = root("lifecycle-fence-owner-restart");
        let _ = fs::remove_dir_all(&persisted_root);
        let store = HubStateStore::open(&persisted_root).unwrap();
        store.write(&state).unwrap();
        state = store.read().unwrap().unwrap();
        assert!(environment_is_draining_for_restart(
            &state,
            &job.environment_id
        ));
        state
            .record_lifecycle_controller_cycle(&job.job_id)
            .unwrap();
        let job = state.lifecycle_job(&job.job_id).unwrap().clone();

        assert!(!has_ready_environment_route(&state));
        assert!(slack_connection_required(&state));
        assert!(!environment_is_draining_for_restart(
            &state,
            &job.environment_id
        ));
        assert!(!runtime_controller_probe_is_authorized(&state, None, None));
        assert!(pending_lifecycle_controller_work_is_authorized(
            &state, &job
        ));
        assert!(runtime_controller_probe_is_authorized(
            &state,
            Some(&job),
            None
        ));

        let mut forged = job.clone();
        forged.job_id = RadioId::new("job-controller-probe-forged").unwrap();
        assert!(!pending_lifecycle_controller_work_is_authorized(
            &state, &forged
        ));
        assert!(!runtime_controller_probe_is_authorized(
            &state,
            Some(&forged),
            None
        ));
        let test_name = "admitted-lifecycle-revision-recovery";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        runtime.commit(state.clone()).unwrap();
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (_server, _) = socket.accept().unwrap();
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            socket.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let (sender, requests) = mpsc::sync_channel(1);
        let (_results, receiver) = mpsc::channel();
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider().provider_registration_id,
            router,
            runtime_controller: RuntimeControllerWorker {
                requests: Some(sender),
                results: receiver,
                worker: None,
            },
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let later = controller_capability_snapshot(&environment, &lifecycle_capability(41), true);
        for snapshot in [None, Some((later, Instant::now()))] {
            live.runtime_controller_capability = snapshot;
            live.runtime_controller_job_in_flight = None;
            live.drive_lifecycle_controller(&mut runtime, &config, &job)
                .unwrap();
            let RuntimeControllerWorkerRequest::Runtime { job_id, request } =
                requests.try_recv().unwrap()
            else {
                panic!(
                    "recovery must dispatch the original request, not query or construct a new one"
                );
            };
            assert_eq!(job_id, job.job_id);
            assert_eq!(request, job.mutation_request().unwrap());
            assert_eq!(runtime.state.lifecycle_job(&job.job_id), Some(&job));
        }
        drop(live);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
        fs::remove_dir_all(persisted_root).unwrap();
    }

    #[test]
    fn forbidden_remote_restart_directs_the_owner_to_local_launch() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let environment = environment();
        let profile = lifecycle_capability(1);
        let capability = controller_environment_capability(&environment, &profile, false);
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-forbidden-restart").unwrap(),
            job_id: RadioId::new("job-forbidden-restart").unwrap(),
            provider_thread_id: RadioId::new("thread-forbidden-restart").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: false,
            expected_environment_generation: Some(environment.environment_generation),
            expected_app_server_process_generation: Some(environment.app_server_process_generation),
            controller_capability_revision: Some(
                controller_environment_capability_revision(&capability).unwrap(),
            ),
            content_digest: Digest::of_text("forbidden-restart"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(environment.environment_id.clone()),
        };
        let mut job = new_hub_lifecycle_job(
            &project,
            &HubLifecycleCapability::Registered(capability.clone()),
            &delivery,
        )
        .unwrap();
        let request = job.mutation_request().unwrap();
        job.result = Some(HubLifecycleResult::Controller {
            receipt: Box::new(RuntimeControllerReceipt {
                contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                idempotency_key: request.idempotency_key,
                outcome: RuntimeControllerOutcome::Failed,
                runtime_id: request.runtime_id,
                project_id: request.project_id,
                environment_id: request.environment_id,
                environment_generation: request.expected_environment_generation,
                app_server_process_generation: None,
                running: None,
                retained_workspace: None,
                retained_codex_home: None,
                ownership_fingerprint: None,
                error_code: Some(RuntimeControllerErrorCode::Forbidden),
                retryable: Some(false),
            }),
            recovery_complete: false,
        });

        let envelope = lifecycle_presentation(&state, &job).unwrap();
        assert!(matches!(
            envelope.presentation,
            OutboundPresentation::Rejection { text }
                if text.as_str()
                    == "Environment `environment-1` cannot restart remotely. Run `spacesuit launch` locally to restart it with fresh network admission."
        ));
    }

    fn apply_json<T: Serialize>(
        runtime: &mut HubRuntime,
        action: AdminAction,
        body: &T,
    ) -> Result<HubAdminResult, HubRuntimeError> {
        runtime
            .apply(action, &serde_json::to_vec(body).unwrap())
            .map(|outcome| outcome.0)
    }

    #[test]
    fn admin_state_and_credentials_survive_restart_without_secret_output() {
        let config = config("restart");
        let mut runtime = HubRuntime::open(&config).unwrap();
        let key_path = config
            .secrets_root
            .join("mission-control-correlation-v1.key");
        let original_correlation_key = fs::read(&key_path).unwrap();
        runtime
            .apply(AdminAction::InstallSlackCredentials, &credentials())
            .unwrap();
        apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).unwrap();
        apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RegisterProjectChannel,
            &project(),
        )
        .unwrap();
        assert!(matches!(
            apply_json(
                &mut runtime,
                AdminAction::GetEnvironment,
                &serde_json::json!({"environmentId": "environment-1"}),
            )
            .unwrap(),
            HubAdminResult::EnvironmentRoute { route: None }
        ));
        apply_json(
            &mut runtime,
            AdminAction::RegisterProjectChannel,
            &project(),
        )
        .unwrap();
        runtime.apply(AdminAction::Enable, &[]).unwrap();
        runtime.apply(AdminAction::Panic, &[]).unwrap();
        drop(runtime);

        let mut restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(fs::read(&key_path).unwrap(), original_correlation_key);
        let (result, _, _) = restarted.apply(AdminAction::Status, &[]).unwrap();
        let HubAdminResult::Status { status } = result else {
            panic!("expected status");
        };
        assert!(status.panic_locked && !status.enabled);
        assert_eq!((status.provider_count, status.project_count), (1, 1));
        let encoded = serde_json::to_string(&HubAdminResponse::success(HubAdminResult::Status {
            status,
        }))
        .unwrap();
        assert!(!encoded.contains("xapp-") && !encoded.contains("xoxb-"));
        assert!(!encoded.contains("mission-control-correlation-v1.key"));
        restarted.apply(AdminAction::Enable, &[]).unwrap();
        let status = restarted.status().unwrap();
        assert!(status.enabled && !status.panic_locked);
        fs::write(config.state_root.join("hub-state.json"), b"corrupt").unwrap();
        assert!(restarted.status().is_err());
        fs::remove_dir_all(root("restart")).unwrap();
    }

    #[test]
    fn mission_control_correlation_key_corruption_and_unsafe_paths_fail_closed() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let config = config("correlation-key-integrity");
        drop(HubRuntime::open(&config).unwrap());
        let key_path = config
            .secrets_root
            .join("mission-control-correlation-v1.key");

        fs::write(&key_path, b"short").unwrap();
        fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            HubRuntime::open(&config).err().unwrap().code(),
            "HUB_INTEGRITY"
        );

        fs::write(&key_path, [3_u8; 32]).unwrap();
        fs::set_permissions(&key_path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            HubRuntime::open(&config).err().unwrap().code(),
            "HUB_INTEGRITY"
        );

        fs::remove_file(&key_path).unwrap();
        let target = config.secrets_root.join("correlation-key-target");
        fs::write(&target, [4_u8; 32]).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&target, &key_path).unwrap();
        assert_eq!(
            HubRuntime::open(&config).err().unwrap().code(),
            "HUB_INTEGRITY"
        );
        fs::remove_dir_all(root("correlation-key-integrity")).unwrap();
    }

    #[test]
    fn routing_updates_are_transactional_bounded_and_dependency_checked() {
        let config = config("routing");
        let mut runtime = HubRuntime::open(&config).unwrap();
        assert!(apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).is_err());
        runtime
            .apply(AdminAction::InstallSlackCredentials, &credentials())
            .unwrap();
        apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RegisterProjectChannel,
            &project(),
        )
        .unwrap();
        apply_json(
            &mut runtime,
            AdminAction::DetachProjectChannel,
            &serde_json::json!({"projectId": "project-1"}),
        )
        .unwrap();
        let status = runtime.status().unwrap();
        assert_eq!((status.provider_count, status.project_count), (1, 0));
        apply_json(
            &mut runtime,
            AdminAction::RegisterProjectChannel,
            &project(),
        )
        .unwrap();
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterEnvironment,
                &serde_json::json!({"expectedRouteGeneration": null, "route": environment()}),
            )
            .is_err()
        );
        install_environment_credential(&config);
        apply_json(
            &mut runtime,
            AdminAction::RegisterEnvironment,
            &serde_json::json!({"expectedRouteGeneration": null, "route": environment()}),
        )
        .unwrap();
        assert!(matches!(
            apply_json(
                &mut runtime,
                AdminAction::GetEnvironment,
                &serde_json::json!({"environmentId": "environment-1"}),
            )
            .unwrap(),
            HubAdminResult::EnvironmentRoute { route: Some(route) }
                if route.route_generation == 1
        ));
        apply_json(
            &mut runtime,
            AdminAction::InstallEnvironmentKnownHost,
            &serde_json::json!({
                "credentialRef": "ssh-credential-1",
                "host": "environment.internal",
                "port": 22,
                "hostPublicKey": ssh_public_key(),
            }),
        )
        .unwrap();
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::DetachProjectChannel,
                &serde_json::json!({"projectId": "project-1"}),
            )
            .is_err()
        );
        assert!(
            runtime
                .apply(
                    AdminAction::Disable,
                    &vec![0_u8; MAX_HUB_ADMIN_BODY_BYTES + 1],
                )
                .is_err()
        );
        assert!(
            runtime
                .apply(AdminAction::RegisterProjectChannel, br#"{"unknown":true}"#)
                .is_err()
        );
        fs::remove_dir_all(root("routing")).unwrap();
    }

    #[test]
    fn unregister_environment_removes_only_its_owned_radio_artifacts() {
        let test_name = "unregister-environment-artifacts";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        install_environment_credential(&config);

        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        let environment = environment();
        next.bind_environment(None, environment.clone()).unwrap();
        let attachment_id = RadioId::new("attachment-owned-by-environment").unwrap();
        next.reserve_provider_attachment(HubProviderAttachment {
            input_after: None,
            provider_attachment_id: attachment_id.clone(),
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            provider_registration_id: RadioId::new("provider-1").unwrap(),
            conversation_id: RadioId::new("channel-1").unwrap(),
            provider_thread_id: RadioId::new("provider-thread-1").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: environment.route_generation,
            },
        })
        .unwrap();
        next.mark_environment_unavailable(
            &environment.project_id,
            &environment.environment_id,
            environment.route_generation,
        )
        .unwrap();
        runtime.commit(next).unwrap();

        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        fs::create_dir_all(controller_root.join("state")).unwrap();
        fs::write(controller_root.join("state/record"), b"radio state").unwrap();
        let content_key = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        content_key.store(&[7_u8; 32]).unwrap();
        let unrelated_root = config.state_root.join("controllers/unrelated-attachment");
        fs::create_dir_all(&unrelated_root).unwrap();

        let request = serde_json::json!({
            "projectId": environment.project_id,
            "environmentId": environment.environment_id,
            "expectedRouteGeneration": environment.route_generation,
            "expectedEnvironmentGeneration": environment.environment_generation,
            "expectedCredentialRef": environment.session.credential_ref,
        });
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();

        assert!(
            runtime
                .state
                .environment(&RadioId::new("environment-1").unwrap())
                .is_none()
        );
        assert!(!controller_root.exists());
        assert!(!content_key.path.exists());
        assert!(unrelated_root.is_dir());
        assert!(
            !config
                .secrets_root
                .join("environment-ssh/ssh-credential-1")
                .exists()
        );
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    // TC-ACC-HOST-CONTROL-001: absence-fenced cleanup survives a crash before
    // retained-profile removal is committed, including an exact repeated retry.
    #[test]
    fn unregister_absent_route_reopens_after_ssh_cleanup_before_commit() {
        let test_name = "unregister-retained-profile-reopen";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let environment = environment();
        let unrelated = secondary_environment();
        for route in [&environment, &unrelated] {
            install_environment_credential_for(
                &config,
                &route.session.credential_ref,
                &route.session.host,
            );
        }
        let ssh_root = config.secrets_root.join("environment-ssh");
        let target_ssh = ssh_root.join(environment.session.credential_ref.as_str());
        let unrelated_ssh = ssh_root.join(unrelated.session.credential_ref.as_str());

        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        next.bind_environment(None, unrelated.clone()).unwrap();

        let expected_survivors = next.clone();
        next.bind_environment(None, environment.clone()).unwrap();

        // Recover SSH cleanup after the environment route was already removed.
        let mut persisted = serde_json::to_value(&next).unwrap();
        persisted["environments"]
            .as_object_mut()
            .unwrap()
            .remove(environment.environment_id.as_str());
        let retained: HubState = serde_json::from_value(persisted).unwrap();
        runtime.commit(retained.clone()).unwrap();
        drop(runtime);

        let mut runtime = HubRuntime::open(&config).unwrap();
        assert_eq!(runtime.state, retained);
        let request = EnvironmentUnregisterBody {
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            expected_route_generation: None,
            expected_environment_generation: environment.environment_generation,
            expected_credential_ref: environment.session.credential_ref.clone(),
        };
        let mut crossed = request.clone();
        crossed.expected_credential_ref = unrelated.session.credential_ref.clone();
        let mut wrong_project = request.clone();
        wrong_project.project_id = RadioId::new("project-other").unwrap();
        for stale in [crossed, wrong_project] {
            assert_eq!(
                apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &stale)
                    .unwrap_err()
                    .code,
                RadioErrorCode::Conflict.as_str()
            );
            assert_eq!(runtime.state, retained);
            assert!(target_ssh.join("id_ed25519").is_file());
            assert!(unrelated_ssh.join("id_ed25519").is_file());
        }

        let cleanup = runtime
            .begin_environment_unregister(&serde_json::to_vec(&request).unwrap())
            .unwrap();
        assert!(cleanup.attachment_ids.is_empty());
        perform_environment_cleanup(&config.state_root, &config.secrets_root, &cleanup).unwrap();
        assert!(!target_ssh.exists());
        // Simulate termination after physical cleanup, before the final durable
        // metadata write. Reopening must preserve all unrelated routes.
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        assert_eq!(runtime.state, retained);
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();
        assert_eq!(runtime.state, expected_survivors);
        drop(runtime);

        let mut runtime = HubRuntime::open(&config).unwrap();
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();
        assert_eq!(runtime.state, expected_survivors);
        assert!(!target_ssh.exists());
        assert_eq!(
            fs::read(unrelated_ssh.join("id_ed25519")).unwrap(),
            b"test-private-key"
        );
        assert_eq!(
            fs::read_to_string(unrelated_ssh.join("id_ed25519.pub")).unwrap(),
            ssh_public_key()
        );
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    // TC-ACC-HOST-CONTROL-001: a partial artifact failure must preserve durable
    // exact cleanup identities and fence rebind until the retry completes.
    #[test]
    fn unregister_artifact_failure_reopens_pending_cleanup_and_retries_exactly() {
        let test_name = "unregister-artifact-failure-reopen";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        let add_environment = |state: &mut HubState, route: &HubEnvironmentRoute, key_byte| {
            state.bind_environment(None, route.clone()).unwrap();
            let attachment_id =
                RadioId::new(format!("attachment-{}", route.environment_id.as_str())).unwrap();
            state
                .reserve_provider_attachment(HubProviderAttachment {
                    input_after: None,
                    provider_attachment_id: attachment_id.clone(),
                    project_id: route.project_id.clone(),
                    environment_id: route.environment_id.clone(),
                    provider_registration_id: RadioId::new("provider-1").unwrap(),
                    conversation_id: RadioId::new("channel-1").unwrap(),
                    provider_thread_id: attachment_id.clone(),
                    principal_id: RadioId::new("owner-1").unwrap(),
                    target: HubAttachmentTarget::Reserved {
                        environment_route_generation: route.route_generation,
                    },
                })
                .unwrap();
            let controller_root = config
                .state_root
                .join("controllers")
                .join(attachment_id.as_str());
            fs::create_dir_all(&controller_root).unwrap();
            fs::write(controller_root.join("record"), b"owned radio state").unwrap();
            let key = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
            key.store(&[key_byte; 32]).unwrap();
            install_environment_credential_for(
                &config,
                &route.session.credential_ref,
                &route.session.host,
            );
            (attachment_id, controller_root, key)
        };
        let unrelated = secondary_environment();
        let (_, unrelated_root, unrelated_key) = add_environment(&mut next, &unrelated, 5);
        let expected_survivors = next.clone();
        let environment = environment();
        let (attachment_id, controller_root, content_key) =
            add_environment(&mut next, &environment, 7);
        next.mark_environment_unavailable(
            &environment.project_id,
            &environment.environment_id,
            environment.route_generation,
        )
        .unwrap();
        runtime.commit(next).unwrap();

        // Fail the second physical cleanup step with a test-owned unsafe path;
        // the unrelated key is a sentinel that must never be followed/deleted.
        fs::remove_file(&content_key.path).unwrap();
        std::os::unix::fs::symlink(&unrelated_key.path, &content_key.path).unwrap();
        let request = EnvironmentUnregisterBody {
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            expected_route_generation: Some(environment.route_generation),
            expected_environment_generation: environment.environment_generation,
            expected_credential_ref: environment.session.credential_ref.clone(),
        };
        let error =
            apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Storage.as_str());
        assert!(error.requires_fail_stop());
        assert!(!controller_root.exists());
        let pending = runtime.state.clone();
        drop(runtime);

        let mut runtime = HubRuntime::open(&config).unwrap();
        assert_eq!(runtime.state, pending);
        assert!(
            runtime
                .state
                .environment_cleanup_pending(&environment.environment_id)
        );
        assert!(!runtime.state.environment_ready(&environment.environment_id));
        assert!(runtime.state.provider_attachment(&attachment_id).is_some());
        assert_eq!(unrelated_key.load().unwrap(), Some(vec![5_u8; 32]));
        let mut attempted_rebind = runtime.state.clone();
        assert_eq!(
            attempted_rebind
                .bind_environment(Some(environment.route_generation), environment.clone())
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        let ssh_root = config.secrets_root.join("environment-ssh");
        let target_ssh = ssh_root.join(environment.session.credential_ref.as_str());
        assert!(target_ssh.join("id_ed25519").is_file());

        // Repair only the fixture link. An already-absent target key and
        // controller directory must both be safe to retry after reopening.
        fs::remove_file(&content_key.path).unwrap();
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();
        assert_eq!(runtime.state, expected_survivors);
        drop(runtime);

        let mut runtime = HubRuntime::open(&config).unwrap();
        apply_json(&mut runtime, AdminAction::UnregisterEnvironment, &request).unwrap();
        assert_eq!(runtime.state, expected_survivors);
        assert!(!controller_root.exists());
        assert!(!content_key.path.exists());
        assert!(!target_ssh.exists());
        assert_eq!(unrelated_key.load().unwrap(), Some(vec![5_u8; 32]));
        assert_eq!(
            fs::read(unrelated_root.join("record")).unwrap(),
            b"owned radio state"
        );
        assert_eq!(
            fs::read(
                ssh_root
                    .join(unrelated.session.credential_ref.as_str())
                    .join("id_ed25519")
            )
            .unwrap(),
            b"test-private-key"
        );
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn unregister_write_failure_retains_a_rebind_fence_and_exact_retry_ids() {
        let test_name = "unregister-environment-write-failure";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        install_environment_credential(&config);

        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        let environment = environment();
        next.bind_environment(None, environment.clone()).unwrap();
        let attachment_id = RadioId::new("attachment-cleanup-crash").unwrap();
        next.reserve_provider_attachment(HubProviderAttachment {
            input_after: None,
            provider_attachment_id: attachment_id.clone(),
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            provider_registration_id: RadioId::new("provider-1").unwrap(),
            conversation_id: RadioId::new("channel-1").unwrap(),
            provider_thread_id: RadioId::new("provider-thread-cleanup-crash").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: environment.route_generation,
            },
        })
        .unwrap();
        next.mark_environment_unavailable(
            &environment.project_id,
            &environment.environment_id,
            environment.route_generation,
        )
        .unwrap();
        runtime.commit(next).unwrap();

        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        fs::create_dir_all(controller_root.join("state")).unwrap();
        fs::write(controller_root.join("state/record"), b"radio state").unwrap();
        let content_key = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        content_key.store(&[7_u8; 32]).unwrap();

        let durable_state = Arc::new(Mutex::new(Some(runtime.state.clone())));
        runtime.store = Box::new(FailOneWriteStateStore {
            root: config.state_root.clone(),
            state: Arc::clone(&durable_state),
            writes: AtomicUsize::new(0),
            fail_on_write: 2,
        });
        let body = serde_json::to_vec(&EnvironmentUnregisterBody {
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            expected_route_generation: Some(environment.route_generation),
            expected_environment_generation: environment.environment_generation,
            expected_credential_ref: environment.session.credential_ref.clone(),
        })
        .unwrap();
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut first = MemoryAdminStream::request(AdminAction::UnregisterEnvironment, &body);

        serve_admin(
            &mut first,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            false,
            false,
        )
        .unwrap();

        assert!(!first.response().ok);
        assert!(stopping.load(Ordering::SeqCst));
        assert_eq!(state_revision.load(Ordering::SeqCst), 2);
        assert!(
            runtime
                .state
                .environment_cleanup_pending(&environment.environment_id)
        );
        assert!(!runtime.state.environment_ready(&environment.environment_id));
        assert!(runtime.state.provider_attachment(&attachment_id).is_some());
        assert_eq!(*durable_state.lock().unwrap(), Some(runtime.state.clone()));
        assert!(!controller_root.exists());
        assert!(!content_key.path.exists());

        let mut attempted_rebind = runtime.state.clone();
        assert_eq!(
            attempted_rebind
                .bind_environment(Some(environment.route_generation), environment.clone())
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );

        runtime
            .apply(AdminAction::UnregisterEnvironment, &body)
            .unwrap();
        assert!(
            runtime
                .state
                .environment(&environment.environment_id)
                .is_none()
        );
        assert_eq!(*durable_state.lock().unwrap(), Some(runtime.state.clone()));
        runtime
            .apply(AdminAction::UnregisterEnvironment, &body)
            .unwrap();

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn deferred_cleanup_keeps_admin_and_state_owner_responsive() {
        let test_name = "deferred-cleanup-responsive";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        install_environment_credential(&config);
        let environment = environment();
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        next.mark_environment_unavailable(
            &environment.project_id,
            &environment.environment_id,
            environment.route_generation,
        )
        .unwrap();
        runtime.commit(next).unwrap();

        let body = serde_json::to_vec(&EnvironmentUnregisterBody {
            project_id: environment.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            expected_route_generation: Some(environment.route_generation),
            expected_environment_generation: environment.environment_generation,
            expected_credential_ref: environment.session.credential_ref.clone(),
        })
        .unwrap();
        let state_revision = AtomicU64::new(1);
        let live_configuration_revision = AtomicU64::new(1);
        let live_observed_revision = AtomicU64::new(1);
        let provider_connection_dirty = AtomicBool::new(false);
        let mut environment_live_fences = BTreeMap::new();
        let stopping = AtomicBool::new(false);
        let mut unregister = MemoryAdminStream::request(AdminAction::UnregisterEnvironment, &body);
        let cleanup = serve_admin(
            &mut unregister,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            true,
            false,
        )
        .unwrap()
        .cleanup
        .unwrap();
        assert!(unregister.output.is_empty());
        assert!(
            runtime
                .state
                .environment_cleanup_pending(&environment.environment_id)
        );
        let mut rebind = runtime.state.clone();
        assert_eq!(
            rebind
                .bind_environment(Some(environment.route_generation), environment.clone())
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );

        let mut committed = runtime.state.clone();
        committed
            .set_notification_policy(&environment.project_id, ProjectNotificationPolicy::Off)
            .unwrap();
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Commit {
                expected: Box::new(runtime.state.clone()),
                next: Box::new(committed),
                response,
            },
            &mut runtime,
            &state_revision,
            &stopping,
        );
        result.recv().unwrap().unwrap();

        let mut status = MemoryAdminStream::request(AdminAction::Status, &[]);
        serve_admin(
            &mut status,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            true,
            true,
        )
        .unwrap();
        assert!(status.response().ok);
        let mut shutdown = MemoryAdminStream::request(AdminAction::Shutdown, &[]);
        let shutdown_outcome = serve_admin(
            &mut shutdown,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            true,
            true,
        )
        .unwrap();
        assert!(shutdown_outcome.shutdown);
        assert!(shutdown.response().ok);
        let credential_body = serde_json::to_vec(&json!({
            "credentialRef": environment.session.credential_ref.clone(),
        }))
        .unwrap();
        let mut credential =
            MemoryAdminStream::request(AdminAction::EnsureEnvironmentCredential, &credential_body);
        serve_admin(
            &mut credential,
            false,
            &mut runtime,
            &state_revision,
            &live_configuration_revision,
            &provider_connection_dirty,
            Some(&live_observed_revision),
            &mut environment_live_fences,
            &stopping,
            true,
            true,
        )
        .unwrap();
        assert_eq!(credential.response().error.unwrap().code, "HUB_BUSY");

        perform_environment_cleanup(&config.state_root, &config.secrets_root, &cleanup).unwrap();
        runtime.finish_environment_unregister(&cleanup).unwrap();
        write_admin_response(
            &mut unregister,
            &HubAdminResponse::success(accepted(AdminAction::UnregisterEnvironment)),
        )
        .unwrap();
        assert!(unregister.response().ok);
        assert!(
            runtime
                .state
                .environment(&environment.environment_id)
                .is_none()
        );

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn local_host_key_repair_allocates_one_successor_and_preserves_retained_pin() {
        let test_name = "local-host-key-repair";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let original = RadioId::new("ssh-original").unwrap();
        let request = |credential: &RadioId, host_key: &str| {
            json!({
                "credentialRef": credential,
                "knownHost": {
                    "host": "environment.internal",
                    "port": 22,
                    "hostPublicKey": host_key
                }
            })
        };
        let decode = |result| match result {
            HubAdminResult::EnvironmentCredential {
                credential_ref,
                public_key,
            } => (credential_ref, public_key),
            _ => panic!("expected a verified SSH credential"),
        };
        let first = decode(
            apply_json(
                &mut runtime,
                AdminAction::EnsureEnvironmentCredential,
                &request(&original, &ssh_public_key()),
            )
            .unwrap(),
        );
        assert_eq!(first.0, original);
        let original_directory = config
            .secrets_root
            .join("environment-ssh")
            .join(original.as_str());
        let old_private = fs::read(original_directory.join("id_ed25519")).unwrap();
        let old_pin = fs::read(original_directory.join("known_hosts")).unwrap();
        let successor = crate::environment_credential_replacement_ref(&original).unwrap();
        let mut repaired = None;
        for _ in 0..2 {
            let result = decode(
                apply_json(
                    &mut runtime,
                    AdminAction::EnsureEnvironmentCredential,
                    &request(&original, &first.1),
                )
                .unwrap(),
            );
            assert_eq!(result.0, successor);
            if let Some(previous) = &repaired {
                assert_eq!(previous, &result);
            }
            repaired = Some(result);
            assert_eq!(
                fs::read(original_directory.join("id_ed25519")).unwrap(),
                old_private
            );
            assert_eq!(
                fs::read(original_directory.join("known_hosts")).unwrap(),
                old_pin
            );
        }
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let result = decode(
            apply_json(
                &mut runtime,
                AdminAction::EnsureEnvironmentCredential,
                &request(&successor, &first.1),
            )
            .unwrap(),
        );
        assert_eq!(Some(result), repaired);
        let successor_directory = config
            .secrets_root
            .join("environment-ssh")
            .join(successor.as_str());
        fs::remove_file(successor_directory.join("known_hosts")).unwrap();
        std::os::unix::fs::symlink(
            original_directory.join("known_hosts"),
            successor_directory.join("known_hosts"),
        )
        .unwrap();
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::EnsureEnvironmentCredential,
                &request(&successor, &first.1),
            )
            .is_err()
        );
        assert_eq!(
            fs::read(original_directory.join("known_hosts")).unwrap(),
            old_pin
        );
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn credential_retirement_requires_exact_replacement_readback() {
        let test_name = "credential-retirement";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let old = environment().session.credential_ref;
        let current = RadioId::new("ssh-credential-current").unwrap();
        install_environment_credential_for(
            &config,
            &old,
            &RadioId::new("environment.internal").unwrap(),
        );
        install_environment_credential_for(
            &config,
            &current,
            &RadioId::new("environment.internal").unwrap(),
        );

        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project()).unwrap();
        let mut replaced = environment();
        next.bind_environment(None, replaced.clone()).unwrap();
        replaced.route_generation = 2;
        replaced.environment_generation = 2;
        replaced.app_server_process_generation = 2;
        replaced.session.credential_ref = current.clone();
        next.bind_environment(Some(1), replaced.clone()).unwrap();
        runtime.commit(next).unwrap();

        let request = EnvironmentCredentialRetirementBody {
            project_id: replaced.project_id.clone(),
            environment_id: replaced.environment_id.clone(),
            expected_route_generation: replaced.route_generation,
            expected_environment_generation: replaced.environment_generation,
            active_credential_ref: current.clone(),
            retired_credential_ref: old.clone(),
        };
        let mut stale = request.clone();
        stale.expected_route_generation -= 1;
        assert_eq!(
            apply_json(
                &mut runtime,
                AdminAction::RetireEnvironmentCredential,
                &stale
            )
            .unwrap_err()
            .code,
            "HUB_CONFLICT"
        );
        let mut current_as_retired = request.clone();
        current_as_retired.retired_credential_ref = current.clone();
        assert_eq!(
            apply_json(
                &mut runtime,
                AdminAction::RetireEnvironmentCredential,
                &current_as_retired
            )
            .unwrap_err()
            .code,
            "HUB_CONFLICT"
        );

        apply_json(
            &mut runtime,
            AdminAction::RetireEnvironmentCredential,
            &request,
        )
        .unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RetireEnvironmentCredential,
            &request,
        )
        .unwrap();
        assert!(
            !config
                .secrets_root
                .join("environment-ssh")
                .join(old.as_str())
                .exists()
        );
        assert!(
            config
                .secrets_root
                .join("environment-ssh")
                .join(current.as_str())
                .exists()
        );

        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    fn home_notification_policy_request(
        state: &HubState,
        key: &MissionControlCorrelationKey,
        project_id: &RadioId,
        policy: ProjectNotificationPolicy,
        observed_at: &RadioTimestamp,
    ) -> ProviderNotificationRequest {
        home_project_preference_request(
            state,
            key,
            project_id,
            ProjectPreference::Notifications(policy),
            observed_at,
        )
    }

    fn home_project_preference_request(
        state: &HubState,
        key: &MissionControlCorrelationKey,
        project_id: &RadioId,
        selection: ProjectPreference,
        observed_at: &RadioTimestamp,
    ) -> ProviderNotificationRequest {
        let project = state.project(project_id).unwrap();
        let registration = state.provider(&project.provider_registration_id).unwrap();
        let choices = notification_policy_choices(
            state,
            registration,
            project,
            &registration.owner_user_id,
            key,
            observed_at,
        )
        .unwrap()
        .unwrap();
        ProviderNotificationRequest {
            delivery_id: RadioId::new("notification-policy-delivery").unwrap(),
            provider: ProviderIdentity::slack(
                registration.installation_id.clone(),
                registration.tenant_id.clone(),
                registration.application_id.clone(),
            ),
            owner_user_id: registration.owner_user_id.clone(),
            route_correlation: choices
                .into_iter()
                .find(|choice| choice.selection == selection)
                .unwrap()
                .correlation,
        }
    }

    #[test]
    fn home_notification_policy_uses_only_current_project_authority() {
        // FR-RADIO-011-NOTIFICATIONS / TC-SEC-RADIO-004: a native choice
        // authorizes exactly one current project policy without task authority.
        let mut state = HubState::new();
        state.local_enable();
        let registration = provider();
        let first = project();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(first.clone()).unwrap();
        let mut second = first.clone();
        second.project_id = RadioId::new("notification-project-two").unwrap();
        second.project_channel_registration_id = RadioId::new("notification-channel-two").unwrap();
        second.conversation_id = RadioId::new("notification-conversation-two").unwrap();
        state.register_project(second.clone()).unwrap();
        let key = MissionControlCorrelationKey::from_bytes([41; 32]);
        let observed = RadioTimestamp::new("2026-09-06T08:00:00Z").unwrap();
        let authorize = |state: &HubState, request: &ProviderNotificationRequest| {
            authorize_mission_control_notification_policy(
                state,
                &key,
                &registration.provider_registration_id,
                request,
                &observed,
            )
        };
        for target in [&first, &second] {
            for selection in ProjectPreference::choices() {
                let request = home_project_preference_request(
                    &state,
                    &key,
                    &target.project_id,
                    selection,
                    &observed,
                );
                assert_eq!(
                    authorize(&state, &request).unwrap(),
                    (target.project_id.clone(), selection)
                );
            }
        }
        let request = home_notification_policy_request(
            &state,
            &key,
            &first.project_id,
            ProjectNotificationPolicy::Off,
            &observed,
        );
        for field in 0..5 {
            let mut crossed = request.clone();
            let other = RadioId::new("notification-foreign-identity").unwrap();
            match field {
                0 => crossed.owner_user_id = other,
                1 => crossed.provider.installation_id = other,
                2 => crossed.provider.tenant_id = other,
                3 => crossed.provider.application_id = other,
                _ => crossed.route_correlation = RadioId::new("off").unwrap(),
            }
            assert!(authorize(&state, &crossed).is_err());
        }
        for field in 0..3 {
            let mut crossed_project = first.clone();
            let other = RadioId::new("notification-foreign-route").unwrap();
            match field {
                0 => crossed_project.project_id = other,
                1 => crossed_project.project_channel_registration_id = other,
                _ => crossed_project.conversation_id = other,
            }
            let mut crossed = request.clone();
            crossed.route_correlation = key
                .issue(
                    MissionControlCorrelationPurpose::NotificationPolicy,
                    MissionControlStaticAction::SetNotificationPolicy,
                    &notification_policy_claims(
                        &state,
                        &registration,
                        &crossed_project,
                        ProjectPreference::Notifications(ProjectNotificationPolicy::Off),
                    )
                    .unwrap(),
                    &observed,
                )
                .unwrap();
            assert!(authorize(&state, &crossed).is_err());
        }
        let expired = RadioTimestamp::new("2026-09-06T08:10:01Z").unwrap();
        assert!(
            authorize_mission_control_notification_policy(
                &state,
                &key,
                &registration.provider_registration_id,
                &request,
                &expired,
            )
            .is_err()
        );
        let mut disabled = state.clone();
        disabled.local_disable();
        assert!(authorize(&disabled, &request).is_err());
        disabled.local_panic();
        assert!(authorize(&disabled, &request).is_err());
        let mut revoked = state.clone();
        revoked.detach_project(&first.project_id).unwrap();
        let mut without_owner = first.clone();
        without_owner.authorized_principals = [RadioId::new("another-principal").unwrap()].into();
        revoked.register_project(without_owner).unwrap();
        assert!(authorize(&revoked, &request).is_err());
        let mut changed = state.clone();
        changed
            .set_notification_policy(&first.project_id, ProjectNotificationPolicy::Off)
            .unwrap();
        changed
            .set_notification_policy(&first.project_id, first.notification_policy)
            .unwrap();
        assert!(authorize(&changed, &request).is_err());
        let mut registered_again = state.clone();
        registered_again.detach_project(&first.project_id).unwrap();
        registered_again.register_project(first.clone()).unwrap();
        assert!(authorize(&registered_again, &request).is_err());

        // Unavailable environments do not revoke an otherwise current setting.
        let environment = environment();
        state.bind_environment(None, environment.clone()).unwrap();
        state
            .mark_environment_unavailable(
                &environment.project_id,
                &environment.environment_id,
                environment.route_generation,
            )
            .unwrap();
        assert_eq!(
            authorize(&state, &request).unwrap(),
            (
                first.project_id,
                ProjectPreference::Notifications(ProjectNotificationPolicy::Off)
            )
        );
    }

    struct PostCommitErrorStore(HubStateStore);

    struct DirectorySyncErrorStore(HubStateStore);

    impl HubStateAccess for DirectorySyncErrorStore {
        fn root(&self) -> &Path {
            self.0.root()
        }

        fn read(&self) -> Result<Option<HubState>, RadioError> {
            self.0.read_with_directory_sync(|_| {
                Err(radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "injected directory sync failure",
                ))
            })
        }

        fn write(&self, state: &HubState) -> Result<(), RadioError> {
            self.0.write_with_directory_sync(state, |_| {
                Err(radio_error(
                    RadioErrorCode::Storage,
                    false,
                    "injected directory sync failure",
                ))
            })
        }
    }

    #[test]
    fn live_state_stops_when_published_commit_cannot_be_made_durable() {
        // TC-ACC-BACKEND-KUBERNETES-002 / K20: a failed commit barrier cannot
        // publish authoritative state for reads, dispatch or duplicate requests.
        let test_name = "live-state-directory-sync-failure";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let previous = runtime.state.clone();
        let previous_bytes = fs::read(config.state_root.join("hub-state.json")).unwrap();
        let mut candidate = previous.clone();
        candidate.local_enable();
        assert_ne!(candidate, previous);
        runtime.store = Box::new(DirectorySyncErrorStore(
            HubStateStore::open(&config.state_root).unwrap(),
        ));
        let revision = AtomicU64::new(11);
        let stopping = AtomicBool::new(false);
        for _ in 0..2 {
            let (response, result) = mpsc::sync_channel(1);
            apply_live_state_request(
                HubStateRequest::Commit {
                    expected: Box::new(previous.clone()),
                    next: Box::new(candidate.clone()),
                    response,
                },
                &mut runtime,
                &revision,
                &stopping,
            );
            assert_eq!(
                result.recv().unwrap().unwrap_err().code,
                RadioErrorCode::Storage
            );
            assert_eq!(runtime.state, previous);
            assert_eq!(revision.load(Ordering::SeqCst), 11);
            assert!(stopping.load(Ordering::SeqCst));
        }
        assert_ne!(
            fs::read(config.state_root.join("hub-state.json")).unwrap(),
            previous_bytes
        );
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Read { response },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert!(result.recv().unwrap().is_err());
        drop(runtime);
        let restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(restarted.state, candidate);
        drop(restarted);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    impl HubStateAccess for PostCommitErrorStore {
        fn root(&self) -> &Path {
            self.0.root()
        }

        fn read(&self) -> Result<Option<HubState>, RadioError> {
            self.0.read()
        }

        fn write(&self, state: &HubState) -> Result<(), RadioError> {
            self.0.write(state)?;
            Err(radio_error(
                RadioErrorCode::Storage,
                false,
                "test Hub state post-commit cleanup failed",
            ))
        }
    }

    #[test]
    fn home_notification_policy_reconciles_a_durable_commit_reported_as_failed() {
        // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: an uncertain reply
        // cannot restore an older policy over the state actually committed.
        let test_name = "home-notification-post-commit-error";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let registration = provider();
        let project = project();
        let mut previous = runtime.state.clone();
        previous.local_enable();
        previous.register_provider(registration.clone()).unwrap();
        previous.register_project(project.clone()).unwrap();
        runtime.commit(previous.clone()).unwrap();
        let observed = RadioTimestamp::new("2026-09-06T08:00:00Z").unwrap();
        let request = home_notification_policy_request(
            &previous,
            &runtime.mission_control_correlations,
            &project.project_id,
            ProjectNotificationPolicy::Off,
            &observed,
        );
        let (project_id, selection) = authorize_mission_control_notification_policy(
            &previous,
            &runtime.mission_control_correlations,
            &registration.provider_registration_id,
            &request,
            &observed,
        )
        .unwrap();
        let mut candidate = previous.clone();
        candidate
            .set_project_preference(&project_id, selection)
            .unwrap();
        runtime.store = Box::new(PostCommitErrorStore(
            HubStateStore::open(&config.state_root).unwrap(),
        ));
        let revision = AtomicU64::new(11);
        let stopping = AtomicBool::new(false);
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Commit {
                expected: Box::new(previous.clone()),
                next: Box::new(candidate.clone()),
                response,
            },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert_eq!(
            result.recv().unwrap().unwrap_err().code,
            RadioErrorCode::Storage
        );
        assert_eq!(runtime.state, candidate);
        assert_eq!(revision.load(Ordering::SeqCst), 12);
        assert!(!stopping.load(Ordering::SeqCst));
        assert_eq!(
            runtime.state.notification_control_revision(),
            previous.notification_control_revision() + 1,
        );
        assert_eq!(runtime.store.read().unwrap(), Some(candidate.clone()));
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Read { response },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert_eq!(result.recv().unwrap().unwrap(), (candidate.clone(), 12));

        // Neither the old signed choice nor a delayed owner CAS may replay
        // after the failed response has already advanced durable authority.
        assert!(
            runtime
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &request,
                    &observed,
                )
                .is_err()
        );
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Commit {
                expected: Box::new(previous.clone()),
                next: Box::new(previous),
                response,
            },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert_eq!(
            result.recv().unwrap().unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(runtime.state, candidate);
        assert_eq!(runtime.store.read().unwrap(), Some(candidate.clone()));
        assert_eq!(revision.load(Ordering::SeqCst), 12);
        drop(runtime);
        let mut restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(restarted.state, candidate);
        assert!(
            restarted
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &request,
                    &observed,
                )
                .is_err()
        );
        assert_eq!(restarted.store.read().unwrap(), Some(candidate));
        drop(restarted);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn home_notification_policy_stops_when_failed_write_cannot_be_read_back() {
        // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: cached state is not
        // an authoritative readback after both durable write and read fail.
        let test_name = "home-notification-unreadable-commit";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut previous = runtime.state.clone();
        previous.local_enable();
        previous.register_provider(provider()).unwrap();
        let project = project();
        previous.register_project(project.clone()).unwrap();
        runtime.commit(previous.clone()).unwrap();
        let mut candidate = previous.clone();
        candidate
            .set_notification_policy(&project.project_id, ProjectNotificationPolicy::Off)
            .unwrap();

        // The test owns this state root. A directory at the released lock
        // path makes the real store reject both operations before publication.
        let lock_path = config.state_root.join("hub-state.lock");
        fs::remove_file(&lock_path).unwrap();
        fs::create_dir(&lock_path).unwrap();
        let revision = AtomicU64::new(11);
        let stopping = AtomicBool::new(false);
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Commit {
                expected: Box::new(previous.clone()),
                next: Box::new(candidate),
                response,
            },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert_eq!(
            result.recv().unwrap().unwrap_err().code,
            RadioErrorCode::Storage
        );
        assert!(runtime.store.read().is_err());
        assert!(stopping.load(Ordering::SeqCst));
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Read { response },
            &mut runtime,
            &revision,
            &stopping,
        );
        assert!(result.recv().unwrap().is_err());
        drop(runtime);
        fs::remove_dir(&lock_path).unwrap();
        let restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(restarted.state, previous);
        drop(restarted);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn home_notification_policy_native_save_precedes_failed_publication_without_downstream_work() {
        // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: a real native
        // selection is acknowledged and committed independently of publication.
        assert_project_preference_saved(
            "home-notification-native-save",
            ProjectPreference::Notifications(ProjectNotificationPolicy::Off),
            "Off",
        );
    }

    #[test]
    fn home_slack_progress_selection_survives_restart() {
        assert_project_preference_saved(
            "home-slack-progress-native-save",
            ProjectPreference::ShowSlackProgress(true),
            "On",
        );
    }

    fn assert_project_preference_saved(
        test_name: &str,
        preference: ProjectPreference,
        label: &str,
    ) {
        use std::net::TcpListener;
        use std::os::unix::net::UnixListener;
        use tungstenite::{Message, WebSocket, protocol::Role};

        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let registration = raw_slack_provider();
        let project = project();
        let mut state = runtime.state.clone();
        state.local_enable();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        runtime.commit(state).unwrap();
        let request = home_project_preference_request(
            &runtime.state,
            &runtime.mission_control_correlations,
            &project.project_id,
            preference,
            &current_radio_timestamp().unwrap(),
        );
        let mut expected = runtime.state.clone();
        expected
            .set_project_preference(&project.project_id, preference)
            .unwrap();

        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        http_proxy.set_nonblocking(true).unwrap();
        let controller_socket = config.state_root.join("c.sock");
        let controller = UnixListener::bind(&controller_socket).unwrap();
        controller.set_nonblocking(true).unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (server, _) = socket_listener.accept().unwrap();
        server.set_nodelay(true).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut pushed = WebSocket::from_raw_socket(server, Role::Server, None);
        let connection = SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        );
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: registration.provider_registration_id,
            router: HubSlackRouter::new(connection),
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(&controller_socket).unwrap(),
            )
            .unwrap(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let initial_service_opens = SERVICE_OPEN_ATTEMPTS.get();
        pushed
            .send(Message::Text(
                json!({
                    "type": "hello", "connection_info": {"app_id": "application-1"},
                })
                .to_string()
                .into(),
            ))
            .unwrap();
        live.step(&mut runtime, &config).unwrap();
        assert!(
            matches!(http_proxy.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        pushed.send(Message::Text(json!({
            "type": "interactive",
            "envelope_id": "native-notification-save",
            "payload": {
                "type": "block_actions",
                "api_app_id": "application-1",
                "team": {"id": "tenant-1"},
                "user": {"id": "owner-1"},
                "container": {"type": "view", "view_id": "notification-home"},
                "view": {"type": "home", "id": "notification-home"},
                "actions": [{
                    "type": "static_select",
                    "action_id": crate::slack::MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID,
                    "action_ts": "1700000004.000010",
                    "selected_option": {
                        "text": {"type": "plain_text", "text": label},
                        "value": request.route_correlation,
                    },
                }],
            },
        }).to_string().into())).unwrap();

        let publication = http_proxy.try_clone().unwrap();
        let state_root = config.state_root.clone();
        let published_state = expected.clone();
        let peer = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(2);
            let blocked_request = loop {
                match publication.accept() {
                    Ok((connection, _)) => break connection,
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        assert!(
                            Instant::now() < deadline,
                            "expected a Home publication attempt"
                        );
                        thread::park_timeout(Duration::from_millis(1));
                    }
                    Err(error) => panic!("local publication listener failed: {error}"),
                }
            };
            // At the first Web API connection the complete saved state is
            // readable, and Socket Mode already has acknowledgement bytes.
            pushed.get_ref().set_nonblocking(true).unwrap();
            assert!(pushed.get_ref().peek(&mut [0]).is_ok_and(|count| count > 0));
            pushed.get_ref().set_nonblocking(false).unwrap();
            let acknowledgement: Value =
                serde_json::from_str(pushed.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(
                acknowledgement,
                json!({"envelope_id": "native-notification-save"})
            );
            assert_eq!(
                HubStateStore::open(&state_root).unwrap().read().unwrap(),
                Some(published_state),
            );
            // Never forward CONNECT or read credentials/content. Dropping
            // this socket deliberately fails the replaceable publication.
            drop(blocked_request);
        });
        live.step(&mut runtime, &config).unwrap();
        peer.join().unwrap();
        assert_eq!(runtime.state, expected);
        assert_eq!(runtime.store.read().unwrap(), Some(expected.clone()));
        assert!(live.last_app_home_revision.is_none());
        assert_eq!(runtime.state.environment_count(), 0);
        assert_eq!(runtime.state.thread_count(), 0);
        assert_eq!(SERVICE_OPEN_ATTEMPTS.get(), initial_service_opens);
        assert!(live.services.is_empty());
        assert!(!live.runtime_controller_probe_in_flight);
        assert!(live.runtime_controller_job_in_flight.is_none());
        assert!(
            matches!(http_proxy.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        drop(live);
        assert!(
            matches!(controller.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        drop(controller);
        drop(runtime);
        let restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(restarted.state, expected);
        drop(restarted);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn home_notification_policy_commits_once_and_preserves_state_on_failure() {
        // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: the state owner,
        // not a Socket Mode acknowledgement, establishes the saved setting.
        let test_name = "home-notification-policy-commit";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let registration = provider();
        let project = project();
        let mut state = runtime.state.clone();
        state.local_enable();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        runtime.commit(state).unwrap();
        let observed = RadioTimestamp::new("2026-09-06T08:00:00Z").unwrap();
        let request = home_notification_policy_request(
            &runtime.state,
            &runtime.mission_control_correlations,
            &project.project_id,
            ProjectNotificationPolicy::Off,
            &observed,
        );
        runtime
            .change_notification_policy(&registration.provider_registration_id, &request, &observed)
            .unwrap();
        let saved = runtime.state.clone();
        assert_eq!(
            saved
                .project(&project.project_id)
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::Off
        );
        assert_eq!(runtime.store.read().unwrap(), Some(saved.clone()));
        assert!(
            runtime
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &request,
                    &observed
                )
                .is_err()
        );
        assert_eq!(runtime.state, saved);
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        assert_eq!(runtime.state, saved);
        assert!(
            runtime
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &request,
                    &observed
                )
                .is_err()
        );
        let unchanged = home_notification_policy_request(
            &runtime.state,
            &runtime.mission_control_correlations,
            &project.project_id,
            ProjectNotificationPolicy::Off,
            &observed,
        );
        for _ in 0..2 {
            runtime
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &unchanged,
                    &observed,
                )
                .unwrap();
            assert_eq!(runtime.state, saved);
        }
        let changed = home_notification_policy_request(
            &runtime.state,
            &runtime.mission_control_correlations,
            &project.project_id,
            ProjectNotificationPolicy::NeedsAttention,
            &observed,
        );
        let durable = Arc::new(Mutex::new(Some(saved.clone())));
        runtime.store = Box::new(FailOneWriteStateStore {
            root: config.state_root.clone(),
            state: Arc::clone(&durable),
            writes: AtomicUsize::new(0),
            fail_on_write: 1,
        });
        assert_eq!(
            runtime
                .change_notification_policy(
                    &registration.provider_registration_id,
                    &changed,
                    &observed
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Storage
        );
        assert_eq!(runtime.state, saved);
        assert_eq!(*durable.lock().unwrap(), Some(saved.clone()));

        // Exercise the same owner CAS used by a live Home save after a
        // concurrent local edit. It cannot replace the newly committed policy.
        let mut candidate = saved.clone();
        candidate
            .set_notification_policy(
                &project.project_id,
                ProjectNotificationPolicy::NeedsAttention,
            )
            .unwrap();
        let mut concurrent = saved.clone();
        concurrent
            .set_notification_policy(
                &project.project_id,
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
            )
            .unwrap();
        runtime.commit(concurrent.clone()).unwrap();
        let (response, result) = mpsc::sync_channel(1);
        apply_live_state_request(
            HubStateRequest::Commit {
                expected: Box::new(saved),
                next: Box::new(candidate),
                response,
            },
            &mut runtime,
            &AtomicU64::new(1),
            &AtomicBool::new(false),
        );
        assert_eq!(
            result.recv().unwrap().unwrap_err().code,
            RadioErrorCode::Conflict
        );
        assert_eq!(runtime.state, concurrent);
        assert_eq!(*durable.lock().unwrap(), Some(concurrent));
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn notification_policy_update_is_project_scoped_and_survives_restart() {
        let config = config("notification-policy");
        let mut runtime = HubRuntime::open(&config).unwrap();
        runtime
            .apply(AdminAction::InstallSlackCredentials, &credentials())
            .unwrap();
        apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).unwrap();
        let mut first = project();
        first.notification_policy = ProjectNotificationPolicy::Off;
        apply_json(&mut runtime, AdminAction::RegisterProjectChannel, &first).unwrap();
        let mut second = project();
        second.project_id = RadioId::new("project-2").unwrap();
        second.project_channel_registration_id = RadioId::new("channel-route-2").unwrap();
        second.conversation_id = RadioId::new("channel-2").unwrap();
        second.notification_policy = ProjectNotificationPolicy::NeedsAttention;
        apply_json(&mut runtime, AdminAction::RegisterProjectChannel, &second).unwrap();

        apply_json(
            &mut runtime,
            AdminAction::SetProjectNotificationPolicy,
            &serde_json::json!({
                "projectId": "project-1",
                "policy": "needs-attention-and-completion",
            }),
        )
        .unwrap();
        assert_eq!(
            runtime
                .state
                .project(&RadioId::new("project-1").unwrap())
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::NeedsAttentionAndCompletion
        );
        assert_eq!(
            runtime
                .state
                .project(&RadioId::new("project-2").unwrap())
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::NeedsAttention
        );
        let mut first_environment = environment();
        first_environment.environment_id = RadioId::new("environment-policy-1").unwrap();
        let mut second_environment = environment();
        second_environment.project_id = RadioId::new("project-2").unwrap();
        second_environment.environment_id = RadioId::new("environment-policy-2").unwrap();
        second_environment.app_server_instance_id = RadioId::new("app-server-policy-2").unwrap();
        second_environment.session.credential_ref =
            RadioId::new("ssh-credential-policy-2").unwrap();
        runtime
            .state
            .bind_environment(None, first_environment)
            .unwrap();
        runtime
            .state
            .bind_environment(None, second_environment)
            .unwrap();
        for (attachment_id, project_id, environment_id, channel_id) in [
            (
                "attachment-policy-1",
                "project-1",
                "environment-policy-1",
                "channel-1",
            ),
            (
                "attachment-policy-2",
                "project-2",
                "environment-policy-2",
                "channel-2",
            ),
        ] {
            runtime
                .state
                .reserve_provider_attachment(HubProviderAttachment {
                    input_after: None,
                    provider_attachment_id: RadioId::new(attachment_id).unwrap(),
                    project_id: RadioId::new(project_id).unwrap(),
                    environment_id: RadioId::new(environment_id).unwrap(),
                    provider_registration_id: RadioId::new("provider-1").unwrap(),
                    conversation_id: RadioId::new(channel_id).unwrap(),
                    provider_thread_id: RadioId::new(format!("thread-{attachment_id}")).unwrap(),
                    principal_id: RadioId::new("owner-1").unwrap(),
                    target: HubAttachmentTarget::Reserved {
                        environment_route_generation: 1,
                    },
                })
                .unwrap();
        }
        assert_eq!(
            hub_route_notifications(
                &runtime.state,
                &RadioId::new("attachment-policy-1").unwrap(),
            )
            .unwrap(),
            (
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                RadioId::new("owner-1").unwrap(),
            )
        );
        assert_eq!(
            hub_route_notifications(
                &runtime.state,
                &RadioId::new("attachment-policy-2").unwrap(),
            )
            .unwrap(),
            (
                ProjectNotificationPolicy::NeedsAttention,
                RadioId::new("owner-1").unwrap(),
            )
        );
        drop(runtime);

        let restarted = HubRuntime::open(&config).unwrap();
        assert_eq!(
            restarted
                .state
                .project(&RadioId::new("project-1").unwrap())
                .unwrap()
                .notification_policy,
            ProjectNotificationPolicy::NeedsAttentionAndCompletion
        );
        fs::remove_dir_all(root("notification-policy")).unwrap();
    }

    // TC-ACC-RADIO-003: policy changes preserve live work and delivery state.
    #[test]
    fn notification_policy_changes_preserve_live_service_driver_pending_work_and_delivery() {
        use std::net::TcpListener;
        let test_name = "notification-live-continuity";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let (state, mut core, binding, attachment_id, thread_id) = active_mission_control_context();
        runtime.commit(state).unwrap();
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();
        let approval_correlation = OpaqueRef::new("policy-pending-approval").unwrap();
        core.register_pending_inner_approval(
            approval_correlation.clone(),
            OpaqueRef::new("policy-native-request").unwrap(),
            RadioTimestamp::new("2026-08-30T01:10:00Z").unwrap(),
        )
        .unwrap();
        let active = core.active_turn().unwrap().clone();
        let (mut driver, output) = scripted_driver(
            &binding,
            environment().driver_compatibility,
            vec![
                idle_thread(thread_id.as_str()),
                resumed_thread(thread_id.as_str()),
                json!({"turn": {"id": active.turn_ref.as_str()}}),
            ],
            config.state_root.join("policy-scripted-results"),
        );
        let driver_binding = existing_driver_binding(&driver, &binding);
        let accepted = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    RadioId::new("command-mission-control-active").unwrap(),
                    RadioId::new("policy-active-idempotency").unwrap(),
                    0,
                    driver_binding,
                    DriverCommand::resume(
                        Some(crate::BoundedText::new("continue").unwrap()),
                        vec![],
                    )
                    .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        assert!(matches!(&accepted[..], [DriverEventEnvelope {
            event: DriverEvent::Accepted { turn, .. }, ..
        }] if turn.turn_ref == active.turn_ref && turn.turn_generation == active.turn_generation));

        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let content_keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &content_keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        // Persist the original admitted ingress already represented by the
        // active-core fixture, then admit one durable queued continuation.
        controller
            .ingest(
                restart_probe_ingress(&binding, "mission-control-active", "2026-08-30T01:00:00Z"),
                observed_at.clone(),
            )
            .unwrap();
        controller
            .ingest(
                waiting_file_ingress(&binding, "policy-queued", "2026-08-30T01:00:01Z"),
                observed_at.clone(),
            )
            .unwrap();
        let mut rejected =
            restart_probe_ingress(&binding, "policy-undelivered", "2026-08-30T01:00:02Z");
        rejected.action = InboundAction::cancel(RadioId::new("unknown-policy-job").unwrap());
        rejected.action_source = crate::ActionSource::TextCommand;
        let (_, undelivered) = controller.ingest(rejected, observed_at.clone()).unwrap();
        assert_eq!(undelivered.len(), 1);
        assert_eq!(controller.core().pending_outbound().count(), 1);
        assert_eq!(controller.core().queued_job_ids().count(), 1);
        let approval = controller
            .core()
            .authorized_pending_owner_interaction(
                &approval_correlation,
                PendingOwnerRequestKind::Approval,
                &observed_at,
            )
            .unwrap();

        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (_server, _) = socket_listener.accept().unwrap();
        let connection = SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        );
        let router = HubSlackRouter::new(connection);
        let initial_policy = runtime
            .state
            .project(&binding.target.project_id)
            .unwrap()
            .notification_policy;
        let provider_port = router
            .route_port(
                attachment_id.clone(),
                initial_policy,
                binding.owner_user_id.clone(),
            )
            .unwrap();
        let service = HubRadioService {
            provider_attachment_id: attachment_id.clone(),
            service: RadioService::new(controller, provider_port).unwrap(),
            settings_view: None,
        };
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider().provider_registration_id,
            router,
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(config.state_root.join("policy-controller.sock"))
                    .unwrap(),
            )
            .unwrap(),
            services: BTreeMap::from([(attachment_id.clone(), service)]),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let original_service = std::ptr::from_ref(live.services.get(&attachment_id).unwrap());
        let original_driver =
            std::ptr::from_ref(live.services[&attachment_id].service.controller().driver());
        let original_core = live.services[&attachment_id]
            .service
            .controller()
            .core()
            .snapshot_bytes()
            .unwrap();
        let original_wire = output.0.lock().unwrap().clone();
        assert!(
            output
                .app_server_sends()
                .iter()
                .any(|request| request["method"] == "turn/start")
        );
        let initial_service_opens = SERVICE_OPEN_ATTEMPTS.get();
        for (local_reconciliation, policy) in [
            (true, ProjectNotificationPolicy::Off),
            (false, ProjectNotificationPolicy::NeedsAttention),
            (
                false,
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
            ),
        ] {
            let mut next = runtime.state.clone();
            next.set_notification_policy(&binding.target.project_id, policy)
                .unwrap();
            runtime.commit(next).unwrap();
            if local_reconciliation {
                live.reconcile_committed_routes(&runtime.state);
            } else {
                live.refresh_notification_policies(&runtime.state);
            }
            let service = live
                .services
                .get(&attachment_id)
                .expect("policy update retains the live service");
            let controller = service.service.controller();
            assert_eq!(std::ptr::from_ref(service), original_service);
            assert_eq!(std::ptr::from_ref(controller.driver()), original_driver);
            assert_eq!(controller.core().snapshot_bytes().unwrap(), original_core);
            assert_eq!(controller.core().active_turn(), Some(&active));
            assert_eq!(controller.core().binding().radio_fence, binding.radio_fence);
            assert_eq!(
                controller.core().authorized_pending_owner_interaction(
                    &approval_correlation,
                    PendingOwnerRequestKind::Approval,
                    &observed_at,
                ),
                Some(approval.clone())
            );
            assert_eq!(controller.core().queued_job_ids().count(), 1);
            assert_eq!(controller.core().pending_outbound().count(), 1);
            let port = service.service.provider();
            assert_eq!(port.notification_policy, policy);
            assert_eq!(
                notification_owner_for(
                    port.notification_policy,
                    &port.owner_user_id,
                    &undelivered[0]
                ),
                (policy != ProjectNotificationPolicy::Off).then_some(&binding.owner_user_id)
            );
            assert_eq!(*output.0.lock().unwrap(), original_wire);
            assert_eq!(SERVICE_OPEN_ATTEMPTS.get(), initial_service_opens);
        }
        drop(live);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn notification_eligibility_is_typed_and_never_uses_presentation_text() {
        fn envelope(
            presentation: OutboundPresentation,
            hint: NotificationHint,
        ) -> ProviderOutboundEnvelope {
            ProviderOutboundEnvelope::new(
                RadioId::new("presentation-1").unwrap(),
                RadioId::new("job-1").unwrap(),
                Some(RadioId::new("command-1").unwrap()),
                RadioId::new("correlation-1").unwrap(),
                crate::ProviderConversation::private(
                    crate::ProviderIdentity::slack(
                        test_slack_installation_id(
                            &RadioId::new("tenant-1").unwrap(),
                            &RadioId::new("application-1").unwrap(),
                        ),
                        RadioId::new("tenant-1").unwrap(),
                        RadioId::new("application-1").unwrap(),
                    ),
                    RadioId::new("channel-1").unwrap(),
                    RadioId::new("thread-1").unwrap(),
                ),
                presentation,
                hint,
            )
            .unwrap()
        }

        let first_owner = RadioId::new("owner-1").unwrap();
        let second_owner = RadioId::new("owner-2").unwrap();
        let progress = envelope(
            OutboundPresentation::Progress {
                text: crate::BoundedText::new("failure needs attention complete").unwrap(),
            },
            NotificationHint::Attention,
        );
        let failure = envelope(
            OutboundPresentation::Failure {
                text: crate::BoundedText::new("A typed failure occurred.").unwrap(),
            },
            NotificationHint::Attention,
        );
        let blocked = envelope(
            OutboundPresentation::Status {
                text: crate::BoundedText::new("Codex reported that the goal is blocked.").unwrap(),
            },
            NotificationHint::Attention,
        );
        let unclassified_blocked_text = envelope(
            OutboundPresentation::Status {
                text: crate::BoundedText::new("Codex reported that the goal is blocked.").unwrap(),
            },
            NotificationHint::None,
        );
        let completion = envelope(
            OutboundPresentation::Final {
                text: crate::BoundedText::new("Completed successfully.").unwrap(),
                attachments: None,
            },
            NotificationHint::Normal,
        );
        let question = envelope(
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: OpaqueRef::new("signed-native-question-correlation")
                    .unwrap(),
                questions: vec![
                    crate::ProviderInteractiveQuestion::new(
                        RadioId::new("color").unwrap(),
                        BoundedText::new("Which color should the report use?").unwrap(),
                        crate::ProviderQuestionResponseMode::SingleChoice,
                        Some(vec![BoundedText::new("Cobalt").unwrap()]),
                    )
                    .unwrap()
                    .with_choice_details(Some(crate::QuestionChoiceDetails::new(
                        true,
                        vec![Some(BoundedText::new("A cool blue.").unwrap())],
                    )))
                    .unwrap(),
                ],
            },
            NotificationHint::Attention,
        );
        let approval = envelope(
            OutboundPresentation::InnerApproval {
                interaction_correlation_ref: OpaqueRef::new("signed-native-approval-correlation")
                    .unwrap(),
                text: BoundedText::new("Allow the configured action?").unwrap(),
            },
            NotificationHint::Attention,
        );
        for request in [&question, &approval] {
            for policy in ProjectNotificationPolicy::ALL {
                assert_eq!(
                    notification_owner_for(policy, &first_owner, request),
                    (policy != ProjectNotificationPolicy::Off).then_some(&first_owner),
                );
            }
        }

        assert!(
            notification_owner_for(ProjectNotificationPolicy::Off, &first_owner, &failure)
                .is_none()
        );
        assert!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                &first_owner,
                &progress,
            )
            .is_none()
        );
        assert!(
            notification_owner_for(ProjectNotificationPolicy::Off, &first_owner, &blocked)
                .is_none()
        );
        assert_eq!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttention,
                &first_owner,
                &blocked,
            ),
            Some(&first_owner)
        );
        assert_eq!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                &first_owner,
                &blocked,
            ),
            Some(&first_owner)
        );
        assert!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                &first_owner,
                &unclassified_blocked_text,
            )
            .is_none()
        );
        assert_eq!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttention,
                &first_owner,
                &failure,
            ),
            Some(&first_owner)
        );
        assert!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttention,
                &first_owner,
                &completion,
            )
            .is_none()
        );
        assert_eq!(
            notification_owner_for(
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                &second_owner,
                &completion,
            ),
            Some(&second_owner)
        );
    }

    #[test]
    fn slack_roots_are_authorized_reserved_and_reselected_after_restart() {
        let config = config("slack-routing");
        let mut runtime = HubRuntime::open(&config).unwrap();
        runtime
            .apply(AdminAction::InstallSlackCredentials, &credentials())
            .unwrap();
        apply_json(&mut runtime, AdminAction::RegisterProvider, &provider()).unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RegisterProjectChannel,
            &project(),
        )
        .unwrap();
        install_environment_credential(&config);
        apply_json(
            &mut runtime,
            AdminAction::RegisterEnvironment,
            &serde_json::json!({"expectedRouteGeneration": null, "route": environment()}),
        )
        .unwrap();
        apply_json(
            &mut runtime,
            AdminAction::SetDefaultEnvironment,
            &serde_json::json!({
                "projectId": "project-1",
                "environmentId": "environment-1",
            }),
        )
        .unwrap();
        runtime.apply(AdminAction::Enable, &[]).unwrap();

        let root_candidate = candidate("owner-1", "1712345.000001", true);
        let binding =
            select_provider_binding_with_store(&mut runtime.state, &runtime.store, &root_candidate)
                .unwrap();
        assert!(binding.codex_thread_ref.is_none());
        assert_eq!(binding.target.environment_id.as_str(), "environment-1");
        assert_eq!(runtime.state.attachment_count(), 1);
        assert!(matches!(
            runtime
                .state
                .provider_attachment(&binding.binding_id)
                .unwrap()
                .target,
            HubAttachmentTarget::Reserved { .. }
        ));
        let binding_id = binding.binding_id;
        drop(runtime);

        let mut restarted = HubRuntime::open(&config).unwrap();
        let reply_candidate = candidate("owner-1", "1712345.000001", false);
        let reselected = select_provider_binding_with_store(
            &mut restarted.state,
            &restarted.store,
            &reply_candidate,
        )
        .unwrap();
        assert_eq!(reselected.binding_id, binding_id);
        assert_eq!(restarted.state.attachment_count(), 1);

        assert!(
            select_provider_binding_with_store(
                &mut restarted.state,
                &restarted.store,
                &candidate("intruder-1", "1712345.000002", true),
            )
            .is_err()
        );
        assert!(
            select_provider_binding_with_store(
                &mut restarted.state,
                &restarted.store,
                &candidate("owner-1", "1712345.000003", false),
            )
            .is_err()
        );
        assert_eq!(restarted.state.attachment_count(), 1);

        let mut thread_bound = reselected;
        thread_bound.codex_thread_ref = Some(OpaqueRef::new("codex-thread-0001").unwrap());
        finalize_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &binding_id,
            &thread_bound,
            1,
        )
        .unwrap();
        assert_eq!(restarted.state.thread_count(), 1);
        finalize_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &binding_id,
            &thread_bound,
            2,
        )
        .unwrap();
        let advanced_route = restarted
            .state
            .thread(&RadioId::new("codex-thread-0001").unwrap())
            .unwrap()
            .clone();
        assert_eq!(advanced_route.thread_generation, 2);
        finalize_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &binding_id,
            &thread_bound,
            2,
        )
        .unwrap();
        assert!(
            finalize_hub_thread(
                &mut restarted.state,
                &restarted.store,
                &binding_id,
                &thread_bound,
                1,
            )
            .is_err()
        );
        let mut crossed_fence = thread_bound.clone();
        crossed_fence.radio_fence = RadioFence::new(2).unwrap();
        assert!(
            finalize_hub_thread(
                &mut restarted.state,
                &restarted.store,
                &binding_id,
                &crossed_fence,
                2,
            )
            .is_err()
        );
        assert_eq!(
            restarted
                .state
                .thread(&RadioId::new("codex-thread-0001").unwrap()),
            Some(&advanced_route)
        );
        assert!(matches!(
            restarted
                .state
                .provider_attachment(&binding_id)
                .unwrap()
                .target,
            HubAttachmentTarget::Attached { ref codex_thread_id }
                if codex_thread_id.as_str() == "codex-thread-0001"
        ));
        let resumed = select_provider_binding_with_store(
            &mut restarted.state,
            &restarted.store,
            &reply_candidate,
        )
        .unwrap();
        assert_eq!(
            resumed.codex_thread_ref.as_ref().map(OpaqueRef::as_str),
            Some("codex-thread-0001")
        );

        let second_root = candidate("owner-1", "1712345.000004", true);
        let second_binding = select_provider_binding_with_store(
            &mut restarted.state,
            &restarted.store,
            &second_root,
        )
        .unwrap();
        assert_ne!(second_binding.binding_id, binding_id);
        assert!(second_binding.codex_thread_ref.is_none());
        let second_binding_id = second_binding.binding_id.clone();
        let mut second_thread_bound = second_binding;
        second_thread_bound.codex_thread_ref = Some(OpaqueRef::new("codex-thread-0002").unwrap());
        finalize_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &second_binding_id,
            &second_thread_bound,
            1,
        )
        .unwrap();

        let first_reply = select_provider_binding_with_store(
            &mut restarted.state,
            &restarted.store,
            &reply_candidate,
        )
        .unwrap();
        let second_reply = select_provider_binding_with_store(
            &mut restarted.state,
            &restarted.store,
            &candidate("owner-1", "1712345.000004", false),
        )
        .unwrap();
        assert_eq!(
            first_reply.codex_thread_ref.as_ref().map(OpaqueRef::as_str),
            Some("codex-thread-0001")
        );
        assert_eq!(
            second_reply
                .codex_thread_ref
                .as_ref()
                .map(OpaqueRef::as_str),
            Some("codex-thread-0002")
        );
        let mut recovered = std::collections::BTreeSet::from([binding_id.clone()]);
        assert!(!environment_attachments_recovered(
            &restarted.state,
            &RadioId::new("environment-1").unwrap(),
            |attachment_id| recovered.contains(attachment_id),
        ));
        recovered.insert(second_binding_id.clone());
        assert!(environment_attachments_recovered(
            &restarted.state,
            &RadioId::new("environment-1").unwrap(),
            |attachment_id| recovered.contains(attachment_id),
        ));
        assert_eq!(restarted.state.attachment_count(), 2);
        assert_eq!(restarted.state.thread_count(), 2);

        let radio_state = RadioStateStore::open(
            config
                .state_root
                .join("controllers")
                .join(binding_id.as_str())
                .join("state"),
        )
        .unwrap();
        let mut core = RadioCore::new(thread_bound.clone());
        core.initialize_thread_tombstone(ThreadLifecycle::Archived, 2)
            .unwrap();
        radio_state.write(&core).unwrap();
        let mut terminal = restarted.state.clone();
        assert!(
            terminal
                .tombstone_thread(
                    &RadioId::new("codex-thread-0001").unwrap(),
                    &binding_id,
                    advanced_route.environment_route_generation,
                    3,
                    thread_bound.radio_fence,
                    ThreadLifecycle::Deleted,
                )
                .unwrap()
        );
        restarted.commit(terminal).unwrap();
        reconcile_persisted_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &config.state_root,
            &binding_id,
        )
        .unwrap();
        let reconciled = radio_state.read().unwrap().unwrap();
        assert_eq!(reconciled.thread_generation(), 3);
        assert_eq!(reconciled.thread_lifecycle(), ThreadLifecycle::Deleted);
        fs::remove_dir_all(root("slack-routing")).unwrap();
    }

    #[test]
    fn new_task_passes_session_input_to_controller_and_binds_selection() {
        let target = SelectedCreationTarget::Fresh {
            runtime_id: HostControlId::new("runtime-1").unwrap(),
            template: spacesuit_core::runtime_control::RuntimeProjectCapability {
                project_id: HostControlId::new("project-1").unwrap(),
                template_id: HostControlId::new("template-1").unwrap(),
                template_revision: Digest::of_text("template"),
                project_quota: spacesuit_core::runtime_control::RuntimeControllerQuota {
                    max_environments: 10,
                    max_running_environments: 10,
                },
                configured_ref: None,
                launch_mode: spacesuit_core::runtime_control::RuntimeProjectLaunchMode::Runtime,
                available: true,
            },
        };
        let launcher = RadioId::new("launcher").unwrap();
        let blank = ProviderCreationSelection::default();
        let blank_digest = creation_selection_digest(&launcher, &blank).unwrap();
        for input in ["", "review"] {
            let session_name = creation_session_name(input).unwrap();
            let HubCreationTarget::Fresh { request } = target
                .admit(
                    HostControlId::new("create-1").unwrap(),
                    &ProviderCreationSource::Configured,
                    session_name.clone(),
                )
                .unwrap()
            else {
                unreachable!()
            };
            assert_eq!(request.session_name, session_name);
            let selection = ProviderCreationSelection {
                session_name: input.to_owned(),
                ..blank.clone()
            };
            assert_eq!(
                creation_selection_digest(&launcher, &selection).unwrap() == blank_digest,
                input.is_empty()
            );
        }
        for invalid in ["Uppercase", "../outside", "two words"] {
            assert!(creation_session_name(invalid).is_err());
        }
    }

    #[test]
    fn new_task_projection_pages_every_exact_reuse_target_and_preserves_original_expiry() {
        let mut state = HubState::new();
        state.local_enable();
        let registration = provider();
        state.register_provider(registration.clone()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        for index in 0..256 {
            let mut route = environment();
            route.environment_id = RadioId::new(format!("environment-{index:03}")).unwrap();
            route.app_server_instance_id = RadioId::new(format!("app-server-{index:03}")).unwrap();
            route.session.credential_ref =
                RadioId::new(format!("ssh-credential-{index:03}")).unwrap();
            state.bind_environment(None, route).unwrap();
        }
        let key = MissionControlCorrelationKey::from_bytes([49; 32]);
        let issued = RadioTimestamp::new("2026-09-06T01:00:00Z").unwrap();
        let launcher = key
            .issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::OpenCreation,
                &creation_launcher_claims(
                    &registration.provider_registration_id,
                    &registration.owner_user_id,
                    None,
                )
                .unwrap(),
                &issued,
            )
            .unwrap();
        let project_choice = key
            .issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationProject,
                &creation_project_claims(&registration, &project).unwrap(),
                &issued,
            )
            .unwrap();
        let selection = ProviderCreationSelection {
            project: Some(project_choice),
            mode: ProviderCreationMode::Reuse,
            target: None,
            source: ProviderCreationSource::Configured,
            session_name: String::new(),
        };
        let mut page = None;
        let mut seen = BTreeSet::new();
        let later = RadioTimestamp::new("2026-09-06T01:05:00Z").unwrap();
        for index in 0..32 {
            let projection = creation_projection(
                &state,
                &key,
                &registration.provider_registration_id,
                &selection,
                &launcher,
                page.as_ref(),
                &later,
                None,
            )
            .unwrap();
            assert_eq!(projection.targets.len(), 8);
            for target in &projection.targets {
                assert_eq!(
                    mission_control_correlation_expiry(&target.value).unwrap(),
                    mission_control_correlation_expiry(&launcher).unwrap()
                );
                let selected = ProviderCreationSelection {
                    target: Some(target.value.clone()),
                    ..selection.clone()
                };
                let exact = creation_projection(
                    &state,
                    &key,
                    &registration.provider_registration_id,
                    &selected,
                    &launcher,
                    None,
                    &later,
                    None,
                )
                .unwrap();
                let Some(SelectedCreationTarget::Reuse(route)) = exact.target else {
                    panic!("exact Reuse route required")
                };
                assert!(seen.insert(route.environment_id));
            }
            page = projection.next;
            assert_eq!(page.is_some(), index < 31);
        }
        assert_eq!(seen.len(), 256);
        let first = creation_projection(
            &state,
            &key,
            &registration.provider_registration_id,
            &selection,
            &launcher,
            None,
            &later,
            None,
        )
        .unwrap();
        let mut changed = state
            .environment(&RadioId::new("environment-000").unwrap())
            .unwrap()
            .clone();
        changed.route_generation += 1;
        changed.environment_generation += 1;
        changed.app_server_process_generation += 1;
        state.bind_environment(Some(1), changed).unwrap();
        assert!(
            creation_projection(
                &state,
                &key,
                &registration.provider_registration_id,
                &selection,
                &launcher,
                first.next.as_ref(),
                &later,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn new_task_shared_pages_use_only_the_selected_environment_and_reject_stale_authority() {
        let mut state = HubState::new();
        state.local_enable();
        let registration = provider();
        let project = project();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        let selected_environment = environment();
        let other_environment = secondary_environment();
        state
            .bind_environment(None, selected_environment.clone())
            .unwrap();
        state
            .bind_environment(None, other_environment.clone())
            .unwrap();
        let reserve = |state: &mut HubState, index: usize, environment: &HubEnvironmentRoute| {
            let attachment = HubProviderAttachment {
                input_after: None,
                provider_attachment_id: RadioId::new(format!("attachment-shared-{index:03}"))
                    .unwrap(),
                project_id: project.project_id.clone(),
                environment_id: environment.environment_id.clone(),
                provider_registration_id: registration.provider_registration_id.clone(),
                conversation_id: project.conversation_id.clone(),
                provider_thread_id: RadioId::new(format!("root-shared-{index:03}")).unwrap(),
                principal_id: registration.owner_user_id.clone(),
                target: HubAttachmentTarget::Reserved {
                    environment_route_generation: environment.route_generation,
                },
            };
            state
                .reserve_provider_attachment(attachment.clone())
                .unwrap();
            attachment
        };
        for index in 0..18 {
            let environment = if index < 17 {
                &selected_environment
            } else {
                &other_environment
            };
            let attachment = reserve(&mut state, index, environment);
            if index < 12 {
                let thread = RadioId::new(format!("thread-shared-{index:03}")).unwrap();
                state
                    .bind_thread(
                        project.project_id.clone(),
                        environment.environment_id.clone(),
                        thread.clone(),
                        attachment.provider_attachment_id.clone(),
                        None,
                        1,
                        1,
                        RadioFence::new(1).unwrap(),
                    )
                    .unwrap();
                state
                    .finalize_provider_attachment(&attachment.provider_attachment_id, &thread, 1)
                    .unwrap();
            }
        }
        let key = MissionControlCorrelationKey::from_bytes([53; 32]);
        let issued = RadioTimestamp::new("2026-09-06T01:00:00Z").unwrap();
        let observed = RadioTimestamp::new("2026-09-06T01:05:00Z").unwrap();
        let launcher = key
            .issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::OpenCreation,
                &creation_launcher_claims(
                    &registration.provider_registration_id,
                    &registration.owner_user_id,
                    None,
                )
                .unwrap(),
                &issued,
            )
            .unwrap();
        let select_target = |environment: HubEnvironmentRoute| {
            key.issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationTarget,
                &SelectedCreationTarget::Reuse(environment)
                    .claims(&registration, &project)
                    .unwrap(),
                &issued,
            )
            .unwrap()
        };
        let selection = ProviderCreationSelection {
            project: Some(
                key.issue(
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::SelectCreationProject,
                    &creation_project_claims(&registration, &project).unwrap(),
                    &issued,
                )
                .unwrap(),
            ),
            mode: ProviderCreationMode::Reuse,
            target: Some(select_target(selected_environment.clone())),
            source: ProviderCreationSource::Configured,
            session_name: String::new(),
        };
        let services = BTreeMap::new();
        let project_view =
            |state: &HubState, selection: &ProviderCreationSelection, page: Option<&RadioId>| {
                creation_view_projection(
                    state,
                    &services,
                    &key,
                    &registration.provider_registration_id,
                    selection,
                    &launcher,
                    page,
                    &observed,
                    None,
                )
            };
        let before = state.clone();
        let first = project_view(&state, &selection, None).unwrap();
        assert_eq!(first.shared_page_label, "Tasks 1–8 of 17");
        assert!(first.view().shared_tasks.is_some());
        let next = first.shared_next.unwrap();
        assert_eq!(
            mission_control_correlation_expiry(&next).unwrap(),
            mission_control_correlation_expiry(&launcher).unwrap()
        );
        let second = project_view(&state, &selection, Some(&next)).unwrap();
        assert_eq!(second.shared_page_label, "Tasks 9–16 of 17");
        assert!(
            key.authenticates(
                second.selection.target.as_ref().unwrap(),
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::SelectCreationTarget,
                &SelectedCreationTarget::Reuse(selected_environment.clone())
                    .claims(&registration, &project)
                    .unwrap(),
                &observed,
            )
            .unwrap()
        );
        let third = project_view(&state, &selection, second.shared_next.as_ref()).unwrap();
        assert_eq!(third.shared_page_label, "Tasks 17–17 of 17");
        assert_eq!(third.shared_tasks.len(), 1);
        assert_eq!(third.shared_tasks[0].title, "New task");
        assert!(third.shared_next.is_none());
        let previous = project_view(&state, &selection, third.shared_previous.as_ref()).unwrap();
        assert_eq!(previous.shared_tasks, second.shared_tasks);
        let crossed = ProviderCreationSelection {
            target: Some(select_target(other_environment)),
            ..selection.clone()
        };
        assert!(project_view(&state, &crossed, Some(&next)).is_err());
        assert!(
            creation_projection(
                &state,
                &key,
                &registration.provider_registration_id,
                &selection,
                &launcher,
                Some(&next),
                &observed,
                None
            )
            .is_err()
        );
        assert_eq!(state, before, "browsing must not create work");
        reserve(&mut state, 18, &selected_environment);
        assert!(project_view(&state, &selection, Some(&next)).is_err());
        let refreshed = project_view(&state, &selection, None).unwrap();
        assert_eq!(refreshed.shared_page_label, "Tasks 1–8 of 18");
    }

    #[test]
    fn uncertain_fresh_observation_recovers_completion_without_another_attempt() {
        use spacesuit_core::runtime_control::{FreshOutcome, FreshReceipt, FreshReceiptOperation};

        let test_name = "uncertain-fresh-completion";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let registration = provider();
        let project = project();
        let observed = current_radio_timestamp().unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        let job = HubCreationJob {
            job_id: RadioId::new("uncertain-fresh").unwrap(),
            content_digest: Digest::of_text("blank Fresh task"),
            provider_registration_id: registration.provider_registration_id.clone(),
            provider: ProviderIdentity::slack(
                registration.installation_id.clone(),
                registration.tenant_id.clone(),
                registration.application_id.clone(),
            ),
            principal_id: registration.owner_user_id.clone(),
            project_id: project.project_id.clone(),
            project_channel_registration_id: project.project_channel_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            admitted_at: observed.clone(),
            target: HubCreationTarget::Fresh {
                request: Box::new(CreateFreshRequest {
                    contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
                    operation: CreateFreshOperation::CreateFreshEnvironment,
                    runtime_id: HostControlId::new("local-runtime").unwrap(),
                    project_id: HostControlId::new(project.project_id.as_str()).unwrap(),
                    template_id: HostControlId::new("template-1").unwrap(),
                    template_revision: Digest::of_text("template"),
                    idempotency_key: HostControlId::new("original-creation").unwrap(),
                    session_name: None,
                    source_ref: None,
                }),
            },
            progress: HubCreationProgress::Admitted,
            provider_thread_id: None,
            environment_id: None,
            provider_attachment_id: None,
            receipt: None,
            client_failure: None,
            presented_revision: None,
            ready_delivery: None,
        };
        // TC-ACC-RADIO-003: every Fresh status retains its admitted session
        // label, including the implicit default and explicit portable names.
        for session in [None, Some("review.one")] {
            let mut displayed = job.clone();
            let HubCreationTarget::Fresh { request } = &mut displayed.target else {
                unreachable!()
            };
            request.session_name = session
                .map(|name| spacesuit_core::environment::EnvironmentInstanceId::new(name).unwrap());
            for progress in [
                HubCreationProgress::Queued,
                HubCreationProgress::Preparing,
                HubCreationProgress::Connecting,
                HubCreationProgress::Ready,
                HubCreationProgress::Failed,
                HubCreationProgress::Uncertain,
            ] {
                displayed.progress = progress;
                let text =
                    creation_root_text(&state, &displayed, &creation_progress_text(&displayed));
                assert!(text.starts_with(&format!(
                    "{} · {}\n\n",
                    project.project_id,
                    session.unwrap_or("default")
                )));
                let rendered =
                    crate::slack_transport::render_slack_creation_progress(&text).unwrap();
                assert_eq!(rendered["blocks"][0]["text"]["type"], "plain_text");
                assert_eq!(rendered["blocks"][0]["text"]["text"], text);
            }
        }
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, RadioId::new("1700000000.000001").unwrap())
            .unwrap();
        state.mark_creation_dispatched(&job.job_id).unwrap();
        let mut receipt = FreshReceipt {
            diagnostic: Some(
                "start-ssh: the selected environment provider operation failed".to_owned(),
            ),
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: FreshReceiptOperation::Create,
            idempotency_key: HostControlId::new("original-creation").unwrap(),
            runtime_id: HostControlId::new("local-runtime").unwrap(),
            project_id: HostControlId::new(project.project_id.as_str()).unwrap(),
            outcome: FreshOutcome::Uncertain,
            creation_idempotency_key: HostControlId::new("original-creation").unwrap(),
            operation_id: Some(HostControlId::new("original-operation").unwrap()),
            environment_id: Some(HostControlId::new("original-environment").unwrap()),
            profile_id: None,
            profile_generation: None,
            environment_generation: None,
            app_server_process_generation: None,
            ownership_fingerprint: None,
            error_code: Some(RuntimeControllerErrorCode::Uncertain),
            retryable: Some(true),
            connection: None,
        };
        let request = state
            .creation_job(&job.job_id)
            .unwrap()
            .controller_request()
            .unwrap();
        state
            .record_creation_result(
                &job.job_id,
                &request,
                RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt.clone())),
            )
            .unwrap();
        let pending = state.creation_job(&job.job_id).unwrap();
        let expected_request = pending.controller_request().unwrap();
        let revision = pending.presentation_revision().unwrap();
        state
            .record_creation_presentation(&job.job_id, revision)
            .unwrap();
        runtime.commit(state).unwrap();
        drop(runtime);
        let mut runtime = HubRuntime::open(&config).unwrap();
        assert!(
            creation_progress_text(runtime.state.creation_job(&job.job_id).unwrap())
                .contains(receipt.diagnostic.as_deref().unwrap())
        );
        let mut occupied = runtime.state.creation_job(&job.job_id).unwrap().clone();
        occupied.progress = HubCreationProgress::Failed;
        let RuntimeControllerRemoteReceipt::Fresh(conflict) =
            occupied.receipt.as_deref_mut().unwrap()
        else {
            unreachable!()
        };
        conflict.error_code = Some(RuntimeControllerErrorCode::Conflict);
        conflict.diagnostic = Some("Session 'default' already exists.".to_owned());
        assert_eq!(
            creation_progress_text(&occupied),
            "Session 'default' already exists."
        );
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (_server, _) = socket.accept().unwrap();
        let (sender, requests) = mpsc::sync_channel(1);
        let (results, receiver) = mpsc::channel();
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: registration.provider_registration_id,
            router: HubSlackRouter::new(SlackConnection::local_test_connection(
                client,
                socket.local_addr().unwrap(),
                slack_identity(),
                RadioId::new("application-1").unwrap(),
            )),
            runtime_controller: RuntimeControllerWorker {
                requests: Some(sender),
                results: receiver,
                worker: None,
            },
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        live.drive_one_creation(&mut runtime, &config, &observed)
            .unwrap();
        let RuntimeControllerWorkerRequest::Fresh { job_id, request } = requests
            .try_recv()
            .expect("observe the existing uncertain attempt")
        else {
            panic!("expected Fresh observation")
        };
        assert_eq!(request, expected_request);
        assert_eq!(job_id, job.job_id);
        let (_, public_key) = runtime
            .ssh_credentials
            .prepare_identity(
                &RadioId::new("environment-original-environment-generation-1").unwrap(),
                false,
            )
            .unwrap();
        receipt.outcome = FreshOutcome::Created;
        receipt.connection = Some(spacesuit_core::runtime_control::RuntimeConnectionFacts {
            ssh_host: "original-environment".to_owned(),
            ssh_port: 22,
            ssh_user: HostControlId::new("spacesuit").unwrap(),
            ssh_host_public_key: public_key.clone(),
            session_public_key: Some(public_key),
            plan_fingerprint: Digest::of_text("plan"),
            architecture: spacesuit_core::operations::TargetArchitecture::Amd64,
            codex_release: "1.0.0".to_owned(),
            codex_digest: Digest::of_text("codex"),
        });
        receipt.error_code = None;
        receipt.diagnostic = None;
        receipt.retryable = None;
        receipt.profile_id = Some(HostControlId::new("original-profile").unwrap());
        receipt.profile_generation = Some(1);
        receipt.environment_generation = Some(1);
        receipt.app_server_process_generation = Some(1);
        receipt.ownership_fingerprint = Some(Digest::of_text("original-resources"));
        let registration: RuntimeEnvironmentBody = serde_json::from_value(json!({
            "receipt": &receipt, "sessionName": "review.one",
        }))
        .unwrap();
        assert_eq!(registration.session_name.unwrap().as_str(), "review.one");
        let revalidation = RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt.clone()));
        results
            .send(RuntimeControllerWorkerResult::Fresh {
                job_id,
                request,
                result: Box::new(Ok(RuntimeControllerRemoteReceipt::Fresh(Box::new(receipt)))),
            })
            .unwrap();
        live.drain_runtime_controller_results(&mut runtime).unwrap();
        let recovered = runtime.state.creation_job(&job.job_id).unwrap();
        assert_eq!(
            runtime
                .state
                .environment(&RadioId::new("original-environment").unwrap())
                .unwrap()
                .session_name
                .as_ref()
                .unwrap()
                .as_str(),
            "default"
        );
        assert_eq!(recovered.progress, HubCreationProgress::Connecting);
        assert_eq!(recovered.controller_request(), Some(expected_request));
        assert_eq!(
            recovered.environment_id.as_ref().unwrap().as_str(),
            "original-environment"
        );
        assert_eq!(runtime.state.creation_jobs().count(), 1);
        assert_eq!(runtime.state.attachment_count(), 0);
        assert_eq!(runtime.state.thread_count(), 0);
        assert!(live.services.is_empty());
        assert!(requests.try_recv().is_err());
        let environment_id = RadioId::new("original-environment").unwrap();
        let original_route = runtime.state.environment(&environment_id).unwrap().clone();
        let mut next = runtime.state.clone();
        next.set_environment_ready(&project.project_id, &environment_id, false)
            .unwrap();
        assert!(!next.environment_ready(&environment_id));
        runtime
            .bind_created_environment(&mut next, &revalidation, None)
            .unwrap();
        assert!(next.environment_ready(&environment_id));
        assert_eq!(next.environment(&environment_id), Some(&original_route));
        assert_eq!(next, runtime.state);
        drop(live);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn new_task_submission_commits_before_ack_and_duplicate_survives_expiry_without_driver_work() {
        use std::net::{TcpListener, TcpStream};
        use std::os::unix::net::UnixListener;
        let test_name = "creation-admission";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        runtime.commit(state).unwrap();
        let observed = current_radio_timestamp().unwrap();
        let registration = provider();
        let project = project();
        let key = &runtime.mission_control_correlations;
        let launcher = key
            .issue(
                MissionControlCorrelationPurpose::Creation,
                MissionControlStaticAction::OpenCreation,
                &creation_launcher_claims(
                    &registration.provider_registration_id,
                    &registration.owner_user_id,
                    None,
                )
                .unwrap(),
                &observed,
            )
            .unwrap();
        let selection = ProviderCreationSelection {
            project: Some(
                key.issue(
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::SelectCreationProject,
                    &creation_project_claims(&registration, &project).unwrap(),
                    &observed,
                )
                .unwrap(),
            ),
            mode: ProviderCreationMode::Reuse,
            target: Some(
                key.issue(
                    MissionControlCorrelationPurpose::Creation,
                    MissionControlStaticAction::SelectCreationTarget,
                    &SelectedCreationTarget::Reuse(environment())
                        .claims(&registration, &project)
                        .unwrap(),
                    &observed,
                )
                .unwrap(),
            ),
            source: ProviderCreationSource::Configured,
            session_name: String::new(),
        };
        let request = SlackNewTaskRequest {
            delivery_id: RadioId::new("creation-delivery").unwrap(),
            provider: ProviderIdentity::slack(
                registration.installation_id.clone(),
                registration.tenant_id.clone(),
                registration.application_id.clone(),
            ),
            owner_user_id: registration.owner_user_id.clone(),
            launcher_correlation: launcher,
            action: SlackNewTaskAction::Submit {
                view: crate::slack_transport::SlackNewTaskViewRef {
                    view_id: RadioId::new("creation-native-view").unwrap(),
                    hash: "hash".to_owned(),
                    input_blocks: vec!["spacesuit_new_task_target".to_owned()],
                },
                selection,
            },
        };
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        http.set_nonblocking(true).unwrap();
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (mut server, _) = socket.accept().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let controller_socket = config.state_root.join("c.sock");
        let controller = UnixListener::bind(&controller_socket).unwrap();
        controller.set_nonblocking(true).unwrap();
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: registration.provider_registration_id.clone(),
            router: HubSlackRouter::new(SlackConnection::local_test_connection(
                client,
                http.local_addr().unwrap(),
                slack_identity(),
                RadioId::new("application-1").unwrap(),
            )),
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(&controller_socket).unwrap(),
            )
            .unwrap(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        let original_store = std::mem::replace(
            &mut runtime.store,
            Box::new(FailOneWriteStateStore {
                root: config.state_root.clone(),
                state: Arc::new(Mutex::new(Some(runtime.state.clone()))),
                writes: AtomicUsize::new(0),
                fail_on_write: 1,
            }),
        );
        assert!(
            live.handle_new_task(&mut runtime, &request, &observed)
                .is_err()
        );
        assert_eq!(runtime.state.creation_jobs().count(), 0);
        server.set_nonblocking(true).unwrap();
        let mut acknowledgement = [0; 2_048];
        assert!(
            matches!(server.read(&mut acknowledgement), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        assert!(
            matches!(controller.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        assert!(matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));
        runtime.store = original_store;
        server.set_nonblocking(false).unwrap();
        live.handle_new_task(&mut runtime, &request, &observed)
            .unwrap();
        let saved = runtime.store.read().unwrap().unwrap();
        assert_eq!(saved.creation_jobs().count(), 1);
        assert_eq!(saved.attachment_count(), 0);
        assert_eq!(saved.thread_count(), 0);
        let job = saved.creation_jobs().next().unwrap();
        assert_eq!(job.progress, HubCreationProgress::Admitted);
        assert!(job.provider_thread_id.is_none());
        assert!(
            matches!(controller.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
        );
        assert!(matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));
        assert!(server.read(&mut acknowledgement).unwrap() > 0);
        let mut disabled = runtime.state.clone();
        disabled.local_disable();
        runtime.commit(disabled).unwrap();
        let expired = RadioTimestamp::new(
            (observed.instant() + jiff::SignedDuration::from_secs(601)).to_string(),
        )
        .unwrap();
        live.handle_new_task(&mut runtime, &request, &expired)
            .unwrap();
        assert_eq!(
            runtime.state.creation_jobs().collect::<Vec<_>>(),
            saved.creation_jobs().collect::<Vec<_>>()
        );
        assert!(server.read(&mut acknowledgement).unwrap() > 0);
        assert!(live.services.is_empty());
        drop(live);
        drop(controller);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn creation_handoff_blocks_history_and_delayed_input_then_starts_one_durable_native_turn() {
        use std::net::{TcpListener, TcpStream};
        use tungstenite::{Message, WebSocket, protocol::Role};

        struct FirstTurnSession {
            input: Cursor<Vec<u8>>,
            output: CapturedSessionOutput,
            pending: Option<Value>,
            thread: &'static str,
        }
        impl Read for FirstTurnSession {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                let count = self.input.read(bytes)?;
                if count > 0 {
                    return Ok(count);
                }
                let mut sent = FrameReader::new(Cursor::new(self.output.0.lock().unwrap().clone()));
                let _: SessionHello = sent.read_header().unwrap().unwrap();
                let mut latest = None;
                while let Some(request) = sent.read_header::<SessionRequest>().unwrap() {
                    let body = sent
                        .read_body(
                            request.body_length,
                            spacesuit_agent_session::REQUEST_BODY_MAX,
                        )
                        .unwrap();
                    latest = Some((request, body));
                }
                let (request, request_body) = latest.expect("native request before its reply");
                let mut outcome = "succeeded";
                let mut metadata = None;
                let mut body = Vec::new();
                match request.operation {
                    Operation::AppServerSend => {
                        let call: Value = serde_json::from_slice(&request_body).unwrap();
                        let result = match call["method"].as_str().unwrap() {
                            "project/list" => json!({"data":[{
                                "id":"workspace-project","roots":[{"path":"/workspace"}]
                            }],"nextCursor":null}),
                            "thread/start" => {
                                assert_eq!(call["params"]["projectId"], "workspace-project");
                                let mut result = resumed_thread(self.thread);
                                result["thread"]["projectId"] = json!("workspace-project");
                                result
                            }
                            "turn/start" => {
                                json!({"turn":{"id":"019c1234-1234-7000-8000-222222222222"}})
                            }
                            method => panic!("unexpected native call: {method}"),
                        };
                        self.pending = Some(json!({"id":call["id"], "result":result}));
                    }
                    Operation::AppServerPoll => {
                        if let Some(reply) = self.pending.take() {
                            body = serde_json::to_vec(&reply).unwrap();
                        } else {
                            outcome = "idle";
                        }
                    }
                    Operation::PrepareResultDrop => {
                        let resource = request.metadata.as_ref().unwrap()["resultDropId"]
                            .as_str()
                            .unwrap();
                        let digest = SessionDigest::of(resource.as_bytes()).to_string();
                        metadata = Some(
                            json!({"path":format!("/run/spacesuit/radio/outbox/result-{}", digest.trim_start_matches("sha256:"))}),
                        );
                    }
                    operation => panic!("unexpected environment operation: {operation:?}"),
                }
                self.input = Cursor::new(resume_session_frame(
                    json!({
                        "kind":"session-response", "requestId":request.request_id, "outcome":outcome,
                        "bodyLength":body.len(), "contentDigest":(!body.is_empty()).then(|| SessionDigest::of(&body)), "metadata":metadata,
                    }),
                    &body,
                ));
                self.input.read(bytes)
            }
        }

        let test_name = "creation-ready-first-native-turn";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let registration = raw_slack_provider();
        let project = project();
        let environment = environment();
        let root_id = RadioId::new("1700000000.000001").unwrap();
        let observed = current_radio_timestamp().unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(registration.clone()).unwrap();
        state.register_project(project.clone()).unwrap();
        state.bind_environment(None, environment.clone()).unwrap();
        let job = HubCreationJob {
            job_id: RadioId::new("creation-first-native-turn").unwrap(),
            content_digest: Digest::of_text("create a blank task"),
            provider_registration_id: registration.provider_registration_id.clone(),
            provider: ProviderIdentity::slack(
                registration.installation_id.clone(),
                registration.tenant_id.clone(),
                registration.application_id.clone(),
            ),
            principal_id: registration.owner_user_id.clone(),
            project_id: project.project_id.clone(),
            project_channel_registration_id: project.project_channel_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            admitted_at: observed.clone(),
            target: HubCreationTarget::Reuse {
                environment_id: environment.environment_id.clone(),
                route_revision: HubState::creation_route_revision(&environment).unwrap(),
            },
            progress: HubCreationProgress::Admitted,
            provider_thread_id: None,
            environment_id: Some(environment.environment_id.clone()),
            provider_attachment_id: None,
            receipt: None,
            client_failure: None,
            presented_revision: None,
            ready_delivery: None,
        };
        // TC-ACC-RADIO-003: Reuse reads the exact route's session metadata;
        // neither an opaque environment ID nor absent metadata means default.
        for name in [Some("default"), Some("review.one"), None] {
            let mut labeled_state = state.clone();
            let mut labeled_route = environment.clone();
            labeled_route.route_generation += 1;
            labeled_route.session_name = name
                .map(|name| spacesuit_core::environment::EnvironmentInstanceId::new(name).unwrap());
            labeled_state
                .bind_environment(Some(environment.route_generation), labeled_route)
                .unwrap();
            for status in [
                "Starting",
                SLACK_CREATION_READY_TEXT,
                "Session unavailable",
                "Creation failed",
            ] {
                assert_eq!(
                    creation_root_text(&labeled_state, &job, status),
                    format!(
                        "{} · {}\n\n{status}",
                        project.project_id,
                        name.unwrap_or("session name unavailable")
                    )
                );
            }
        }
        state.admit_creation(job.clone()).unwrap();
        state
            .record_creation_root(&job.job_id, root_id.clone())
            .unwrap();
        let attachment_id = RadioId::new("creation-first-attachment").unwrap();
        let attachment = HubProviderAttachment {
            provider_attachment_id: attachment_id.clone(),
            project_id: project.project_id.clone(),
            environment_id: environment.environment_id.clone(),
            provider_registration_id: registration.provider_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            provider_thread_id: root_id.clone(),
            principal_id: registration.owner_user_id.clone(),
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: environment.route_generation,
            },
            input_after: None,
        };
        state
            .reserve_creation_attachment(&job.job_id, attachment.clone())
            .unwrap();
        runtime.commit(state).unwrap();
        let binding = persisted_attachment_binding(&runtime.state, &attachment).unwrap();
        let thread_id = "019c1234-1234-7000-8000-123456789abc";
        let identity = AgentSessionIdentity::new(
            Identifier::new(binding.target.project_id.as_str()).unwrap(),
            Identifier::new(binding.target.environment_id.as_str()).unwrap(),
            Identifier::new(binding.target.stable_app_server_id.as_str()).unwrap(),
            binding.target.environment_generation,
        )
        .unwrap();
        let pending = PendingDriverRouteBinding::new(
            binding.binding_id.clone(),
            project.project_id.clone(),
            environment.environment_id.clone(),
            environment.environment_generation,
            environment.session.credential_ref.clone(),
            environment.app_server_instance_id.clone(),
            environment.app_server_process_generation,
            environment.plan_fingerprint.clone(),
            environment.driver_compatibility.digest().unwrap(),
        )
        .unwrap();
        let output = CapturedSessionOutput::default();
        let input = FirstTurnSession {
            input: Cursor::new(scripted_session_input(&identity, vec![])),
            output: output.clone(),
            pending: None,
            thread: thread_id,
        };
        let driver = NativeCodexDriver::connect_environment_session(
            input,
            output.clone(),
            identity,
            pending,
            environment.driver_compatibility.clone(),
            Box::<MappedAttachmentResolver>::default(),
            config.state_root.join("scripted-first-input-results"),
        )
        .unwrap();
        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let mut controller = RadioController::create(
            RadioCore::new(binding.clone()),
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        controller.set_enabled(true).unwrap();
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        http.set_nonblocking(true).unwrap();
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (server, _) = socket.accept().unwrap();
        server
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        let mut server = WebSocket::from_raw_socket(server, Role::Server, None);
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let port = router
            .route_port(
                attachment_id.clone(),
                project.notification_policy,
                registration.owner_user_id.clone(),
            )
            .unwrap();
        let mut service = HubRadioService {
            provider_attachment_id: attachment_id.clone(),
            service: RadioService::new(controller, port).unwrap(),
            settings_view: None,
        };

        let initial = output.app_server_sends();
        assert!(
            initial.iter().all(|send| !matches!(
                send["method"].as_str(),
                Some("thread/start" | "turn/start")
            ))
        );
        assert_eq!(
            service
                .recover_with_store(&mut runtime.state, &runtime.store, observed.clone())
                .unwrap(),
            0
        );
        assert_eq!(
            service
                .step_with_store(&mut runtime.state, &runtime.store, observed.clone())
                .unwrap(),
            RadioServiceStep::Idle
        );
        assert!(matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock));
        assert_eq!(output.app_server_sends(), initial);
        let mut next = runtime.state.clone();
        next.mark_creation_ready(&job.job_id).unwrap();
        next.begin_creation_ready_delivery(&job.job_id).unwrap();
        runtime.commit(next).unwrap();
        server
            .send(Message::text(
                json!({"type":"hello", "connection_info":{"app_id":"application-1"}}).to_string(),
            ))
            .unwrap();
        server
            .send(Message::text(slack_message_frame(
                "early-delivery",
                "1700000001.000001",
                root_id.as_str(),
                "early message",
                false,
            )))
            .unwrap();
        assert!(matches!(
            router
                .route_once(
                    observed.clone(),
                    &mut runtime.state,
                    &runtime.store,
                    &mut BTreeMap::new(),
                    &runtime.mission_control_correlations,
                    None
                )
                .unwrap(),
            HubSlackPumpStep::Idle
        ));
        assert!(server.read().is_err());
        assert_eq!(router.queued_deliveries(), 0);
        assert!(service.service.controller().core().is_unused_reservation());

        let cutoff =
            crate::slack_transport::slack_timestamp(&RadioId::new("1700000002.000003").unwrap())
                .unwrap();
        let mut next = runtime.state.clone();
        next.confirm_creation_ready_delivery(&job.job_id, cutoff.clone())
            .unwrap();
        let revision = next
            .creation_job(&job.job_id)
            .unwrap()
            .presentation_revision()
            .unwrap();
        next.record_creation_presentation(&job.job_id, revision)
            .unwrap();
        next.settle_creation(&job.job_id).unwrap();
        runtime.commit(next).unwrap();
        runtime.state = runtime.store.read().unwrap().unwrap();
        server
            .send(Message::text(slack_message_frame(
                "early-delivery",
                "1700000001.000001",
                root_id.as_str(),
                "early message",
                false,
            )))
            .unwrap();
        assert!(matches!(
            router
                .route_once(
                    observed.clone(),
                    &mut runtime.state,
                    &runtime.store,
                    &mut BTreeMap::new(),
                    &runtime.mission_control_correlations,
                    None
                )
                .unwrap(),
            HubSlackPumpStep::PermanentlyRejected { .. }
        ));
        assert!(server.read().unwrap().is_text());
        assert_eq!(output.app_server_sends(), initial);
        server
            .send(Message::text(slack_message_frame(
                "first-delivery",
                "1700000003.000004",
                root_id.as_str(),
                "first accepted message",
                false,
            )))
            .unwrap();
        assert!(matches!(
            router
                .route_once(
                    observed.clone(),
                    &mut runtime.state,
                    &runtime.store,
                    &mut BTreeMap::new(),
                    &runtime.mission_control_correlations,
                    None
                )
                .unwrap(),
            HubSlackPumpStep::Routed { .. }
        ));
        let mut steps = Vec::new();
        for _ in 0..4 {
            steps.push(service.step_with_store(
                &mut runtime.state,
                &runtime.store,
                observed.clone(),
            ));
            if output
                .app_server_sends()
                .iter()
                .any(|send| send["method"] == "turn/start")
            {
                break;
            }
        }
        let sends = output.app_server_sends();
        assert_eq!(
            sends
                .iter()
                .filter(|send| send["method"] == "thread/start")
                .count(),
            1,
            "{steps:?}"
        );
        assert_eq!(
            sends
                .iter()
                .filter(|send| send["method"] == "turn/start")
                .count(),
            1
        );
        assert!(
            serde_json::to_string(&sends)
                .unwrap()
                .contains("first accepted message")
        );
        assert!(
            !serde_json::to_string(&sends)
                .unwrap()
                .contains("early message")
        );
        let saved = RadioStateStore::open(controller_root.join("state"))
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(saved.binding().codex_thread_ref.is_some());
        assert!(!saved.is_unused_reservation());
        assert_eq!(
            runtime
                .store
                .read()
                .unwrap()
                .unwrap()
                .provider_attachment(&attachment_id)
                .unwrap()
                .input_after
                .as_ref(),
            Some(&cutoff)
        );
        drop(service);
        drop(router);
        drop(runtime);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    #[test]
    fn non_default_environment_choice_reserves_one_root_and_first_reply_creates_its_thread() {
        let config = config("slack-non-default-environment-choice");
        let mut runtime = HubRuntime::open(&config).unwrap();
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        let project = project();
        state.register_project(project.clone()).unwrap();
        let primary = environment();
        let secondary = secondary_environment();
        state.bind_environment(None, primary.clone()).unwrap();
        state.bind_environment(None, secondary.clone()).unwrap();
        state
            .set_default_environment(&project.project_id, &primary.environment_id)
            .unwrap();
        runtime.commit(state).unwrap();

        let owner = RadioId::new("owner-1").unwrap();
        let observed_at = RadioTimestamp::new("2026-08-30T01:00:00Z").unwrap();
        let registration = runtime
            .state
            .provider(&project.provider_registration_id)
            .unwrap();
        let correlation = environment_chooser_correlation(
            &runtime.mission_control_correlations,
            registration,
            &project,
            &secondary,
            &owner,
            &observed_at,
        )
        .unwrap();
        let request =
            environment_choice_request(correlation, "owner-1", "delivery-environment-secondary");
        let choice = authorize_creation_reuse_launcher(
            &runtime.state,
            &runtime.mission_control_correlations,
            &request.provider,
            &request.owner_user_id,
            &request.launcher_correlation,
            &observed_at,
        )
        .unwrap();
        assert_eq!(choice.environment_id, secondary.environment_id);
        let root_candidate = candidate("owner-1", "1712345.000020", true);
        let attachment = HubProviderAttachment {
            input_after: None,
            provider_attachment_id: deterministic_attachment_id(
                &project.provider_registration_id,
                &root_candidate,
            )
            .unwrap(),
            project_id: project.project_id.clone(),
            environment_id: secondary.environment_id.clone(),
            provider_registration_id: project.provider_registration_id.clone(),
            conversation_id: project.conversation_id.clone(),
            provider_thread_id: root_candidate.provider_thread_id.clone(),
            principal_id: owner,
            target: HubAttachmentTarget::Reserved {
                environment_route_generation: secondary.route_generation,
            },
        };
        let mut next = runtime.state.clone();
        next.reserve_provider_attachment(attachment.clone())
            .unwrap();
        runtime.commit(next).unwrap();

        assert_eq!(runtime.state.attachment_count(), 1);

        let reply_candidate = candidate("owner-1", "1712345.000020", false);
        let binding = select_provider_binding_with_store(
            &mut runtime.state,
            &runtime.store,
            &reply_candidate,
        )
        .unwrap();
        assert!(binding.codex_thread_ref.is_none());
        assert_eq!(binding.target.environment_id, secondary.environment_id);
        let mut created = binding.clone();
        created.codex_thread_ref = Some(OpaqueRef::new("codex-thread-secondary-first").unwrap());
        finalize_hub_thread(
            &mut runtime.state,
            &runtime.store,
            &binding.binding_id,
            &created,
            1,
        )
        .unwrap();
        assert_eq!(
            runtime
                .state
                .thread(&RadioId::new("codex-thread-secondary-first").unwrap())
                .map(|thread| &thread.environment_id),
            Some(&secondary.environment_id)
        );
        assert_eq!(runtime.state.attachment_count(), 1);

        drop(runtime);
        fs::remove_dir_all(root("slack-non-default-environment-choice")).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn secret_replacement_recovers_interrupted_artifacts_without_a_publish_gap() {
        let directory = root("secret-replacement-recovery");
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let secret = directory.join("credential.json");
        let stage = secret.with_extension("json.new");
        fs::write(&stage, b"interrupted-new-secret").unwrap();

        replace_private_file(&secret, b"current-secret").unwrap();

        assert_eq!(fs::read(&secret).unwrap(), b"current-secret");
        assert!(!stage.exists());
        replace_private_file(&secret, b"replacement-secret").unwrap();
        assert_eq!(fs::read(&secret).unwrap(), b"replacement-secret");
        assert!(!stage.exists());
        fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unregister_waits_for_cleanup_while_other_admin_remains_responsive() {
        use std::{os::unix::net::UnixListener, sync::mpsc, thread};

        let config = config("slow-unregister-admin");
        fs::create_dir_all(config.socket.parent().unwrap()).unwrap();
        let listener = UnixListener::bind(&config.socket).unwrap();
        let (unregister_received_sender, unregister_received_receiver) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut unregister, _) = listener.accept().unwrap();
            let header = read_frame(&mut unregister, MAX_ADMIN_HEADER_BYTES).unwrap();
            let header: AdminHeader = decode_strict_json(&header).unwrap();
            assert!(matches!(header.action, AdminAction::UnregisterEnvironment));
            read_frame(&mut unregister, MAX_HUB_ADMIN_BODY_BYTES).unwrap();
            unregister_received_sender.send(()).unwrap();
            let slow_reply = thread::spawn(move || {
                thread::sleep(Duration::from_millis(2_100));
                write_admin_response(
                    &mut unregister,
                    &HubAdminResponse::success(accepted(AdminAction::UnregisterEnvironment)),
                )
                .unwrap();
            });

            let (mut status, _) = listener.accept().unwrap();
            let header = read_frame(&mut status, MAX_ADMIN_HEADER_BYTES).unwrap();
            let header: AdminHeader = decode_strict_json(&header).unwrap();
            assert!(matches!(header.action, AdminAction::Status));
            read_frame(&mut status, MAX_HUB_ADMIN_BODY_BYTES).unwrap();
            write_admin_response(
                &mut status,
                &HubAdminResponse::success(accepted(AdminAction::Status)),
            )
            .unwrap();
            slow_reply.join().unwrap();
        });

        let socket = config.socket.clone();
        let unregister = thread::spawn(move || {
            invoke_hub_admin(&socket, "unregister-environment", b"{}").unwrap()
        });
        unregister_received_receiver.recv().unwrap();
        let status = invoke_hub_admin(&config.socket, "status", &[]).unwrap();
        assert!(status.ok);
        assert!(unregister.join().unwrap().ok);
        server.join().unwrap();
        fs::remove_dir_all(root("slow-unregister-admin")).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn unix_admin_round_trip_health_shutdown_and_permissions() {
        use std::{os::unix::fs::PermissionsExt as _, thread};

        let config = config("socket");
        let server_config = config.clone();
        let handle = thread::spawn(move || run_hub_with_signals(server_config, false).unwrap());
        // TC-INT-RADIO-001: the socket path can exist before the Hub is listening.
        let mut ready = false;
        for _ in 0..100 {
            assert!(!handle.is_finished(), "Hub server exited before readiness");
            match invoke_hub_admin(&config.socket, "status", &[]) {
                Ok(response) => {
                    assert!(response.ok, "{response:?}");
                    let Some(HubAdminResult::Status { status }) = response.result else {
                        panic!("expected Hub status response");
                    };
                    if status.ready {
                        ready = true;
                        break;
                    }
                }
                Err(error) => assert_eq!(error.code(), "HUB_UNAVAILABLE", "{error}"),
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert!(ready, "Hub did not become ready within the retry budget");
        let enabled = invoke_hub_admin(&config.socket, "enable", &[]).unwrap();
        assert!(enabled.ok);
        let mut malformed = std::os::unix::net::UnixStream::connect(&config.socket).unwrap();
        malformed
            .write_all(&((MAX_ADMIN_HEADER_BYTES + 1) as u32).to_be_bytes())
            .unwrap();
        drop(malformed);
        let status = invoke_hub_admin(&config.socket, "status", &[]).unwrap();
        assert!(matches!(
            status.result,
            Some(HubAdminResult::Status {
                status: HubStatus { enabled: true, .. }
            })
        ));
        assert_eq!(
            fs::metadata(&config.socket).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let secret = config.secrets_root.join("credential-slack-credential.json");
        let installed =
            invoke_hub_admin(&config.socket, "install-slack-credentials", &credentials()).unwrap();
        assert!(installed.ok);
        assert_eq!(
            fs::metadata(secret).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&config.secrets_root)
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert!(
            invoke_hub_admin(&config.socket, "shutdown", &[])
                .unwrap()
                .ok
        );
        handle.join().unwrap();
        assert!(!config.socket.exists());
        fs::remove_dir_all(root("socket")).unwrap();
    }

    #[cfg(unix)]
    #[derive(Clone)]
    struct StopSessionInput(Arc<Mutex<Cursor<Vec<u8>>>>);

    #[cfg(unix)]
    impl Read for StopSessionInput {
        fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
            self.0.lock().unwrap().read(bytes)
        }
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: current descriptions join
    // the exact native task before publication without changing durable output.
    #[test]
    fn notification_context_uses_current_native_labels_and_rejects_crossed_routes() {
        use std::net::TcpListener;

        let test_name = "notification-context-native";
        let config = config(test_name);
        let (mut state, core, binding, attachment_id, thread_id) = active_mission_control_context();
        let active = core.active_turn().unwrap().clone();
        let command_id = core
            .job(active.radio_job_id.as_ref().unwrap())
            .unwrap()
            .command_id
            .clone()
            .unwrap();
        let target = TurnTarget::new(active.turn_ref.clone(), active.turn_generation).unwrap();
        let active_thread = json!({"thread": {
            "id": thread_id.as_str(), "name": "Earlier task title",
            "status": {"type":"active", "activeFlags":[]},
            "turns": [{"id": active.turn_ref.as_str(), "status":"inProgress"}],
        }});
        let mut resumed = resumed_thread(thread_id.as_str());
        resumed["thread"] = active_thread["thread"].clone();
        let (mut driver, output, input) = scripted_driver_with_events(
            &binding,
            environment().driver_compatibility,
            vec![active_thread.clone(), resumed, active_thread],
            config.state_root.join("native-context-results"),
        );
        assert!(
            driver
                .restore_after_app_server_restart(
                    binding.codex_thread_ref.as_ref(),
                    core.thread_generation(),
                    Some(&command_id),
                    Some(&target),
                )
                .unwrap()
        );
        let initial_sends = output.app_server_sends();
        let mut session_request = 12;
        let mut append_events = |events: Vec<Value>| {
            let mut cursor = input.0.lock().unwrap();
            for event in events {
                cursor
                    .get_mut()
                    .extend(resume_session_reply(session_request, Some(event)));
                session_request += 1;
            }
            cursor.get_mut().extend(resume_session_frame(
                json!({
                    "kind":"session-response", "requestId":format!("request-{session_request}"),
                    "outcome":"idle", "bodyLength":0,
                }),
                &[],
            ));
            session_request += 1;
        };
        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let controller = RadioController::create(
            core,
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        let store = HubStateStore::open(&config.state_root).unwrap();
        store.write(&state).unwrap();
        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        http_proxy.set_nonblocking(true).unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (_server, _) = socket_listener.accept().unwrap();
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let port = router
            .route_port(
                attachment_id.clone(),
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                binding.owner_user_id.clone(),
            )
            .unwrap();
        let mut service = RadioService::new(controller, port).unwrap();
        let fail_publication = || {
            let listener = http_proxy.try_clone().unwrap();
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(2);
                while Instant::now() < deadline {
                    match listener.accept() {
                        Ok((connection, _)) => {
                            drop(connection);
                            return true;
                        }
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            thread::park_timeout(Duration::from_millis(1));
                        }
                        Err(error) => panic!("publication listener failed: {error}"),
                    }
                }
                false
            })
        };
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();
        append_events(vec![
            json!({"method":"thread/name/updated", "params":{
                "threadId":thread_id.as_str(), "name":"Current task <@owner-2> & title",
            }}),
            json!({"method":"turn/completed", "params":{
                "threadId":thread_id.as_str(), "turn":{
                    "id":active.turn_ref.as_str(), "status":"completed", "error":null,
                    "itemsView":"summary", "items":[{
                        "type":"agentMessage", "id":"context-final", "phase":"final_answer",
                        "text":"The complete saved answer.",
                    }],
                },
            }}),
        ]);
        // A name event updates the native projection without an outbound
        // event; the next service cycle consumes the already queued terminal.
        assert_eq!(
            service
                .step_for_environment_drain_with_pre_delivery(
                    observed_at.clone(),
                    |controller, provider, pending| {
                        assert!(pending.is_empty());
                        prepare_hub_delivery(
                            &mut state,
                            &store,
                            &attachment_id,
                            controller,
                            provider,
                            !pending.is_empty(),
                        )?;
                        assert!(provider.notification_context.is_none());
                        assert_eq!(
                            controller
                                .driver()
                                .mission_control_snapshot_for(
                                    binding.codex_thread_ref.as_ref().unwrap(),
                                    controller.core().thread_generation(),
                                )
                                .unwrap()
                                .title
                                .as_deref(),
                            Some("Current task <@owner-2> & title"),
                        );
                        Ok(())
                    },
                )
                .unwrap(),
            RadioServiceStep::Idle,
        );
        let mut saved = None;
        let publication = fail_publication();
        let error = service
            .step_for_environment_drain_with_pre_delivery(
                observed_at.clone(),
                |controller, provider, pending| {
                    prepare_hub_delivery(
                        &mut state,
                        &store,
                        &attachment_id,
                        controller,
                        provider,
                        !pending.is_empty(),
                    )?;
                    let context = provider.notification_context.as_ref().unwrap();
                    assert_eq!(context.project.as_ref(), "Project One");
                    assert_eq!(context.task.as_ref(), "Current task <@owner-2> & title");
                    assert!(matches!(pending, [ProviderOutboundEnvelope {
                    presentation: OutboundPresentation::ConversationMessage {text, final_response: true, ..}, ..
                }] if text.as_str() == "The complete saved answer."));
                    saved = Some(pending[0].clone());
                    Ok(())
                },
            )
            .unwrap_err();
        assert!(publication.join().unwrap());
        assert!(retryable_lifecycle_publication(&error));
        let saved = saved.unwrap();
        let saved_bytes = serde_json::to_vec(&saved).unwrap();
        assert_eq!(
            service
                .controller_mut()
                .recover_pending_outbound(&observed_at)
                .unwrap(),
            vec![saved.clone()]
        );
        assert_eq!(output.app_server_sends(), initial_sends);

        // A native title removal is current known state. Recovery uses the
        // explicit unavailable label while retaining the original answer.
        append_events(vec![json!({"method":"thread/name/updated", "params":{
            "threadId":thread_id.as_str(), "name":null,
        }})]);
        assert!(
            service
                .controller_mut()
                .pump_for_environment_drain(observed_at.clone())
                .unwrap()
                .is_empty()
        );
        let (mut controller, mut port) = service.into_parts();
        prepare_hub_delivery(
            &mut state,
            &store,
            &attachment_id,
            &controller,
            &mut port,
            true,
        )
        .unwrap();
        assert_eq!(
            port.notification_context.as_ref().unwrap().task.as_ref(),
            "Title unavailable"
        );

        // Missing and long registered labels stay descriptive and bounded.
        for (name, expected) in [
            (Value::Null, "Name unavailable".to_owned()),
            (json!("界".repeat(90)), format!("{}…", "界".repeat(79))),
        ] {
            let mut value = serde_json::to_value(&state).unwrap();
            value["projects"]["project-1"]["displayName"] = name;
            let mut labeled: HubState = serde_json::from_value(value).unwrap();
            prepare_hub_delivery(
                &mut labeled,
                &store,
                &attachment_id,
                &controller,
                &mut port,
                true,
            )
            .unwrap();
            assert_eq!(
                port.notification_context.as_ref().unwrap().project.as_ref(),
                expected
            );
        }
        for (pointer, changed) in [
            ("/environments/environment-1/routeGeneration", json!(2)),
            (
                "/environments/environment-1/session/credentialRef",
                json!("session-other"),
            ),
            (
                "/environments/environment-1/appServerProcessGeneration",
                json!(2),
            ),
        ] {
            let mut value = serde_json::to_value(&state).unwrap();
            *value.pointer_mut(pointer).unwrap() = changed;
            let mut refreshed: HubState = serde_json::from_value(value).unwrap();
            prepare_hub_delivery(
                &mut refreshed,
                &store,
                &attachment_id,
                &controller,
                &mut port,
                true,
            )
            .unwrap();
            assert!(port.notification_context.is_some());
        }
        for (pointer, changed) in [
            ("/providers/provider-1/ownerUserId", json!("owner-other")),
            (
                "/providers/provider-1/installationId",
                json!("installation-other"),
            ),
            (
                "/projects/project-1/authorizedPrincipals",
                json!(["owner-other"]),
            ),
            (
                "/attachments/attachment-control-1/principalId",
                json!("owner-other"),
            ),
            (
                "/attachments/attachment-control-1/projectId",
                json!("project-other"),
            ),
            ("/threads/codex-thread-control-1/threadGeneration", json!(3)),
            ("/threads/codex-thread-control-1/radioFence", json!(2)),
        ] {
            prepare_hub_delivery(
                &mut state,
                &store,
                &attachment_id,
                &controller,
                &mut port,
                true,
            )
            .unwrap();
            let mut value = serde_json::to_value(&state).unwrap();
            *value
                .pointer_mut(pointer)
                .expect("fixture authority field exists") = changed;
            let mut crossed: HubState = serde_json::from_value(value).unwrap();
            assert!(
                prepare_hub_delivery(
                    &mut crossed,
                    &store,
                    &attachment_id,
                    &controller,
                    &mut port,
                    true,
                )
                .is_err(),
                "{pointer}"
            );
            assert!(port.notification_context.is_none(), "{pointer}");
        }
        prepare_hub_delivery(
            &mut state,
            &store,
            &attachment_id,
            &controller,
            &mut port,
            true,
        )
        .unwrap();
        port.provider_attachment_id = RadioId::new("attachment-other").unwrap();
        assert!(
            prepare_hub_delivery(
                &mut state,
                &store,
                &attachment_id,
                &controller,
                &mut port,
                true,
            )
            .is_err()
        );
        assert!(port.notification_context.is_none());
        port.provider_attachment_id = attachment_id.clone();
        prepare_hub_delivery(
            &mut state,
            &store,
            &attachment_id,
            &controller,
            &mut port,
            true,
        )
        .unwrap();
        for pointer in [
            "/conversation/provider/installationId",
            "/conversation/conversationId",
            "/conversation/threadId",
            "/conversation/externalShared",
        ] {
            let mut value = serde_json::to_value(&saved).unwrap();
            *value.pointer_mut(pointer).unwrap() = if pointer.ends_with("externalShared") {
                json!(true)
            } else {
                json!("crossed")
            };
            let mut crossed = saved.clone();
            crossed.conversation = serde_json::from_value(value["conversation"].clone()).unwrap();
            assert_eq!(
                port.present(&crossed, &[], observed_at.clone())
                    .unwrap_err()
                    .code,
                RadioErrorCode::Binding
            );
        }
        assert_eq!(
            http_proxy.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(output.app_server_sends(), initial_sends);
        assert_eq!(
            serde_json::to_vec(&controller.recover_pending_outbound(&observed_at).unwrap()[0])
                .unwrap(),
            saved_bytes
        );

        let mut hub_service = HubRadioService {
            provider_attachment_id: attachment_id.clone(),
            service: RadioService::new(controller, port).unwrap(),
            settings_view: None,
        };
        let publication = fail_publication();
        assert!(retryable_lifecycle_publication(
            &hub_service
                .recover_with_store(&mut state, &store, observed_at.clone())
                .unwrap_err()
        ));
        assert!(publication.join().unwrap());
        assert!(
            hub_service
                .service
                .provider()
                .notification_context
                .is_none()
        );
        assert_eq!(
            serde_json::to_vec(
                &hub_service
                    .service
                    .controller_mut()
                    .recover_pending_outbound(&observed_at)
                    .unwrap()[0]
            )
            .unwrap(),
            saved_bytes
        );
        assert_eq!(output.app_server_sends(), initial_sends);
        drop(hub_service);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    // TC-ACC-RADIO-003: native progress refreshes Home without a conversation post.
    #[cfg(unix)]
    #[test]
    fn native_deltas_update_home_and_complete_messages_reach_the_conversation() {
        use std::net::TcpListener;

        let test_name = "native-progress-home";
        let config = config(test_name);
        let (state, core, binding, attachment_id, thread_id) = active_mission_control_context();
        let active = core.active_turn().unwrap().clone();
        let command_id = core
            .job(active.radio_job_id.as_ref().unwrap())
            .unwrap()
            .command_id
            .clone()
            .unwrap();
        let target = TurnTarget::new(active.turn_ref.clone(), active.turn_generation).unwrap();
        let environment = environment();
        let active_thread = json!({"thread":{
            "id":thread_id.as_str(), "status":{"type":"active","activeFlags":[]},
            "turns":[{"id":active.turn_ref.as_str(),"status":"inProgress"}]
        }});
        let mut resumed = resumed_thread(thread_id.as_str());
        resumed["thread"] = active_thread["thread"].clone();
        let (mut driver, output, input) = scripted_driver_with_events(
            &binding,
            environment.driver_compatibility,
            vec![active_thread.clone(), resumed, active_thread],
            config.state_root.join("native-results"),
        );
        assert!(
            driver
                .restore_after_app_server_restart(
                    binding.codex_thread_ref.as_ref(),
                    core.thread_generation(),
                    Some(&command_id),
                    Some(&target),
                )
                .unwrap()
        );
        let initial_sends = output.app_server_sends();
        let mut session_request = 12;
        let mut append_event = |event| {
            let mut cursor = input.0.lock().unwrap();
            cursor
                .get_mut()
                .extend(resume_session_reply(session_request, Some(event)));
            session_request += 1;
            cursor.get_mut().extend(resume_session_frame(
                json!({
                    "kind":"session-response", "requestId":format!("request-{session_request}"),
                    "outcome":"idle", "bodyLength":0,
                }),
                &[],
            ));
            session_request += 1;
        };
        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        controller.set_show_slack_progress(state.shows_slack_progress(&binding.target.project_id));
        let observed_at = RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap();
        let (_, queued_output) = controller
            .ingest(
                waiting_file_ingress(&binding, "native-progress-queued", "2026-08-30T01:00:01Z"),
                observed_at.clone(),
            )
            .unwrap();
        assert!(queued_output.is_empty());
        let queued = controller
            .core()
            .queued_job_ids()
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(queued.len(), 1);
        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        http_proxy.set_nonblocking(true).unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (_server, _) = socket_listener.accept().unwrap();
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let port = router
            .route_port(
                attachment_id.clone(),
                project().notification_policy,
                binding.owner_user_id.clone(),
            )
            .unwrap();
        let mut services = BTreeMap::from([(
            attachment_id.clone(),
            HubRadioService {
                provider_attachment_id: attachment_id.clone(),
                service: RadioService::new(controller, port).unwrap(),
                settings_view: None,
            },
        )]);
        let key = MissionControlCorrelationKey::from_bytes([13_u8; 32]);
        let view = MissionControlViewState::Thread {
            project_id: binding.target.project_id.clone(),
            codex_thread_id: thread_id.clone(),
            request_page: 0,
        };
        let home = |services: &BTreeMap<RadioId, HubRadioService>| {
            let snapshot = mission_control_snapshot(
                &state,
                services,
                &key,
                &provider().provider_registration_id,
                &binding.owner_user_id,
                &observed_at,
                None,
            )
            .unwrap();
            // Hold the refresh epoch fixed so only changed task content advances it.
            let revision = app_home_revision(&snapshot, &view, &observed_at, &[], &[]).unwrap();
            (snapshot.projects[0].agents[0].latest.clone(), revision)
        };
        let mut previous_revision = home(&services).1;
        let mut expected = String::new();
        for (seconds, delta) in [
            (0, "Reviewing ".to_owned()),
            (6, "the changes. ".to_owned()),
            (12, "x".repeat(500)),
        ] {
            append_event(json!({"method":"item/agentMessage/delta","params":{
                "threadId":thread_id.as_str(),"turnId":active.turn_ref.as_str(),
                "itemId":"progress-item","delta":delta,
            }}));
            let tick = RadioTimestamp::new(format!("2026-08-30T01:01:{seconds:02}Z")).unwrap();
            let service = &mut services.get_mut(&attachment_id).unwrap().service;
            assert!(matches!(
                service
                    .step_for_environment_drain_with_pre_delivery(tick, |controller, _, pending| {
                        assert!(pending.is_empty());
                        assert_eq!(controller.core().pending_outbound().count(), 0);
                        Ok(())
                    })
                    .unwrap(),
                RadioServiceStep::Idle
            ));
            assert_eq!(service.controller().core().active_turn(), Some(&active));
            expected.push_str(&delta);
            expected = expected.chars().take(320).collect();
            let (latest, revision) = home(&services);
            assert_eq!(latest.as_deref(), Some(expected.as_str()));
            assert_ne!(revision, previous_revision);
            previous_revision = revision;
            assert_eq!(
                http_proxy.accept().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        let update = json!({"type":"agentMessage","id":"progress-item","phase":"commentary","text":"Review complete"});
        append_event(json!({"method":"item/completed","params":{
            "threadId":thread_id.as_str(),"turnId":active.turn_ref.as_str(),"item":update,
        }}));
        let service = &mut services.get_mut(&attachment_id).unwrap().service;
        assert!(
            service
                .controller_mut()
                .pump_for_environment_drain(observed_at.clone())
                .unwrap()
                .is_empty()
        );
        let final_text = format!(
            "## Result\n\n{}",
            "The authoritative answer. ".repeat(3_000)
        );
        append_event(json!({"method":"turn/completed","params":{
            "threadId":thread_id.as_str(),"turn":{
                "id":active.turn_ref.as_str(),"status":"completed","error":null,"itemsView":"summary",
                 "items":[update, {"type":"agentMessage","id":"final-item","text":final_text,"phase":"final_answer"}]
            }
        }}));
        let controller = services
            .get_mut(&attachment_id)
            .unwrap()
            .service
            .controller_mut();
        let terminal_at = RadioTimestamp::new("2026-08-30T01:01:18Z").unwrap();
        // The scripted session also supplies an idle response after the
        // commentary item. Ordinary polling reaches completion on the next tick.
        let mut terminal = controller
            .pump_for_environment_drain(terminal_at.clone())
            .unwrap();
        if terminal.is_empty() {
            terminal = controller
                .pump_for_environment_drain(terminal_at.clone())
                .unwrap();
        }
        assert_eq!(terminal.len(), 2);
        let mut delivered = String::new();
        for (index, part) in terminal.iter().enumerate() {
            let OutboundPresentation::ConversationMessage {
                text,
                final_response,
                ..
            } = &part.presentation
            else {
                panic!("expected a conversation message");
            };
            assert_eq!(*final_response, index == 1);
            let owner = notification_owner_for(
                ProjectNotificationPolicy::NeedsAttentionAndCompletion,
                &binding.owner_user_id,
                part,
            );
            assert_eq!(owner, (index == 1).then_some(&binding.owner_user_id));
            delivered.push_str(text.as_str());
        }
        assert_eq!(delivered, final_text);
        assert_eq!(
            controller.recover_pending_outbound(&terminal_at).unwrap(),
            terminal
        );
        assert_eq!(
            controller
                .core()
                .queued_job_ids()
                .cloned()
                .collect::<Vec<_>>(),
            queued
        );
        assert!(controller.core().active_turn().is_none());
        assert_eq!(output.app_server_sends(), initial_sends);
        assert_eq!(
            http_proxy.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        drop(services);
        fs::remove_dir_all(root(test_name)).unwrap();
    }

    // TC-ACC-RADIO-003: shutdown does not depend on task state or task I/O.
    #[test]
    fn retained_stop_releases_routes_without_waiting_for_tasks() {
        for task in ["active", "archived", "deleted", "unavailable"] {
            lifecycle_teardown_case(HubLifecycleAction::Stop, task);
        }
    }

    #[test]
    fn delete_releases_routes_with_running_or_absent_compute() {
        for task in ["active", "archived", "deleted", "unavailable", "absent"] {
            lifecycle_teardown_case(HubLifecycleAction::Delete, task);
        }
    }

    fn lifecycle_teardown_case(action: HubLifecycleAction, task: &str) {
        use spacesuit_core::runtime_control::{
            RuntimeControllerControlRequest, RuntimeControllerControlResponse,
            RuntimeControllerOperation, read_runtime_controller_frame,
            write_runtime_controller_frame,
        };
        use std::{net::TcpListener, os::unix::net::UnixListener};

        let test_name = format!("teardown-{action:?}-{task}");
        let config = config(&test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let (mut state, mut core, binding, attachment_id, thread_id) =
            active_mission_control_context();
        let environment = environment();
        core.register_pending_inner_approval(
            OpaqueRef::new("teardown-approval-correlation").unwrap(),
            OpaqueRef::new("teardown-approval-request").unwrap(),
            RadioTimestamp::new("2026-08-30T01:01:00Z").unwrap(),
        )
        .unwrap();
        core.ingest(waiting_file_ingress(
            &binding,
            "held-for-relaunch",
            "2026-08-30T01:01:00Z",
        ))
        .unwrap();
        core.register_pending_outbound(
            RadioId::new("held-delivery").unwrap(),
            RadioId::new("job-mission-control-active").unwrap(),
            None,
        )
        .unwrap();
        let lifecycle = match task {
            "archived" => Some(crate::ThreadLifecycle::Archived),
            "deleted" => Some(crate::ThreadLifecycle::Deleted),
            _ => None,
        };
        if let Some(lifecycle) = lifecycle {
            let thread = state.thread(&thread_id).unwrap().clone();
            state
                .tombstone_thread(
                    &thread_id,
                    &attachment_id,
                    thread.environment_route_generation,
                    thread.thread_generation,
                    thread.radio_fence,
                    lifecycle,
                )
                .unwrap();
        }
        let running = task != "absent";
        if !running {
            state
                .mark_environment_unavailable(
                    &environment.project_id,
                    &environment.environment_id,
                    environment.route_generation,
                )
                .unwrap();
        }
        let profile = lifecycle_capability(1);
        runtime.commit(state).unwrap();
        let mut capability = controller_environment_capability(&environment, &profile, running);
        capability.delete_supported = action == HubLifecycleAction::Delete;
        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-teardown").unwrap(),
            job_id: RadioId::new("job-teardown").unwrap(),
            provider_thread_id: RadioId::new("thread-teardown").unwrap(),
            principal_id: binding.owner_user_id.clone(),
            is_new_root: false,
            expected_environment_generation: Some(environment.environment_generation),
            expected_app_server_process_generation: Some(environment.app_server_process_generation),
            controller_capability_revision: Some(
                controller_environment_capability_revision(&capability).unwrap(),
            ),
            content_digest: Digest::of_text("teardown"),
            action,
            environment_id: Some(environment.environment_id.clone()),
        };
        let job = new_hub_lifecycle_job(
            &project(),
            &HubLifecycleCapability::Registered(capability.clone()),
            &delivery,
        )
        .unwrap();

        let identity = AgentSessionIdentity::new(
            Identifier::new(binding.target.project_id.as_str()).unwrap(),
            Identifier::new(binding.target.environment_id.as_str()).unwrap(),
            Identifier::new(binding.target.stable_app_server_id.as_str()).unwrap(),
            binding.target.environment_generation,
        )
        .unwrap();
        let pending = PendingDriverRouteBinding::new(
            binding.binding_id.clone(),
            binding.target.project_id.clone(),
            binding.target.environment_id.clone(),
            binding.target.environment_generation,
            environment.session.credential_ref.clone(),
            binding.target.stable_app_server_id.clone(),
            binding.target.app_server_process_generation,
            binding.target.plan_fingerprint.clone(),
            environment.driver_compatibility.digest().unwrap(),
        )
        .unwrap();
        let input = StopSessionInput(Arc::new(Mutex::new(Cursor::new(scripted_session_input(
            &identity,
            vec![
                idle_thread(thread_id.as_str()),
                resumed_thread(thread_id.as_str()),
            ],
        )))));
        let output = CapturedSessionOutput::default();
        let mut driver = NativeCodexDriver::connect_environment_session(
            input.clone(),
            output.clone(),
            identity,
            pending,
            environment.driver_compatibility.clone(),
            Box::<MappedAttachmentResolver>::default(),
            config.state_root.join("native-results"),
        )
        .unwrap();
        assert!(
            !driver
                .restore_after_app_server_restart(binding.codex_thread_ref.as_ref(), 2, None, None)
                .unwrap()
        );
        let controller_root = config
            .state_root
            .join("controllers")
            .join(attachment_id.as_str());
        let content_keys = HubContentKeyStore::open(&config.secrets_root, &attachment_id).unwrap();
        let controller = RadioController::create(
            core,
            RadioStateStore::open(controller_root.join("state")).unwrap(),
            EncryptedSpool::open(controller_root.join("spool"), &content_keys, true).unwrap(),
            controller_root.join("attachments"),
            driver,
        )
        .unwrap();
        let retained = controller.core().snapshot_bytes().unwrap();
        assert!(controller.core().active_turn().is_some());
        assert_eq!(controller.core().pending_owner_requests().approvals, 1);
        assert!(controller.core().queued_job_ids().next().is_some());
        assert_eq!(controller.core().pending_outbound().count(), 1);
        let http_proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        http_proxy.set_nonblocking(true).unwrap();
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (_server, _) = socket_listener.accept().unwrap();
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http_proxy.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        let provider_port = router
            .route_port(
                attachment_id.clone(),
                project().notification_policy,
                binding.owner_user_id.clone(),
            )
            .unwrap();
        let service = HubRadioService {
            provider_attachment_id: attachment_id.clone(),
            service: RadioService::new(controller, provider_port).unwrap(),
            settings_view: None,
        };
        let controller_socket = config.state_root.join("stop.sock");
        let listener = UnixListener::bind(&controller_socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut live = HubLiveSlack {
            native_tasks: discovery::Discovery::default(),
            provider_registration_id: provider().provider_registration_id,
            router,
            runtime_controller: RuntimeControllerWorker::start(
                RuntimeControllerClient::new(controller_socket).unwrap(),
            )
            .unwrap(),
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            retry_started_at: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            setup_retry_after: BTreeMap::new(),
            runtime_controller_capability: Some((
                controller_capability_snapshot(&environment, &profile, running),
                Instant::now(),
            )),
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            conversation_link: MissionControlConversationLink::default(),
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        };
        if action == HubLifecycleAction::Delete {
            live.runtime_controller_capability
                .as_mut()
                .unwrap()
                .0
                .environments[0]
                .delete_supported = true;
        }
        let before = output.0.lock().unwrap().clone();
        if task == "active" {
            live.services.insert(attachment_id.clone(), service);
        } else {
            drop(service);
        }
        let mut next = runtime.state.clone();
        next.accept_lifecycle_job(job.clone()).unwrap();
        runtime.commit(next).unwrap();
        live.drive_lifecycle_controller(&mut runtime, &config, &job)
            .unwrap();
        assert!(!runtime.state.environment_ready(&environment.environment_id));
        assert!(!environment_is_draining_for_restart(
            &runtime.state,
            &environment.environment_id
        ));
        live.ensure_persisted_services(&mut runtime, &config);
        assert!(live.services.is_empty());
        assert_eq!(
            RadioStateStore::open(controller_root.join("state"))
                .unwrap()
                .read()
                .unwrap()
                .unwrap()
                .snapshot_bytes()
                .unwrap(),
            retained,
        );
        assert_eq!(
            runtime
                .state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .controller_cycles,
            1
        );
        assert_eq!(
            runtime.state.thread(&thread_id).unwrap().lifecycle,
            lifecycle.unwrap_or(crate::ThreadLifecycle::Active)
        );
        assert_eq!(*output.0.lock().unwrap(), before);
        assert_eq!(
            http_proxy.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        assert_eq!(
            live.runtime_controller_job_in_flight.as_ref(),
            Some(&job.job_id)
        );
        assert!(!live.services.contains_key(&attachment_id));
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut connection = loop {
            match listener.accept() {
                Ok((connection, _)) => break connection,
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
                {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("Controller request was not received: {error}"),
            }
        };
        connection.set_nonblocking(false).unwrap();
        connection
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let RuntimeControllerControlRequest::Runtime { request } =
            read_runtime_controller_frame(&mut connection).unwrap()
        else {
            panic!("Stop must send a runtime mutation");
        };
        let RuntimeControllerRemoteRequest::Retained(request) = *request else {
            panic!("Stop must send a retained mutation");
        };
        assert_eq!(
            request,
            runtime
                .state
                .lifecycle_job(&job.job_id)
                .unwrap()
                .mutation_request()
                .unwrap()
        );
        assert_eq!(
            request.operation,
            if action == HubLifecycleAction::Delete {
                RuntimeControllerOperation::DeleteEnvironment
            } else {
                RuntimeControllerOperation::StopEnvironment
            }
        );
        assert_eq!(
            request.retain_state,
            Some(action == HubLifecycleAction::Stop)
        );
        let mut receipt = RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: request.idempotency_key.clone(),
            outcome: RuntimeControllerOutcome::StoppedRetained,
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            environment_id: request.environment_id.clone(),
            environment_generation: Some(1),
            app_server_process_generation: Some(1),
            running: Some(false),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(spacesuit_core::configuration::Digest::of_text(
                "stop-owned",
            )),
            error_code: None,
            retryable: None,
        };
        if action == HubLifecycleAction::Delete {
            receipt.outcome = RuntimeControllerOutcome::Pending;
            receipt.app_server_process_generation = None;
            receipt.running = None;
            receipt.retained_workspace = None;
            receipt.retained_codex_home = None;
            receipt.ownership_fingerprint = None;
        }
        write_runtime_controller_frame(
            &mut connection,
            &RuntimeControllerControlResponse::Runtime {
                receipt: Box::new(RuntimeControllerRemoteReceipt::Retained(receipt.clone())),
            },
        )
        .unwrap();
        match live
            .runtime_controller
            .results
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
        {
            RuntimeControllerWorkerResult::Runtime { job_id, result } => {
                assert_eq!(job_id, job.job_id);
                assert_eq!(result.unwrap(), receipt);
            }
            RuntimeControllerWorkerResult::Capabilities(_) => panic!("unexpected capability probe"),
            RuntimeControllerWorkerResult::Fresh { .. } => panic!("unexpected creation result"),
        }
        assert_eq!(*output.0.lock().unwrap(), before);
        assert_eq!(
            http_proxy.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
        if action == HubLifecycleAction::Stop {
            let mut next = runtime.state.clone();
            next.complete_lifecycle_controller(
                &job.job_id,
                HubLifecycleResult::Controller {
                    receipt: Box::new(receipt),
                    recovery_complete: false,
                },
            )
            .unwrap();
            next.record_lifecycle_delivery_attempt(&job.job_id, true)
                .unwrap();
            next.complete_lifecycle_delivery(
                &job.job_id,
                RadioId::new("teardown-delivered").unwrap(),
            )
            .unwrap();
            let snapshot = |state: &HubState| {
                mission_control_snapshot(
                    state,
                    &BTreeMap::new(),
                    &MissionControlCorrelationKey::from_bytes([7_u8; 32]),
                    &provider().provider_registration_id,
                    &binding.owner_user_id,
                    &RadioTimestamp::new("2026-09-24T00:00:00Z").unwrap(),
                    Some(&controller_capability_snapshot(
                        &environment,
                        &profile,
                        true,
                    )),
                )
                .unwrap()
            };
            let stopped = snapshot(&next);
            assert_eq!(
                stopped.projects[0].environments[0].state,
                MissionControlEnvironmentState::Stopped
            );
            assert!(
                stopped.projects[0].environments[0]
                    .stop_correlation
                    .is_none()
            );
            next.bind_environment(Some(environment.route_generation), environment.clone())
                .unwrap();
            let ready = snapshot(&next);
            assert_eq!(
                ready.projects[0].environments[0].state,
                MissionControlEnvironmentState::Available
            );
            assert!(ready.projects[0].environments[0].stop_correlation.is_some());
        }
        drop(connection);
        drop(live);
        drop(runtime);
        drop(listener);
        fs::remove_dir_all(root(&test_name)).unwrap();
    }
    #[test]
    fn generic_provider_owner_requests_and_routes_use_the_complete_registered_identity() {
        let config = config("generic-owner-and-route");
        let store = HubStateStore::open(&config.state_root).unwrap();
        let mut state = HubState::new();
        let mut registration = provider();
        registration.provider_kind = RadioId::new("synthetic-provider").unwrap();
        state.register_provider(registration.clone()).unwrap();
        let mut project = project();
        project.default_environment_id = Some(environment().environment_id);
        state.register_project(project).unwrap();
        state.bind_environment(None, environment()).unwrap();
        state.local_enable();
        let request = ProviderInteractionRequest::new(
            RadioId::new("home-request").unwrap(),
            crate::RemotePrincipal::owner(
                registration.identity(),
                registration.owner_user_id.clone(),
            ),
            ProviderInteractionIntent::Home,
        )
        .unwrap();
        authorize_provider_owner_request(&state, &request).unwrap();
        let mut candidate = candidate("owner-1", "1700000000.000001", true);
        candidate.provider = registration.identity();
        let binding = select_provider_binding(&mut state, &store, &candidate).unwrap();
        assert_eq!(binding.provider, registration.identity());
        let mut crossed = request.clone();
        crossed.principal.provider.provider_kind = RadioId::new("different-provider").unwrap();
        assert!(authorize_provider_owner_request(&state, &crossed).is_err());
        candidate.provider = crossed.principal.provider;
        assert!(select_provider_binding(&mut state, &store, &candidate).is_err());
        let mut crossed = request;
        crossed.principal.user_id = RadioId::new("different-owner").unwrap();
        assert!(authorize_provider_owner_request(&state, &crossed).is_err());
        fs::remove_dir_all(&config.state_root).unwrap();
    }

    #[test]
    fn text_lifecycle_requests_open_selection_without_admitting_a_mutation() {
        use std::net::{TcpListener, TcpStream};
        use tungstenite::{Message, WebSocket, protocol::Role};
        let config = config("text-lifecycle-selection");
        let store = HubStateStore::open(&config.state_root).unwrap();
        let mut state = HubState::new();
        state.register_provider(raw_slack_provider()).unwrap();
        state.register_project(project()).unwrap();
        state.local_enable();
        let before = state.clone();
        let http = TcpListener::bind("127.0.0.1:0").unwrap();
        http.set_nonblocking(true).unwrap();
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (server, _) = socket.accept().unwrap();
        let mut server = WebSocket::from_raw_socket(server, Role::Server, None);
        let router = HubSlackRouter::new(SlackConnection::local_test_connection(
            client,
            http.local_addr().unwrap(),
            slack_identity(),
            RadioId::new("application-1").unwrap(),
        ));
        server
            .send(Message::text(
                json!({"type":"hello","connection_info":{"app_id":"application-1"}}).to_string(),
            ))
            .unwrap();
        let key = MissionControlCorrelationKey::from_bytes([0; 32]);
        let observed = RadioTimestamp::new("2026-09-10T00:00:00Z").unwrap();
        assert!(matches!(
            router
                .route_once(
                    observed.clone(),
                    &mut state,
                    &store,
                    &mut BTreeMap::new(),
                    &key,
                    None
                )
                .unwrap(),
            HubSlackPumpStep::Idle
        ));
        let mut distinct_requests = BTreeSet::new();
        for (index, action) in ["stop", "restart", "stop"].into_iter().enumerate() {
            let message_id = format!("170000000{}.000001", index + 1);
            let mut logical_request = None;
            for (copy, app_mention) in [false, true, true].into_iter().enumerate() {
                let envelope_id = format!("lifecycle-{index}-{copy}");
                server
                    .send(Message::text(slack_message_frame(
                        &envelope_id,
                        &message_id,
                        &message_id,
                        &format!("<@bot-user-1> {action}"),
                        app_mention,
                    )))
                    .unwrap();
                let result = router
                    .route_once(
                        observed.clone(),
                        &mut state,
                        &store,
                        &mut BTreeMap::new(),
                        &key,
                        None,
                    )
                    .unwrap();
                let HubSlackPumpStep::LifecycleSelection {
                    delivery_id,
                    request_id,
                    provider_thread_id,
                    ..
                } = result
                else {
                    panic!("expected lifecycle selection, got {result:?}");
                };
                assert_eq!(delivery_id.as_str(), envelope_id);
                assert_eq!(provider_thread_id.as_str(), message_id);
                if let Some(expected) = &logical_request {
                    assert_eq!(&request_id, expected);
                } else {
                    logical_request = Some(request_id);
                }
                assert_eq!(state, before);
                assert_eq!(router.queued_deliveries(), 0);
                assert!(
                    matches!(http.accept(), Err(error) if error.kind() == io::ErrorKind::WouldBlock)
                );
            }
            assert!(distinct_requests.insert(logical_request.unwrap()));
        }
        assert!(
            !config.state_root.exists(),
            "view requests never publish work state"
        );
    }
}
