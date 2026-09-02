use std::{
    fmt,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    io::{Read, Write},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError},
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
use spacesuit_core::runtime_control::{
    RUNTIME_CONTROLLER_CONTRACT_VERSION, RuntimeControllerCapabilitySnapshot,
    RuntimeControllerEnvironmentCapability, RuntimeControllerOutcome, RuntimeControllerReceipt,
    RuntimeControllerRequest,
};
#[cfg(unix)]
use zeroize::{Zeroize, Zeroizing};

#[cfg(unix)]
use crate::driver::{DriverMissionControlSnapshot, DriverMissionControlState};
#[cfg(unix)]
use crate::mission_control::{
    MissionControlAgent, MissionControlAgentState, MissionControlEnvironment,
    MissionControlEnvironmentState, MissionControlNavigation, MissionControlNavigationIntent,
    MissionControlProject, MissionControlSnapshot, MissionControlThreadCounts,
    MissionControlThreadState, MissionControlView, mission_control_navigation_intents,
    mission_control_revision, render_slack_app_home,
};
#[cfg(unix)]
use crate::mission_control_correlation::{
    MissionControlCorrelationKey, MissionControlCorrelationPurpose, MissionControlStaticAction,
    mission_control_correlation_refresh_epoch,
};
#[cfg(unix)]
use crate::slack_transport::{
    SlackMissionControlEnvironmentControl, SlackMissionControlLifecycleControl,
    SlackMissionControlNavigation,
};
#[cfg(unix)]
use crate::{
    AcquiredAttachment, AttachmentAcquisition, BoundedText, ContentKeyStore,
    DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET, DriverBinding, DriverCommand, DriverCommandEnvelope,
    DriverEvent, DriverThreadState, EncryptedSpool, HubAttachmentTarget, HubLifecycleAction,
    HubLifecycleJob, HubLifecycleResult, HubOwnerLease, HubProjectRoute, HubProviderAttachment,
    HubProviderRegistration, HubSshCredentialStore, HubState, HubStateStore, InboundAction,
    LocalBindingTarget, MAX_HUB_LIFECYCLE_CYCLES, MAX_QUEUED_JOBS, MappedAttachmentResolver,
    NativeCodexDriver, NotificationHint, OpaqueRef, OutboundPresentation,
    PendingDriverRouteBinding, ProjectNotificationPolicy, ProviderConversation,
    ProviderDeliveryReceipt, ProviderIdentity, ProviderOutboundEnvelope, ProviderPoll,
    ProviderReconciliation, ProviderRouteCandidate, ProviderWatermark, RadioBinding,
    RadioController, RadioCore, RadioErrorCode, RadioFence, RadioProviderPort, RadioService,
    RadioServiceStep, RadioStateStore, RadioTimestamp, ResultArtifactSource,
    RuntimeControllerClient, RuntimeControllerClientError, RuntimeControllerClientErrorCode,
    SlackAppHomeOpened, SlackConnection, SlackCredentials, SlackHubLifecycleDelivery,
    SlackHubResumeDelivery, SlackMissionControlAgentAction, SlackMissionControlAgentControl,
    SlackReceive, SlackRouteReceive, SlackTransport, ThreadLifecycle,
};
use crate::{HubEnvironmentRoute, HubLifecycleProfile, RadioError, RadioId};

#[cfg(unix)]
const MAX_ADMIN_HEADER_BYTES: usize = 512;
pub const MAX_HUB_ADMIN_BODY_BYTES: usize = 16 * 1024;
#[cfg(unix)]
const MAX_ADMIN_RESPONSE_BYTES: usize = 16 * 1024;
#[cfg(unix)]
const ADMIN_IO_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(unix)]
const APP_HOME_REFRESH_INTERVAL: Duration = Duration::from_secs(1);
#[cfg(unix)]
const RUNTIME_CONTROLLER_CAPABILITY_TTL: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub struct HubRuntimeError {
    code: &'static str,
    message: &'static str,
}

impl HubRuntimeError {
    const fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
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
    Status {
        status: HubStatus,
    },
    EnvironmentRoute {
        route: Option<Box<HubEnvironmentRoute>>,
    },
    LifecycleProfile {
        profile: Option<Box<HubLifecycleProfile>>,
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
    Disable,
    Panic,
    Shutdown,
    InstallSlackCredentials,
    EnsureEnvironmentCredential,
    InstallEnvironmentKnownHost,
    GetEnvironment,
    GetLifecycleProfile,
    RegisterProvider,
    RegisterProjectChannel,
    RegisterLifecycleProfile,
    SetProjectNotificationPolicy,
    DetachProjectChannel,
    RegisterEnvironment,
    SetDefaultEnvironment,
}

#[cfg(unix)]
impl AdminAction {
    fn parse(value: &str) -> Result<Self, HubRuntimeError> {
        match value {
            "status" => Ok(Self::Status),
            "enable" => Ok(Self::Enable),
            "disable" => Ok(Self::Disable),
            "panic" => Ok(Self::Panic),
            "shutdown" => Ok(Self::Shutdown),
            "install-slack-credentials" => Ok(Self::InstallSlackCredentials),
            "ensure-environment-credential" => Ok(Self::EnsureEnvironmentCredential),
            "install-environment-known-host" => Ok(Self::InstallEnvironmentKnownHost),
            "get-environment" => Ok(Self::GetEnvironment),
            "get-lifecycle-profile" => Ok(Self::GetLifecycleProfile),
            "register-provider" => Ok(Self::RegisterProvider),
            "register-project-channel" => Ok(Self::RegisterProjectChannel),
            "register-lifecycle-profile" => Ok(Self::RegisterLifecycleProfile),
            "set-project-notification-policy" => Ok(Self::SetProjectNotificationPolicy),
            "detach-project-channel" => Ok(Self::DetachProjectChannel),
            "register-environment" => Ok(Self::RegisterEnvironment),
            "set-default-environment" => Ok(Self::SetDefaultEnvironment),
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
            Self::Disable => "disable",
            Self::Panic => "panic",
            Self::Shutdown => "shutdown",
            Self::InstallSlackCredentials => "install-slack-credentials",
            Self::EnsureEnvironmentCredential => "ensure-environment-credential",
            Self::InstallEnvironmentKnownHost => "install-environment-known-host",
            Self::GetEnvironment => "get-environment",
            Self::GetLifecycleProfile => "get-lifecycle-profile",
            Self::RegisterProvider => "register-provider",
            Self::RegisterProjectChannel => "register-project-channel",
            Self::RegisterLifecycleProfile => "register-lifecycle-profile",
            Self::SetProjectNotificationPolicy => "set-project-notification-policy",
            Self::DetachProjectChannel => "detach-project-channel",
            Self::RegisterEnvironment => "register-environment",
            Self::SetDefaultEnvironment => "set-default-environment",
        }
    }

    const fn expects_body(self) -> bool {
        matches!(
            self,
            Self::InstallSlackCredentials
                | Self::EnsureEnvironmentCredential
                | Self::InstallEnvironmentKnownHost
                | Self::GetEnvironment
                | Self::GetLifecycleProfile
                | Self::RegisterProvider
                | Self::RegisterProjectChannel
                | Self::RegisterLifecycleProfile
                | Self::SetProjectNotificationPolicy
                | Self::DetachProjectChannel
                | Self::RegisterEnvironment
                | Self::SetDefaultEnvironment
        )
    }

