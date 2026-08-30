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
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
#[cfg(unix)]
use spacesuit_agent_session::{AgentSessionIdentity, Identifier, decode_strict_json};
#[cfg(unix)]
use spacesuit_core::configuration::Digest;
#[cfg(unix)]
use spacesuit_core::runtime_control::{RuntimeControllerOutcome, RuntimeControllerReceipt};
#[cfg(unix)]
use zeroize::{Zeroize, Zeroizing};

#[cfg(unix)]
use crate::mission_control::{
    MissionControlEnvironment, MissionControlEnvironmentState, MissionControlProject,
    MissionControlSnapshot, MissionControlThreadCounts, MissionControlThreadState,
    render_slack_app_home,
};
#[cfg(unix)]
use crate::{
    AcquiredAttachment, AttachmentAcquisition, BoundedText, ContentKeyStore, ControllerLease,
    ControllerRole, DEFAULT_RUNTIME_CONTROLLER_CONTROL_SOCKET, EncryptedSpool, HubAttachmentTarget,
    HubLifecycleAction, HubLifecycleJob, HubLifecycleResult, HubProjectRoute,
    HubProviderAttachment, HubProviderRegistration, HubSshCredentialStore, HubState, HubStateStore,
    LocalBindingTarget, MAX_HUB_LIFECYCLE_CYCLES, MAX_QUEUED_JOBS, MappedAttachmentResolver,
    NativeCodexDriver, NotificationHint, OpaqueRef, OutboundPresentation,
    PendingDriverRouteBinding, ProjectNotificationPolicy, ProviderConversation,
    ProviderDeliveryReceipt, ProviderIdentity, ProviderOutboundEnvelope, ProviderPoll,
    ProviderReconciliation, ProviderRouteCandidate, ProviderWatermark, RadioBinding,
    RadioController, RadioCore, RadioErrorCode, RadioProviderPort, RadioService, RadioServiceStep,
    RadioStateStore, RadioTimestamp, ResultArtifactSource, RuntimeControllerClient,
    RuntimeControllerClientError, RuntimeControllerClientErrorCode, SlackAppHomeOpened,
    SlackConnection, SlackCredentials, SlackHubLifecycleDelivery, SlackReceive, SlackRouteReceive,
    SlackTransport, ThreadLifecycle,
};
use crate::{HubEnvironmentRoute, HubLifecycleProfile, RadioError, RadioId};