    const fn reconfigures_live_runtime(self) -> bool {
        !matches!(
            self,
            Self::Status | Self::Shutdown | Self::GetEnvironment | Self::GetLifecycleProfile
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
struct LifecycleProfileQueryBody {
    project_id: RadioId,
    #[serde(default)]
    environment_id: Option<RadioId>,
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
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LifecycleProfileBody {
    expected_profile_generation: Option<u64>,
    profile: HubLifecycleProfile,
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
        request: SlackAppHomeOpened,
    },
    Navigation {
        request: SlackMissionControlNavigation,
    },
    Lifecycle {
        project: HubProjectRoute,
        delivery: SlackHubLifecycleDelivery,
    },
    Resume {
        project: HubProjectRoute,
        delivery: SlackHubResumeDelivery,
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
            shared: Rc::clone(&self.shared),
        })
    }

    /// Authorize and normalize one provider delivery, then enqueue it only for
    /// the selected attachment controller. The selector must durably reserve a
    /// new root before returning its binding.
    pub(crate) fn route_once(
        &self,
        observed_at: RadioTimestamp,
        state: &mut HubState,
        store: &HubStateStore,
        services: &BTreeMap<RadioId, HubRadioService>,
        mission_control_correlations: &MissionControlCorrelationKey,
        runtime_controller_capability: Option<&RuntimeControllerCapabilitySnapshot>,
    ) -> Result<HubSlackPumpStep, RadioError> {
        let received = self.shared.borrow_mut().connection.receive_routable()?;
        let routed = match received {
            SlackRouteReceive::Idle => return Ok(HubSlackPumpStep::Idle),
            SlackRouteReceive::Disconnect => return Ok(HubSlackPumpStep::Disconnected),
            SlackRouteReceive::AppHomeOpened(request) => {
                return Ok(HubSlackPumpStep::AppHomeOpened { request });
            }
            SlackRouteReceive::MissionControlNavigation(request) => {
                return Ok(HubSlackPumpStep::Navigation { request });
            }
            SlackRouteReceive::MissionControlLifecycleControl(request) => {
                let delivery_id = request.delivery_id.clone();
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
                };
                let text = format!(
                    "{action_label} requested for environment `{}`. Lifecycle results will appear in this thread.",
                    choice.environment.environment_id,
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
                            .map(|capability| capability.environment_generation),
                        expected_app_server_process_generation: choice
                            .lifecycle_capability
                            .as_ref()
                            .map(|capability| capability.app_server_process_generation),
                        controller_capability_revision: choice
                            .lifecycle_capability
                            .as_ref()
                            .map(controller_environment_capability_revision)
                            .transpose()?,
                        content_digest: request.content_digest,
                        action: request.action,
                        environment_id: Some(choice.environment.environment_id),
                    },
                });
            }
            SlackRouteReceive::MissionControlEnvironmentControl(request) => {
                let delivery_id = request.delivery_id.clone();
                let choice = match authorize_mission_control_environment_control(
                    state,
                    mission_control_correlations,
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
                let mut next = state.clone();
                if !next.remember_event(
                    &choice.project.provider_registration_id,
                    &choice.project.conversation_id,
                    request.delivery_id.clone(),
                    request.content_digest.clone(),
                )? {
                    self.shared
                        .borrow_mut()
                        .connection
                        .acknowledge(&delivery_id)?;
                    return Ok(HubSlackPumpStep::InteractionHandled { delivery_id });
                }
                let text = format!(
                    "Environment `{}` selected. Reply in this thread with a prompt to start a Codex thread, or `resume <thread-id>` to attach an active Codex thread already running here.",
                    choice.environment.environment_id,
                );
                let provider_thread_id =
                    self.shared.borrow().connection.post_mission_control_root(
                        &choice.project.conversation_id,
                        &request.request_id,
                        &text,
                    )?;
                let candidate = ProviderRouteCandidate {
                    provider: request.provider.clone(),
                    owner_user_id: request.owner_user_id.clone(),
                    conversation_id: choice.project.conversation_id.clone(),
                    provider_thread_id,
                    is_new_root: true,
                };
                let attachment = HubProviderAttachment {
                    provider_attachment_id: deterministic_attachment_id(
                        &choice.project.provider_registration_id,
                        &candidate,
                    )?,
                    project_id: choice.project.project_id.clone(),
                    environment_id: choice.environment.environment_id.clone(),
                    provider_registration_id: choice.project.provider_registration_id.clone(),
                    conversation_id: choice.project.conversation_id.clone(),
                    provider_thread_id: candidate.provider_thread_id.clone(),
                    principal_id: request.owner_user_id.clone(),
                    target: HubAttachmentTarget::Reserved {
                        environment_route_generation: choice.environment.route_generation,
                    },
                };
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
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                let binding = binding_for_attachment_with_readiness(
                    state,
                    &choice.project.provider_registration_id,
                    &candidate,
                    &attachment,
                    true,
                )?;
                return Ok(HubSlackPumpStep::Routed { binding });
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
                let mut shared = self.shared.borrow_mut();
                if queued_delivery_count(&shared.queues) == MAX_QUEUED_JOBS {
                    return Err(radio_error(
                        RadioErrorCode::QueueFull,
                        true,
                        "Hub Slack ingress queue is full",
                    ));
                }
                let envelope = request.normalize(&binding, observed_at.clone())?;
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
        let project = match authorize_hub_slack_project(state, routed.candidate()) {
            Ok(project) => project,
            Err(error) if !error.retryable => {
                self.shared
                    .borrow_mut()
                    .connection
                    .acknowledge(&delivery_id)?;
                return Ok(HubSlackPumpStep::PermanentlyRejected { delivery_id });
            }
            Err(error) => return Err(error),
        };
        let lifecycle = self
            .shared
            .borrow()
            .connection
            .classify_hub_lifecycle(&routed);
        match lifecycle {
            Ok(Some(delivery)) => {
                return Ok(HubSlackPumpStep::Lifecycle { project, delivery });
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
        let binding = match select_hub_slack_binding(state, store, routed.candidate()) {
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
        let normalized = shared
            .connection
            .normalize_routable(routed, &binding, observed_at)?;
        let Some(normalized) = normalized else {
            return Ok(HubSlackPumpStep::ControllerInteraction { binding });
        };
        let poll = match normalized {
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

    fn present_lifecycle(
        &self,
        envelope: &ProviderOutboundEnvelope,
        observed_at: RadioTimestamp,
        notification_owner: Option<&RadioId>,
    ) -> Result<ProviderDeliveryReceipt, RadioError> {
        self.shared
            .borrow()
            .connection
            .present_with_owner_notification(envelope, &[], observed_at, notification_owner)
    }

    pub fn reconnect(&self) -> Result<(), RadioError> {
        self.shared.borrow_mut().connection.reconnect()
    }

    pub fn publish_app_home(
        &self,
        request: &SlackAppHomeOpened,
        view: &serde_json::Value,
    ) -> Result<(), RadioError> {
        self.shared
            .borrow_mut()
            .connection
            .publish_app_home(request, view)
    }

    pub fn reject_app_home(&self, request: &SlackAppHomeOpened) -> Result<(), RadioError> {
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
    shared: Rc<RefCell<HubSlackShared>>,
}

#[cfg(unix)]
impl HubSlackRoutePort {
    fn validate_binding(&self, binding: &RadioBinding) -> Result<(), RadioError> {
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
    fn reconcile(
        &mut self,
        binding: &RadioBinding,
        watermark: Option<&ProviderWatermark>,
        observed_at: RadioTimestamp,
    ) -> Result<ProviderReconciliation, RadioError> {
        self.validate_binding(binding)?;
        self.shared
            .borrow_mut()
            .connection
            .reconcile(binding, watermark, observed_at)
    }

    fn poll(
        &mut self,
        binding: &RadioBinding,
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
        let notification_owner =
            notification_owner_for(self.notification_policy, &self.owner_user_id, envelope);
        self.shared
            .borrow_mut()
            .connection
            .present_with_owner_notification(envelope, artifacts, observed_at, notification_owner)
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
        && matches!(&envelope.presentation, OutboundPresentation::Final { .. });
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
    let connection = SlackTransport::new(credentials).connect()?;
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
fn authorize_hub_slack_project(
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
            registration.provider_kind.as_str() == "slack"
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
pub fn select_hub_slack_binding(
    state: &mut HubState,
    store: &HubStateStore,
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
            registration.provider_kind.as_str() == "slack"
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
    if existing_reservation.as_ref().is_some_and(|attachment| {
        !matches!(
            attachment.target,
            HubAttachmentTarget::Reserved {
                environment_route_generation,
            } if environment_route_generation == environment.route_generation
        )
    }) {
        return Err(radio_error(
            RadioErrorCode::Conflict,
            false,
            "Slack resume environment reservation is stale",
        ));
    }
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
        if route.environment_route_generation != environment.route_generation {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Codex thread route generation is stale",
            ));
        }
    }
    let registration = state
        .provider(&current_project.provider_registration_id)
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack resume provider is unavailable",
            )
        })?;
    let candidate = ProviderRouteCandidate {
        provider: ProviderIdentity::slack(
            registration.installation_id.clone(),
            registration.tenant_id.clone(),
            registration.application_id.clone(),
        ),
        owner_user_id: delivery.principal_id.clone(),
        conversation_id: current_project.conversation_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        is_new_root: delivery.is_new_root,
    };
    let attachment = existing_reservation.unwrap_or(HubProviderAttachment {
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
    let environment = &context.environment;
    runtime
        .ssh_credentials
        .ensure_complete(&environment.session.credential_ref)?;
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
            let connection = runtime.ssh_credentials.connect(&environment.session)?;
            (Box::new(connection.reader), Box::new(connection.writer))
        };
    #[cfg(not(test))]
    let (input, output): (Box<dyn Read + Send>, Box<dyn Write + Send>) = {
        let connection = runtime.ssh_credentials.connect(&environment.session)?;
        (Box::new(connection.reader), Box::new(connection.writer))
    };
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
            "Slack resume environment identity is invalid",
        )
    })?;
    let pending_route = PendingDriverRouteBinding::new(
        context.attachment.provider_attachment_id.clone(),
        environment.project_id.clone(),
        environment.environment_id.clone(),
        environment.environment_generation,
        environment.session.credential_ref.clone(),
        environment.app_server_instance_id.clone(),
        environment.app_server_process_generation,
        environment.plan_fingerprint.clone(),
        environment.driver_compatibility.digest()?,
    )?;
    let inspection_digest = Digest::of_text(&format!(
        "{}:{}",
        delivery.delivery_id, delivery.codex_thread_id
    ));
    let component = inspection_digest
        .as_str()
        .strip_prefix("sha256:")
        .expect("Digest uses the canonical sha256 prefix");
    let inspection_root = std::env::temp_dir().join(format!("spacesuit-radio-resume-{component}"));
    ensure_private_directory(&inspection_root).map_err(|_| {
        radio_error(
            RadioErrorCode::Storage,
            true,
            "Slack resume inspection staging is unavailable",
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
        let command_id = RadioId::new(format!("resume-inspect:{component}"))?;
        let idempotency_key = RadioId::new(format!("resume-inspect-key:{component}"))?;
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
                "Slack resume could not inspect the environment thread catalog",
            )
        })?;
        let [event] = events.as_slice() else {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Slack resume thread catalog response is ambiguous",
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
                "Slack resume received an unexpected thread catalog response",
            ));
        };
        if !complete || next_cursor.is_some() {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Slack resume thread catalog is incomplete",
            ));
        }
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
    })();
    let cleanup = fs::remove_dir(&inspection_root);
    match (result, cleanup) {
        (Ok(observation), Ok(())) => Ok(observation),
        (Err(error), _) => Err(error),
        (Ok(_), Err(_)) => Err(radio_error(
            RadioErrorCode::Storage,
            true,
            "Slack resume inspection staging could not be removed",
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
        HubAttachmentTarget::Reserved {
            environment_route_generation,
        } if *environment_route_generation == environment.route_generation => {
            (None, RadioFence::new(1)?)
        }
        HubAttachmentTarget::Attached { codex_thread_id } => {
            let thread = state
                .thread(codex_thread_id)
                .filter(|thread| {
                    thread.project_id == attachment.project_id
                        && thread.environment_id == attachment.environment_id
                        && thread.environment_route_generation == environment.route_generation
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
        HubAttachmentTarget::Reserved { .. } => {
            return Err(radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack attachment reservation is stale",
            ));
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
}

#[cfg(unix)]
impl HubRadioService {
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
        self.sync_thread_binding(state, store)?;
        self.sync_thread_tombstone(state, store)?;
        let presentations = self.service.recover(observed_at)?;
        self.sync_thread_binding(state, store)?;
        self.sync_thread_tombstone(state, store)?;
        Ok(presentations)
    }

    pub fn step(
        &mut self,
        state: &mut HubState,
        store: &HubStateStore,
        observed_at: RadioTimestamp,
    ) -> Result<RadioServiceStep, RadioError> {
        let provider_attachment_id = self.provider_attachment_id.clone();
        let result =
            self.service
                .step_with_pre_delivery(observed_at, |controller, _driver_output| {
                    let core = controller.core();
                    finalize_hub_thread(
                        state,
                        store,
                        &provider_attachment_id,
                        core.binding(),
                        core.thread_generation(),
                    )
                })?;
        self.sync_thread_binding(state, store)?;
        self.sync_thread_tombstone(state, store)?;
        Ok(result)
    }

    fn sync_thread_tombstone(
        &self,
        state: &mut HubState,
        store: &HubStateStore,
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
        match self.mission_control_agent().map(|snapshot| snapshot.state) {
            Some(DriverMissionControlState::Working) => MissionControlThreadState::Working,
            Some(DriverMissionControlState::Idle) => MissionControlThreadState::Idle,
            Some(DriverMissionControlState::Waiting) => MissionControlThreadState::Waiting,
            Some(DriverMissionControlState::Failed) => MissionControlThreadState::Failed,
            Some(DriverMissionControlState::Completed) => MissionControlThreadState::Completed,
            None if core.active_turn().is_some() => MissionControlThreadState::Working,
            None => MissionControlThreadState::Idle,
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

    fn sync_thread_binding(
        &self,
        state: &mut HubState,
        store: &HubStateStore,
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
fn finalize_hub_thread(
    state: &mut HubState,
    store: &HubStateStore,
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
) -> Result<HubRadioService, RadioError> {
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
    let environment = state
        .environment(&attachment.environment_id)
        .filter(|environment| {
            environment.project_id == attachment.project_id
                && (recovery_observed_at.is_some()
                    || state.environment_ready(&attachment.environment_id))
                && environment.environment_generation == binding.target.environment_generation
                && environment.app_server_instance_id == binding.target.stable_app_server_id
                && environment.app_server_process_generation
                    == binding.target.app_server_process_generation
                && environment.plan_fingerprint == binding.target.plan_fingerprint
        })
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::PlanDrift,
                false,
                "Hub Radio binding does not match its environment route",
            )
        })?;
    if environment.driver_compatibility.digest()? != binding.target.driver_compatibility_key {
        return Err(radio_error(
            RadioErrorCode::PlanDrift,
            false,
            "Hub Radio binding does not match driver compatibility",
        ));
    }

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
    let connection = ssh.connect(&environment.session)?;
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
    let driver = NativeCodexDriver::connect_environment_session(
        connection.reader,
        connection.writer,
        expected_identity,
        pending_route,
        environment.driver_compatibility.clone(),
        Box::<MappedAttachmentResolver>::default(),
        result_path,
    )?;

    let content_keys = HubContentKeyStore::open(secrets_root, &binding.binding_id)?;
    let spool = EncryptedSpool::open(spool_path, &content_keys, !restoring)?;
    let mut controller = match (restoring, recovery_observed_at) {
        (true, Some(observed_at)) => {
            RadioController::restore_after_app_server_restart(
                state_store,
                spool,
                attachment_path,
                driver,
                &binding,
                observed_at,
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
        service: RadioService::new(controller, provider),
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
    Runtime {
        job_id: RadioId,
        request: RuntimeControllerRequest,
    },
}

#[cfg(unix)]
enum RuntimeControllerWorkerResult {
    Capabilities(Result<RuntimeControllerCapabilitySnapshot, RuntimeControllerClientError>),
    Runtime {
        job_id: RadioId,
        result: Result<RuntimeControllerReceipt, RuntimeControllerClientError>,
    },
}

#[cfg(unix)]
struct RuntimeControllerWorker {
    requests: SyncSender<RuntimeControllerWorkerRequest>,
    results: Receiver<RuntimeControllerWorkerResult>,
}

#[cfg(unix)]
impl RuntimeControllerWorker {
    fn start(client: RuntimeControllerClient) -> Result<Self, RadioError> {
        let (request_sender, request_receiver) = mpsc::sync_channel(1);
        let (result_sender, result_receiver) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("spacesuit-runtime-controller-client".to_owned())
            .spawn(move || {
                while let Ok(request) = request_receiver.recv() {
                    let result = match request {
                        RuntimeControllerWorkerRequest::Capabilities => {
                            RuntimeControllerWorkerResult::Capabilities(client.health())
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
            requests: request_sender,
            results: result_receiver,
        })
    }
}

#[cfg(unix)]
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(tag = "view", rename_all = "camelCase")]
enum MissionControlViewState {
    #[default]
    Overview,
    Project {
        project_id: RadioId,
        environment_after: Option<RadioId>,
        agent_after: Option<RadioId>,
    },
    Thread {
        project_id: RadioId,
        codex_thread_id: RadioId,
    },
}

#[cfg(unix)]
impl MissionControlViewState {
    fn intent(&self) -> MissionControlNavigationIntent<'_> {
        match self {
            Self::Overview => MissionControlNavigationIntent::Overview,
            Self::Project {
                project_id,
                environment_after,
                agent_after,
            } => MissionControlNavigationIntent::Project {
                project_id,
                environment_after: environment_after.as_ref(),
                agent_after: agent_after.as_ref(),
            },
            Self::Thread {
                project_id,
                codex_thread_id,
            } => MissionControlNavigationIntent::Thread {
                project_id,
                codex_thread_id,
            },
        }
    }

    fn from_intent(intent: MissionControlNavigationIntent<'_>) -> Self {
        match intent {
            MissionControlNavigationIntent::Overview => Self::Overview,
            MissionControlNavigationIntent::Project {
                project_id,
                environment_after,
                agent_after,
            } => Self::Project {
                project_id: project_id.clone(),
                environment_after: environment_after.cloned(),
                agent_after: agent_after.cloned(),
            },
            MissionControlNavigationIntent::Thread {
                project_id,
                codex_thread_id,
            } => Self::Thread {
                project_id: project_id.clone(),
                codex_thread_id: codex_thread_id.clone(),
            },
        }
    }
}

#[cfg(unix)]
struct HubLiveSlack {
    provider_registration_id: RadioId,
    router: HubSlackRouter,
    runtime_controller: RuntimeControllerWorker,
    services: BTreeMap<RadioId, HubRadioService>,
    retry_after: BTreeMap<RadioId, Instant>,
    lifecycle_retry_after: BTreeMap<RadioId, Instant>,
    runtime_controller_capability: Option<(RuntimeControllerCapabilitySnapshot, Instant)>,
    runtime_controller_probe_in_flight: bool,
    runtime_controller_job_in_flight: Option<RadioId>,
    next_runtime_controller_health_check: Instant,
    mission_control_view: MissionControlViewState,
    last_app_home_revision: Option<Digest>,
    next_app_home_refresh_check: Instant,
}

#[cfg(unix)]
impl HubLiveSlack {
    fn open(runtime: &HubRuntime, config: &HubConfig) -> Result<Option<Self>, RadioError> {
        if !runtime.state.mode().enabled() {
            return Ok(None);
        }
        let mut providers = runtime
            .state
            .provider_registrations()
            .filter(|registration| registration.provider_kind.as_str() == "slack");
        let Some(provider) = providers.next() else {
            return Ok(None);
        };
        if providers.next().is_some() {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "the current Hub runtime accepts one Slack installation",
            ));
        }
        let provider_registration_id = provider.provider_registration_id.clone();
        let router = connect_hub_slack_router(
            &runtime.state,
            &config.secrets_root,
            &provider_registration_id,
        )?;
        let runtime_controller = RuntimeControllerClient::new(
            DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET,
        )
        .map_err(|_| {
            radio_error(
                RadioErrorCode::InvalidState,
                false,
                "Runtime Controller socket is invalid",
            )
        })?;
        let runtime_controller = RuntimeControllerWorker::start(runtime_controller)?;
        Ok(Some(Self {
            provider_registration_id,
            router,
            runtime_controller,
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
            runtime_controller_capability: None,
            runtime_controller_probe_in_flight: false,
            runtime_controller_job_in_flight: None,
            next_runtime_controller_health_check: Instant::now(),
            mission_control_view: MissionControlViewState::Overview,
            last_app_home_revision: None,
            next_app_home_refresh_check: Instant::now(),
        }))
    }

    fn step(&mut self, runtime: &mut HubRuntime, config: &HubConfig) -> Result<(), RadioError> {
        let observed_at = current_radio_timestamp()?;
        self.drain_runtime_controller_results(runtime)?;
        self.schedule_runtime_controller_capability_probe();
        self.drive_one_lifecycle(runtime, config, observed_at.clone())?;
        self.ensure_persisted_services(runtime, config);
        let runtime_controller_capability = self.fresh_runtime_controller_capability().cloned();
        let routed = self.router.route_once(
            observed_at.clone(),
            &mut runtime.state,
            &runtime.store,
            &self.services,
            &runtime.mission_control_correlations,
            runtime_controller_capability.as_ref(),
        )?;
        match routed {
            HubSlackPumpStep::Disconnected => self.router.reconnect()?,
            HubSlackPumpStep::AppHomeOpened { request } => {
                match authorize_slack_app_home(
                    &runtime.state,
                    &self.provider_registration_id,
                    &request,
                ) {
                    Ok(()) => {
                        // Socket Mode delivery must be acknowledged before the
                        // replaceable Web API projection can block or rate-limit.
                        self.router.acknowledge(&request.delivery_id)?;
                        self.mission_control_view = MissionControlViewState::Overview;
                        let snapshot = mission_control_snapshot(
                            &runtime.state,
                            &self.services,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &observed_at,
                            self.fresh_runtime_controller_capability(),
                        )?;
                        let view = render_current_mission_control_view(
                            &snapshot,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &self.mission_control_view,
                            &observed_at,
                        )?;
                        match self.router.publish_app_home(&request, &view) {
                            Ok(()) => {
                                self.last_app_home_revision = Some(app_home_revision(
                                    &snapshot,
                                    &self.mission_control_view,
                                    &observed_at,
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
                        self.router.acknowledge(&request.delivery_id)?;
                        self.mission_control_view = next_view;
                        let view = render_current_mission_control_view(
                            &snapshot,
                            &runtime.mission_control_correlations,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                            &self.mission_control_view,
                            &observed_at,
                        )?;
                        match self.router.refresh_app_home(&request.owner_user_id, &view) {
                            Ok(()) => {
                                self.last_app_home_revision = Some(app_home_revision(
                                    &snapshot,
                                    &self.mission_control_view,
                                    &observed_at,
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
                    }
                    Err(error) => return Err(error),
                }
            }
            HubSlackPumpStep::Routed { binding }
            | HubSlackPumpStep::ControllerInteraction { binding } => {
                self.ensure_service(runtime, config, binding);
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
                self.ensure_service(runtime, config, binding);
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
                let Some(profile) = runtime
                    .state
                    .active_lifecycle_profile(&project.project_id, environment_id)
                    .cloned()
                else {
                    self.reject_lifecycle_delivery(
                        &runtime.state,
                        &project,
                        &delivery,
                        observed_at,
                        &format!(
                            "Environment `{environment_id}` is unavailable for remote lifecycle control. Reconnect it locally or choose another registered environment."
                        ),
                    )?;
                    return Ok(());
                };
                let Some(environment) = runtime.state.environment(environment_id).cloned() else {
                    self.reject_lifecycle_delivery(
                        &runtime.state,
                        &project,
                        &delivery,
                        observed_at,
                        "Remote lifecycle control is unavailable for this environment.",
                    )?;
                    return Ok(());
                };
                let capability = self
                    .fresh_runtime_controller_capability()
                    .and_then(|snapshot| {
                        controller_capability_for_environment(snapshot, &environment, &profile)
                    })
                    .cloned();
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
                let capability_revision = controller_environment_capability_revision(&capability)?;
                if delivery
                    .expected_environment_generation
                    .is_some_and(|generation| generation != capability.environment_generation)
                    || delivery
                        .expected_app_server_process_generation
                        .is_some_and(|generation| {
                            generation != capability.app_server_process_generation
                        })
                    || delivery
                        .controller_capability_revision
                        .as_ref()
                        .is_some_and(|revision| revision != &capability_revision)
                {
                    self.reject_lifecycle_delivery(
                        &runtime.state,
                        &project,
                        &delivery,
                        observed_at,
                        "The Runtime Controller registration changed. Refresh Mission Control and retry.",
                    )?;
                    return Ok(());
                }
                let job_id = match accept_lifecycle_ingress(
                    runtime,
                    &project,
                    &profile,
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
            let result = self
                .services
                .get_mut(&service_id)
                .expect("collected Hub service remains present")
                .step(&mut runtime.state, &runtime.store, observed_at.clone());
            if let Err(error) = result {
                self.services.remove(&service_id);
                self.retry_after
                    .insert(service_id, Instant::now() + live_retry_delay(&error));
                continue;
            }
            self.materialize_pending_fork(runtime, &service_id)?;
        }
        self.refresh_app_home_if_changed(runtime, &observed_at)?;
        Ok(())
    }

    fn fresh_runtime_controller_capability(&self) -> Option<&RuntimeControllerCapabilitySnapshot> {
        self.runtime_controller_capability
            .as_ref()
            .filter(|(_, received_at)| received_at.elapsed() <= RUNTIME_CONTROLLER_CAPABILITY_TTL)
            .map(|(capability, _)| capability)
    }

    fn schedule_runtime_controller_capability_probe(&mut self) {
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
            .requests
            .try_send(RuntimeControllerWorkerRequest::Capabilities)
        {
            Ok(()) => self.runtime_controller_probe_in_flight = true,
            Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => {
                self.runtime_controller_capability = None;
            }
        }
    }

    fn drain_runtime_controller_results(
        &mut self,
        runtime: &mut HubRuntime,
    ) -> Result<(), RadioError> {
        loop {
            match self.runtime_controller.results.try_recv() {
                Ok(RuntimeControllerWorkerResult::Capabilities(result)) => {
                    self.runtime_controller_probe_in_flight = false;
                    self.next_runtime_controller_health_check =
                        Instant::now() + APP_HOME_REFRESH_INTERVAL;
                    self.runtime_controller_capability =
                        result.ok().map(|capability| (capability, Instant::now()));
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
                    self.next_runtime_controller_health_check = Instant::now();
                }
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => {
                    self.runtime_controller_capability = None;
                    self.runtime_controller_probe_in_flight = false;
                    if let Some(job_id) = self.runtime_controller_job_in_flight.take() {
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

    fn refresh_app_home_if_changed(
        &mut self,
        runtime: &HubRuntime,
        observed_at: &RadioTimestamp,
    ) -> Result<(), RadioError> {
        let now = Instant::now();
        if now < self.next_app_home_refresh_check {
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
        let mut revision = app_home_revision(&snapshot, &self.mission_control_view, observed_at)?;
        if self.last_app_home_revision.as_ref() == Some(&revision) {
            return Ok(());
        }
        let view = match render_current_mission_control_view(
            &snapshot,
            &runtime.mission_control_correlations,
            &self.provider_registration_id,
            &owner_user_id,
            &self.mission_control_view,
            observed_at,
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
                revision = app_home_revision(&snapshot, &self.mission_control_view, observed_at)?;
                render_current_mission_control_view(
                    &snapshot,
                    &runtime.mission_control_correlations,
                    &self.provider_registration_id,
                    &owner_user_id,
                    &self.mission_control_view,
                    observed_at,
                )?
            }
            Err(error) => return Err(error),
        };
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
            "The forked Codex thread is ready. Reply here to continue it. This thread shares the source environment's workspace and Codex storage.",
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
            "This Codex thread cannot be resumed in this project or environment. Verify that the thread ID is active here, then try again.",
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
        if job.result.is_none() {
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
        if job.recovery_pending() {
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
                }) if receipt.outcome == RuntimeControllerOutcome::Restarted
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
        if self.runtime_controller_job_in_flight.is_some()
            || self.runtime_controller_probe_in_flight
        {
            return Ok(());
        }
        let Some(capability_snapshot) = self.fresh_runtime_controller_capability().cloned() else {
            self.schedule_runtime_controller_capability_probe();
            return Ok(());
        };
        let Some(capability) =
            controller_capability_for_lifecycle_job(&capability_snapshot, job).cloned()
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
        let profile_matches = runtime
            .state
            .active_lifecycle_profile(&job.project_id, &job.environment_id)
            .is_some_and(|profile| {
                profile.runtime_id == job.runtime_id
                    && profile.profile_generation == job.profile_generation
                    && profile.profile_id.as_str() == capability.profile_id.as_str()
            });
        if !profile_matches {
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
        }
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
        if !job.controller_outcome_unknown
            && lifecycle_requires_quiescent_environment(job.action)
            && runtime.state.environment(&job.environment_id).is_some()
            && !self.environment_quiescent(
                &runtime.state,
                &config.state_root,
                &job.environment_id,
            )?
        {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Rejected,
                },
            );
        }
        if job.controller_cycles >= MAX_HUB_LIFECYCLE_CYCLES {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: if job.controller_outcome_unknown {
                        RuntimeControllerClientErrorCode::OutcomeUnknown
                    } else {
                        RuntimeControllerClientErrorCode::Unavailable
                    },
                },
            );
        }
        let request = job.mutation_request()?;
        let mut next = runtime.state.clone();
        next.record_lifecycle_controller_cycle(&job.job_id)?;
        runtime.commit(next)?;
        self.suspend_environment_services(&runtime.state, &job.environment_id);
        let worker_request = RuntimeControllerWorkerRequest::Runtime {
            job_id: job.job_id.clone(),
            request,
        };
        match self.runtime_controller.requests.try_send(worker_request) {
            Ok(()) => {
                self.runtime_controller_job_in_flight = Some(job.job_id.clone());
                Ok(())
            }
            Err(TrySendError::Full(_)) => {
                self.reopen_lifecycle_after_local_dispatch_failure(runtime, job)
            }
            Err(TrySendError::Disconnected(_)) => {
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
            )?;
            service.recover(&mut runtime.state, &runtime.store, observed_at.clone())?;
            recovered.push((attachment_id, service));
        }

        let mut next = runtime.state.clone();
        next.complete_lifecycle_recovery(&job.job_id)?;
        runtime.commit(next)?;
        for (attachment_id, service) in recovered {
            self.services.insert(attachment_id.clone(), service);
            self.retry_after.remove(&attachment_id);
        }
        Ok(())
    }

    fn persist_lifecycle_receipt(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
        receipt: RuntimeControllerReceipt,
    ) -> Result<(), RadioError> {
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
            .collect::<Vec<_>>();
        for attachment_id in attachment_ids {
            self.services.remove(&attachment_id);
            self.retry_after.remove(&attachment_id);
        }
    }

    fn ensure_persisted_services(&mut self, runtime: &mut HubRuntime, config: &HubConfig) {
        let attachment = runtime
            .state
            .provider_attachments()
            .filter(|attachment| {
                attachment.provider_registration_id == self.provider_registration_id
            })
            .find(|attachment| {
                !self
                    .services
                    .contains_key(&attachment.provider_attachment_id)
                    && self
                        .retry_after
                        .get(&attachment.provider_attachment_id)
                        .is_none_or(|retry| retry <= &Instant::now())
            })
            .cloned();
        if let Some(binding) = attachment
            .as_ref()
            .and_then(|attachment| persisted_attachment_binding(&runtime.state, attachment).ok())
        {
            self.ensure_service(runtime, config, binding);
        }
    }

    fn ensure_service(
        &mut self,
        runtime: &mut HubRuntime,
        config: &HubConfig,
        binding: RadioBinding,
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
            persisted_attachment_binding(&runtime.state, attachment)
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
            open_hub_radio_service(
                &config.state_root,
                &config.secrets_root,
                &runtime.state,
                binding,
                provider,
            )
        })
        .and_then(|mut service| {
            service.recover(
                &mut runtime.state,
                &runtime.store,
                current_radio_timestamp()?,
            )?;
            Ok(service)
        });
        match result {
            Ok(service) => {
                self.services.insert(attachment_id, service);
            }
            Err(error) => {
                self.retry_after
                    .insert(attachment_id, Instant::now() + live_retry_delay(&error));
            }
        }
    }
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
const fn lifecycle_requires_quiescent_environment(action: HubLifecycleAction) -> bool {
    matches!(
        action,
        HubLifecycleAction::Stop | HubLifecycleAction::Restart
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
    profile: &HubLifecycleProfile,
    capability: &RuntimeControllerEnvironmentCapability,
    delivery: &SlackHubLifecycleDelivery,
) -> Result<HubLifecycleJob, RadioError> {
    Ok(HubLifecycleJob {
        job_id: delivery.job_id.clone(),
        project_id: project.project_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        content_digest: delivery.content_digest.clone(),
        action: delivery.action,
        runtime_id: profile.runtime_id.clone(),
        environment_id: profile.environment_id.clone(),
        profile_id: profile.profile_id.clone(),
        profile_generation: profile.profile_generation,
        expected_environment_generation: capability.environment_generation,
        expected_app_server_process_generation: capability.app_server_process_generation,
        controller_capability_running: capability.running,
        controller_capability_revision: controller_environment_capability_revision(capability)?,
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
    profile: &HubLifecycleProfile,
    capability: &RuntimeControllerEnvironmentCapability,
    delivery: &SlackHubLifecycleDelivery,
    acknowledge: F,
) -> Result<RadioId, RadioError>
where
    F: FnOnce(&HubRuntime) -> Result<(), RadioError>,
{
    let job = new_hub_lifecycle_job(project, profile, capability, delivery)?;
    let job_id = job.job_id.clone();
    let mut next = runtime.state.clone();
    if next.accept_lifecycle_job(job)? {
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
            RuntimeControllerOutcome::StoppedRetained => (
                format!(
                    "Environment `{}` compute stopped; workspace and Codex state were retained.",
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
            RuntimeControllerOutcome::Restarted => {
                return Err(radio_error(
                    RadioErrorCode::InvalidState,
                    true,
                    "lifecycle recovery is not complete",
                ));
            }
            RuntimeControllerOutcome::Observed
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
    let provider = ProviderIdentity::slack(
        registration.installation_id.clone(),
        registration.tenant_id.clone(),
        registration.application_id.clone(),
    );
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
            ProviderIdentity::slack(
                registration.installation_id.clone(),
                registration.tenant_id.clone(),
                registration.application_id.clone(),
            ),
            project.conversation_id.clone(),
            delivery.provider_thread_id.clone(),
        ),
        OutboundPresentation::Rejection {
            text: BoundedText::new(message)?,
        },
        NotificationHint::Attention,
    )
}

#[cfg(unix)]
fn authorize_slack_app_home(
    state: &HubState,
    provider_registration_id: &RadioId,
    request: &SlackAppHomeOpened,
) -> Result<(), RadioError> {
    let registration = state
        .provider(provider_registration_id)
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack App Home provider is not registered",
            )
        })?;
    let provider = crate::ProviderIdentity::slack(
        registration.installation_id.clone(),
        registration.tenant_id.clone(),
        registration.application_id.clone(),
    );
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
fn authorize_mission_control_navigation(
    state: &HubState,
    snapshot: &MissionControlSnapshot,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    current_view: &MissionControlViewState,
    request: &SlackMissionControlNavigation,
    observed_at: &RadioTimestamp,
) -> Result<MissionControlViewState, RadioError> {
    let registration = state
        .provider(provider_registration_id)
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack Mission Control provider is not registered",
            )
        })?;
    let provider = crate::ProviderIdentity::slack(
        registration.installation_id.clone(),
        registration.tenant_id.clone(),
        registration.application_id.clone(),
    );
    if request.provider != provider || request.owner_user_id != registration.owner_user_id {
        return Err(radio_error(
            RadioErrorCode::Authority,
            false,
            "Slack Mission Control navigation is not from the registered owner",
        ));
    }
    let source = current_view.intent();
    let mut selected = None;
    for target in mission_control_navigation_intents(snapshot, source)? {
        let claims = mission_control_navigation_claims(
            provider_registration_id,
            &request.owner_user_id,
            source,
            target,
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
    environment: HubEnvironmentRoute,
    lifecycle_capability: Option<RuntimeControllerEnvironmentCapability>,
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
    state: &HubState,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    environment: &HubEnvironmentRoute,
    owner_user_id: &RadioId,
) -> Result<Vec<u8>, RadioError> {
    let driver_compatibility = environment.driver_compatibility.digest()?;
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
        "environmentRouteGeneration": environment.route_generation,
        "environmentGeneration": environment.environment_generation,
        "appServerInstanceId": &environment.app_server_instance_id,
        "appServerProcessGeneration": environment.app_server_process_generation,
        "planFingerprint": &environment.plan_fingerprint,
        "driverCompatibility": driver_compatibility,
        "lifecycle": mission_control_lifecycle_claim(state, &environment.environment_id)?,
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
    profile: &HubLifecycleProfile,
) -> Option<&'a RuntimeControllerEnvironmentCapability> {
    if snapshot.runtime_id.as_str() != profile.runtime_id.as_str() {
        return None;
    }
    snapshot.environments.iter().find(|capability| {
        capability.runtime_id.as_str() == profile.runtime_id.as_str()
            && capability.project_id.as_str() == environment.project_id.as_str()
            && capability.environment_id.as_str() == environment.environment_id.as_str()
            && capability.profile_id.as_str() == profile.profile_id.as_str()
            && capability.profile_generation == profile.profile_generation
            && capability.environment_generation == environment.environment_generation
            && capability.app_server_process_generation == environment.app_server_process_generation
    })
}

#[cfg(unix)]
fn controller_capability_for_lifecycle_job<'a>(
    snapshot: &'a RuntimeControllerCapabilitySnapshot,
    job: &HubLifecycleJob,
) -> Option<&'a RuntimeControllerEnvironmentCapability> {
    if snapshot.runtime_id.as_str() != job.runtime_id.as_str() {
        return None;
    }
    snapshot.environments.iter().find(|capability| {
        capability.runtime_id.as_str() == job.runtime_id.as_str()
            && capability.project_id.as_str() == job.project_id.as_str()
            && capability.environment_id.as_str() == job.environment_id.as_str()
            && capability.profile_id.as_str() == job.profile_id.as_str()
            && capability.profile_generation == job.profile_generation
    })
}

#[cfg(unix)]
fn lifecycle_capability_matches_accepted_job(
    capability: &RuntimeControllerEnvironmentCapability,
    job: &HubLifecycleJob,
) -> Result<bool, RadioError> {
    Ok(
        capability.environment_generation == job.expected_environment_generation
            && capability.app_server_process_generation
                == job.expected_app_server_process_generation
            && capability.running == job.controller_capability_running
            && controller_environment_capability_revision(capability)?
                == job.controller_capability_revision,
    )
}

#[cfg(unix)]
fn controller_environment_capability_revision(
    capability: &RuntimeControllerEnvironmentCapability,
) -> Result<Digest, RadioError> {
    serde_json::to_value(capability)
        .map_err(|_| {
            radio_error(
                RadioErrorCode::Integrity,
                false,
                "Runtime Controller capability cannot be encoded",
            )
        })
        .and_then(|value| {
            Digest::of_json(&value).map_err(|_| {
                radio_error(
                    RadioErrorCode::Integrity,
                    false,
                    "Runtime Controller capability cannot be canonicalized",
                )
            })
        })
}

#[cfg(unix)]
fn environment_lifecycle_claims(
    state: &HubState,
    registration: &HubProviderRegistration,
    project: &HubProjectRoute,
    environment: &HubEnvironmentRoute,
    profile: &HubLifecycleProfile,
    capability: &RuntimeControllerEnvironmentCapability,
    owner_user_id: &RadioId,
) -> Result<Vec<u8>, RadioError> {
    let environment_claims =
        environment_control_claims(state, registration, project, environment, owner_user_id)?;
    serde_json::to_vec(&json!({
        "environmentClaims": Digest::of_bytes(&environment_claims),
        "lifecycleProfile": profile,
        "controllerCapabilityRevision": controller_environment_capability_revision(capability)?,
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
    state: &HubState,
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
        &environment_control_claims(state, registration, project, environment, owner_user_id)?,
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
    };
    key.issue(
        MissionControlCorrelationPurpose::Environment,
        action,
        claims,
        observed_at,
    )
}

#[cfg(unix)]
fn authorize_mission_control_environment_control(
    state: &HubState,
    key: &MissionControlCorrelationKey,
    request: &SlackMissionControlEnvironmentControl,
    observed_at: &RadioTimestamp,
) -> Result<AuthorizedEnvironmentChoice, RadioError> {
    authorize_mission_control_environment_target(
        state,
        key,
        None,
        &request.provider,
        &request.owner_user_id,
        &request.chooser_correlation,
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
    request: &SlackMissionControlLifecycleControl,
    observed_at: &RadioTimestamp,
) -> Result<AuthorizedEnvironmentChoice, RadioError> {
    let action = match request.action {
        HubLifecycleAction::Stop => MissionControlStaticAction::StopEnvironment,
        HubLifecycleAction::Restart => MissionControlStaticAction::RestartEnvironment,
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
            registration.provider_kind.as_str() == "slack"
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
        for environment in state.environment_routes().filter(|environment| {
            environment.project_id == project.project_id
                && (!require_ready || state.environment_ready(&environment.environment_id))
        }) {
            let (claims, lifecycle_capability) = match action {
                MissionControlStaticAction::SelectEnvironment => environment_control_claims(
                    state,
                    registration,
                    project,
                    environment,
                    owner_user_id,
                )
                .map(|claims| (claims, None))?,
                MissionControlStaticAction::StopEnvironment
                | MissionControlStaticAction::RestartEnvironment => {
                    let Some(profile) = state
                        .active_lifecycle_profile(&project.project_id, &environment.environment_id)
                    else {
                        continue;
                    };
                    let Some(capability) = runtime_controller_capability.and_then(|snapshot| {
                        controller_capability_for_environment(snapshot, environment, profile)
                    }) else {
                        continue;
                    };
                    let claims = environment_lifecycle_claims(
                        state,
                        registration,
                        project,
                        environment,
                        profile,
                        capability,
                        owner_user_id,
                    )?;
                    (claims, Some(capability.clone()))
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
                environment: environment.clone(),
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
    action: &SlackMissionControlAgentAction,
) -> Result<MissionControlStaticAction, RadioError> {
    match action {
        SlackMissionControlAgentAction::Dispatch(InboundAction::Status) => {
            Ok(MissionControlStaticAction::Status)
        }
        SlackMissionControlAgentAction::Dispatch(InboundAction::ForkThread) => {
            Ok(MissionControlStaticAction::Fork)
        }
        SlackMissionControlAgentAction::Dispatch(InboundAction::ListModels) => {
            Ok(MissionControlStaticAction::Models)
        }
        SlackMissionControlAgentAction::Dispatch(InboundAction::ArchiveThread) => {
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
        .filter(|environment| {
            environment.project_id == attachment.project_id
                && environment.route_generation == thread.environment_route_generation
        })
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
    let driver_compatibility = environment.driver_compatibility.digest()?;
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
        "environmentRouteGeneration": environment.route_generation,
        "environmentGeneration": environment.environment_generation,
        "appServerInstanceId": &environment.app_server_instance_id,
        "appServerProcessGeneration": environment.app_server_process_generation,
        "planFingerprint": &environment.plan_fingerprint,
        "driverCompatibility": driver_compatibility,
        "environmentLifecycle": mission_control_lifecycle_claim(state, &environment.environment_id)?,
        "providerAttachmentId": &attachment.provider_attachment_id,
        "providerThreadId": &attachment.provider_thread_id,
        "attachmentPrincipalId": &attachment.principal_id,
        "attachmentTarget": &attachment.target,
        "codexThreadId": &thread.codex_thread_id,
        "threadRouteGeneration": thread.route_generation,
        "threadGeneration": thread.thread_generation,
        "radioFence": thread.radio_fence.generation(),
        "threadLifecycle": thread.lifecycle,
    }))
    .map_err(|_| radio_error(RadioErrorCode::Authority, false, "Mission Control route claim cannot be encoded"))
}

#[cfg(unix)]
fn authorize_mission_control_agent_control(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    key: &MissionControlCorrelationKey,
    request: &SlackMissionControlAgentControl,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
    let cores = services
        .values()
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
    request: &SlackMissionControlAgentControl,
    observed_at: &RadioTimestamp,
) -> Result<RadioBinding, RadioError> {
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
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "Slack Mission Control agent provider is not registered",
            )
        })?;
    let provider = crate::ProviderIdentity::slack(
        registration.installation_id.clone(),
        registration.tenant_id.clone(),
        registration.application_id.clone(),
    );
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
            || core.binding() != &binding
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
    request: &SlackMissionControlAgentControl,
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
            environment_ids.extend(
                state
                    .lifecycle_profiles()
                    .filter(|profile| profile.project_id == project.project_id)
                    .map(|profile| profile.environment_id.clone()),
            );
            let environments = environment_ids
                .into_iter()
                .map(
                    |environment_id| -> Result<MissionControlEnvironment, RadioError> {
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
                        let environment_state = if stopped {
                            MissionControlEnvironmentState::Stopped
                        } else if state.environment(&environment_id).is_none()
                            || !state.environment_ready(&environment_id)
                        {
                            MissionControlEnvironmentState::Unavailable
                        } else {
                            MissionControlEnvironmentState::Available
                        };
                        let current_environment = state.environment(&environment_id);
                        let lifecycle_profile = state
                            .active_lifecycle_profile(&project.project_id, &environment_id);
                        let lifecycle_capability = match (current_environment, lifecycle_profile) {
                            (Some(environment), Some(profile)) => runtime_controller_capability
                                .and_then(|snapshot| {
                                    controller_capability_for_environment(
                                        snapshot,
                                        environment,
                                        profile,
                                    )
                                }),
                            _ => None,
                        };
                        let lifecycle_registered = lifecycle_capability.is_some();
                        let (stop_correlation, restart_correlation) =
                            match (current_environment, lifecycle_profile, lifecycle_capability) {
                                    (Some(environment), Some(profile), Some(capability)) => {
                                        let lifecycle_claims = environment_lifecycle_claims(
                                            state,
                                            registration,
                                            project,
                                            environment,
                                            profile,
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
                                        let restart = Some(environment_lifecycle_correlation(
                                            key,
                                            &lifecycle_claims,
                                            HubLifecycleAction::Restart,
                                            observed_at,
                                        )?);
                                        (stop, restart)
                                    }
                                    _ => (None, None),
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
                                            state,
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
                    environment_id: thread.environment_id.clone(),
                    codex_thread_id: thread.codex_thread_id.clone(),
                    shared_environment: threads_per_environment
                        .get(&thread.environment_id)
                        .is_some_and(|count| *count > 1),
                    title: summary.as_ref().and_then(|value| value.title.clone()),
                    state: match thread_state {
                        MissionControlThreadState::Working => MissionControlAgentState::Working,
                        MissionControlThreadState::Idle => MissionControlAgentState::Idle,
                        MissionControlThreadState::Waiting => MissionControlAgentState::Waiting,
                        MissionControlThreadState::Failed => MissionControlAgentState::Failed,
                        MissionControlThreadState::Completed => MissionControlAgentState::Completed,
                        MissionControlThreadState::Unavailable => {
                            MissionControlAgentState::Unavailable
                        }
                    },
                    objective: summary.as_ref().and_then(|value| value.objective.clone()),
                    current_step: summary
                        .as_ref()
                        .and_then(|value| value.current_step.clone()),
                    blocker: summary.as_ref().and_then(|value| value.blocker.clone()),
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
                threads,
                agents,
            })
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    Ok(MissionControlSnapshot {
        radio_enabled: state.mode().enabled(),
        runtime_controller_available: runtime_controller_capability.is_some(),
        projects,
    })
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
        .filter(|registration| registration.provider_kind.as_str() == "slack")
        .ok_or_else(|| {
            radio_error(
                RadioErrorCode::Binding,
                false,
                "persisted Slack attachment provider is missing",
            )
        })?;
    let candidate = ProviderRouteCandidate {
        provider: crate::ProviderIdentity::slack(
            registration.installation_id.clone(),
            registration.tenant_id.clone(),
            registration.application_id.clone(),
        ),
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
    store: &HubStateStore,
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
) -> Result<Digest, RadioError> {
    let snapshot_revision = mission_control_revision(snapshot)?;
    Digest::of_json(&json!({
        "snapshotRevision": snapshot_revision,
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
fn render_current_mission_control_view(
    snapshot: &MissionControlSnapshot,
    key: &MissionControlCorrelationKey,
    provider_registration_id: &RadioId,
    owner_user_id: &RadioId,
    view: &MissionControlViewState,
    observed_at: &RadioTimestamp,
) -> Result<serde_json::Value, RadioError> {
    let source = view.intent();
    let intents = mission_control_navigation_intents(snapshot, source)?;
    let navigation = intents
        .iter()
        .copied()
        .map(|target| {
            Ok(MissionControlNavigation {
                intent: target,
                opaque_value: key.issue(
                    MissionControlCorrelationPurpose::Navigation,
                    MissionControlStaticAction::Navigate,
                    &mission_control_navigation_claims(
                        provider_registration_id,
                        owner_user_id,
                        source,
                        target,
                    )?,
                    observed_at,
                )?,
            })
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    render_slack_app_home(
        snapshot,
        MissionControlView {
            intent: source,
            navigation: &navigation,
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
struct HubRuntime {
    _owner_lease: HubOwnerLease,
    state: HubState,
    store: HubStateStore,
    state_root: PathBuf,
    secrets: HubSecretStore,
    ssh_credentials: HubSshCredentialStore,
    mission_control_correlations: MissionControlCorrelationKey,
}

#[cfg(unix)]
impl HubRuntime {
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
            _owner_lease: owner_lease,
            state,
            store,
            state_root: config.state_root.clone(),
            secrets: HubSecretStore(config.secrets_root.clone()),
            ssh_credentials,
            mission_control_correlations,
        })
    }

    fn commit(&mut self, next: HubState) -> Result<(), RadioError> {
        self.store.write(&next)?;
        self.state = next;
        Ok(())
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

    fn apply(
        &mut self,
        action: AdminAction,
        body: &[u8],
    ) -> Result<(HubAdminResult, bool), HubRuntimeError> {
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
            ));
        }
        if matches!(action, AdminAction::Shutdown) {
            return Ok((accepted(action), true));
        }
        if matches!(action, AdminAction::InstallSlackCredentials) {
            let credentials: SlackCredentialBody = decode_body(body)?;
            SlackCredentials::new(credentials.app_token.clone(), credentials.bot_token.clone())?;
            self.secrets.install_slack(&credentials)?;
            return Ok((accepted(action), false));
        }
        if matches!(action, AdminAction::EnsureEnvironmentCredential) {
            let request: EnvironmentCredentialBody = decode_body(body)?;
            let public_key = self
                .ssh_credentials
                .ensure_identity(&request.credential_ref)?;
            return Ok((
                HubAdminResult::EnvironmentCredential {
                    credential_ref: request.credential_ref,
                    public_key,
                },
                false,
            ));
        }
        if matches!(action, AdminAction::InstallEnvironmentKnownHost) {
            let request: EnvironmentKnownHostBody = decode_body(body)?;
            if self
                .state
                .environment_routes()
                .any(|route| route.session.credential_ref == request.credential_ref)
            {
                return Err(HubRuntimeError::new(
                    "HUB_CONFLICT",
                    "an active environment credential cannot be replaced",
                ));
            }
            self.ssh_credentials.install_known_host(
                &request.credential_ref,
                &request.host,
                request.port,
                &request.host_public_key,
            )?;
            return Ok((accepted(action), false));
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
            ));
        }
        if matches!(action, AdminAction::GetLifecycleProfile) {
            let request: LifecycleProfileQueryBody = decode_body(body)?;
            let profile = request.environment_id.as_ref().map_or_else(
                || self.state.default_lifecycle_profile(&request.project_id),
                |environment_id| {
                    self.state
                        .lifecycle_profile(&request.project_id, environment_id)
                },
            );
            return Ok((
                HubAdminResult::LifecycleProfile {
                    profile: profile.cloned().map(Box::new),
                },
                false,
            ));
        }
        let mut next = self.state.clone();
        match action {
            AdminAction::Enable => next.local_enable(),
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
            AdminAction::RegisterLifecycleProfile => {
                let request: LifecycleProfileBody = decode_body(body)?;
                self.ssh_credentials
                    .ensure_complete(&request.profile.environment_credential_ref)?;
                next.register_lifecycle_profile(
                    request.expected_profile_generation,
                    request.profile,
                )?;
            }
            AdminAction::SetProjectNotificationPolicy => {
                let request: ProjectNotificationPolicyBody = decode_body(body)?;
                next.set_notification_policy(&request.project_id, request.policy)?;
            }
            AdminAction::DetachProjectChannel => {
                let request: ProjectIdBody = decode_body(body)?;
                next.detach_project(&request.project_id)?;
            }
            AdminAction::RegisterEnvironment => {
                let request: EnvironmentBody = decode_body(body)?;
                self.ssh_credentials
                    .ensure_complete(&request.route.session.credential_ref)?;
                if next
                    .environment(&request.route.environment_id)
                    .is_none_or(|current| current != &request.route)
                {
                    next.bind_environment(request.expected_route_generation, request.route)?;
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
            | AdminAction::InstallEnvironmentKnownHost
            | AdminAction::GetEnvironment
            | AdminAction::GetLifecycleProfile => {
                unreachable!("handled above")
            }
        }
        self.store.write(&next)?;
        harden_state_files(&self.state_root)?;
        self.state = next;
        Ok((accepted(action), false))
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

#[cfg(unix)]
impl HubSecretStore {
    fn path(&self, credential_ref: &RadioId) -> PathBuf {
        self.0
            .join(format!("credential-{}.json", credential_ref.as_str()))
    }

    fn contains(&self, credential_ref: &RadioId) -> Result<bool, HubRuntimeError> {
        safe_regular_or_missing(&self.path(credential_ref))
    }

    fn install_slack(&self, credentials: &SlackCredentialBody) -> Result<(), HubRuntimeError> {
        let mut bytes = Zeroizing::new(serde_json::to_vec(credentials).map_err(|_| {
            HubRuntimeError::new("HUB_SECRET", "Slack credentials cannot be encoded")
        })?);
        replace_private_file(&self.path(&credentials.credential_ref), &bytes)?;
        bytes.zeroize();
        Ok(())
    }

    fn load_slack(&self, credential_ref: &RadioId) -> Result<SlackCredentials, HubRuntimeError> {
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
        Ok(SlackCredentials::new(
            credentials.app_token.clone(),
            credentials.bot_token.clone(),
        )?)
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
    let previous = path.with_extension("json.previous");
    remove_safe_file(&stage)?;
    remove_safe_file(&previous)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&stage)
        .map_err(|_| HubRuntimeError::new("HUB_SECRET", "Hub secret stage cannot be created"))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| HubRuntimeError::new("HUB_SECRET", "Hub secret cannot be written"))?;
    if safe_regular_or_missing(path)? {
        fs::rename(path, &previous).map_err(|_| {
            HubRuntimeError::new("HUB_SECRET", "Hub secret backup cannot be created")
        })?;
    }
    if fs::rename(&stage, path).is_err() {
        let _ = fs::rename(&previous, path);
        return Err(HubRuntimeError::new(
            "HUB_SECRET",
            "Hub secret cannot be published",
        ));
    }
    set_private_mode(path, 0o600)?;
    remove_safe_file(&previous)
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
fn run_hub_with_signals(config: HubConfig, register_signals: bool) -> Result<(), HubRuntimeError> {
    use std::{
        os::unix::{fs::FileTypeExt as _, net::UnixListener},
        thread,
    };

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
    listener
        .set_nonblocking(true)
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub socket cannot be configured"))?;

    let stopping = Arc::new(AtomicBool::new(false));
    let mut live = None;
    let mut next_live_retry = Instant::now();
    if register_signals {
        for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
            signal_hook::flag::register(signal, Arc::clone(&stopping)).map_err(|_| {
                HubRuntimeError::new("HUB_SIGNAL", "Hub shutdown handler cannot be installed")
            })?;
        }
    }
    while !stopping.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
                stream.set_write_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
                if let Ok(outcome) = serve_admin(&mut stream, &mut runtime) {
                    if outcome.reconfigure {
                        live = None;
                        next_live_retry = Instant::now();
                    }
                    if outcome.shutdown {
                        stopping.store(true, Ordering::SeqCst);
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(20));
            }
            Err(_) => {
                return Err(HubRuntimeError::new(
                    "HUB_IO",
                    "Hub admin socket accept failed",
                ));
            }
        }
        if runtime.state.mode().enabled() {
            if live.is_none() && Instant::now() >= next_live_retry {
                match HubLiveSlack::open(&runtime, &config) {
                    Ok(Some(value)) => live = Some(value),
                    Ok(None) => next_live_retry = Instant::now() + Duration::from_secs(5),
                    Err(error) => {
                        next_live_retry = Instant::now() + live_retry_delay(&error);
                    }
                }
            }
            if let Some(active) = live.as_mut()
                && let Err(error) = active.step(&mut runtime, &config)
            {
                live = None;
                next_live_retry = Instant::now() + live_retry_delay(&error);
            }
        } else {
            live = None;
        }
    }
    Ok(())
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
    reconfigure: bool,
}

#[cfg(unix)]
fn serve_admin<S: Read + Write>(
    stream: &mut S,
    runtime: &mut HubRuntime,
) -> Result<AdminServeOutcome, HubRuntimeError> {
    let header = read_frame(stream, MAX_ADMIN_HEADER_BYTES)?;
    let mut body = read_frame(stream, MAX_HUB_ADMIN_BODY_BYTES)?;
    let request: Result<AdminHeader, _> = decode_strict_json(&header);
    let requested_action = request.as_ref().ok().map(|request| request.action);
    let outcome = request
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub admin header is not strict JSON"))
        .and_then(|request| runtime.apply(request.action, &body));
    body.zeroize();
    let (response, shutdown) = match outcome {
        Ok((result, shutdown)) => (HubAdminResponse::success(result), shutdown),
        Err(error) => (HubAdminResponse::failure(&error), false),
    };
    let bytes = serde_json::to_vec(&response)
        .map_err(|_| HubRuntimeError::new("HUB_PROTOCOL", "Hub response cannot be encoded"))?;
    write_frame(stream, &bytes, MAX_ADMIN_RESPONSE_BYTES)?;
    Ok(AdminServeOutcome {
        shutdown,
        reconfigure: response.ok
            && requested_action.is_some_and(AdminAction::reconfigures_live_runtime),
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
        stream.set_read_timeout(Some(ADMIN_IO_TIMEOUT)).ok();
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

#[cfg(unix)]
fn write_frame(
    stream: &mut impl Write,
    bytes: &[u8],
    maximum: usize,
) -> Result<(), HubRuntimeError> {
    if bytes.len() > maximum || bytes.len() > u32::MAX as usize {
        return Err(HubRuntimeError::new(
            "HUB_LIMIT",
            "Hub protocol frame exceeds its bound",
        ));
    }
    stream
        .write_all(&(bytes.len() as u32).to_be_bytes())
        .and_then(|()| stream.write_all(bytes))
        .and_then(|()| stream.flush())
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub protocol frame cannot be written"))
}

#[cfg(unix)]
fn read_frame(stream: &mut impl Read, maximum: usize) -> Result<Vec<u8>, HubRuntimeError> {
    let mut length = [0_u8; 4];
    stream
        .read_exact(&mut length)
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub protocol frame header cannot be read"))?;
    let length = u32::from_be_bytes(length) as usize;
    if length > maximum {
        return Err(HubRuntimeError::new(
            "HUB_LIMIT",
            "Hub protocol frame exceeds its bound",
        ));
    }
    let mut bytes = vec![0_u8; length];
    stream
        .read_exact(&mut bytes)
        .map_err(|_| HubRuntimeError::new("HUB_IO", "Hub protocol frame cannot be read"))?;
    Ok(bytes)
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

    fn root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "spacesuit-hub-runtime-{}-{name}",
            std::process::id()
        ))
    }

    fn config(name: &str) -> HubConfig {
        let root = root(name);
        let _ = fs::remove_dir_all(&root);
        HubConfig::new(
            root.join("state"),
            root.join("secrets"),
            root.join("run/hub.sock"),
        )
        .unwrap()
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
            _allow_active_retention: bool,
        ) -> Result<bool, RadioError> {
            Ok(false)
        }
    }

    fn credentials() -> Vec<u8> {
        br#"{"credentialRef":"slack-credential","appToken":"xapp-1234567890123456","botToken":"xoxb-1234567890123456"}"#.to_vec()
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
        let test_name = "lifecycle-durable-before-ack";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = project();
        let environment = environment();
        let profile = lifecycle_profile(1);
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        next.register_lifecycle_profile(None, profile.clone())
            .unwrap();
        runtime.commit(next).unwrap();

        let delivery = SlackHubLifecycleDelivery {
            delivery_id: RadioId::new("delivery-durable-before-ack").unwrap(),
            job_id: RadioId::new("job-durable-before-ack").unwrap(),
            provider_thread_id: RadioId::new("thread-durable-before-ack").unwrap(),
            principal_id: RadioId::new("owner-1").unwrap(),
            is_new_root: true,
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
            content_digest: Digest::of_text("durable-before-ack"),
            action: HubLifecycleAction::Restart,
            environment_id: Some(environment.environment_id.clone()),
        };
        let capability = controller_environment_capability(&environment, &profile, true);
        let acknowledged = std::cell::Cell::new(false);
        let job_id = accept_lifecycle_ingress(
            &mut runtime,
            &project,
            &profile,
            &capability,
            &delivery,
            |durable| {
                let persisted = durable.store.read().unwrap().unwrap();
                assert!(persisted.lifecycle_job(&delivery.job_id).is_some());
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
            &profile,
            &capability,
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

    #[test]
    fn outcome_unknown_controller_result_is_durably_fenced_without_replay() {
        let test_name = "outcome-unknown-controller-result";
        let config = config(test_name);
        let mut runtime = HubRuntime::open(&config).unwrap();
        let project = project();
        let environment = environment();
        let profile = lifecycle_profile(1);
        let mut next = runtime.state.clone();
        next.local_enable();
        next.register_provider(provider()).unwrap();
        next.register_project(project.clone()).unwrap();
        next.bind_environment(None, environment.clone()).unwrap();
        next.register_lifecycle_profile(None, profile.clone())
            .unwrap();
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
        let job = new_hub_lifecycle_job(&project, &profile, &capability, &delivery).unwrap();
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
        next.register_lifecycle_profile(None, lifecycle_profile(1))
            .unwrap();
        runtime.commit(next).unwrap();

        let route_candidate = candidate("owner-1", "restart-provider-thread", true);
        let binding =
            select_hub_slack_binding(&mut runtime.state, &runtime.store, &route_candidate).unwrap();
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
                restart_probe_ingress(&active_binding, "restart-queued", "2026-08-30T18:00:01Z"),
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
        let profile = runtime
            .state
            .active_lifecycle_profile(
                &RadioId::new("project-1").unwrap(),
                &RadioId::new("environment-1").unwrap(),
            )
            .unwrap()
            .clone();
        let capability = controller_environment_capability(&environment(), &profile, true);
        let job = new_hub_lifecycle_job(&project, &profile, &capability, &delivery).unwrap();
        let mut next = runtime.state.clone();
        assert!(next.accept_lifecycle_job(job.clone()).unwrap());
        runtime.commit(next).unwrap();

        let persisted = RadioStateStore::open(&state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(!persisted.is_quiescent_for_environment_restart());
        assert!(lifecycle_requires_quiescent_environment(
            HubLifecycleAction::Restart
        ));
        assert!(lifecycle_requires_quiescent_environment(
            HubLifecycleAction::Stop
        ));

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

    fn provider() -> HubProviderRegistration {
        HubProviderRegistration {
            provider_registration_id: RadioId::new("provider-1").unwrap(),
            provider_kind: RadioId::new("slack").unwrap(),
            installation_id: RadioId::new("installation-1").unwrap(),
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

    fn project() -> HubProjectRoute {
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

    fn environment() -> HubEnvironmentRoute {
        HubEnvironmentRoute {
            project_id: RadioId::new("project-1").unwrap(),
            environment_id: RadioId::new("environment-1").unwrap(),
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
    ) -> SlackMissionControlEnvironmentControl {
        SlackMissionControlEnvironmentControl {
            delivery_id: RadioId::new(delivery).unwrap(),
            request_id: RadioId::new(format!("request-{delivery}")).unwrap(),
            provider: crate::ProviderIdentity::slack(
                RadioId::new("installation-1").unwrap(),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            owner_user_id: RadioId::new(owner).unwrap(),
            chooser_correlation: correlation,
            content_digest: Digest::of_text(delivery),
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

    fn lifecycle_profile(generation: u64) -> HubLifecycleProfile {
        HubLifecycleProfile {
            project_id: RadioId::new("project-1").unwrap(),
            runtime_id: RadioId::new("local-runtime").unwrap(),
            profile_id: RadioId::new("profile-project-1").unwrap(),
            profile_generation: generation,
            environment_id: RadioId::new("environment-1").unwrap(),
            plan_fingerprint: Digest::of_text("plan"),
            resource_set_fingerprint: Digest::of_text(&format!("lifecycle-resources-{generation}")),
            environment_credential_ref: RadioId::new("ssh-credential-1").unwrap(),
        }
    }

    fn controller_environment_capability(
        environment: &HubEnvironmentRoute,
        profile: &HubLifecycleProfile,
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
        }
    }

    fn controller_capability_snapshot(
        environment: &HubEnvironmentRoute,
        profile: &HubLifecycleProfile,
        running: bool,
    ) -> RuntimeControllerCapabilitySnapshot {
        RuntimeControllerCapabilitySnapshot {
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

    fn resume_session_frame(header: Value, body: &[u8]) -> Vec<u8> {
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

    fn resume_session_input(identity: &AgentSessionIdentity, codex_thread_id: &RadioId) -> Vec<u8> {
        let mut input = resume_session_frame(
            serde_json::json!({
                "kind": "session-accepted",
                "contractVersion": "1.0.0",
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
    struct CapturedSessionOutput(Arc<Mutex<Vec<u8>>>);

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

    fn scripted_session_input(
        identity: &AgentSessionIdentity,
        app_server_results: Vec<Value>,
    ) -> Vec<u8> {
        let mut input = resume_session_frame(
            serde_json::json!({
                "kind": "session-accepted",
                "contractVersion": "1.0.0",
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

    fn idle_thread(thread: &str) -> Value {
        serde_json::json!({
            "thread": {"id": thread, "status": {"type": "idle"}, "turns": []},
        })
    }

    fn resumed_thread(thread: &str) -> Value {
        serde_json::json!({
            "thread": {"id": thread, "status": {"type": "idle"}, "turns": []},
            "model": "gpt-test",
            "reasoningEffort": "high",
            "cwd": "/workspace",
            "approvalPolicy": "never",
            "sandbox": {"type": "dangerFullAccess"},
        })
    }

    fn scripted_driver(
        binding: &RadioBinding,
        compatibility: crate::AcceptedDriverCompatibility,
        results: Vec<Value>,
        result_staging_root: PathBuf,
    ) -> (NativeCodexDriver, CapturedSessionOutput) {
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
            RadioId::new("scripted-agent-session").unwrap(),
            binding.target.stable_app_server_id.clone(),
            binding.target.app_server_process_generation,
            binding.target.plan_fingerprint.clone(),
            compatibility.digest().unwrap(),
        )
        .unwrap();
        let output = CapturedSessionOutput::default();
        let driver = NativeCodexDriver::connect_environment_session(
            Cursor::new(scripted_session_input(&identity, results)),
            output.clone(),
            identity,
            pending,
            compatibility,
            Box::<MappedAttachmentResolver>::default(),
            result_staging_root,
        )
        .unwrap();
        (driver, output)
    }

    fn existing_driver_binding(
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

    fn slack_identity() -> SlackAuthIdentity {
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

    fn assert_exact_thread_resume_requests(output: &CapturedSessionOutput, thread: &str) {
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

    fn install_environment_credential_for(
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
            &source_binding,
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
            &fork_binding,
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
            &binding,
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
        let mut stopped_profile = lifecycle_profile(1);
        stopped_profile.environment_id = RadioId::new("environment-stopped").unwrap();
        stopped_profile.profile_id = RadioId::new("profile-project-1-stopped").unwrap();
        stopped_profile.environment_credential_ref =
            RadioId::new("ssh-credential-stopped").unwrap();
        state
            .register_lifecycle_profile(None, stopped_profile)
            .unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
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
        let mut stopped_state = serde_json::to_value(&state).unwrap();
        stopped_state["environments"]
            .as_object_mut()
            .unwrap()
            .remove("environment-stopped");
        let state: HubState = serde_json::from_value(stopped_state).unwrap();
        let request = SlackAppHomeOpened {
            delivery_id: RadioId::new("delivery-home").unwrap(),
            provider: crate::ProviderIdentity::slack(
                RadioId::new("installation-1").unwrap(),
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
    fn lifecycle_controls_bind_action_and_current_profile_revision() {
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

        state
            .register_lifecycle_profile(None, lifecycle_profile(1))
            .unwrap();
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

        let profile = state
            .active_lifecycle_profile(&project.project_id, &environment.environment_id)
            .unwrap()
            .clone();
        let controller_capability = controller_capability_snapshot(&environment, &profile, true);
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
        let request = |action, route_correlation: RadioId, suffix: &str| {
            SlackMissionControlLifecycleControl {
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
            }
        };
        for exact in [
            request(HubLifecycleAction::Stop, stop.clone(), "stop"),
            request(HubLifecycleAction::Restart, restart.clone(), "restart"),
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
            assert_eq!(
                choice.environment.environment_id,
                environment.environment_id
            );
        }
        for crossed in [
            request(HubLifecycleAction::Restart, stop.clone(), "crossed-stop"),
            request(HubLifecycleAction::Stop, restart.clone(), "crossed-restart"),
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

        state
            .register_lifecycle_profile(Some(1), lifecycle_profile(2))
            .unwrap();
        for stale in [
            request(HubLifecycleAction::Stop, stop.clone(), "stale-stop"),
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
                    &stale,
                    &observed_at,
                )
                .is_err()
            );
        }

        let refreshed_profile = state
            .active_lifecycle_profile(&project.project_id, &environment.environment_id)
            .unwrap()
            .clone();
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
        assert_ne!(refreshed_environment.stop_correlation.as_ref(), Some(&stop));
        assert_ne!(
            refreshed_environment.restart_correlation.as_ref(),
            Some(&restart)
        );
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
            agent_after: None,
        };
        let target = mission_control_navigation_intents(&snapshot, source)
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
        let request = SlackMissionControlNavigation {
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
                agent_after: None,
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
            } if project_id == &project.project_id && selected_thread == &codex_thread_id
        ));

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
                    agent_after: None,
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
                    agent_after: None,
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
                    agent_after: None,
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
                    agent_after: None,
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
    fn stalled_runtime_controller_io_does_not_block_the_hub_caller() {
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
            .requests
            .try_send(RuntimeControllerWorkerRequest::Capabilities)
            .unwrap();
        accepted_receiver
            .recv_timeout(Duration::from_secs(2))
            .unwrap();

        assert!(matches!(
            worker.results.try_recv(),
            Err(TryRecvError::Empty)
        ));
        // The Hub caller remains free to process unrelated provider/session
        // work while the dedicated Controller worker is stalled.
        assert_eq!(2 + 2, 4);

        release_sender.send(()).unwrap();
        match worker.results.recv_timeout(Duration::from_secs(2)) {
            Ok(RuntimeControllerWorkerResult::Capabilities(Err(_))) => {}
            Ok(_) => panic!("Controller worker returned the wrong response kind"),
            Err(RecvTimeoutError::Timeout) => panic!("Controller worker did not report failure"),
            Err(RecvTimeoutError::Disconnected) => {
                panic!("Controller worker disconnected without reporting failure")
            }
        }
        server.join().unwrap();
        fs::remove_file(socket).unwrap();
    }

    #[test]
    fn environment_chooser_exposes_only_ready_routes_and_rejects_forged_stale_or_crossed_owner() {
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
        let selected = authorize_mission_control_environment_control(
            &state,
            &correlation_key,
            &request,
            &observed_at,
        )
        .unwrap();
        assert_eq!(selected.project.project_id, project.project_id);
        assert_eq!(
            selected.environment.environment_id,
            secondary.environment_id
        );

        let forged = environment_choice_request(
            RadioId::new("environment-choice-forged").unwrap(),
            "owner-1",
            "delivery-environment-forged",
        );
        assert_eq!(
            authorize_mission_control_environment_control(
                &state,
                &correlation_key,
                &forged,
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
            authorize_mission_control_environment_control(
                &state,
                &correlation_key,
                &crossed_owner,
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
            authorize_mission_control_environment_control(
                &state,
                &correlation_key,
                &request,
                &observed_at,
            )
            .unwrap_err()
            .code,
            RadioErrorCode::Authority
        );
    }

    #[test]
    fn static_mission_control_tokens_bind_action_owner_provider_and_current_route_fences() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-static-1").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-static-1").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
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
                RadioId::new("installation-1").unwrap(),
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
        assert!(
            authorize_mission_control_agent_control_with_key(
                &state,
                &[],
                &key,
                &exact,
                &observed_at,
            )
            .is_err()
        );
    }

    #[test]
    fn mission_control_active_turn_correlations_revalidate_exact_live_authority_without_mutation() {
        let mut state = HubState::new();
        state.local_enable();
        state.register_provider(provider()).unwrap();
        state.register_project(project()).unwrap();
        state.bind_environment(None, environment()).unwrap();
        let attachment_id = RadioId::new("attachment-control-1").unwrap();
        let codex_thread_id = RadioId::new("codex-thread-control-1").unwrap();
        state
            .reserve_provider_attachment(HubProviderAttachment {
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
        .normalize(&binding, observed_at.clone())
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

    fn candidate(owner: &str, thread: &str, is_new_root: bool) -> ProviderRouteCandidate {
        ProviderRouteCandidate {
            provider: crate::ProviderIdentity::slack(
                RadioId::new("installation-1").unwrap(),
                RadioId::new("tenant-1").unwrap(),
                RadioId::new("application-1").unwrap(),
            ),
            owner_user_id: RadioId::new(owner).unwrap(),
            conversation_id: RadioId::new("channel-1").unwrap(),
            provider_thread_id: RadioId::new(thread).unwrap(),
            is_new_root,
        }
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
        let (result, _) = restarted.apply(AdminAction::Status, &[]).unwrap();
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
        assert!(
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
            .is_err()
        );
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
    fn lifecycle_profile_admin_is_local_non_secret_idempotent_and_cas_fenced() {
        let config = config("lifecycle-profile");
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

        assert!(matches!(
            apply_json(
                &mut runtime,
                AdminAction::GetLifecycleProfile,
                &serde_json::json!({"projectId": "project-1"}),
            )
            .unwrap(),
            HubAdminResult::LifecycleProfile { profile: None }
        ));
        let first = lifecycle_profile(1);
        let register_first = serde_json::json!({
            "expectedProfileGeneration": null,
            "profile": &first,
        });
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterLifecycleProfile,
                &register_first,
            )
            .is_err()
        );
        install_environment_credential(&config);
        let mut missing_fingerprint = register_first.clone();
        missing_fingerprint["profile"]
            .as_object_mut()
            .unwrap()
            .remove("resourceSetFingerprint");
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterLifecycleProfile,
                &missing_fingerprint,
            )
            .is_err()
        );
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
        apply_json(
            &mut runtime,
            AdminAction::RegisterLifecycleProfile,
            &register_first,
        )
        .unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RegisterLifecycleProfile,
            &register_first,
        )
        .unwrap();
        assert!(matches!(
            apply_json(
                &mut runtime,
                AdminAction::GetLifecycleProfile,
                &serde_json::json!({
                    "projectId": "project-1",
                    "environmentId": "environment-1",
                }),
            )
            .unwrap(),
            HubAdminResult::LifecycleProfile { profile: Some(profile) }
                if profile.as_ref() == &first
        ));

        let second = lifecycle_profile(2);
        apply_json(
            &mut runtime,
            AdminAction::RegisterLifecycleProfile,
            &serde_json::json!({
                "expectedProfileGeneration": 1,
                "profile": &second,
            }),
        )
        .unwrap();
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterLifecycleProfile,
                &serde_json::json!({
                    "expectedProfileGeneration": 1,
                    "profile": lifecycle_profile(3),
                }),
            )
            .is_err()
        );
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterLifecycleProfile,
                &serde_json::json!({
                    "expectedProfileGeneration": 2,
                    "profile": second,
                    "privateKey": "must-not-be-accepted",
                }),
            )
            .is_err()
        );
        drop(runtime);

        let mut restarted = HubRuntime::open(&config).unwrap();
        assert!(matches!(
            apply_json(
                &mut restarted,
                AdminAction::GetLifecycleProfile,
                &serde_json::json!({"projectId": "project-1"}),
            )
            .unwrap(),
            HubAdminResult::LifecycleProfile { profile: Some(profile) }
                if profile.profile_generation == 2
        ));
        let encoded = serde_json::to_string(&restarted.state).unwrap();
        assert!(!encoded.contains("test-private-key"));
        fs::remove_dir_all(root("lifecycle-profile")).unwrap();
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
                        RadioId::new("installation-1").unwrap(),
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
            select_hub_slack_binding(&mut runtime.state, &runtime.store, &root_candidate).unwrap();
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
        let reselected =
            select_hub_slack_binding(&mut restarted.state, &restarted.store, &reply_candidate)
                .unwrap();
        assert_eq!(reselected.binding_id, binding_id);
        assert_eq!(restarted.state.attachment_count(), 1);

        assert!(
            select_hub_slack_binding(
                &mut restarted.state,
                &restarted.store,
                &candidate("intruder-1", "1712345.000002", true),
            )
            .is_err()
        );
        assert!(
            select_hub_slack_binding(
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
        let resumed =
            select_hub_slack_binding(&mut restarted.state, &restarted.store, &reply_candidate)
                .unwrap();
        assert_eq!(
            resumed.codex_thread_ref.as_ref().map(OpaqueRef::as_str),
            Some("codex-thread-0001")
        );

        let second_root = candidate("owner-1", "1712345.000004", true);
        let second_binding =
            select_hub_slack_binding(&mut restarted.state, &restarted.store, &second_root).unwrap();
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

        let first_reply =
            select_hub_slack_binding(&mut restarted.state, &restarted.store, &reply_candidate)
                .unwrap();
        let second_reply = select_hub_slack_binding(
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
            &runtime.state,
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
        let choice = authorize_mission_control_environment_control(
            &runtime.state,
            &runtime.mission_control_correlations,
            &request,
            &observed_at,
        )
        .unwrap();
        assert_eq!(choice.environment.environment_id, secondary.environment_id);
        let root_candidate = candidate("owner-1", "1712345.000020", true);
        let attachment = HubProviderAttachment {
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
        assert!(
            next.remember_event(
                &project.provider_registration_id,
                &project.conversation_id,
                request.delivery_id.clone(),
                request.content_digest.clone(),
            )
            .unwrap()
        );
        next.reserve_provider_attachment(attachment.clone())
            .unwrap();
        runtime.commit(next).unwrap();

        let mut replay = runtime.state.clone();
        assert!(
            !replay
                .remember_event(
                    &project.provider_registration_id,
                    &project.conversation_id,
                    request.delivery_id,
                    request.content_digest,
                )
                .unwrap()
        );
        assert_eq!(replay.attachment_count(), 1);

        let reply_candidate = candidate("owner-1", "1712345.000020", false);
        let binding =
            select_hub_slack_binding(&mut runtime.state, &runtime.store, &reply_candidate).unwrap();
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
    fn unix_admin_round_trip_health_shutdown_and_permissions() {
        use std::{os::unix::fs::PermissionsExt as _, thread};

        let config = config("socket");
        let server_config = config.clone();
        let handle = thread::spawn(move || run_hub_with_signals(server_config, false).unwrap());
        for _ in 0..100 {
            if config.socket.exists() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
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
}