#[cfg(unix)]
const MAX_ADMIN_HEADER_BYTES: usize = 512;
pub const MAX_HUB_ADMIN_BODY_BYTES: usize = 16 * 1024;
#[cfg(unix)]
const MAX_ADMIN_RESPONSE_BYTES: usize = 16 * 1024;
#[cfg(unix)]
const ADMIN_IO_TIMEOUT: Duration = Duration::from_secs(2);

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
    GetLaunchProfile,
    RegisterProvider,
    RegisterProjectChannel,
    RegisterLaunchProfile,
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
            "get-launch-profile" => Ok(Self::GetLaunchProfile),
            "register-provider" => Ok(Self::RegisterProvider),
            "register-project-channel" => Ok(Self::RegisterProjectChannel),
            "register-launch-profile" => Ok(Self::RegisterLaunchProfile),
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
            Self::GetLaunchProfile => "get-launch-profile",
            Self::RegisterProvider => "register-provider",
            Self::RegisterProjectChannel => "register-project-channel",
            Self::RegisterLaunchProfile => "register-launch-profile",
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
                | Self::GetLaunchProfile
                | Self::RegisterProvider
                | Self::RegisterProjectChannel
                | Self::RegisterLaunchProfile
                | Self::SetProjectNotificationPolicy
                | Self::DetachProjectChannel
                | Self::RegisterEnvironment
                | Self::SetDefaultEnvironment
        )
    }

    const fn reconfigures_live_runtime(self) -> bool {
        !matches!(
            self,
            Self::Status | Self::Shutdown | Self::GetEnvironment | Self::GetLaunchProfile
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
    Lifecycle {
        project: HubProjectRoute,
        delivery: SlackHubLifecycleDelivery,
    },
    Routed {
        binding: RadioBinding,
    },
    ControllerInteraction {
        binding: RadioBinding,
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
    pub fn route_once(
        &self,
        observed_at: RadioTimestamp,
        state: &mut HubState,
        store: &HubStateStore,
    ) -> Result<HubSlackPumpStep, RadioError> {
        let received = self.shared.borrow_mut().connection.receive_routable()?;
        let routed = match received {
            SlackRouteReceive::Idle => return Ok(HubSlackPumpStep::Idle),
            SlackRouteReceive::Disconnect => return Ok(HubSlackPumpStep::Disconnected),
            SlackRouteReceive::AppHomeOpened(request) => {
                return Ok(HubSlackPumpStep::AppHomeOpened { request });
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
    binding_for_attachment(
        state,
        &registration.provider_registration_id,
        candidate,
        &attachment,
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
fn binding_for_attachment(
    state: &HubState,
    provider_registration_id: &RadioId,
    candidate: &ProviderRouteCandidate,
    attachment: &HubProviderAttachment,
) -> Result<RadioBinding, RadioError> {
    binding_for_attachment_with_readiness(
        state,
        provider_registration_id,
        candidate,
        attachment,
        true,
    )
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
    let (codex_thread_ref, writer_fence) = match &attachment.target {
        HubAttachmentTarget::Reserved {
            environment_route_generation,
        } if *environment_route_generation == environment.route_generation => (None, 1),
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
                thread.writer_fence,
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
        ControllerLease::new(ControllerRole::Radio, writer_fence)?,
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
                        core.last_thread_fork(),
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
            binding.lease.fence,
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
            MissionControlThreadState::Attention
        } else if core.active_turn().is_some() {
            MissionControlThreadState::Working
        } else {
            MissionControlThreadState::Idle
        }
    }

    fn mission_control_last_update(&self) -> Option<&RadioTimestamp> {
        self.service.controller().core().last_reconciled_at()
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
            self.service.controller().core().last_thread_fork(),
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
    last_thread_fork: Option<(&OpaqueRef, &OpaqueRef)>,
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
                || route.writer_fence != binding.lease.fence
                || thread_generation < route.thread_generation
            {
                return Err(radio_error(
                    RadioErrorCode::Conflict,
                    false,
                    "persisted Radio thread generation or writer fence is crossed",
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
                binding.lease.fence,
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
        let Some((source_thread_ref, fork_thread_ref)) = last_thread_fork else {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Hub attachment changed Codex thread identity",
            ));
        };
        if codex_thread_id.as_str() != source_thread_ref.as_str() || thread_ref != fork_thread_ref {
            return Err(radio_error(
                RadioErrorCode::Conflict,
                false,
                "Hub attachment does not match the durable Codex fork transition",
            ));
        }
        let fork_thread_id = RadioId::new(fork_thread_ref.as_str().to_owned())?;
        let mut next = state.clone();
        next.reattach_forked_thread(
            provider_attachment_id,
            codex_thread_id,
            &fork_thread_id,
            thread_generation,
            binding.lease.fence,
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
        binding.lease.fence,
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
struct HubLiveSlack {
    provider_registration_id: RadioId,
    router: HubSlackRouter,
    runtime_controller: RuntimeControllerClient,
    services: BTreeMap<RadioId, HubRadioService>,
    retry_after: BTreeMap<RadioId, Instant>,
    lifecycle_retry_after: BTreeMap<RadioId, Instant>,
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
        Ok(Some(Self {
            provider_registration_id,
            router,
            runtime_controller,
            services: BTreeMap::new(),
            retry_after: BTreeMap::new(),
            lifecycle_retry_after: BTreeMap::new(),
        }))
    }

    fn step(&mut self, runtime: &mut HubRuntime, config: &HubConfig) -> Result<(), RadioError> {
        let observed_at = current_radio_timestamp()?;
        self.drive_one_lifecycle(runtime, config, observed_at.clone())?;
        self.ensure_persisted_services(runtime, config);
        let routed =
            self.router
                .route_once(observed_at.clone(), &mut runtime.state, &runtime.store)?;
        match routed {
            HubSlackPumpStep::Disconnected => self.router.reconnect()?,
            HubSlackPumpStep::AppHomeOpened { request } => {
                match authorize_slack_app_home(
                    &runtime.state,
                    &self.provider_registration_id,
                    &request,
                ) {
                    Ok(()) => {
                        let snapshot = mission_control_snapshot(
                            &runtime.state,
                            &self.services,
                            &self.provider_registration_id,
                            &request.owner_user_id,
                        );
                        let view = render_slack_app_home(&snapshot)?;
                        self.router.publish_app_home(&request, &view)?;
                    }
                    Err(error) if !error.retryable => {
                        self.router.reject_app_home(&request)?;
                    }
                    Err(error) => return Err(error),
                }
            }
            HubSlackPumpStep::Routed { binding }
            | HubSlackPumpStep::ControllerInteraction { binding } => {
                self.ensure_service(runtime, config, binding);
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
                let job = new_hub_lifecycle_job(&project, profile, &delivery);
                let job_id = job.job_id.clone();
                let mut next = runtime.state.clone();
                let accepted = match next.accept_lifecycle_job(job) {
                    Ok(accepted) => accepted,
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
                if accepted {
                    runtime.commit(next)?;
                    harden_state_files(runtime.store.root()).map_err(|_| {
                        radio_error(
                            RadioErrorCode::Storage,
                            true,
                            "Hub lifecycle ingress permissions could not be restricted",
                        )
                    })?;
                }
                self.router.acknowledge(&delivery.delivery_id)?;
                self.drive_lifecycle_job(runtime, config, &job_id, observed_at.clone())?;
            }
            HubSlackPumpStep::Idle | HubSlackPumpStep::PermanentlyRejected { .. } => {}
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
            }
        }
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
        let envelope = lifecycle_rejection_presentation(state, project, delivery, message)?;
        match self.router.present_lifecycle(&envelope, observed_at, None) {
            Ok(_) => self.router.acknowledge(&delivery.delivery_id),
            Err(error) if error.retryable => Err(error),
            Err(_) => self.router.acknowledge(&delivery.delivery_id),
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
                    outcome: RuntimeControllerOutcome::Launched
                        | RuntimeControllerOutcome::Restarted,
                    receipt: Some(_),
                    recovery_complete: true,
                })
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
        if job.controller_cycles == 0
            && runtime.state.environment(&job.environment_id).is_some()
            && !self.environment_quiescent(
                &runtime.state,
                &config.state_root,
                &job.environment_id,
            )?
        {
            let mut next = runtime.state.clone();
            next.reject_lifecycle_while_busy(&job.job_id)?;
            runtime.commit(next)?;
            return Ok(());
        }
        if runtime.state.environment(&job.environment_id).is_some() {
            if runtime.state.environment_ready(&job.environment_id) {
                let mut next = runtime.state.clone();
                next.set_environment_ready(&job.project_id, &job.environment_id, false)?;
                runtime.commit(next)?;
            }
            self.suspend_environment_services(&runtime.state, &job.environment_id);
        }
        if job.controller_cycles >= MAX_HUB_LIFECYCLE_CYCLES {
            return persist_lifecycle_result(
                runtime,
                job,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Unavailable,
                },
            );
        }
        let mut next = runtime.state.clone();
        next.record_lifecycle_controller_cycle(&job.job_id)?;
        runtime.commit(next)?;

        let current = runtime
            .state
            .lifecycle_job(&job.job_id)
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub lifecycle job disappeared",
                )
            })?;
        let observed_generation = if current.action != HubLifecycleAction::Launch
            && current.expected_environment_generation.is_none()
        {
            match self.runtime_controller.request(current.observe_request()?) {
                Ok(receipt) if receipt.outcome == RuntimeControllerOutcome::Observed => {
                    receipt.environment_generation
                }
                Ok(receipt) => {
                    return self.persist_lifecycle_receipt(runtime, &current, receipt);
                }
                Err(error) => {
                    return self.persist_lifecycle_client_error(runtime, &current, error);
                }
            }
        } else {
            current.expected_environment_generation
        };
        if current.action != HubLifecycleAction::Launch && observed_generation.is_none() {
            return persist_lifecycle_result(
                runtime,
                &current,
                HubLifecycleResult::ClientFailure {
                    failure: RuntimeControllerClientErrorCode::Rejected,
                },
            );
        }

        let mut next = runtime.state.clone();
        if let Some(generation) = observed_generation {
            next.prepare_lifecycle_generation(&current.job_id, generation)?;
        }
        runtime.commit(next)?;
        self.suspend_environment_services(&runtime.state, &current.environment_id);
        let current = runtime
            .state
            .lifecycle_job(&job.job_id)
            .cloned()
            .ok_or_else(|| {
                radio_error(
                    RadioErrorCode::Binding,
                    false,
                    "Hub lifecycle job disappeared",
                )
            })?;
        match self.runtime_controller.request(current.mutation_request()?) {
            Ok(receipt) => self.persist_lifecycle_receipt(runtime, &current, receipt),
            Err(error) => self.persist_lifecycle_client_error(runtime, &current, error),
        }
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
            return Ok(());
        }
        persist_lifecycle_result(
            runtime,
            job,
            HubLifecycleResult::Controller {
                outcome: receipt.outcome,
                receipt: Some(receipt),
                recovery_complete: false,
            },
        )
    }

    fn persist_lifecycle_client_error(
        &mut self,
        runtime: &mut HubRuntime,
        job: &HubLifecycleJob,
        error: RuntimeControllerClientError,
    ) -> Result<(), RadioError> {
        if error.retryable && job.controller_cycles < MAX_HUB_LIFECYCLE_CYCLES {
            return Ok(());
        }
        persist_lifecycle_result(
            runtime,
            job,
            HubLifecycleResult::ClientFailure {
                failure: error.code,
            },
        )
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
    delivery: &SlackHubLifecycleDelivery,
) -> HubLifecycleJob {
    HubLifecycleJob {
        job_id: delivery.job_id.clone(),
        project_id: project.project_id.clone(),
        provider_thread_id: delivery.provider_thread_id.clone(),
        content_digest: delivery.content_digest.clone(),
        action: delivery.action,
        runtime_id: profile.runtime_id.clone(),
        environment_id: profile.environment_id.clone(),
        profile_generation: profile.profile_generation,
        expected_environment_generation: None,
        controller_cycles: 0,
        result: None,
        delivery_attempts: 0,
        delivery_unknown: false,
        provider_message_id: None,
    }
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
            outcome,
            receipt,
            recovery_complete,
        }) => match (outcome, receipt.as_ref()) {
            (RuntimeControllerOutcome::Launched, Some(_)) if *recovery_complete => (format!(
                "Environment `{}` compute launched and its agent session is ready.",
                job.environment_id
            ), true),
            (RuntimeControllerOutcome::StoppedRetained, Some(_)) => (format!(
                "Environment `{}` compute stopped; workspace and Codex state were retained.",
                job.environment_id
            ), true),
            (RuntimeControllerOutcome::Restarted, Some(_)) if *recovery_complete => (format!(
                "Environment `{}` compute restarted and its agent session is ready.",
                job.environment_id
            ), true),
            (RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted, Some(_)) => {
                return Err(radio_error(
                    RadioErrorCode::InvalidState,
                    true,
                    "lifecycle recovery is not complete",
                ));
            }
            (
                RuntimeControllerOutcome::Observed
                | RuntimeControllerOutcome::Failed
                | RuntimeControllerOutcome::Uncertain,
                Some(_),
            ) => (format!(
                "Environment `{}` lifecycle operation failed.",
                job.environment_id
            ), false),
            (_, None) => (
                "This retained lifecycle result predates recoverable session receipts; reconnect locally before retrying remote lifecycle control.".to_owned(),
                false,
            ),
        },
        Some(HubLifecycleResult::ClientFailure {
            failure: RuntimeControllerClientErrorCode::Rejected,
        }) => (format!(
            "The lifecycle change for environment `{}` was rejected. Finish or interrupt active work, verify the environment is registered, then retry.",
            job.environment_id
        ), false),
        Some(HubLifecycleResult::ClientFailure { .. }) => (format!(
            "Remote lifecycle control for environment `{}` is unavailable.",
            job.environment_id
        ), false),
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
fn mission_control_snapshot(
    state: &HubState,
    services: &BTreeMap<RadioId, HubRadioService>,
    provider_registration_id: &RadioId,
    owner_user_id: &RadioId,
) -> MissionControlSnapshot {
    let projects = state
        .project_routes()
        .filter(|project| {
            &project.provider_registration_id == provider_registration_id
                && project.authorized_principals.contains(owner_user_id)
        })
        .map(|project| {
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
                .map(|environment_id| {
                    let stopped = state
                        .lifecycle_jobs()
                        .filter(|job| job.environment_id == environment_id)
                        .last()
                        .is_some_and(|job| {
                            matches!(
                                job.result.as_ref(),
                                Some(HubLifecycleResult::Controller {
                                    outcome: RuntimeControllerOutcome::StoppedRetained,
                                    ..
                                })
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
                    MissionControlEnvironment {
                        is_default: project.default_environment_id.as_ref()
                            == Some(&environment_id),
                        environment_id,
                        state: environment_state,
                    }
                })
                .collect::<Vec<_>>();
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
            for thread in state
                .thread_routes()
                .filter(|thread| thread.project_id == project.project_id)
            {
                threads.record(
                    services
                        .get(&thread.driver_route_id)
                        .map_or(MissionControlThreadState::Unavailable, |service| {
                            service.mission_control_state()
                        }),
                );
            }
            MissionControlProject {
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
            }
        })
        .collect();
    MissionControlSnapshot {
        radio_enabled: state.mode().enabled(),
        projects,
    }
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
        core.last_thread_fork(),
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
fn live_retry_delay(error: &RadioError) -> Duration {
    Duration::from_secs(if error.retryable { 5 } else { 30 })
}

#[cfg(unix)]
struct HubRuntime {
    state: HubState,
    store: HubStateStore,
    state_root: PathBuf,
    secrets: HubSecretStore,
    ssh_credentials: HubSshCredentialStore,
}

#[cfg(unix)]
impl HubRuntime {
    fn open(config: &HubConfig) -> Result<Self, HubRuntimeError> {
        ensure_private_directory(&config.state_root)?;
        ensure_private_directory(&config.secrets_root)?;
        let store = HubStateStore::open(&config.state_root)?;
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
        Ok(Self {
            state,
            store,
            state_root: config.state_root.clone(),
            secrets: HubSecretStore(config.secrets_root.clone()),
            ssh_credentials,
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
        if matches!(action, AdminAction::GetLaunchProfile) {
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
            AdminAction::RegisterLaunchProfile => {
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
            | AdminAction::GetLaunchProfile => {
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
    for name in ["hub-state.json", "hub-state.lock"] {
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
    use spacesuit_core::configuration::Digest;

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

    fn lifecycle_profile(generation: u64) -> HubLifecycleProfile {
        HubLifecycleProfile {
            project_id: RadioId::new("project-1").unwrap(),
            runtime_id: RadioId::new("local-runtime").unwrap(),
            profile_id: RadioId::new("profile-project-1").unwrap(),
            profile_generation: generation,
            environment_id: RadioId::new("environment-1").unwrap(),
            plan_fingerprint: Digest::of_text(&format!("lifecycle-plan-{generation}")),
            resource_set_fingerprint: Digest::of_text(&format!("lifecycle-resources-{generation}")),
            environment_credential_ref: RadioId::new("ssh-credential-1").unwrap(),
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
            .bind_thread(
                RadioId::new("project-1").unwrap(),
                RadioId::new("environment-1").unwrap(),
                RadioId::new("codex-thread-1").unwrap(),
                RadioId::new("attachment-1").unwrap(),
                None,
                1,
                1,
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
        authorize_slack_app_home(&state, &provider_id, &request).unwrap();

        let snapshot = mission_control_snapshot(
            &state,
            &BTreeMap::new(),
            &provider_id,
            &request.owner_user_id,
        );
        assert!(snapshot.radio_enabled);
        assert_eq!(snapshot.projects.len(), 1);
        assert_eq!(snapshot.projects[0].environment_count, 2);
        assert_eq!(snapshot.projects[0].live_session_count, 0);
        assert_eq!(snapshot.projects[0].threads.unavailable, 1);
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
        restarted.apply(AdminAction::Enable, &[]).unwrap();
        let status = restarted.status().unwrap();
        assert!(status.enabled && !status.panic_locked);
        fs::write(config.state_root.join("hub-state.json"), b"corrupt").unwrap();
        assert!(restarted.status().is_err());
        fs::remove_dir_all(root("restart")).unwrap();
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
    fn launch_profile_admin_is_local_non_secret_idempotent_and_cas_fenced() {
        let config = config("launch-profile");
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
                AdminAction::GetLaunchProfile,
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
                AdminAction::RegisterLaunchProfile,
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
                AdminAction::RegisterLaunchProfile,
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
            AdminAction::RegisterLaunchProfile,
            &register_first,
        )
        .unwrap();
        apply_json(
            &mut runtime,
            AdminAction::RegisterLaunchProfile,
            &register_first,
        )
        .unwrap();
        assert!(matches!(
            apply_json(
                &mut runtime,
                AdminAction::GetLaunchProfile,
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
            AdminAction::RegisterLaunchProfile,
            &serde_json::json!({
                "expectedProfileGeneration": 1,
                "profile": &second,
            }),
        )
        .unwrap();
        assert!(
            apply_json(
                &mut runtime,
                AdminAction::RegisterLaunchProfile,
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
                AdminAction::RegisterLaunchProfile,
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
                AdminAction::GetLaunchProfile,
                &serde_json::json!({"projectId": "project-1"}),
            )
            .unwrap(),
            HubAdminResult::LifecycleProfile { profile: Some(profile) }
                if profile.profile_generation == 2
        ));
        let encoded = serde_json::to_string(&restarted.state).unwrap();
        assert!(!encoded.contains("test-private-key"));
        fs::remove_dir_all(root("launch-profile")).unwrap();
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
            None,
        )
        .unwrap();
        assert_eq!(restarted.state.thread_count(), 1);
        finalize_hub_thread(
            &mut restarted.state,
            &restarted.store,
            &binding_id,
            &thread_bound,
            2,
            None,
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
            None,
        )
        .unwrap();
        assert!(
            finalize_hub_thread(
                &mut restarted.state,
                &restarted.store,
                &binding_id,
                &thread_bound,
                1,
                None,
            )
            .is_err()
        );
        let mut crossed_fence = thread_bound.clone();
        crossed_fence.lease = ControllerLease::new(ControllerRole::Radio, 2).unwrap();
        assert!(
            finalize_hub_thread(
                &mut restarted.state,
                &restarted.store,
                &binding_id,
                &crossed_fence,
                2,
                None,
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
            None,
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
                    thread_bound.lease.fence,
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
