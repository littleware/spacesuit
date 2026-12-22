use crate::provider_requests::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    fs::{self, OpenOptions},
    io::{Read, Seek, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use spacesuit_core::configuration::Digest;
use tungstenite::{Message, WebSocket, client::IntoClientRequest, stream::MaybeTlsStream};
use zeroize::{Zeroize, Zeroizing};

use crate::contract::{ProviderRouteCandidate, QuestionAnswer};
use crate::mission_control::{
    MissionControlCreationField, MissionControlCreationPage, MissionControlCreationTaskPage,
    MissionControlCreationView, ProviderCreationMode, ProviderCreationSelection,
    ProviderCreationSource,
};
use crate::slack::{
    MISSION_CONTROL_ANSWER_ACTION_ID, MISSION_CONTROL_ENVIRONMENT_ACTION_ID,
    MISSION_CONTROL_INTERRUPT_ACTION_ID, MISSION_CONTROL_LIFECYCLE_ACTION_ID,
    MISSION_CONTROL_MORE_ACTION_ID, MISSION_CONTROL_MORE_ARCHIVE, MISSION_CONTROL_MORE_FORK,
    MISSION_CONTROL_MORE_MODELS, MISSION_CONTROL_NAVIGATION_ACTION_ID,
    MISSION_CONTROL_NEW_PROJECT_TASK_ACTION_ID, MISSION_CONTROL_NEW_TASK_ACTION_ID,
    MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID, MISSION_CONTROL_REVIEW_ACTION_ID,
    MISSION_CONTROL_STATUS_ACTION_ID, MISSION_CONTROL_STEER_ACTION_ID,
};
#[cfg(unix)]
use crate::slack_render::validate_slack_app_home;
use crate::{
    APP_TOKEN_SCOPES, AcquiredAttachment, ActionKind, ActionSource, ApprovalDecision,
    AttachmentAcquisition, AttachmentDestination, BOT_TOKEN_SCOPES, BoundedText,
    HubLifecycleAction, InboundAction, MediaClass, NotificationHint, OpaqueRef,
    OutboundPresentation, ProviderAttachmentIntent, ProviderAttachmentMetadata,
    ProviderConversation, ProviderInboundEnvelope, ProviderInteractiveQuestion,
    ProviderOutboundEnvelope, ProviderQuestionResponseMode, ProviderRoute, RadioError,
    RadioErrorCode, RadioId, RadioTimestamp, RemotePrincipal, ResultArtifactSource, SlackEventKind,
    escape_slack_text, parse_slack_attachment_text, parse_slack_hub_lifecycle,
    parse_slack_hub_resume, parse_slack_message,
};
#[cfg(any(unix, test))]
use crate::{ProviderHistoryItem, ProviderReconciliation, ProviderWatermark};

const SLACK_API_ROOT: &str = "https://slack.com/api";
const MAX_SLACK_FRAME_BYTES: usize = 1024 * 1024;
const MAX_SLACK_MESSAGE_CHARACTERS: usize = 39_000;
const MAX_SLACK_MARKDOWN_BLOCK_CHARACTERS: usize = 12_000;
const MAX_SLACK_BLOCK_TEXT_CHARACTERS: usize = 3_000;
// Bound the full descriptive preview in Unicode scalars before Slack escaping.
const MAX_QUESTION_PREVIEW_CHARACTERS: usize = 1_500;
const MAX_SLACK_RETRY_AFTER_SECONDS: u64 = 3_600;
const SOCKET_READ_TIMEOUT: Duration = Duration::from_millis(250);
#[cfg(unix)]
const SLACK_HISTORY_PAGE_LIMIT: usize = 200;
#[cfg(any(unix, test))]
const EXPIRED_HISTORY_CURSOR: &str = "Slack history cursor expired";
#[cfg(unix)]
const HISTORY_WALK_STALLED: &str = "Slack history pagination did not advance";
#[cfg(unix)]
const HISTORY_BODY_TOO_LARGE: &str = "Slack history page exceeds its byte budget";

#[cfg(unix)]
/// Used only to cross sparse provider pages at the same durable boundary.
#[derive(Default)]
pub(crate) struct SlackHistoryWalk {
    cursor: Option<String>,
    seen_cursors: BTreeSet<String>,
    anchor: Option<Value>,
    oldest: Option<RadioId>,
    // Some bounded Slack responses contain the newest slice first. Only
    // timestamps are retained while dividing such a range into ordered reads.
    subrange_ends: Vec<jiff::Timestamp>,
    scanned_through: Option<jiff::Timestamp>,
}

#[cfg(unix)]
impl SlackHistoryWalk {
    fn reset_page(&mut self, anchor: &RadioId) {
        self.oldest = Some(anchor.clone());
        self.cursor = None;
        self.seen_cursors.clear();
        self.anchor = None;
    }

    fn split_before_newer_page(
        &mut self,
        anchor: &RadioId,
        start: jiff::Timestamp,
        end: jiff::Timestamp,
        earliest: jiff::Timestamp,
    ) -> Result<(), RadioError> {
        let lower = self
            .scanned_through
            .unwrap_or(start)
            .max(start)
            .as_microsecond();
        let upper = end.as_microsecond();
        // Try the first actual reply once. A quiet thread often fits in two
        // reads. Halving subsequent subdivisions bounds the stack by the
        // width of a Slack timestamp, independent of the number of replies.
        let split = if self.subrange_ends.is_empty()
            && earliest.as_microsecond() > lower
            && earliest.as_microsecond() < upper
        {
            earliest.as_microsecond()
        } else {
            lower.midpoint(upper)
        };
        if split <= lower || split >= upper {
            return Err(malformed_provider(
                "Slack returned an inconsistent full time range",
            ));
        }
        self.subrange_ends.push(
            jiff::Timestamp::from_microsecond(split)
                .map_err(|_| malformed_provider("invalid Slack history range"))?,
        );
        self.reset_page(anchor);
        Ok(())
    }
}

const APPROVE_ACTION_ID: &str = "spacesuit_radio_approve";
const DENY_ACTION_ID: &str = "spacesuit_radio_deny";
const APPROVAL_MODAL_CALLBACK_ID: &str = "spacesuit_radio_approval_modal";
const APPROVAL_INPUT_BLOCK_ID: &str = "spacesuit_radio_approval_decision";
const APPROVAL_INPUT_ACTION_ID: &str = "spacesuit_radio_approval_choice";
const QUESTION_ACTION_ID: &str = "spacesuit_radio_questions";
const QUESTION_MODAL_CALLBACK_ID: &str = "spacesuit_radio_question_modal";
const QUESTION_INPUT_ACTION_ID: &str = "spacesuit_radio_question_answer";
const QUESTION_BLOCK_PREFIX: &str = "spacesuit_radio_question_";
const STEER_ACTION_ID: &str = "spacesuit_radio_steer";
const INTERRUPT_ACTION_ID: &str = "spacesuit_radio_interrupt";
const MODEL_SELECT_ACTION_ID: &str = "spacesuit_radio_model_select";
const EFFORT_SELECT_ACTION_ID: &str = "spacesuit_radio_effort_select";
const STEER_MODAL_CALLBACK_ID: &str = "spacesuit_radio_steer_modal";
const STEER_INPUT_BLOCK_ID: &str = "spacesuit_radio_steer_input";
const STEER_INPUT_ACTION_ID: &str = "spacesuit_radio_steer_text";
const MISSION_CONTROL_STEER_MODAL_CALLBACK_ID: &str = "spacesuit_radio_mission_control_steer_modal";
const MAX_STEER_MODAL_CHARACTERS: usize = 3_000;
const MAX_SLACK_ACTION_VALUE_CHARACTERS: usize = 2_000;
const MAX_SLACK_OPTION_VALUE_CHARACTERS: usize = 150;
const MAX_SLACK_MODAL_METADATA_CHARACTERS: usize = 3_000;
const MAX_SLACK_MODAL_LABEL_CHARACTERS: usize = 2_000;
const MAX_SLACK_OPTION_TEXT_CHARACTERS: usize = 75;
const MAX_SLACK_STATIC_SELECT_OPTIONS: usize = 100;
const SETTINGS_MODAL_CALLBACK_ID: &str = "spacesuit_radio_settings";
const SETTINGS_MODEL_ACTION_ID: &str = "spacesuit_radio_settings_model";
const SETTINGS_EFFORT_ACTION_ID: &str = "spacesuit_radio_settings_effort";
const SETTINGS_PREVIOUS_PAGE_ACTION_ID: &str = "spacesuit_radio_settings_previous";
const SETTINGS_NEXT_PAGE_ACTION_ID: &str = "spacesuit_radio_settings_next";
const SETTINGS_REFRESH_ACTION_ID: &str = "spacesuit_radio_settings_refresh";
const MAX_SETTINGS_METADATA_BYTES: usize = 115;
const MAX_SETTINGS_VIEW_HASH_BYTES: usize = 256;
const NEW_TASK_MODAL_CALLBACK_ID: &str = "spacesuit_radio_new_task_modal";
const NEW_TASK_PROJECT_BLOCK_ID: &str = "new_task_project";
const NEW_TASK_PROJECT_ACTION_ID: &str = "spacesuit_radio_new_task_project";
const NEW_TASK_MODE_BLOCK_ID: &str = "new_task_mode";
const NEW_TASK_MODE_ACTION_ID: &str = "spacesuit_radio_new_task_mode";
const NEW_TASK_TARGET_BLOCK_ID: &str = "new_task_target";
const NEW_TASK_TARGET_ACTION_ID: &str = "spacesuit_radio_new_task_target";
const NEW_TASK_SESSION_BLOCK_ID: &str = "new_task_session";
const NEW_TASK_SESSION_ACTION_ID: &str = "spacesuit_radio_new_task_session";
const NEW_TASK_SOURCE_BLOCK_ID: &str = "new_task_source";
const NEW_TASK_SOURCE_ACTION_ID: &str = "spacesuit_radio_new_task_source";
const NEW_TASK_BRANCH_BLOCK_ID: &str = "new_task_branch";
const NEW_TASK_BRANCH_ACTION_ID: &str = "spacesuit_radio_new_task_branch";
const NEW_TASK_PR_BLOCK_ID: &str = "new_task_pr";
const NEW_TASK_PR_ACTION_ID: &str = "spacesuit_radio_new_task_pr";
const NEW_TASK_PROJECT_PREVIOUS_ACTION_ID: &str = "spacesuit_radio_new_task_projects_previous";
const NEW_TASK_PROJECT_NEXT_ACTION_ID: &str = "spacesuit_radio_new_task_projects_next";
const NEW_TASK_TARGET_PREVIOUS_ACTION_ID: &str = "spacesuit_radio_new_task_targets_previous";
const NEW_TASK_TARGET_NEXT_ACTION_ID: &str = "spacesuit_radio_new_task_targets_next";
const NEW_TASK_SHARED_PREVIOUS_ACTION_ID: &str = "spacesuit_radio_new_task_shared_previous";
const NEW_TASK_SHARED_NEXT_ACTION_ID: &str = "spacesuit_radio_new_task_shared_next";
const NEW_TASK_REFRESH_ACTION_ID: &str = "spacesuit_radio_new_task_refresh";
const MAX_NEW_TASK_METADATA_BYTES: usize = 112;
const MAX_SLACK_QUESTION_ANSWER_CHARACTERS: usize = 3_000;
#[cfg(any(target_os = "windows", target_os = "macos"))]
const APP_TOKEN_SERVICE: &str = "dev.spacesuit.radio-slack-app-token";
#[cfg(any(target_os = "windows", target_os = "macos"))]
const BOT_TOKEN_SERVICE: &str = "dev.spacesuit.radio-slack-bot-token";

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackSteerModalMetadata {
    correlation: String,
    conversation_id: RadioId,
    provider_thread_id: RadioId,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackMissionControlSteerMetadata {
    interaction_correlation_ref: OpaqueRef,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SlackNewTaskViewRef {
    pub view_id: RadioId,
    pub hash: String,
    /// Bounded native input coordinates, used only for submission errors.
    pub input_blocks: Vec<String>,
}

#[derive(Clone, Eq, PartialEq)]
pub(crate) enum SlackNewTaskAction {
    Open {
        context: ProviderCreationContext,
        trigger_id: Zeroizing<String>,
    },
    Change {
        view: SlackNewTaskViewRef,
        selection: ProviderCreationSelection,
    },
    Refresh {
        view: SlackNewTaskViewRef,
        selection: ProviderCreationSelection,
    },
    Page {
        view: SlackNewTaskViewRef,
        selection: ProviderCreationSelection,
        page_correlation: RadioId,
    },
    Submit {
        view: SlackNewTaskViewRef,
        selection: ProviderCreationSelection,
    },
    Close {
        view_id: RadioId,
    },
}

#[derive(Clone, Eq, PartialEq)]
pub struct SlackNewTaskRequest {
    pub(crate) delivery_id: RadioId,
    pub(crate) provider: crate::ProviderIdentity,
    pub(crate) owner_user_id: RadioId,
    pub(crate) launcher_correlation: RadioId,
    pub(crate) action: SlackNewTaskAction,
}

impl fmt::Debug for SlackNewTaskRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = match self.action {
            SlackNewTaskAction::Open { .. } => "Open",
            SlackNewTaskAction::Change { .. } => "Change",
            SlackNewTaskAction::Refresh { .. } => "Refresh",
            SlackNewTaskAction::Page { .. } => "Page",
            SlackNewTaskAction::Submit { .. } => "Submit",
            SlackNewTaskAction::Close { .. } => "Close",
        };
        formatter
            .debug_struct("SlackNewTaskRequest")
            .field("action", &action)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackNewTaskMetadata {
    launcher_correlation: RadioId,
}

#[derive(Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SlackSettingsMetadata {
    pub route_correlation: RadioId,
    pub page: u8,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SlackModalRef {
    pub view_id: RadioId,
    pub hash: String,
}

#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Eq, PartialEq)]
pub struct SlackSettingsRequest {
    pub(crate) delivery_id: RadioId,
    pub(crate) provider: crate::ProviderIdentity,
    pub(crate) owner_user_id: RadioId,
    pub(crate) metadata: SlackSettingsMetadata,
    pub(crate) action: SlackSettingsAction,
}

#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Eq, PartialEq)]
pub(crate) enum SlackSettingsAction {
    Open {
        trigger_id: Zeroizing<String>,
    },
    Select {
        view: SlackModalRef,
        action_kind: ActionKind,
        choice: RadioId,
        job_id: RadioId,
        message_id: RadioId,
        provider_timestamp: RadioTimestamp,
        content_digest: Digest,
    },
    Page {
        view: SlackModalRef,
        page: u8,
    },
    Refresh {
        view: SlackModalRef,
    },
    Close {
        view_id: RadioId,
    },
}

impl fmt::Debug for SlackSettingsRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let action = match self.action {
            SlackSettingsAction::Open { .. } => "Open",
            SlackSettingsAction::Select { .. } => "Select",
            SlackSettingsAction::Page { .. } => "Page",
            SlackSettingsAction::Refresh { .. } => "Refresh",
            SlackSettingsAction::Close { .. } => "Close",
        };
        formatter
            .debug_struct("SlackSettingsRequest")
            .field("action", &action)
            .finish_non_exhaustive()
    }
}

#[cfg(any(unix, test))]
impl SlackSettingsRequest {
    pub(crate) fn selection_envelope(
        &self,
        binding: &ProviderRoute,
        resolved_action: InboundAction,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        let SlackSettingsAction::Select {
            action_kind,
            job_id,
            message_id,
            provider_timestamp,
            content_digest,
            ..
        } = &self.action
        else {
            return Err(interaction_error(
                "Slack Settings request is not a selection",
            ));
        };
        if resolved_action.kind() != *action_kind
            || !matches!(action_kind, ActionKind::SetModel | ActionKind::SetEffort)
        {
            return Err(interaction_error(
                "Slack Settings selection changed its authorized target",
            ));
        }
        SlackMissionControlAgentControl {
            delivery_id: self.delivery_id.clone(),
            job_id: job_id.clone(),
            message_id: message_id.clone(),
            provider_timestamp: Some(provider_timestamp.clone()),
            provider: self.provider.clone(),
            owner_user_id: self.owner_user_id.clone(),
            route_correlation: Some(self.metadata.route_correlation.clone()),
            action: SlackMissionControlAgentAction::Dispatch(resolved_action),
            content_digest: content_digest.clone(),
        }
        .normalize(binding, received_at)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackQuestionLauncherPayload {
    correlation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    questions: Vec<ProviderInteractiveQuestion>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackQuestionModalMetadata {
    correlation: String,
    conversation_id: RadioId,
    provider_thread_id: RadioId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    choices_digest: Option<Digest>,
    questions: Vec<SlackQuestionAnswerSchema>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackApprovalModalMetadata {
    correlation: String,
    conversation_id: RadioId,
    provider_thread_id: RadioId,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SlackQuestionAnswerSchema {
    question_id: RadioId,
    response_mode: ProviderQuestionResponseMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<BoundedText>>,
    #[serde(default, skip_serializing_if = "is_false")]
    allow_other: bool,
}

fn is_false(value: &bool) -> bool {
    !value
}

pub struct SlackCredentials {
    app_token: Zeroizing<String>,
    bot_token: Zeroizing<String>,
}

impl SlackCredentials {
    pub fn new(app_token: String, bot_token: String) -> Result<Self, RadioError> {
        validate_token(&app_token, "xapp-")?;
        validate_token(&bot_token, "xoxb-")?;
        Ok(Self {
            app_token: Zeroizing::new(app_token),
            bot_token: Zeroizing::new(bot_token),
        })
    }
}

impl fmt::Debug for SlackCredentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SlackCredentials")
            .field("app_token", &"[REDACTED]")
            .field("bot_token", &"[REDACTED]")
            .finish()
    }
}

fn validate_token(value: &str, prefix: &str) -> Result<(), RadioError> {
    if !(16..=4096).contains(&value.len())
        || !value.starts_with(prefix)
        || value.chars().any(char::is_whitespace)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack credential has an invalid type or shape",
        ));
    }
    Ok(())
}

pub trait SlackCredentialStore {
    fn load(&self) -> Result<Option<SlackCredentials>, RadioError>;
    fn store(&self, credentials: &SlackCredentials) -> Result<(), RadioError>;
    fn delete(&self) -> Result<(), RadioError>;
}

pub struct OsSlackCredentialStore {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    app_entry: keyring_core::Entry,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    bot_entry: keyring_core::Entry,
}

impl OsSlackCredentialStore {
    pub fn new(app_handle: &RadioId, bot_handle: &RadioId) -> Result<Self, RadioError> {
        if app_handle == bot_handle {
            return Err(provider_error(
                RadioErrorCode::ProviderUnauthorized,
                false,
                "Slack app and bot credential handles must be distinct",
            ));
        }
        #[cfg(target_os = "windows")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = windows_native_keyring_store::Store::new().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Windows Credential Manager is unavailable",
                )
            })?;
            let app_entry = store
                .build(APP_TOKEN_SERVICE, app_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            let bot_entry = store
                .build(BOT_TOKEN_SERVICE, bot_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            Ok(Self {
                app_entry,
                bot_entry,
            })
        }
        #[cfg(target_os = "macos")]
        {
            use keyring_core::api::CredentialStoreApi as _;
            let store = apple_native_keyring_store::keychain::Store::new().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "macOS Keychain is unavailable",
                )
            })?;
            let app_entry = store
                .build(APP_TOKEN_SERVICE, app_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            let bot_entry = store
                .build(BOT_TOKEN_SERVICE, bot_handle.as_str(), None)
                .map_err(|_| credential_store_error())?;
            Ok(Self {
                app_entry,
                bot_entry,
            })
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = (app_handle, bot_handle);
            Err(provider_error(
                RadioErrorCode::Unsupported,
                false,
                "native Slack credential storage is unavailable on this host",
            ))
        }
    }
}

impl SlackCredentialStore for OsSlackCredentialStore {
    fn load(&self) -> Result<Option<SlackCredentials>, RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let mut app = match self.app_entry.get_secret() {
                Ok(value) => value,
                Err(keyring_core::Error::NoEntry) => return Ok(None),
                Err(_) => return Err(credential_store_error()),
            };
            let mut bot = match self.bot_entry.get_secret() {
                Ok(value) => value,
                Err(keyring_core::Error::NoEntry) => {
                    app.zeroize();
                    return Ok(None);
                }
                Err(_) => {
                    app.zeroize();
                    return Err(credential_store_error());
                }
            };
            let app_text = std::str::from_utf8(&app)
                .map(str::to_owned)
                .map_err(|_| credential_store_error());
            let bot_text = std::str::from_utf8(&bot)
                .map(str::to_owned)
                .map_err(|_| credential_store_error());
            app.zeroize();
            bot.zeroize();
            Ok(Some(SlackCredentials::new(app_text?, bot_text?)?))
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(credential_store_error())
        }
    }

    fn store(&self, credentials: &SlackCredentials) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            self.app_entry
                .set_secret(credentials.app_token.as_bytes())
                .map_err(|_| credential_store_error())?;
            if self
                .bot_entry
                .set_secret(credentials.bot_token.as_bytes())
                .is_err()
            {
                let _ = self.app_entry.delete_credential();
                return Err(credential_store_error());
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            let _ = credentials;
            Err(credential_store_error())
        }
    }

    fn delete(&self) -> Result<(), RadioError> {
        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            for entry in [&self.app_entry, &self.bot_entry] {
                match entry.delete_credential() {
                    Ok(()) | Err(keyring_core::Error::NoEntry) => {}
                    Err(_) => return Err(credential_store_error()),
                }
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Err(credential_store_error())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlackAuthIdentity {
    pub team_id: RadioId,
    pub bot_user_id: RadioId,
    pub bot_id: RadioId,
}

#[derive(Clone)]
pub struct SlackTransport {
    stopping: Arc<AtomicBool>,
    agent: ureq::Agent,
    file_agent: ureq::Agent,
    credentials: std::sync::Arc<SlackCredentials>,
    reply_cooldown: Option<crate::store::SlackReplyCooldown>,
    #[cfg(test)]
    test_api_root: Option<String>,
}

pub struct SlackConnection {
    transport: SlackTransport,
    socket: SlackSocket,
    identity: SlackAuthIdentity,
    application_id: Option<RadioId>,
    accepted_capabilities: Option<crate::AcceptedProviderCapabilities>,
    // Upper end of Slack's HTTP Date second, advanced with monotonic time.
    provider_clock: Option<(jiff::Timestamp, Instant)>,
}

struct SlackApiResponse {
    server_date: Option<jiff::Timestamp>,
    value: Value,
    granted_scopes: BTreeSet<String>,
    retry_after_seconds: Option<u64>,
}

pub enum SlackReceive {
    Delivery(Box<ProviderInboundEnvelope>),
    AttachmentIntent(Box<ProviderAttachmentIntent>),
    QuestionLauncher {
        delivery_id: RadioId,
        trigger_id: Zeroizing<String>,
        interaction_correlation_ref: OpaqueRef,
    },
    PermanentlyRejected(RadioId),
    Idle,
    Disconnect,
}

/// One transient Slack delivery paired with only the bounded facts needed to
/// select an authorized Radio binding.
pub struct SlackRoutableDelivery {
    candidate: ProviderRouteCandidate,
    delivery: SlackSocketDelivery,
}

#[cfg(any(unix, test))]
pub(crate) const SLACK_CREATION_READY_TEXT: &str = "Ready — reply in this thread with your first message to start the task. To set up Codex Remote for this environment, mention @Spacesuit with /remote pair here. Reuse this environment for more tasks on the same Remote connection.";

#[cfg(any(unix, test))]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SlackCreationReadyUpdate {
    Confirmed(RadioTimestamp),
    Rejected { retryable: bool },
}

/// A Hub-owned lifecycle control normalized after project/principal
/// authorization and before any environment or Codex-thread route is selected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlackHubLifecycleDelivery {
    pub delivery_id: RadioId,
    pub job_id: RadioId,
    pub provider_thread_id: RadioId,
    pub principal_id: RadioId,
    pub is_new_root: bool,
    pub expected_environment_generation: Option<u64>,
    pub expected_app_server_process_generation: Option<u64>,
    pub controller_capability_revision: Option<Digest>,
    pub content_digest: Digest,
    pub action: HubLifecycleAction,
    pub environment_id: Option<RadioId>,
}

/// A route-neutral request to attach one Slack root to one exact existing Codex
/// thread. A reply is accepted only after a signed environment choice durably
/// reserved that root. It contains no prompt and never enters the Radio queue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlackHubResumeDelivery {
    pub delivery_id: RadioId,
    pub provider_thread_id: RadioId,
    pub principal_id: RadioId,
    pub is_new_root: bool,
    pub codex_thread_id: RadioId,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg(any(unix, test))]
pub struct SlackRemotePairDelivery {
    pub delivery_id: RadioId,
    pub message_id: RadioId,
    pub new_device: bool,
}

/// One App Home agent-card control after Socket Mode authentication and before
/// the Hub selects its exact persisted attachment route.
pub struct SlackMissionControlAgentControl {
    pub delivery_id: RadioId,
    pub job_id: RadioId,
    pub message_id: RadioId,
    pub provider_timestamp: Option<RadioTimestamp>,
    pub provider: crate::ProviderIdentity,
    pub owner_user_id: RadioId,
    /// Opaque Hub-authored route authority for static controls. Active-turn
    /// Steer/Interrupt continue to use their existing one-use correlations.
    pub route_correlation: Option<RadioId>,
    pub action: SlackMissionControlAgentAction,
    pub content_digest: Digest,
}

struct AuthenticatedAppHomeAction<'a> {
    action: &'a Value,
    provider: crate::ProviderIdentity,
    owner_user_id: RadioId,
}

pub enum SlackMissionControlAgentAction {
    Dispatch(InboundAction),
    OpenSteer {
        trigger_id: Zeroizing<String>,
        interaction_correlation_ref: OpaqueRef,
    },
    OpenQuestion {
        trigger_id: Zeroizing<String>,
        interaction_correlation_ref: OpaqueRef,
    },
    OpenApproval {
        trigger_id: Zeroizing<String>,
        interaction_correlation_ref: OpaqueRef,
    },
}

impl SlackMissionControlAgentAction {
    pub(crate) fn interaction_correlation_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::Dispatch(action) => action.interaction_correlation_ref(),
            Self::OpenSteer {
                interaction_correlation_ref,
                ..
            }
            | Self::OpenQuestion {
                interaction_correlation_ref,
                ..
            }
            | Self::OpenApproval {
                interaction_correlation_ref,
                ..
            } => Some(interaction_correlation_ref),
        }
    }

    #[cfg(any(unix, test))]
    pub(crate) fn pending_owner_interaction(
        &self,
    ) -> Option<(&OpaqueRef, crate::state::PendingOwnerRequestKind)> {
        use crate::state::PendingOwnerRequestKind;
        match self {
            Self::OpenQuestion {
                interaction_correlation_ref,
                ..
            }
            | Self::Dispatch(InboundAction::RequestUserInputResponse {
                interaction_correlation_ref,
                ..
            }) => Some((
                interaction_correlation_ref,
                PendingOwnerRequestKind::Question,
            )),
            Self::OpenApproval {
                interaction_correlation_ref,
                ..
            }
            | Self::Dispatch(InboundAction::InnerApprovalResponse {
                interaction_correlation_ref,
                ..
            }) => Some((
                interaction_correlation_ref,
                PendingOwnerRequestKind::Approval,
            )),
            _ => None,
        }
    }
}

impl SlackMissionControlAgentControl {
    fn validate_binding(&self, binding: &ProviderRoute) -> Result<(), RadioError> {
        if self.provider != binding.provider || self.owner_user_id != binding.owner_user_id {
            return Err(interaction_error(
                "Slack Mission Control action does not match its authorized route",
            ));
        }
        Ok(())
    }

    pub fn normalize(
        self,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        self.validate_binding(binding)?;
        let SlackMissionControlAgentAction::Dispatch(action) = self.action else {
            return Err(interaction_error(
                "Slack Mission Control launcher cannot enter the Radio queue",
            ));
        };
        if action.interaction_correlation_ref().is_some() {
            if self.route_correlation.is_some() {
                return Err(interaction_error(
                    "Slack Mission Control correlated action contains raw route authority",
                ));
            }
        } else if self.route_correlation.is_none() {
            return Err(interaction_error(
                "Slack Mission Control action does not match its authorized route",
            ));
        }
        let correlation_id = stable_slack_id("correlation", &[self.job_id.as_str()])?;
        ProviderInboundEnvelope::new_correlated(
            self.job_id,
            self.delivery_id,
            self.message_id,
            correlation_id,
            received_at.clone(),
            self.provider_timestamp.unwrap_or(received_at),
            RemotePrincipal::owner(binding.provider.clone(), self.owner_user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            action,
            self.content_digest,
            self.route_correlation
                .map(|value| OpaqueRef::new(value.as_str()))
                .transpose()?,
        )
    }
}

impl SlackRoutableDelivery {
    #[cfg(unix)]
    pub(crate) fn collaboration_message(&self) -> Result<(RadioId, RadioId), RadioError> {
        let event = self
            .delivery
            .payload
            .get("event")
            .ok_or_else(|| malformed_provider("companion message is missing"))?;
        if self.delivery.kind != SlackSocketPayloadKind::EventsApi
            || event.get("type").and_then(Value::as_str) != Some("message")
            || event.get("subtype").is_some()
            || event.get("bot_id").is_some()
            || event.get("app_id").is_some()
            || event.get("files").is_some()
            || event.get("user").and_then(Value::as_str)
                != Some(self.candidate.owner_user_id.as_str())
        {
            return Err(malformed_provider(
                "companion input must be ordinary owner text",
            ));
        }
        let text = event
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("companion text is missing"))?;
        let text = crate::collaboration_provider::unescape(text);
        if text.is_empty()
            || text.len() > spacesuit_collaboration_protocol::communication::MAX_TEXT
            || text.contains('\0')
        {
            return Err(malformed_provider("companion text exceeds its bound"));
        }
        let timestamp = json_id(event, "/ts")?;
        Ok((
            stable_slack_id(
                "event",
                &[
                    self.candidate.conversation_id.as_str(),
                    self.candidate.provider_thread_id.as_str(),
                    timestamp.as_str(),
                ],
            )?,
            timestamp,
        ))
    }
    #[cfg(unix)]
    pub(crate) fn input_timestamp(&self) -> Result<Option<RadioTimestamp>, RadioError> {
        if self.delivery.kind != SlackSocketPayloadKind::EventsApi {
            return Ok(None);
        }
        slack_timestamp(&json_id(&self.delivery.payload, "/event/ts")?).map(Some)
    }
    #[must_use]
    pub const fn candidate(&self) -> &ProviderRouteCandidate {
        &self.candidate
    }

    #[must_use]
    pub const fn delivery_id(&self) -> &RadioId {
        &self.delivery.delivery_id
    }
}

pub enum SlackRouteReceive {
    Delivery(SlackRoutableDelivery),
    AppHomeOpened(ProviderHomeOpened),
    NewTask(SlackNewTaskRequest),
    MissionControlLifecycleControl(ProviderLifecycleControl),
    MissionControlNavigation(ProviderNavigationRequest),
    MissionControlNotificationPolicy(ProviderNotificationRequest),
    MissionControlAgentControl(SlackMissionControlAgentControl),
    Settings(SlackSettingsRequest),
    PermanentlyRejected(RadioId),
    Idle,
    Disconnect,
}

impl SlackTransport {
    pub(crate) fn use_reply_quota(&mut self, root: &std::path::Path, team: &str, app: &str) {
        self.reply_cooldown = Some(crate::store::SlackReplyCooldown::new(root, team, app));
    }

    fn admit_reply_read(&self, method: &str) -> Result<(), RadioError> {
        if method == "conversations.replies"
            && let Some(quota) = &self.reply_cooldown
        {
            let remaining = quota.remaining(None)?;
            if remaining > 0 {
                return Err(rate_limit_error(
                    "Slack requested a pause before reading replies",
                    Some(remaining),
                ));
            }
        }
        Ok(())
    }

    fn persist_reply_limit(&self, method: &str, error: &RadioError) -> Result<(), RadioError> {
        if method == "conversations.replies"
            && error.code == RadioErrorCode::ProviderRateLimit
            && let Some(quota) = &self.reply_cooldown
        {
            quota.remaining(Some(error.retry_after_seconds().unwrap_or(1)))?;
        }
        Ok(())
    }

    pub(crate) fn for_collaboration(credentials: SlackCredentials) -> Self {
        let mut transport = Self::new(credentials);
        transport.agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .max_redirects(0)
            .http_status_as_error(false)
            .build()
            .into();
        transport
    }

    /// Private adapter calls share ordinary Radio's authentication, bounded
    /// response decoding, scope checks and sanitized provider errors.
    pub(crate) fn collaboration_bot_request(
        &self,
        method: &'static str,
        body: &Value,
        timeout: Duration,
    ) -> Result<
        Value,
        (
            RadioError,
            spacesuit_collaboration_protocol::communication::Submission,
        ),
    > {
        use spacesuit_collaboration_protocol::communication::Submission;
        self.admit_reply_read(method)
            .map_err(|e| (e, Submission::NotSubmitted))?;
        let result =
            (|| {
                let response = self.call_raw_classified(
                    method,
                    &self.credentials.bot_token,
                    body,
                    Some(timeout.min(Duration::from_secs(5))),
                    if method == "conversations.replies" {
                        u64::MAX
                    } else {
                        86_400
                    },
                )?;
                ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)
                    .map_err(|error| (error, Submission::Possible))?;
                // Preserve successful native coordinates even when Slack warns about
                // metadata. The scoped adapter reports a confirmed partial publication.
                if response.value.get("ok").and_then(Value::as_bool) == Some(true) {
                    Ok(response.value)
                } else {
                    validate_api_response(method, response.value, response.retry_after_seconds)
                        .map_err(|error| {
                            let submission = match error.code {
                                RadioErrorCode::ProviderRateLimit => Submission::NotSubmitted,
                                RadioErrorCode::ProviderUnauthorized
                                | RadioErrorCode::Malformed => Submission::Rejected,
                                _ => Submission::Possible,
                            };
                            (error, submission)
                        })
                }
            })();
        if let Err((error, _)) = &result {
            self.persist_reply_limit(method, error)
                .map_err(|e| (e, Submission::NotSubmitted))?;
        }
        result
    }

    #[must_use]
    pub fn new(credentials: SlackCredentials) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build();
        Self {
            stopping: Arc::default(),
            agent: config.into(),
            file_agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(120)))
                .max_redirects(0)
                .http_status_as_error(false)
                .build()
                .into(),
            credentials: std::sync::Arc::new(credentials),
            reply_cooldown: None,
            #[cfg(test)]
            test_api_root: None,
        }
    }

    pub fn probe_bot(&self) -> Result<SlackAuthIdentity, RadioError> {
        self.probe_bot_with_clock().map(|(identity, _)| identity)
    }

    fn probe_bot_with_clock(
        &self,
    ) -> Result<(SlackAuthIdentity, (jiff::Timestamp, Instant)), RadioError> {
        let started = Instant::now();
        let response = self.call_bot("auth.test", &json!({}))?;
        ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)?;
        let date = response
            .server_date
            .ok_or_else(|| malformed_provider("Slack authentication has no valid server time"))?;
        Ok((
            SlackAuthIdentity {
                team_id: json_id(&response.value, "/team_id")?,
                bot_user_id: json_id(&response.value, "/user_id")?,
                bot_id: json_id(&response.value, "/bot_id")?,
            },
            (date, started),
        ))
    }

    #[cfg(unix)]
    pub(crate) fn with_shutdown(mut self, stopping: Arc<AtomicBool>) -> Self {
        self.stopping = stopping;
        self
    }

    pub fn connect_socket(&self) -> Result<SlackSocket, RadioError> {
        let response = self.call_app("apps.connections.open", &json!({}))?;
        ensure_scope_equality(&response.granted_scopes, &APP_TOKEN_SCOPES)?;
        socket_from_open_response(&response.value, &self.stopping)
    }

    pub fn connect(self) -> Result<SlackConnection, RadioError> {
        let (identity, clock) = self.probe_bot_with_clock()?;
        let app = self.call_app("apps.connections.open", &json!({}))?;
        ensure_scope_equality(&app.granted_scopes, &APP_TOKEN_SCOPES)?;
        let mut socket = socket_from_open_response(&app.value, &self.stopping)?;
        let application_id = authenticate_socket_application(&mut socket, &self.stopping)?;
        Ok(SlackConnection {
            transport: self,
            socket,
            identity,
            application_id: Some(application_id),
            accepted_capabilities: None,
            provider_clock: Some(clock),
        })
    }

    pub fn post_presentation(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
    ) -> Result<RadioId, RadioError> {
        self.post_presentation_with_owner_notification(envelope, artifacts, None, None)
    }

    pub(crate) fn post_presentation_with_owner_notification(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        notification_owner: Option<&RadioId>,
        notification_context: Option<(&str, &str)>,
    ) -> Result<RadioId, RadioError> {
        validate_result_artifact_set(envelope, artifacts)?;
        if let OutboundPresentation::QuestionClosed {
            provider_message_id,
        } = &envelope.presentation
        {
            let channel = &envelope.conversation.conversation_id;
            validate_permalink_coordinates(channel, provider_message_id)?;
            let edited = self.call_bot("chat.update", &json!({
                "channel": channel, "ts": provider_message_id, "text": "Question closed.", "blocks": []
            }))?;
            if json_id(&edited.value, "/channel")? != *channel
                || json_id(&edited.value, "/ts")? != *provider_message_id
            {
                return Err(provider_error(
                    RadioErrorCode::Identity,
                    false,
                    "Slack edited a different question card",
                ));
            }
            return Ok(provider_message_id.clone());
        }
        let requests = render_message_requests_with_owner_notification(
            envelope,
            notification_owner,
            notification_context,
        )?;
        post_reply_parts(
            &envelope.conversation,
            requests,
            artifacts,
            |method, body| self.call_bot(method, body).map(|response| response.value),
            |artifact| self.upload_result_artifact(artifact),
        )
    }

    fn open_steer_modal(
        &self,
        trigger_id: &str,
        correlation: &OpaqueRef,
        binding: &ProviderRoute,
    ) -> Result<(), RadioError> {
        self.call_bot(
            "views.open",
            &render_steer_modal_request(
                trigger_id,
                correlation,
                &binding.conversation_id,
                &binding.provider_thread_id,
            )?,
        )?;
        Ok(())
    }

    #[cfg(unix)]
    fn open_mission_control_steer_modal(
        &self,
        trigger_id: &str,
        interaction_correlation_ref: &OpaqueRef,
    ) -> Result<(), RadioError> {
        self.call_bot(
            "views.open",
            &render_mission_control_steer_modal_request(trigger_id, interaction_correlation_ref)?,
        )?;
        Ok(())
    }

    #[cfg(unix)]
    fn open_approval_modal(
        &self,
        trigger_id: &str,
        correlation: &OpaqueRef,
        text: &BoundedText,
        binding: &ProviderRoute,
    ) -> Result<(), RadioError> {
        self.call_bot(
            "views.open",
            &render_approval_modal_request(
                trigger_id,
                correlation,
                text,
                &binding.conversation_id,
                &binding.provider_thread_id,
            )?,
        )?;
        Ok(())
    }

    fn upload_result_artifact(
        &self,
        artifact: &ResultArtifactSource,
    ) -> Result<RadioId, RadioError> {
        let file = open_verified_result_artifact(artifact)?;
        let length = artifact.descriptor.byte_length.to_string();
        let upload = self.call_bot_form(
            "files.getUploadURLExternal",
            &[
                ("filename", artifact.descriptor.display_name.as_str()),
                ("length", length.as_str()),
            ],
        )?;
        let upload_url = upload
            .value
            .get("upload_url")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack omitted its result upload URL"))?;
        validate_slack_file_url(upload_url)?;
        let file_id = json_id(&upload.value, "/file_id")?;
        let response = self
            .file_agent
            .post(upload_url)
            .header("Content-Type", "application/octet-stream")
            .header(
                "Content-Length",
                artifact.descriptor.byte_length.to_string(),
            )
            .send(&file)
            .map_err(map_http_error)?;
        match response.status().as_u16() {
            200 => {}
            429 => {
                return Err(rate_limit_error(
                    "Slack rate-limited result upload",
                    retry_after_seconds(&response)?,
                ));
            }
            _ => {
                return Err(provider_error(
                    RadioErrorCode::ProviderDelivery,
                    true,
                    "Slack result upload failed",
                ));
            }
        }
        Ok(file_id)
    }

    fn download_attachment(
        &self,
        file: &Value,
        destination: &AttachmentDestination,
    ) -> Result<AcquiredAttachment, RadioError> {
        let declared_byte_length = file
            .get("size")
            .and_then(Value::as_u64)
            .ok_or_else(|| malformed_provider("Slack attachment has no byte length"))?;
        let mimetype = file
            .get("mimetype")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack attachment has no media type"))?;
        if declared_byte_length != destination.maximum_bytes {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment byte limit changed after acknowledgement",
            ));
        }
        if destination.final_path.exists() {
            let (content_digest, byte_length, media_class) = inspect_downloaded_file(
                &destination.final_path,
                destination.maximum_bytes,
                mimetype,
            )?;
            if byte_length != declared_byte_length {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "recovered Slack attachment length changed",
                ));
            }
            return Ok(AcquiredAttachment {
                attachment_id: destination.attachment_id.clone(),
                content_digest,
                byte_length,
                media_class,
                host_path: destination.final_path.clone(),
            });
        }
        remove_partial_file(&destination.partial_path)?;
        let result = (|| {
            let initial_url = file
                .get("url_private_download")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment has no download reference"))?;
            let mut url = Zeroizing::new(initial_url.to_owned());
            let mut redirects = 0_u8;
            let mut response = loop {
                validate_slack_file_url(url.as_str())?;
                let authorization =
                    Zeroizing::new(format!("Bearer {}", self.credentials.bot_token.as_str()));
                let response = self
                    .file_agent
                    .get(url.as_str())
                    .header("Authorization", authorization.as_str())
                    .call()
                    .map_err(map_http_error)?;
                if response.status().is_redirection() {
                    if redirects == 3 {
                        return Err(provider_error(
                            RadioErrorCode::ProviderAttachment,
                            false,
                            "Slack attachment exceeded its redirect bound",
                        ));
                    }
                    let location = response
                        .headers()
                        .get("location")
                        .and_then(|value| value.to_str().ok())
                        .ok_or_else(|| {
                            provider_error(
                                RadioErrorCode::ProviderAttachment,
                                false,
                                "Slack attachment redirect has no location",
                            )
                        })?;
                    validate_slack_file_url(location)?;
                    url = Zeroizing::new(location.to_owned());
                    redirects += 1;
                    continue;
                }
                break response;
            };
            match response.status().as_u16() {
                200 => {}
                401 | 403 => {
                    return Err(provider_error(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "Slack rejected attachment download authorization",
                    ));
                }
                429 => {
                    return Err(rate_limit_error(
                        "Slack rate-limited attachment acquisition",
                        retry_after_seconds(&response)?,
                    ));
                }
                _ => {
                    return Err(provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack attachment download failed",
                    ));
                }
            }
            if response
                .headers()
                .get("content-length")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .is_some_and(|length| length != declared_byte_length)
            {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment response length contradicts its intent",
                ));
            }
            let mut output = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&destination.partial_path)
                .map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "attachment partial target is not a new owned file",
                    )
                })?;
            let mut input = response.body_mut().as_reader();
            let mut hasher = Sha256::new();
            let mut prefix = Vec::with_capacity(512);
            let mut total = 0_u64;
            let mut buffer = [0_u8; 64 * 1024];
            loop {
                let count = input.read(&mut buffer).map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack attachment stream ended unexpectedly",
                    )
                })?;
                if count == 0 {
                    break;
                }
                total = total.checked_add(count as u64).ok_or_else(|| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment byte count overflowed",
                    )
                })?;
                if total > destination.maximum_bytes {
                    return Err(provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment exceeded its durable byte bound",
                    ));
                }
                if prefix.len() < 512 {
                    let remaining = 512 - prefix.len();
                    prefix.extend_from_slice(&buffer[..count.min(remaining)]);
                }
                hasher.update(&buffer[..count]);
                output.write_all(&buffer[..count]).map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderAttachment,
                        true,
                        "Slack attachment could not be staged on the host",
                    )
                })?;
            }
            if total != declared_byte_length {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment stream length contradicts its intent",
                ));
            }
            let media_class = classify_media(mimetype, &prefix)?;
            output.sync_all().map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderAttachment,
                    true,
                    "Slack attachment staging could not be synchronized",
                )
            })?;
            drop(output);
            set_attachment_read_only(&destination.partial_path)?;
            if destination.final_path.exists() {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment final target already exists",
                ));
            }
            fs::rename(&destination.partial_path, &destination.final_path).map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderAttachment,
                    true,
                    "Slack attachment staging could not be finalized",
                )
            })?;
            Ok(AcquiredAttachment {
                attachment_id: destination.attachment_id.clone(),
                content_digest: digest_from_sha256(hasher.finalize().as_slice())?,
                byte_length: total,
                media_class,
                host_path: destination.final_path.clone(),
            })
        })();
        if result.is_err() {
            let _ = remove_partial_file(&destination.partial_path);
        }
        result
    }

    fn call_app(&self, method: &'static str, body: &Value) -> Result<SlackApiResponse, RadioError> {
        self.call(method, &self.credentials.app_token, body)
    }

    fn call_bot(&self, method: &'static str, body: &Value) -> Result<SlackApiResponse, RadioError> {
        self.call(method, &self.credentials.bot_token, body)
    }

    fn call_bot_form(
        &self,
        method: &'static str,
        fields: &[(&str, &str)],
    ) -> Result<SlackApiResponse, RadioError> {
        self.call_bot_form_with_timeout(method, fields, None)
    }

    fn call_bot_form_with_timeout(
        &self,
        method: &'static str,
        fields: &[(&str, &str)],
        timeout: Option<Duration>,
    ) -> Result<SlackApiResponse, RadioError> {
        let authorization =
            Zeroizing::new(format!("Bearer {}", self.credentials.bot_token.as_str()));
        let url = format!("{SLACK_API_ROOT}/{method}");
        let mut request = self
            .agent
            .post(&url)
            .header("Authorization", authorization.as_str());
        if let Some(timeout) = timeout {
            request = request.config().timeout_global(Some(timeout)).build();
        }
        let mut response = request
            .send_form(fields.iter().copied())
            .map_err(map_http_error)?;
        validate_http_status(&response)?;
        let retry_after_seconds = retry_after_seconds(&response)?;
        let granted_scopes = response
            .headers()
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Slack did not report the token's granted scopes",
                )
            })
            .and_then(parse_scope_header)?;
        let value: Value = response
            .body_mut()
            .with_config()
            .limit(MAX_SLACK_FRAME_BYTES as u64)
            .read_json()
            .map_err(|_| malformed_provider("Slack API response is not bounded JSON"))?;
        Ok(SlackApiResponse {
            server_date: None,
            value: validate_api_response(method, value, retry_after_seconds)?,
            granted_scopes,
            retry_after_seconds,
        })
    }

    #[cfg(unix)]
    fn call_bot_history(
        &self,
        method: &'static str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        self.admit_reply_read(method)?;
        let result = (|| {
            let mut response = self.call_history_raw(method, &self.credentials.bot_token, body)?;
            ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)?;
            response.value =
                validate_history_api_response(response.value, response.retry_after_seconds)?;
            Ok(response)
        })();
        if let Err(error) = &result {
            self.persist_reply_limit(method, error)?;
        }
        result
    }

    #[cfg(unix)]
    fn call_history_raw(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let object = body
            .as_object()
            .ok_or_else(|| malformed_provider("Slack history request is not an object"))?;
        let required = |name| {
            object
                .get(name)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| malformed_provider("Slack history request is incomplete"))
        };
        let channel = required("channel")?;
        let thread = required("ts")?;
        let oldest = required("oldest")?;
        let inclusive = object
            .get("inclusive")
            .and_then(Value::as_bool)
            .ok_or_else(|| malformed_provider("Slack history request is incomplete"))?;
        let limit = object
            .get("limit")
            .and_then(Value::as_u64)
            .filter(|limit| *limit > 0 && *limit <= SLACK_HISTORY_PAGE_LIMIT as u64)
            .ok_or_else(|| malformed_provider("Slack history request limit is invalid"))?
            .to_string();
        let cursor = object.get("cursor").and_then(Value::as_str);
        let authorization = Zeroizing::new(format!("Bearer {token}"));
        let url = format!("{SLACK_API_ROOT}/{method}");
        #[cfg(test)]
        let url = self
            .test_api_root
            .as_ref()
            .map_or(url, |root| format!("{root}/{method}"));
        let mut request = self
            .agent
            .get(&url)
            .header("Authorization", authorization.as_str())
            .query("channel", channel)
            .query("ts", thread)
            .query("oldest", oldest)
            .query("inclusive", if inclusive { "true" } else { "false" })
            .query("limit", &limit);
        if let Some(latest) = object.get("latest").and_then(Value::as_str) {
            request = request.query("latest", latest);
        }
        if let Some(cursor) = cursor {
            request = request.query("cursor", cursor);
        }
        let mut response = request.call().map_err(map_http_error)?;
        let retry_after_seconds = parse_retry_after_with_limit(
            response
                .headers()
                .get("retry-after")
                .and_then(|header| header.to_str().ok()),
            u64::MAX,
        )?;
        validate_http_status_code(response.status().as_u16(), retry_after_seconds)?;
        let granted_scopes = response
            .headers()
            .get("x-oauth-scopes")
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| {
                provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "Slack did not report the token's granted scopes",
                )
            })
            .and_then(parse_scope_header)?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_SLACK_FRAME_BYTES as u64)
            .read_to_vec()
            .map_err(|error| match error {
                ureq::Error::BodyExceedsLimit(_) => malformed_provider(HISTORY_BODY_TOO_LARGE),
                _ => provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "Slack history page could not be read",
                ),
            })?;
        let value = serde_json::from_slice(&bytes)
            .map_err(|_| malformed_provider("Slack history response is not JSON"))?;
        Ok(SlackApiResponse {
            server_date: None,
            value,
            granted_scopes,
            retry_after_seconds,
        })
    }

    fn call(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        let mut response = self.call_raw(method, token, body)?;
        response.value =
            validate_api_response(method, response.value, response.retry_after_seconds)?;
        Ok(response)
    }

    fn call_raw(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
    ) -> Result<SlackApiResponse, RadioError> {
        self.call_raw_with_timeout(method, token, body, None)
    }

    fn call_raw_with_timeout(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
        timeout: Option<Duration>,
    ) -> Result<SlackApiResponse, RadioError> {
        self.call_raw_classified(method, token, body, timeout, MAX_SLACK_RETRY_AFTER_SECONDS)
            .map_err(|(error, _)| error)
    }

    fn call_raw_classified(
        &self,
        method: &'static str,
        token: &str,
        body: &Value,
        timeout: Option<Duration>,
        retry_maximum: u64,
    ) -> Result<
        SlackApiResponse,
        (
            RadioError,
            spacesuit_collaboration_protocol::communication::Submission,
        ),
    > {
        use spacesuit_collaboration_protocol::communication::Submission;
        let mut submission = Submission::NotSubmitted;
        let result = (|| {
            let authorization = Zeroizing::new(format!("Bearer {token}"));
            let url = format!("{SLACK_API_ROOT}/{method}");
            #[cfg(test)]
            let url = self
                .test_api_root
                .as_ref()
                .map_or(url, |root| format!("{root}/{method}"));
            let mut response = if matches!(
                method,
                "conversations.info"
                    | "conversations.list"
                    | "conversations.members"
                    | "conversations.history"
                    | "conversations.replies"
            ) {
                let fields = body
                    .as_object()
                    .ok_or_else(|| malformed_provider("Slack query request is not an object"))?;
                let mut request = self
                    .agent
                    .get(&url)
                    .header("Authorization", authorization.as_str());
                for (name, value) in fields {
                    let value = match value {
                        Value::String(value) => value.clone(),
                        Value::Bool(_) | Value::Number(_) => value.to_string(),
                        _ => {
                            return Err(malformed_provider(
                                "Slack query parameter is not a scalar",
                            ));
                        }
                    };
                    request = request.query(name, value);
                }
                if let Some(timeout) = timeout {
                    request = request.config().timeout_global(Some(timeout)).build();
                }
                submission = Submission::Possible;
                request.call()
            } else {
                let mut request = self
                    .agent
                    .post(&url)
                    .header("Authorization", authorization.as_str())
                    .header("Content-Type", "application/json; charset=utf-8");
                if let Some(timeout) = timeout {
                    request = request.config().timeout_global(Some(timeout)).build();
                }
                submission = Submission::Possible;
                request.send_json(body)
            }
            .map_err(map_http_error)?;
            submission = match response.status().as_u16() {
                401 | 403 => Submission::Rejected,
                429 => Submission::NotSubmitted,
                _ => Submission::Possible,
            };
            let retry_after_seconds = parse_retry_after_with_limit(
                response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok()),
                retry_maximum,
            )?;
            validate_http_status_code(response.status().as_u16(), retry_after_seconds)?;
            let granted_scopes = response
                .headers()
                .get("x-oauth-scopes")
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| {
                    provider_error(
                        RadioErrorCode::ProviderUnauthorized,
                        false,
                        "Slack did not report the token's granted scopes",
                    )
                })
                .and_then(parse_scope_header)?;
            let server_date = if method == "auth.test" {
                response
                    .headers()
                    .get("date")
                    .and_then(|header| header.to_str().ok())
                    .and_then(|date| jiff::fmt::rfc2822::parse(date).ok())
                    .map(|date| date.timestamp())
            } else {
                None
            };
            let value: Value = response
                .body_mut()
                .with_config()
                .limit(MAX_SLACK_FRAME_BYTES as u64)
                .read_json()
                .map_err(|_| malformed_provider("Slack API response is not bounded JSON"))?;
            Ok(SlackApiResponse {
                server_date,
                value,
                granted_scopes,
                retry_after_seconds,
            })
        })();
        result.map_err(|error| (error, submission))
    }
}

fn validate_slack_attachment_payload(
    intent: &ProviderAttachmentIntent,
    payload: &Value,
) -> Result<(), RadioError> {
    let event = payload
        .get("event")
        .and_then(Value::as_object)
        .ok_or_else(|| malformed_provider("Slack attachment payload has no event"))?;
    let files = event
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| malformed_provider("Slack attachment payload has no files"))?;
    if json_id(payload, "/api_app_id")? != intent.principal.provider.application_id
        || json_id(payload, "/team_id")? != intent.principal.provider.tenant_id
        || event.get("user").and_then(Value::as_str) != Some(intent.principal.user_id.as_str())
        || event.get("channel").and_then(Value::as_str)
            != Some(intent.conversation.conversation_id.as_str())
        || event.get("thread_ts").and_then(Value::as_str)
            != Some(intent.conversation.thread_id.as_str())
        || event.get("ts").and_then(Value::as_str) != Some(intent.message_id.as_str())
        || files.len() != intent.attachments.len()
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment payload changed after durable acknowledgement",
        ));
    }
    for (file, metadata) in files.iter().zip(&intent.attachments) {
        if json_id_value(file, "id")? != metadata.attachment_id
            || file.get("size").and_then(Value::as_u64) != Some(metadata.declared_byte_length)
        {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment metadata changed after durable acknowledgement",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
fn normalize_history_messages(
    messages: Vec<Value>,
    binding: &ProviderRoute,
    bot_user_id: &RadioId,
    anchor: &RadioId,
    include_anchor: bool,
    received_at: RadioTimestamp,
) -> Result<ProviderReconciliation, RadioError> {
    normalize_history_messages_after(
        messages,
        binding,
        bot_user_id,
        anchor,
        include_anchor,
        received_at,
        None,
    )
}

#[cfg(any(unix, test))]
fn normalize_history_messages_after(
    messages: Vec<Value>,
    binding: &ProviderRoute,
    bot_user_id: &RadioId,
    anchor: &RadioId,
    include_anchor: bool,
    received_at: RadioTimestamp,
    input_after: Option<&RadioTimestamp>,
) -> Result<ProviderReconciliation, RadioError> {
    let mut unique = BTreeMap::new();
    for message in messages {
        let message_id = json_id_value(&message, "ts")?;
        let timestamp = slack_timestamp(&message_id)?;
        if let Some((_, existing)) = unique.get(&message_id) {
            if existing != &message {
                return Ok(ProviderReconciliation::Gap);
            }
            continue;
        }
        unique.insert(message_id, (timestamp, message));
    }
    let Some((anchor_timestamp, _)) = unique.get(anchor) else {
        return Ok(ProviderReconciliation::Gap);
    };
    let anchor_position = (anchor_timestamp.instant(), anchor);
    let mut ordered: Vec<_> = unique.into_iter().collect();
    ordered.sort_by(
        |(left_id, (left_timestamp, _)), (right_id, (right_timestamp, _))| {
            (left_timestamp.instant(), left_id).cmp(&(right_timestamp.instant(), right_id))
        },
    );
    let watermark = ordered.last().map(|(message_id, (timestamp, _))| {
        ProviderWatermark::new(message_id.clone(), timestamp.clone())
    });
    let mut items = Vec::new();
    for (message_id, (timestamp, message)) in ordered {
        let position = (timestamp.instant(), &message_id);
        if position < anchor_position
            || (!include_anchor && position == anchor_position)
            || input_after.is_some_and(|cutoff| timestamp.instant() <= cutoff.instant())
        {
            continue;
        }
        if message
            .get("thread_ts")
            .and_then(Value::as_str)
            .is_some_and(|thread| thread != binding.provider_thread_id.as_str())
        {
            return Ok(ProviderReconciliation::Gap);
        }
        let has_attachments = message
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty());
        if crate::slack::is_remote_pair_command(
            message
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            bot_user_id,
        ) {
            continue;
        }
        let supported_subtype = if has_attachments {
            !message
                .as_object()
                .is_some_and(|value| value.contains_key("subtype"))
                || message.get("subtype").and_then(Value::as_str) == Some("file_share")
        } else {
            !message
                .as_object()
                .is_some_and(|value| value.contains_key("subtype"))
        };
        if message.get("type").and_then(Value::as_str) != Some("message")
            || message.get("bot_id").is_some()
            || !supported_subtype
            || message.get("edited").is_some()
            || message.get("hidden").and_then(Value::as_bool) == Some(true)
            || message.get("user").and_then(Value::as_str) != Some(binding.owner_user_id.as_str())
        {
            continue;
        }
        let mut event = message;
        let event_object = event
            .as_object_mut()
            .ok_or_else(|| malformed_provider("Slack history message is malformed"))?;
        event_object.insert(
            "channel".to_owned(),
            Value::String(binding.conversation_id.as_str().to_owned()),
        );
        event_object.insert(
            "thread_ts".to_owned(),
            Value::String(binding.provider_thread_id.as_str().to_owned()),
        );
        let delivery_id = stable_slack_id(
            "history-delivery",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let delivery = SlackSocketDelivery {
            delivery_id,
            #[cfg(any(unix, test))]
            retry: false,
            kind: SlackSocketPayloadKind::EventsApi,
            payload: json!({
                "api_app_id": binding.provider.application_id,
                "team_id": binding.provider.tenant_id,
                "event": event,
            }),
        };
        let normalized = if delivery.has_attachments() {
            delivery
                .normalize_attachment_intent(binding, bot_user_id, received_at.clone())
                .map(|intent| ProviderHistoryItem::AttachmentIntent(Box::new(intent)))
        } else {
            delivery
                .normalize_message(binding, bot_user_id, received_at.clone())
                .map(|envelope| ProviderHistoryItem::Delivery(Box::new(envelope)))
        };
        match normalized {
            Ok(item) => items.push(item),
            Err(error) if error.retryable => return Err(error),
            Err(_) => {}
        }
    }
    Ok(ProviderReconciliation::Complete { items, watermark })
}

fn validate_slack_file_url(url: &str) -> Result<(), RadioError> {
    let request = url.into_client_request().map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment reference is not a valid HTTPS URL",
        )
    })?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default();
    if uri.scheme_str() != Some("https")
        || !(host == "slack.com" || host.ends_with(".slack.com"))
        || uri.port_u16().is_some_and(|port| port != 443)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack attachment reference escaped the pinned provider origin",
        ));
    }
    Ok(())
}

fn validate_result_artifact_set(
    envelope: &ProviderOutboundEnvelope,
    artifacts: &[ResultArtifactSource],
) -> Result<(), RadioError> {
    let expected = match &envelope.presentation {
        OutboundPresentation::Final {
            attachments: Some(attachments),
            ..
        } => attachments.as_slice(),
        _ => &[],
    };
    if expected.len() != artifacts.len()
        || expected
            .iter()
            .zip(artifacts)
            .any(|(descriptor, source)| descriptor != &source.descriptor)
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result sources do not match the outbound presentation",
        ));
    }
    Ok(())
}

fn open_verified_result_artifact(artifact: &ResultArtifactSource) -> Result<fs::File, RadioError> {
    let metadata = fs::symlink_metadata(&artifact.host_path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file is unavailable",
        )
    })?;
    if !artifact.host_path.is_absolute()
        || metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() != artifact.descriptor.byte_length
        || metadata.len() > crate::MAX_RESULT_FILE_BYTES
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file changed shape before upload",
        ));
    }
    let mut file = fs::File::open(&artifact.host_path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file could not be opened",
        )
    })?;
    let mut hasher = Sha256::new();
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file could not be verified",
            )
        })?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file byte count overflowed",
            )
        })?;
        if total > crate::MAX_RESULT_FILE_BYTES {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "controller result file exceeded its byte bound",
            ));
        }
        hasher.update(&buffer[..count]);
    }
    if total != artifact.descriptor.byte_length
        || digest_from_sha256(hasher.finalize().as_slice())? != artifact.descriptor.content_digest
    {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file failed its integrity check",
        ));
    }
    file.rewind().map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "controller result file could not be rewound",
        )
    })?;
    Ok(file)
}

fn json_id_value(value: &Value, field: &str) -> Result<RadioId, RadioError> {
    RadioId::new(
        value
            .get(field)
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack file identity is missing"))?
            .to_owned(),
    )
}

fn inspect_downloaded_file(
    path: &std::path::Path,
    maximum_bytes: u64,
    mimetype: &str,
) -> Result<(Digest, u64, MediaClass), RadioError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is unavailable",
        )
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() || metadata.len() > maximum_bytes {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is not a bounded regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if metadata.permissions().mode() & 0o222 != 0 {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment staging is writable",
            ));
        }
    }
    #[cfg(windows)]
    if !metadata.permissions().readonly() {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging is writable",
        ));
    }
    let mut input = fs::File::open(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "recovered attachment staging could not be opened",
        )
    })?;
    let mut hasher = Sha256::new();
    let mut prefix = Vec::with_capacity(512);
    let mut total = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = input.read(&mut buffer).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment staging could not be read",
            )
        })?;
        if count == 0 {
            break;
        }
        total = total.checked_add(count as u64).ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment byte count overflowed",
            )
        })?;
        if total > maximum_bytes {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "recovered attachment exceeded its byte bound",
            ));
        }
        if prefix.len() < 512 {
            let remaining = 512 - prefix.len();
            prefix.extend_from_slice(&buffer[..count.min(remaining)]);
        }
        hasher.update(&buffer[..count]);
    }
    Ok((
        digest_from_sha256(hasher.finalize().as_slice())?,
        total,
        classify_media(mimetype, &prefix)?,
    ))
}

fn classify_media(mimetype: &str, prefix: &[u8]) -> Result<MediaClass, RadioError> {
    if executable_media_type(mimetype) || executable_magic(prefix) {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "executable attachment content is not accepted",
        ));
    }
    if archive_magic(prefix)
        || matches!(
            mimetype,
            "application/zip"
                | "application/gzip"
                | "application/x-gzip"
                | "application/x-7z-compressed"
                | "application/x-rar-compressed"
                | "application/x-tar"
        )
    {
        return Ok(MediaClass::ArchiveOpaque);
    }
    let image = prefix.starts_with(b"\x89PNG\r\n\x1a\n")
        || prefix.starts_with(&[0xff, 0xd8, 0xff])
        || prefix.starts_with(b"GIF87a")
        || prefix.starts_with(b"GIF89a")
        || (prefix.starts_with(b"RIFF") && prefix.get(8..12) == Some(b"WEBP"));
    if mimetype.starts_with("image/") {
        return if image {
            Ok(MediaClass::Image)
        } else {
            Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack image media type does not match file content",
            ))
        };
    }
    if image {
        return Ok(MediaClass::Image);
    }
    if prefix.starts_with(b"%PDF-")
        || prefix.starts_with(b"{\\rtf")
        || mimetype.starts_with("application/pdf")
        || mimetype.contains("document")
        || mimetype.contains("spreadsheet")
        || mimetype.contains("presentation")
    {
        return Ok(MediaClass::Document);
    }
    if mimetype.starts_with("text/") && !prefix.contains(&0) {
        return Ok(MediaClass::Text);
    }
    Ok(MediaClass::Other)
}

fn executable_media_type(mimetype: &str) -> bool {
    [
        "executable",
        "x-msdownload",
        "x-sharedlib",
        "x-shellscript",
        "x-bat",
        "x-msdos-program",
        "wasm",
    ]
    .iter()
    .any(|marker| mimetype.contains(marker))
}

fn executable_magic(prefix: &[u8]) -> bool {
    prefix.starts_with(b"MZ")
        || prefix.starts_with(b"\x7fELF")
        || prefix.starts_with(b"#!")
        || prefix.starts_with(b"\0asm")
        || matches!(
            prefix.get(..4),
            Some(
                [0xfe, 0xed, 0xfa, 0xce]
                    | [0xce, 0xfa, 0xed, 0xfe]
                    | [0xfe, 0xed, 0xfa, 0xcf]
                    | [0xcf, 0xfa, 0xed, 0xfe]
                    | [0xca, 0xfe, 0xba, 0xbe]
            )
        )
}

fn archive_magic(prefix: &[u8]) -> bool {
    prefix.starts_with(b"PK\x03\x04")
        || prefix.starts_with(b"\x1f\x8b")
        || prefix.starts_with(b"Rar!\x1a\x07")
        || prefix.starts_with(b"7z\xbc\xaf'\x1c")
        || prefix.starts_with(b"BZh")
        || prefix.starts_with(b"\xfd7zXZ\0")
        || prefix.get(257..262) == Some(b"ustar")
}

fn digest_from_sha256(bytes: &[u8]) -> Result<Digest, RadioError> {
    let mut encoded = String::with_capacity(71);
    encoded.push_str("sha256:");
    for byte in bytes {
        use std::fmt::Write as _;
        write!(&mut encoded, "{byte:02x}").expect("writing to String cannot fail");
    }
    Digest::try_from(encoded)
        .map_err(|_| malformed_provider("attachment digest could not be represented"))
}

fn set_attachment_read_only(path: &std::path::Path) -> Result<(), RadioError> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|_| malformed_provider("attachment staging metadata is unavailable"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(malformed_provider(
            "attachment staging target is not a regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o400)).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment staging permissions could not be restricted",
            )
        })?;
    }
    #[cfg(windows)]
    {
        let mut permissions = metadata.permissions();
        permissions.set_readonly(true);
        fs::set_permissions(path, permissions).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment staging permissions could not be restricted",
            )
        })?;
    }
    Ok(())
}

#[allow(clippy::permissions_set_readonly_false)]
fn remove_partial_file(path: &std::path::Path) -> Result<(), RadioError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial staging is unavailable",
            ));
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(provider_error(
            RadioErrorCode::ProviderAttachment,
            false,
            "attachment partial staging is not an owned regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial permissions could not be restored",
            )
        })?;
    }
    #[cfg(windows)]
    if metadata.permissions().readonly() {
        let mut permissions = metadata.permissions();
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions).map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderAttachment,
                true,
                "attachment partial permissions could not be restored",
            )
        })?;
    }
    fs::remove_file(path).map_err(|_| {
        provider_error(
            RadioErrorCode::ProviderAttachment,
            true,
            "attachment partial staging could not be removed",
        )
    })
}

const SOCKET_OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const SOCKET_WRITE_TIMEOUT: Duration = Duration::from_secs(2);

fn socket_unavailable() -> RadioError {
    provider_error(
        RadioErrorCode::ProviderUnavailable,
        true,
        "Slack Socket Mode connection unavailable",
    )
}

// The system resolver cannot be interrupted. Cap outstanding opens, including
// abandoned lookups, and let shutdown stop waiting without joining the resolver.
fn wait_for_socket<T>(
    receiver: std::sync::mpsc::Receiver<T>,
    stopping: &AtomicBool,
    deadline: Instant,
) -> Result<T, RadioError> {
    while !stopping.load(Ordering::Acquire) {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        match receiver.recv_timeout(left.min(SOCKET_READ_TIMEOUT)) {
            Ok(value) if !stopping.load(Ordering::Acquire) => return Ok(value),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            _ => break,
        }
    }
    Err(socket_unavailable())
}

fn socket_from_open_response(
    value: &Value,
    stopping: &Arc<AtomicBool>,
) -> Result<SlackSocket, RadioError> {
    let url = Zeroizing::new(
        value
            .get("url")
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack omitted its Socket Mode URL"))?
            .to_owned(),
    );
    let request = url
        .as_str()
        .into_client_request()
        .map_err(|_| malformed_provider("Slack returned an invalid Socket Mode URL"))?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default();
    if uri.scheme_str() != Some("wss")
        || !(host == "slack.com" || host.ends_with(".slack.com"))
        || uri.port_u16().is_some_and(|port| port != 443)
    {
        return Err(malformed_provider(
            "Slack returned a Socket Mode URL outside its TLS origin",
        ));
    }
    static OPENING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            OPENING.fetch_sub(1, Ordering::Release);
        }
    }
    let permit = Permit;
    if OPENING.fetch_add(1, Ordering::Acquire) >= 4 || stopping.load(Ordering::Acquire) {
        return Err(socket_unavailable());
    }
    let deadline = Instant::now() + SOCKET_OPEN_TIMEOUT;
    let host = host.to_owned();
    let stop = Arc::clone(stopping);
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let _permit = permit;
            let open = || {
                let mut addresses = (host.as_str(), 443).to_socket_addrs().ok()?;
                let stream = addresses.find_map(|address| {
                    if stop.load(Ordering::Acquire) {
                        return None;
                    }
                    let left = deadline.checked_duration_since(Instant::now())?;
                    TcpStream::connect_timeout(&address, left.min(SOCKET_WRITE_TIMEOUT)).ok()
                })?;
                if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
                    return None;
                }
                stream.set_read_timeout(Some(SOCKET_WRITE_TIMEOUT)).ok()?;
                stream.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT)).ok()?;
                // Perform a single TLS upgrade at the validated Slack origin.
                let (mut socket, _) = tungstenite::client_tls(request, stream).ok()?;
                set_socket_timeout(&mut socket).ok()?;
                Some(SlackSocket { socket })
            };
            let _ = send.send(open());
        })
        .map_err(|_| socket_unavailable())?;
    wait_for_socket(receive, stopping, deadline)?.ok_or_else(socket_unavailable)
}

// Scope probes and the authenticated Socket Mode hello must both complete
// before a profile can enter a route. A configured app ID is not an observation.
fn authenticate_socket_application(
    socket: &mut SlackSocket,
    stopping: &AtomicBool,
) -> Result<RadioId, RadioError> {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !stopping.load(Ordering::Acquire) && Instant::now() < deadline {
        match socket.read()? {
            SlackSocketFrame::Hello { application_id } => return Ok(application_id),
            SlackSocketFrame::Idle => {}
            SlackSocketFrame::Disconnect => break,
            SlackSocketFrame::Delivery(_) => {
                return Err(provider_error(
                    RadioErrorCode::Identity,
                    false,
                    "Slack delivered data before authenticating its application",
                ));
            }
        }
    }
    Err(provider_error(
        RadioErrorCode::ProviderUnavailable,
        true,
        "Slack application probe did not complete",
    ))
}

impl SlackConnection {
    #[cfg(unix)]
    pub(crate) fn provision_companion(
        &self,
        project: &RadioId,
        owner: &RadioId,
        setup: &crate::CompanionSetup,
    ) -> Result<
        crate::collaboration_provider::CompanionProgress,
        spacesuit_collaboration_protocol::communication::Failure,
    > {
        let provider = self.observed_provider_identity().map_err(|_| {
            spacesuit_collaboration_protocol::communication::Failure::new(
                spacesuit_collaboration_protocol::communication::ErrorCode::Unavailable,
            )
        })?;
        crate::collaboration_provider::provision_companion(
            &self.transport,
            &self.identity,
            &provider.application_id,
            project,
            owner,
            setup,
        )
    }

    #[cfg(unix)]
    pub(crate) fn collaboration_provider(
        &self,
        binding: spacesuit_collaboration_protocol::communication::Binding,
    ) -> Result<
        crate::SlackCollaborationProvider,
        spacesuit_collaboration_protocol::communication::Failure,
    > {
        use spacesuit_collaboration_protocol::communication::{ErrorCode, Failure};
        let provider = self
            .observed_provider_identity()
            .map_err(|_| Failure::new(ErrorCode::Unavailable))?;
        if provider.installation_id.as_str() != binding.provider_installation_id
            || provider.tenant_id.as_str() != binding.tenant_id
            || provider.application_id.as_str() != binding.application_id
        {
            return Err(Failure::new(ErrorCode::Unauthorized));
        }
        crate::SlackCollaborationProvider::with_transport(self.transport.clone(), binding)
    }
    #[cfg(unix)]
    pub(crate) fn observed_provider_identity(&self) -> Result<crate::ProviderIdentity, RadioError> {
        let app = self
            .application_id
            .as_ref()
            .ok_or_else(|| malformed_provider("Slack application identity is missing"))?;
        Ok(crate::ProviderIdentity::slack(
            stable_slack_id(
                "installation",
                &[self.identity.team_id.as_str(), app.as_str()],
            )?,
            self.identity.team_id.clone(),
            app.clone(),
        ))
    }

    #[cfg(unix)]
    fn project_channel_call(
        &self,
        method: &'static str,
        body: &Value,
        accepted_errors: &[&str],
    ) -> Result<Value, RadioError> {
        let response =
            self.transport
                .call_raw(method, &self.transport.credentials.bot_token, body)?;
        if response
            .value
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(|error| accepted_errors.contains(&error))
        {
            return Ok(response.value);
        }
        validate_api_response(method, response.value, response.retry_after_seconds)
    }

    /// Reconcile a deterministic, private, app-created channel after an
    /// interrupted create. A visible foreign name collision never grants access.
    #[cfg(unix)]
    pub(crate) fn ensure_project_channel(
        &self,
        project: &RadioId,
        configured_name: Option<&str>,
        retained: Option<&RadioId>,
    ) -> Result<RadioId, RadioError> {
        let name = slack_project_channel_name(project.as_str(), configured_name)?;
        self.observed_provider_identity()?;
        if let Some(channel) = retained {
            let response = self.project_channel_call(
                "conversations.info",
                &json!({"channel": channel}),
                &["channel_not_found", "not_in_channel"],
            )?;
            if let Some(value) = response.get("channel") {
                self.validate_project_channel(value, Some(channel))?;
                if value.get("creator").and_then(Value::as_str)
                    != Some(self.identity.bot_user_id.as_str())
                {
                    return Err(provider_error(
                        RadioErrorCode::Authority,
                        false,
                        "the retained Slack channel was not created by this application",
                    ));
                }
                if value.get("is_member").and_then(Value::as_bool) != Some(false) {
                    if !self.restore_project_channel(channel, value)? {
                        return Err(provider_error(
                            RadioErrorCode::Conflict,
                            false,
                            "restore the archived project channel in Slack before reconnecting",
                        ));
                    }
                    if value.get("name").and_then(Value::as_str) != Some(name.as_str()) {
                        let response = self.project_channel_call(
                            "conversations.rename",
                            &json!({"channel": channel, "name": name}),
                            &["name_taken"],
                        )?;
                        if response.get("error").and_then(Value::as_str) == Some("name_taken") {
                            return Err(provider_error(
                                RadioErrorCode::Conflict,
                                false,
                                "the requested project channel name is already occupied in Slack",
                            ));
                        }
                        let renamed = response.get("channel").ok_or_else(|| {
                            malformed_provider("Slack renamed channel is missing")
                        })?;
                        self.validate_project_channel(renamed, Some(channel))?;
                        if renamed.get("name").and_then(Value::as_str) != Some(name.as_str())
                            || renamed.get("creator").and_then(Value::as_str)
                                != Some(self.identity.bot_user_id.as_str())
                        {
                            return Err(provider_error(
                                RadioErrorCode::Identity,
                                false,
                                "Slack returned a different project channel after rename",
                            ));
                        }
                    }
                    return Ok(channel.clone());
                }
            }
        }
        let mut cursor = String::new();
        let mut found = None;
        let mut complete = false;
        for _ in 0..100 {
            let response = self.project_channel_call("conversations.list", &json!({"types": "private_channel", "exclude_archived": false, "limit": 200, "cursor": cursor}), &[])?;
            let channels = response
                .get("channels")
                .and_then(Value::as_array)
                .filter(|channels| channels.len() <= 200)
                .ok_or_else(|| malformed_provider("Slack channel list is invalid"))?;
            found = channels
                .iter()
                .find(|channel| channel.get("name").and_then(Value::as_str) == Some(name.as_str()))
                .cloned();
            cursor = response
                .pointer("/response_metadata/next_cursor")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if cursor.len() > 2048 {
                return Err(malformed_provider("Slack channel cursor exceeds its bound"));
            }
            if found.is_some() || cursor.is_empty() {
                complete = true;
                break;
            }
        }
        if !complete {
            return Err(provider_error(
                RadioErrorCode::QueueFull,
                false,
                "Slack channel discovery exceeds its bound",
            ));
        }
        if let Some(value) = found {
            if value.get("creator").and_then(Value::as_str)
                != Some(self.identity.bot_user_id.as_str())
                || self.validate_project_channel(&value, None).is_err()
            {
                return Err(provider_error(
                    RadioErrorCode::Conflict,
                    false,
                    "the project channel name is occupied by a Slack channel outside this application's authority",
                ));
            }
            let id = json_id(&value, "/id")?;
            if self.restore_project_channel(&id, &value)? {
                return Ok(id);
            }
            return Err(provider_error(
                RadioErrorCode::Conflict,
                false,
                "restore the archived project channel in Slack before reconnecting",
            ));
        }
        let response = self.project_channel_call(
            "conversations.create",
            &json!({"name": name, "is_private": true}),
            &["name_taken"],
        )?;
        if response.get("error").and_then(Value::as_str) == Some("name_taken") {
            // Discovery found no channel this application can safely adopt.
            // The occupied name may be hidden from this token. An explicit
            // later registration may discover a concurrent owned create.
            return Err(provider_error(
                RadioErrorCode::Conflict,
                false,
                "the project channel name is occupied in Slack and this application cannot discover or adopt it",
            ));
        }
        let value = response
            .get("channel")
            .ok_or_else(|| malformed_provider("Slack created channel is missing"))?;
        self.validate_project_channel(value, None)?;
        if value.get("name").and_then(Value::as_str) != Some(name.as_str())
            || value.get("creator").and_then(Value::as_str)
                != Some(self.identity.bot_user_id.as_str())
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack created a different project channel",
            ));
        }
        json_id(value, "/id")
    }

    #[cfg(unix)]
    fn validate_project_channel(
        &self,
        value: &Value,
        expected: Option<&RadioId>,
    ) -> Result<(), RadioError> {
        let id = json_id(value, "/id")?;
        if expected.is_some_and(|expected| expected != &id)
            || value.get("is_private").and_then(Value::as_bool) != Some(true)
            || [
                "is_shared",
                "is_ext_shared",
                "is_org_shared",
                "is_pending_ext_shared",
            ]
            .iter()
            .any(|field| value.get(field).and_then(Value::as_bool) == Some(true))
            || value
                .get("pending_connected_team_ids")
                .and_then(Value::as_array)
                .is_some_and(|teams| !teams.is_empty())
            || value
                .get("pending_shared")
                .and_then(Value::as_array)
                .is_some_and(|teams| !teams.is_empty())
            || value
                .get("shared_team_ids")
                .and_then(Value::as_array)
                .is_some_and(|teams| {
                    teams
                        .iter()
                        .any(|team| team.as_str() != Some(self.identity.team_id.as_str()))
                })
        {
            return Err(provider_error(
                RadioErrorCode::Authority,
                false,
                "Slack project channel is not private to this workspace",
            ));
        }
        Ok(())
    }

    #[cfg(unix)]
    fn restore_project_channel(
        &self,
        channel: &RadioId,
        value: &Value,
    ) -> Result<bool, RadioError> {
        if value.get("is_archived").and_then(Value::as_bool) == Some(true) {
            // Slack can reject bot-token unarchive. The caller then reports
            // owner action for this exact channel instead of changing its name.
            let response = self.project_channel_call(
                "conversations.unarchive",
                &json!({"channel": channel}),
                &[
                    "not_archived",
                    "not_allowed_token_type",
                    "method_not_supported_for_channel_type",
                    "no_permission",
                    "channel_not_found",
                    "not_in_channel",
                ],
            )?;
            return Ok(response.get("ok").and_then(Value::as_bool) == Some(true)
                || response.get("error").and_then(Value::as_str) == Some("not_archived"));
        }
        Ok(true)
    }

    #[cfg(unix)]
    pub(crate) fn ensure_project_owner(
        &self,
        channel: &RadioId,
        owner: &RadioId,
    ) -> Result<(), RadioError> {
        if owner == &self.identity.bot_user_id {
            return Err(provider_error(
                RadioErrorCode::Authority,
                false,
                "Slack owner must be the configured human identity",
            ));
        }
        self.project_channel_call(
            "conversations.invite",
            &json!({"channel": channel, "users": owner}),
            &["already_in_channel"],
        )?;
        let response =
            self.project_channel_call("conversations.info", &json!({"channel": channel}), &[])?;
        let value = response
            .get("channel")
            .ok_or_else(|| malformed_provider("Slack project channel is missing"))?;
        self.validate_project_channel(value, Some(channel))?;
        if value.get("is_archived").and_then(Value::as_bool) == Some(true) {
            return Err(provider_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                "Slack project channel was archived during setup",
            ));
        }
        let mut cursor = String::new();
        let mut owner_present = false;
        let mut bot_present = false;
        for _ in 0..100 {
            let response = self.project_channel_call(
                "conversations.members",
                &json!({"channel": channel, "limit": 200, "cursor": cursor}),
                &[],
            )?;
            let members = response
                .get("members")
                .and_then(Value::as_array)
                .filter(|members| members.len() <= 200)
                .ok_or_else(|| malformed_provider("Slack project members are invalid"))?;
            owner_present |= members.iter().any(|id| id.as_str() == Some(owner.as_str()));
            bot_present |= members
                .iter()
                .any(|id| id.as_str() == Some(self.identity.bot_user_id.as_str()));
            if owner_present && bot_present {
                return Ok(());
            }
            cursor = response
                .pointer("/response_metadata/next_cursor")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if cursor.len() > 2048 {
                return Err(malformed_provider("Slack member cursor exceeds its bound"));
            }
            if cursor.is_empty() {
                break;
            }
        }
        Err(provider_error(
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack project membership is awaiting verification",
        ))
    }

    pub fn accepted_capabilities(
        &mut self,
        provider: &crate::ProviderIdentity,
    ) -> Result<crate::AcceptedProviderCapabilities, RadioError> {
        if provider.provider_kind.as_str() != "slack"
            || provider.tenant_id != self.identity.team_id
            || provider.installation_id
                != stable_slack_id(
                    "installation",
                    &[
                        provider.tenant_id.as_str(),
                        provider.application_id.as_str(),
                    ],
                )?
            || self.application_id.as_ref() != Some(&provider.application_id)
        {
            return Err(provider_error(
                RadioErrorCode::ProviderUnauthorized,
                false,
                "provider probe does not match its registered identity",
            ));
        }
        if let Some(accepted) = &self.accepted_capabilities {
            if &accepted.provider != provider {
                return Err(provider_error(
                    RadioErrorCode::ProviderUnauthorized,
                    false,
                    "provider capability identity changed",
                ));
            }
            return Ok(accepted.clone());
        }
        let accepted = crate::AcceptedProviderCapabilities::slack(provider.clone());
        self.accepted_capabilities = Some(accepted.clone());
        Ok(accepted)
    }

    #[cfg(all(test, unix))]
    pub(crate) fn local_test_connection(
        socket: TcpStream,
        http_proxy: std::net::SocketAddr,
        identity: SlackAuthIdentity,
        application_id: RadioId,
    ) -> Self {
        // Keep the real decoder and HTTP transport, but prevent this fixture
        // from reaching Slack: the loopback proxy never forwards requests.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(Some(
                ureq::Proxy::new(&format!("http://{http_proxy}")).unwrap(),
            ))
            .timeout_global(Some(Duration::from_millis(100)))
            .build()
            .into();
        socket.set_nodelay(true).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        Self {
            transport: SlackTransport {
                stopping: Arc::default(),
                test_api_root: None,
                reply_cooldown: None,
                agent: agent.clone(),
                file_agent: agent,
                credentials: SlackCredentials::new(
                    ["xapp", "test-placeholder"].join("-"),
                    ["xoxb", "test-placeholder"].join("-"),
                )
                .unwrap()
                .into(),
            },
            socket: SlackSocket {
                socket: WebSocket::from_raw_socket(
                    MaybeTlsStream::Plain(socket),
                    tungstenite::protocol::Role::Client,
                    None,
                ),
            },
            identity,
            application_id: Some(application_id),
            accepted_capabilities: None,
            provider_clock: None,
        }
    }

    #[must_use]
    pub const fn identity(&self) -> &SlackAuthIdentity {
        &self.identity
    }

    /// Replace a stale Socket Mode URL while preserving and revalidating the
    /// exact installed Slack identity. Socket URLs are intentionally
    /// short-lived and never become durable controller state.
    pub fn reconnect(&mut self) -> Result<(), RadioError> {
        let (identity, clock) = self.transport.probe_bot_with_clock()?;
        if identity != self.identity {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack credentials changed identity during reconnect",
            ));
        }
        let mut socket = self.transport.connect_socket()?;
        let application_id =
            authenticate_socket_application(&mut socket, &self.transport.stopping)?;
        if self.application_id.as_ref() != Some(&application_id) {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack application changed identity during reconnect",
            ));
        }
        self.socket = socket;
        self.provider_clock = Some(clock);
        Ok(())
    }

    #[cfg(all(unix, test))]
    pub(crate) fn transport_for_test_quota(
        &mut self,
        root: &std::path::Path,
        team: &str,
        app: &str,
    ) {
        self.transport.use_reply_quota(root, team, app);
    }

    #[cfg(unix)]
    pub(crate) fn use_reply_quota(&mut self, root: &std::path::Path) -> Result<(), RadioError> {
        let app = self
            .application_id
            .as_ref()
            .ok_or_else(|| malformed_provider("Slack application is unverified"))?;
        self.transport
            .use_reply_quota(root, self.identity.team_id.as_str(), app.as_str());
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn history_cutover(
        &self,
        observed_at: &RadioTimestamp,
    ) -> Result<RadioTimestamp, RadioError> {
        let Some((date, started)) = self.provider_clock else {
            // Only the local test connection uses an injected provider clock.
            return Ok(observed_at.clone());
        };
        // HTTP Date has one-second resolution. Include the whole second and
        // the request round trip, so a fast Slack clock cannot hide offline input.
        let upper = date
            .checked_add(started.elapsed() + Duration::from_secs(1))
            .map_err(|_| {
                malformed_provider("Slack recovery time is outside the supported range")
            })?;
        RadioTimestamp::new(upper.to_string())
    }

    /// Read and validate a single chronological prefix. Busy threads yield to
    /// other routes. A persisted timestamp also works after a provider cursor expires.
    #[cfg(unix)]
    pub(crate) fn reconcile_history_page(
        &mut self,
        binding: &ProviderRoute,
        watermark: Option<&ProviderWatermark>,
        received_at: RadioTimestamp,
        until: &RadioTimestamp,
        input_after: Option<&RadioTimestamp>,
        walk: &mut SlackHistoryWalk,
    ) -> Result<ProviderReconciliation, RadioError> {
        let anchor = watermark
            .map(|w| &w.message_id)
            .unwrap_or(&binding.provider_thread_id);
        if walk.oldest.as_ref() != Some(anchor) {
            walk.reset_page(anchor);
        }
        let start = slack_timestamp(anchor)?.instant();
        let end = walk
            .subrange_ends
            .last()
            .copied()
            .unwrap_or_else(|| until.instant().max(start));
        let latest = format!("{}.{:06}", end.as_second(), end.subsec_microsecond());
        let mut limit = SLACK_HISTORY_PAGE_LIMIT;
        let mut response = loop {
            let mut request = json!({
                "channel": binding.conversation_id, "ts": binding.provider_thread_id,
                "oldest": anchor, "latest": latest, "inclusive": true, "limit": limit,
            });
            if let Some(cursor) = &walk.cursor {
                request["cursor"] = json!(cursor);
            }
            match self
                .transport
                .call_bot_history("conversations.replies", &request)
            {
                Ok(response) => break response,
                Err(error) if error.message() == HISTORY_BODY_TOO_LARGE && limit > 1 => {
                    limit = limit.div_ceil(2);
                }
                Err(error)
                    if error.message() == EXPIRED_HISTORY_CURSOR && walk.cursor.is_some() =>
                {
                    walk.reset_page(anchor);
                    return Err(error);
                }
                Err(error) if error.code == RadioErrorCode::ProviderGap => {
                    return Ok(ProviderReconciliation::Gap);
                }
                Err(error) => return Err(error),
            }
        };
        let next = response
            .value
            .pointer("/response_metadata/next_cursor")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if next.len() > 4096 || next.chars().any(char::is_control) {
            return Err(malformed_provider("Slack history cursor is malformed"));
        }
        let more = !next.is_empty() || response.value["has_more"] == true;
        if !next.is_empty() && !walk.seen_cursors.insert(next.clone()) {
            *walk = Default::default();
            return Err(provider_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                HISTORY_WALK_STALLED,
            ));
        }
        let mut rows = std::mem::take(
            response
                .value
                .get_mut("messages")
                .and_then(Value::as_array_mut)
                .ok_or_else(|| malformed_provider("Slack history response has no messages"))?,
        );
        let parent = binding.provider_thread_id.as_str();
        let has_parent = rows.first().is_some_and(|row| row["ts"] == parent);
        let replies = &rows[usize::from(has_parent)..];
        if replies.len() > limit || replies.iter().any(|row| row["ts"] == parent) {
            return Err(malformed_provider(
                "Slack history page contains excess replies or a misplaced parent",
            ));
        }
        let mut earliest = None;
        for reply in replies {
            let stamp = slack_timestamp(&json_id(reply, "/ts")?)?.instant();
            earliest = Some(earliest.map_or(stamp, |t: jiff::Timestamp| t.min(stamp)));
            if stamp < start || stamp > end {
                return Err(malformed_provider(
                    "Slack returned a reply beyond the requested interval",
                ));
            }
        }
        // Slack may return the parent as metadata on every page. Its presence
        // alone cannot establish that this is the oldest slice of replies.
        if more
            && let Some(first) = earliest
            && first > start
        {
            walk.split_before_newer_page(anchor, start, end, first)?;
            return Ok(ProviderReconciliation::More {
                items: Vec::new(),
                watermark: None,
            });
        }
        if has_parent {
            let parent = rows[0].as_object_mut().expect("parent has a ts field");
            for field in [
                "reply_count",
                "reply_users_count",
                "reply_users",
                "latest_reply",
            ] {
                parent.remove(field);
            }
        }
        if let Some(previous) = &walk.anchor {
            rows.push(previous.clone());
        }
        let anchor_row = rows.iter().find(|r| r["ts"] == anchor.as_str()).cloned();
        if anchor_row.is_none() && more && rows.iter().all(|row| row["ts"] == parent) {
            if next.is_empty() {
                *walk = Default::default();
                return Err(provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    HISTORY_WALK_STALLED,
                ));
            }
            walk.cursor = Some(next);
            return Ok(ProviderReconciliation::More {
                items: Vec::new(),
                watermark: None,
            });
        }
        let result = normalize_history_messages_after(
            rows,
            binding,
            &self.identity.bot_user_id,
            anchor,
            watermark.is_none() && walk.anchor.is_none(),
            received_at,
            input_after,
        )?;
        if !more {
            if let Some(completed) = walk.subrange_ends.pop()
                && let ProviderReconciliation::Complete { items, watermark } = result
            {
                walk.scanned_through = Some(completed);
                walk.reset_page(anchor);
                return Ok(ProviderReconciliation::More { items, watermark });
            }
            *walk = Default::default();
            return Ok(result);
        }
        let ProviderReconciliation::Complete {
            items,
            watermark: Some(boundary),
        } = result
        else {
            return Ok(ProviderReconciliation::Gap);
        };
        if boundary.message_id == *anchor {
            if next.is_empty() {
                *walk = Default::default();
                return Err(provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    HISTORY_WALK_STALLED,
                ));
            }
            walk.cursor = Some(next);
            walk.anchor = anchor_row;
        } else {
            walk.reset_page(&boundary.message_id);
        }
        Ok(ProviderReconciliation::More {
            items,
            watermark: Some(boundary),
        })
    }

    /// Read one delivery far enough to select a route, but do not normalize it
    /// or let provider wire data enter the Radio core before authorization.
    pub fn receive_routable(&mut self) -> Result<SlackRouteReceive, RadioError> {
        loop {
            let frame = match self.socket.read() {
                Ok(frame) => frame,
                // A broken Socket Mode byte stream is a transport disconnect,
                // not a failure of every environment service that shares it.
                // The Hub reconnects this socket in place.
                Err(error) if error.code == RadioErrorCode::ProviderUnavailable => {
                    return Ok(SlackRouteReceive::Disconnect);
                }
                Err(error) => return Err(error),
            };
            match frame {
                SlackSocketFrame::Idle => return Ok(SlackRouteReceive::Idle),
                SlackSocketFrame::Hello { application_id } => {
                    if self
                        .application_id
                        .as_ref()
                        .is_some_and(|current| current != &application_id)
                    {
                        return Err(provider_error(
                            RadioErrorCode::Identity,
                            false,
                            "Slack Socket Mode application identity changed",
                        ));
                    }
                    self.application_id = Some(application_id);
                }
                SlackSocketFrame::Disconnect => return Ok(SlackRouteReceive::Disconnect),
                SlackSocketFrame::Delivery(delivery) => {
                    let application_id = self.application_id.as_ref().ok_or_else(|| {
                        provider_error(
                            RadioErrorCode::Identity,
                            false,
                            "Slack delivered data before authenticating the Socket Mode app",
                        )
                    })?;
                    if let Some(opened) =
                        delivery.app_home_opened_candidate(&self.identity, application_id)?
                    {
                        return Ok(SlackRouteReceive::AppHomeOpened(opened));
                    }
                    match delivery
                        .mission_control_navigation_candidate(&self.identity, application_id)
                    {
                        Ok(Some(request)) => {
                            return Ok(SlackRouteReceive::MissionControlNavigation(request));
                        }
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    match delivery.mission_control_notification_policy_candidate(
                        &self.identity,
                        application_id,
                    ) {
                        Ok(Some(request)) => {
                            return Ok(SlackRouteReceive::MissionControlNotificationPolicy(
                                request,
                            ));
                        }
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    match delivery
                        .mission_control_lifecycle_control_candidate(&self.identity, application_id)
                    {
                        Ok(Some(request)) => {
                            return Ok(SlackRouteReceive::MissionControlLifecycleControl(request));
                        }
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    match delivery.new_task_candidate(&self.identity, application_id) {
                        Ok(Some(request)) => return Ok(SlackRouteReceive::NewTask(request)),
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    match delivery.settings_candidate(&self.identity, application_id) {
                        Ok(Some(request)) => {
                            return Ok(SlackRouteReceive::Settings(request));
                        }
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    match delivery
                        .mission_control_agent_control_candidate(&self.identity, application_id)
                    {
                        Ok(Some(request)) => {
                            return Ok(SlackRouteReceive::MissionControlAgentControl(request));
                        }
                        Ok(None) => {}
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    }
                    let candidate = match delivery.route_candidate(&self.identity, application_id) {
                        Ok(Some(candidate)) => candidate,
                        Ok(None) => {
                            self.socket.acknowledge(&delivery.delivery_id)?;
                            continue;
                        }
                        Err(error) if error.code == RadioErrorCode::Identity => return Err(error),
                        Err(error) if !error.retryable => {
                            return Ok(SlackRouteReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            ));
                        }
                        Err(error) => return Err(error),
                    };
                    return Ok(SlackRouteReceive::Delivery(SlackRoutableDelivery {
                        candidate,
                        delivery,
                    }));
                }
            }
        }
    }

    /// Classify one already-authorized delivery as a Hub-owned lifecycle
    /// control without constructing a Radio-core ingress envelope.
    pub fn classify_hub_lifecycle(
        &self,
        routed: &SlackRoutableDelivery,
    ) -> Result<Option<SlackHubLifecycleDelivery>, RadioError> {
        routed
            .delivery
            .normalize_hub_lifecycle(&routed.candidate, &self.identity.bot_user_id)
    }

    /// Classify one already-authorized delivery as a route-neutral existing
    /// thread attachment request.
    pub fn classify_hub_resume(
        &self,
        routed: &SlackRoutableDelivery,
    ) -> Result<Option<SlackHubResumeDelivery>, RadioError> {
        routed
            .delivery
            .normalize_hub_resume(&routed.candidate, &self.identity.bot_user_id)
    }

    #[cfg(unix)]
    pub(crate) fn classify_remote_pair(
        &self,
        routed: &SlackRoutableDelivery,
    ) -> Result<Option<SlackRemotePairDelivery>, RadioError> {
        routed.delivery.remote_pair(&self.identity.bot_user_id)
    }

    /// Normalize one route-selected delivery only after the Hub has supplied
    /// the exact authorized binding. `None` means the adapter consumed a
    /// controller-authored launcher after acknowledging it and opening its
    /// modal.
    pub fn normalize_routable(
        &mut self,
        routed: SlackRoutableDelivery,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<Option<SlackReceive>, RadioError> {
        if !routed.candidate.matches(binding) {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack route candidate does not match the authorized Radio binding",
            ));
        }
        let delivery = routed.delivery;
        let normalized = match delivery.kind {
            SlackSocketPayloadKind::EventsApi if delivery.has_attachments() => {
                return match delivery.normalize_attachment_intent(
                    binding,
                    &self.identity.bot_user_id,
                    received_at,
                ) {
                    Ok(intent) => Ok(Some(SlackReceive::AttachmentIntent(Box::new(intent)))),
                    Err(error) if !error.retryable => Ok(Some(SlackReceive::PermanentlyRejected(
                        delivery.delivery_id,
                    ))),
                    Err(error) => Err(error),
                };
            }
            SlackSocketPayloadKind::EventsApi => {
                delivery.normalize_message(binding, &self.identity.bot_user_id, received_at)
            }
            SlackSocketPayloadKind::Interactive => match delivery.interactive_kind() {
                Ok(SlackInteractiveKind::SteerLauncher) => {
                    let (trigger_id, correlation) = match delivery.steer_modal_request(binding) {
                        Ok(request) => request,
                        Err(error) if !error.retryable => {
                            return Ok(Some(SlackReceive::PermanentlyRejected(
                                delivery.delivery_id,
                            )));
                        }
                        Err(error) => return Err(error),
                    };
                    self.socket.acknowledge(&delivery.delivery_id)?;
                    self.transport
                        .open_steer_modal(trigger_id.as_str(), &correlation, binding)?;
                    return Ok(None);
                }
                Ok(SlackInteractiveKind::QuestionLauncher) => {
                    let (trigger_id, correlation, _) =
                        match delivery.question_modal_request(binding) {
                            Ok(request) => request,
                            Err(error) if !error.retryable => {
                                return Ok(Some(SlackReceive::PermanentlyRejected(
                                    delivery.delivery_id,
                                )));
                            }
                            Err(error) => return Err(error),
                        };
                    return Ok(Some(SlackReceive::QuestionLauncher {
                        delivery_id: delivery.delivery_id,
                        trigger_id,
                        interaction_correlation_ref: correlation,
                    }));
                }
                Ok(_) => delivery.normalize_interaction(binding, received_at),
                Err(error) => Err(error),
            },
        };
        match normalized {
            Ok(envelope) => Ok(Some(SlackReceive::Delivery(Box::new(envelope)))),
            Err(error) if !error.retryable => {
                if let Some(payload) = delivery.question_submission_errors(binding) {
                    self.socket
                        .acknowledge_with_payload(&delivery.delivery_id, Some(payload))?;
                    return Ok(None);
                }
                Ok(Some(SlackReceive::PermanentlyRejected(
                    delivery.delivery_id,
                )))
            }
            Err(error) => Err(error),
        }
    }

    /// Acknowledge only after the controller reports durable ingress.
    pub fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.socket.acknowledge(delivery_id)
    }

    #[cfg(unix)]
    pub(crate) fn thread_permalink(
        &self,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
        timeout: Duration,
    ) -> Result<String, RadioError> {
        validate_permalink_coordinates(conversation_id, provider_thread_id)?;
        let response = self.transport.call_bot_form_with_timeout(
            "chat.getPermalink",
            &[
                ("channel", conversation_id.as_str()),
                ("message_ts", provider_thread_id.as_str()),
            ],
            Some(timeout),
        )?;
        thread_permalink_response(&response.value, conversation_id, provider_thread_id)
    }

    #[cfg(unix)]
    pub(crate) fn post_mission_control_root(
        &self,
        conversation_id: &RadioId,
        request_id: &RadioId,
        text: &str,
    ) -> Result<RadioId, RadioError> {
        self.post_creation_root(conversation_id, request_id, text)
    }

    #[cfg(unix)]
    pub(crate) fn post_creation_root(
        &self,
        conversation_id: &RadioId,
        request_id: &RadioId,
        text: &str,
    ) -> Result<RadioId, RadioError> {
        let mut body = render_slack_creation_progress(text)?;
        body["channel"] = json!(conversation_id);
        body["client_msg_id"] = json!(deterministic_client_message_id(request_id, 0));
        body["unfurl_links"] = json!(false);
        body["unfurl_media"] = json!(false);
        let response = self.transport.call_bot("chat.postMessage", &body)?;
        let response_channel = json_id(&response.value, "/channel")?;
        if response_channel != *conversation_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack posted the Mission Control request to a crossed conversation",
            ));
        }
        let root = json_id(&response.value, "/ts")?;
        validate_permalink_coordinates(conversation_id, &root)?;
        Ok(root)
    }

    #[cfg(unix)]
    pub(crate) fn update_creation_root(
        &self,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
        text: &str,
    ) -> Result<(), RadioError> {
        validate_permalink_coordinates(conversation_id, provider_thread_id)?;
        let mut body = render_slack_creation_progress(text)?;
        body["channel"] = json!(conversation_id);
        body["ts"] = json!(provider_thread_id);
        let response = self.transport.call_bot("chat.update", &body)?;
        if json_id(&response.value, "/channel")? != *conversation_id
            || json_id(&response.value, "/ts")? != *provider_thread_id
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack creation update changed its root",
            ));
        }
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn post_creation_ready_reply(
        &self,
        conversation_id: &RadioId,
        root: &RadioId,
        application_id: &RadioId,
        marker: &str,
    ) -> Result<SlackCreationReadyUpdate, RadioError> {
        validate_permalink_coordinates(conversation_id, root)?;
        let mut body = render_slack_creation_progress(SLACK_CREATION_READY_TEXT)?;
        body["blocks"][0]["block_id"] = json!(marker);
        body["channel"] = json!(conversation_id);
        body["thread_ts"] = json!(root);
        body["client_msg_id"] = json!(deterministic_client_message_id(&RadioId::new(marker)?, 0));
        let response = self.transport.call_raw(
            "chat.postMessage",
            &self.transport.credentials.bot_token,
            &body,
        )?;
        ensure_scope_equality(&response.granted_scopes, &BOT_TOKEN_SCOPES)?;
        creation_ready_post_result(
            response.value,
            conversation_id,
            root,
            &self.identity,
            application_id,
            marker,
            response.retry_after_seconds,
        )
    }

    #[cfg(unix)]
    pub(crate) fn read_creation_ready_reply(
        &self,
        conversation_id: &RadioId,
        root: &RadioId,
        application_id: &RadioId,
        marker: &str,
    ) -> Result<RadioTimestamp, RadioError> {
        validate_permalink_coordinates(conversation_id, root)?;
        let response = self.transport.call_bot_history(
            "conversations.replies",
            &json!({
                "channel": conversation_id, "ts": root, "oldest": root,
                "inclusive": true, "limit": 100,
            }),
        )?;
        confirmed_creation_ready_reply(
            &response.value,
            conversation_id,
            root,
            &self.identity,
            application_id,
            marker,
        )
    }

    #[cfg(unix)]
    pub(crate) fn post_thread_notice(
        &self,
        conversation_id: &RadioId,
        provider_thread_id: &RadioId,
        request_id: &RadioId,
        text: &str,
    ) -> Result<RadioId, RadioError> {
        let response = self.transport.call_bot(
            "chat.postMessage",
            &json!({
                "channel": conversation_id,
                "thread_ts": provider_thread_id,
                "text": text,
                "client_msg_id": deterministic_client_message_id(request_id, 0),
                "unfurl_links": false,
                "unfurl_media": false,
            }),
        )?;
        let response_channel = json_id(&response.value, "/channel")?;
        if response_channel != *conversation_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack posted the notice to a crossed conversation",
            ));
        }
        json_id(&response.value, "/ts")
    }

    #[cfg(unix)]
    pub(crate) fn post_remote_pair_notice(
        &self,
        binding: &ProviderRoute,
        text: &str,
    ) -> Result<(), RadioError> {
        // Ephemeral delivery is deliberately single-attempt: neither codes nor
        // failed deliveries enter the durable outbox or ordinary channel history.
        let mut body = remote_pair_notice(binding, text);
        let result = self.transport.call_bot("chat.postEphemeral", &body);
        if let Some(Value::String(text)) = body.get_mut("text") {
            text.zeroize();
        }
        result.and_then(|response| remote_pair_receipt(response.value))
    }

    #[cfg(unix)]
    pub(crate) fn publish_app_home(
        &mut self,
        opened: &ProviderHomeOpened,
        view: &Value,
    ) -> Result<(), RadioError> {
        let application_id = self.application_id.as_ref().ok_or_else(|| {
            provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack App Home refresh has no authenticated application",
            )
        })?;
        let expected_provider = crate::ProviderIdentity::slack(
            stable_slack_id(
                "installation",
                &[self.identity.team_id.as_str(), application_id.as_str()],
            )?,
            self.identity.team_id.clone(),
            application_id.clone(),
        );
        if opened.provider != expected_provider {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack App Home refresh changed installation identity",
            ));
        }
        validate_slack_app_home(view)?;
        self.transport.call_bot(
            "views.publish",
            &json!({"user_id": opened.owner_user_id, "view": view}),
        )?;
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn refresh_app_home(
        &mut self,
        owner_user_id: &RadioId,
        view: &Value,
    ) -> Result<(), RadioError> {
        validate_slack_app_home(view)?;
        self.transport.call_bot(
            "views.publish",
            &json!({"user_id": owner_user_id, "view": view}),
        )?;
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn reject_app_home(
        &mut self,
        opened: &ProviderHomeOpened,
    ) -> Result<(), RadioError> {
        self.socket.acknowledge(&opened.delivery_id)
    }

    #[cfg(unix)]
    pub(crate) fn open_mission_control_steer(
        &mut self,
        request: &SlackMissionControlAgentControl,
    ) -> Result<(), RadioError> {
        let SlackMissionControlAgentAction::OpenSteer {
            trigger_id,
            interaction_correlation_ref,
        } = &request.action
        else {
            return Err(interaction_error(
                "Slack Mission Control action is not a steer launcher",
            ));
        };
        self.socket.acknowledge(&request.delivery_id)?;
        self.transport
            .open_mission_control_steer_modal(trigger_id.as_str(), interaction_correlation_ref)
    }

    #[cfg(unix)]
    pub(crate) fn start_question_view(
        &mut self,
        delivery: &RadioId,
        trigger: &str,
    ) -> Result<SlackModalRef, RadioError> {
        self.socket.acknowledge(delivery)?;
        let response = self.transport.call_bot("views.open", &json!({"trigger_id":trigger, "view":{
            "type":"modal", "title":{"type":"plain_text","text":"Answer questions"},
            "blocks":[{"type":"section","text":{"type":"plain_text","text":"Checking the open question with Codex…"}}]
        }}))?;
        slack_modal_ref(&response.value)
    }

    #[cfg(unix)]
    pub(crate) fn finish_question_view(
        &self,
        target: &SlackModalRef,
        binding: &ProviderRoute,
        form: Result<&Option<(OpaqueRef, Vec<ProviderInteractiveQuestion>)>, &RadioError>,
    ) -> Result<(), RadioError> {
        let mut request = if let Ok(Some((token, questions))) = form {
            render_question_modal_request(
                "view-update",
                token,
                questions,
                &binding.conversation_id,
                &binding.provider_thread_id,
            )?
        } else {
            let mut unavailable = render_pending_unavailable_modal_request("view-update")?;
            unavailable["view"]["blocks"][0]["text"]["text"] = if form.is_err() {
                "Spacesuit could not check this question with Codex. Close this window and open the question again to retry."
            } else {
                "This question is no longer open for this task. Check the conversation for its answer."
            }.into();
            unavailable
        };
        let response = self.transport.call_bot(
            "views.update",
            &json!({"view_id":target.view_id, "hash":target.hash, "view":request["view"].take()}),
        )?;
        updated_modal_hash(target, &response.value).map(|_| ())
    }

    #[cfg(unix)]
    pub(crate) fn open_mission_control_approval(
        &mut self,
        request: &SlackMissionControlAgentControl,
        binding: &ProviderRoute,
        text: &BoundedText,
    ) -> Result<(), RadioError> {
        let SlackMissionControlAgentAction::OpenApproval {
            trigger_id,
            interaction_correlation_ref,
        } = &request.action
        else {
            return Err(interaction_error(
                "Slack Mission Control action is not an approval launcher",
            ));
        };
        request.validate_binding(binding)?;
        self.socket.acknowledge(&request.delivery_id)?;
        self.transport.open_approval_modal(
            trigger_id.as_str(),
            interaction_correlation_ref,
            text,
            binding,
        )
    }

    #[cfg(unix)]
    pub(crate) fn open_mission_control_pending_unavailable(
        &mut self,
        request: &SlackMissionControlAgentControl,
        binding: &ProviderRoute,
    ) -> Result<(), RadioError> {
        let trigger_id = match &request.action {
            SlackMissionControlAgentAction::OpenQuestion { trigger_id, .. }
            | SlackMissionControlAgentAction::OpenApproval { trigger_id, .. } => trigger_id,
            _ => {
                return Err(interaction_error(
                    "Slack action is not a pending-request launcher",
                ));
            }
        };
        request.validate_binding(binding)?;
        let modal = render_pending_unavailable_modal_request(trigger_id.as_str())?;
        self.socket.acknowledge(&request.delivery_id)?;
        self.transport.call_bot("views.open", &modal)?;
        Ok(())
    }

    #[cfg(unix)]
    pub(crate) fn open_new_task_modal(
        &mut self,
        request: &SlackNewTaskRequest,
        view: &MissionControlCreationView<'_>,
    ) -> Result<SlackNewTaskViewRef, RadioError> {
        let SlackNewTaskAction::Open { trigger_id, .. } = &request.action else {
            return Err(interaction_error(
                "Slack New task request is not a launcher",
            ));
        };
        let view = render_slack_new_task_view(&request.launcher_correlation, view)?;
        self.socket.acknowledge(&request.delivery_id)?;
        let response = self.transport.call_bot(
            "views.open",
            &json!({"trigger_id": trigger_id.as_str(), "view": view}),
        )?;
        new_task_view_ref(&response.value)
    }

    #[cfg(unix)]
    pub(crate) fn update_new_task_modal(
        &self,
        target: &SlackNewTaskViewRef,
        launcher_correlation: &RadioId,
        view: &MissionControlCreationView<'_>,
    ) -> Result<String, RadioError> {
        let response = self.transport.call_bot(
            "views.update",
            &json!({
                "view_id": target.view_id, "hash": target.hash,
                "view": render_slack_new_task_view(launcher_correlation, view)?,
            }),
        )?;
        let updated = new_task_view_ref(&response.value)?;
        if updated.view_id != target.view_id {
            return Err(interaction_error(
                "Slack New task update changed its native view",
            ));
        }
        Ok(updated.hash)
    }

    /// The Hub calls this only after immutable creation admission is durable.
    #[cfg(unix)]
    pub(crate) fn acknowledge_new_task_submission(
        &mut self,
        delivery_id: &RadioId,
    ) -> Result<(), RadioError> {
        self.socket.acknowledge(delivery_id)
    }

    #[cfg(unix)]
    pub(crate) fn reject_new_task_submission(
        &mut self,
        delivery_id: &RadioId,
        view: &SlackNewTaskViewRef,
        field: MissionControlCreationField,
        message: &str,
    ) -> Result<(), RadioError> {
        self.socket.acknowledge_with_payload(
            delivery_id,
            Some(new_task_error_payload(view, field, message)?),
        )
    }

    #[cfg(unix)]
    pub(crate) fn open_settings_loading(
        &mut self,
        request: &SlackSettingsRequest,
    ) -> Result<SlackModalRef, RadioError> {
        let SlackSettingsAction::Open { trigger_id } = &request.action else {
            return Err(interaction_error(
                "Slack Settings request is not a launcher",
            ));
        };
        let view = render_settings_view(
            &request.metadata,
            &SettingsView {
                current_model: None,
                current_effort: None,
                model_choices: &[],
                effort_choices: &[],
                page_count: 0,
                state: SettingsViewState::Loading,
                notice: None,
            },
        )?;
        self.socket.acknowledge(&request.delivery_id)?;
        let response = self.transport.call_bot(
            "views.open",
            &json!({"trigger_id": trigger_id.as_str(), "view": view}),
        )?;
        slack_modal_ref(&response.value)
    }

    #[cfg(unix)]
    pub(crate) fn update_settings_view(
        &self,
        target: &SlackModalRef,
        metadata: &SlackSettingsMetadata,
        view: &SettingsView<'_>,
    ) -> Result<String, RadioError> {
        let response = self.transport.call_bot(
            "views.update",
            &json!({
                "view_id": target.view_id, "hash": target.hash,
                "view": render_settings_view(metadata, view)?,
            }),
        )?;
        updated_modal_hash(target, &response.value)
    }

    pub fn present(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
    ) -> Result<crate::ProviderDeliveryReceipt, RadioError> {
        self.present_with_owner_notification(envelope, artifacts, observed_at, None, None)
    }

    pub(crate) fn present_with_owner_notification(
        &self,
        envelope: &ProviderOutboundEnvelope,
        artifacts: &[ResultArtifactSource],
        observed_at: RadioTimestamp,
        notification_owner: Option<&RadioId>,
        notification_context: Option<(&str, &str)>,
    ) -> Result<crate::ProviderDeliveryReceipt, RadioError> {
        let provider_message_id = self.transport.post_presentation_with_owner_notification(
            envelope,
            artifacts,
            notification_owner,
            notification_context,
        )?;
        crate::ProviderDeliveryReceipt::new(
            envelope.presentation_id.clone(),
            envelope.job_id.clone(),
            envelope.command_id.clone(),
            crate::DeliveryState::Delivered,
            Some(provider_message_id),
            observed_at,
            None,
        )
    }

    pub fn acquire_attachments(
        &self,
        acquisition: &AttachmentAcquisition,
    ) -> Result<Vec<AcquiredAttachment>, RadioError> {
        let intent = acquisition.intent();
        let payload: Value = serde_json::from_slice(intent.provider_payload())
            .map_err(|_| malformed_provider("Slack attachment intent payload is not JSON"))?;
        validate_slack_attachment_payload(intent, &payload)?;
        let files = payload
            .pointer("/event/files")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed_provider("Slack attachment intent has no files"))?;
        if files.len() != acquisition.destinations.len() {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachment count changed after acknowledgement",
            ));
        }
        files
            .iter()
            .zip(&acquisition.destinations)
            .map(|(file, destination)| {
                if json_id_value(file, "id")? != destination.attachment_id {
                    return Err(provider_error(
                        RadioErrorCode::ProviderAttachment,
                        false,
                        "Slack attachment identity changed after acknowledgement",
                    ));
                }
                self.transport.download_attachment(file, destination)
            })
            .collect()
    }
}

pub struct SlackSocket {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlackSocketPayloadKind {
    EventsApi,
    Interactive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SlackInteractiveKind {
    Approval,
    ApprovalSubmission,
    QuestionLauncher,
    QuestionSubmission,
    SteerLauncher,
    SteerSubmission,
    Interrupt,
    ModelSelection,
    EffortSelection,
}

pub enum SlackSocketFrame {
    Idle,
    Hello { application_id: RadioId },
    Delivery(SlackSocketDelivery),
    Disconnect,
}

pub struct SlackSocketDelivery {
    pub delivery_id: RadioId,
    pub kind: SlackSocketPayloadKind,
    #[cfg(any(unix, test))]
    retry: bool,
    payload: Value,
}

impl SlackSocket {
    pub fn read(&mut self) -> Result<SlackSocketFrame, RadioError> {
        let message = match self.socket.read() {
            Ok(message) => message,
            Err(tungstenite::Error::Io(error))
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Ok(SlackSocketFrame::Idle);
            }
            Err(_) => {
                return Err(provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "Slack Socket Mode read failed",
                ));
            }
        };
        match message {
            Message::Text(text) => parse_socket_frame(text.as_str()),
            Message::Ping(payload) => {
                self.socket.send(Message::Pong(payload)).map_err(|_| {
                    provider_error(
                        RadioErrorCode::ProviderUnavailable,
                        true,
                        "Slack Socket Mode heartbeat failed",
                    )
                })?;
                Ok(SlackSocketFrame::Idle)
            }
            Message::Close(_) => Ok(SlackSocketFrame::Disconnect),
            Message::Pong(_) | Message::Frame(_) => Ok(SlackSocketFrame::Idle),
            Message::Binary(_) => Err(malformed_provider(
                "Slack Socket Mode sent an unsupported binary payload",
            )),
        }
    }

    /// Acknowledge only after the corresponding immutable ingress is durable.
    pub fn acknowledge(&mut self, delivery_id: &RadioId) -> Result<(), RadioError> {
        self.acknowledge_with_payload(delivery_id, None)
    }

    fn acknowledge_with_payload(
        &mut self,
        delivery_id: &RadioId,
        payload: Option<Value>,
    ) -> Result<(), RadioError> {
        let mut acknowledgement = json!({"envelope_id": delivery_id});
        if let Some(payload) = payload {
            acknowledgement["payload"] = payload;
        }
        self.socket
            .send(Message::Text(
                serde_json::to_string(&acknowledgement)
                    .map_err(|_| malformed_provider("Slack acknowledgement could not be encoded"))?
                    .into(),
            ))
            .map_err(|_| {
                provider_error(
                    RadioErrorCode::ProviderUnavailable,
                    true,
                    "Slack Socket Mode acknowledgement failed",
                )
            })
    }
}

fn set_socket_timeout(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> Result<(), RadioError> {
    let stream = match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream,
        MaybeTlsStream::Rustls(stream) => stream.get_ref(),
        _ => {
            return Err(provider_error(
                RadioErrorCode::Unsupported,
                false,
                "Slack Socket Mode TLS backend is unsupported",
            ));
        }
    };
    stream
        .set_read_timeout(Some(SOCKET_READ_TIMEOUT))
        .and_then(|()| stream.set_write_timeout(Some(SOCKET_WRITE_TIMEOUT)))
        .map_err(|_| {
            provider_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                "Slack Socket Mode I/O timeout could not be configured",
            )
        })
}

impl SlackSocketDelivery {
    #[cfg(any(unix, test))]
    fn remote_pair(
        &self,
        bot_user_id: &RadioId,
    ) -> Result<Option<SlackRemotePairDelivery>, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Ok(None);
        }
        let event = &self.payload["event"];
        let Some(new_device) = crate::slack::remote_pair_new_device(
            event
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            bot_user_id,
        ) else {
            return Ok(None);
        };
        if self.retry
            || event.get("subtype").is_some()
            || event.get("edited").is_some()
            || event.get("hidden").and_then(Value::as_bool) == Some(true)
            || event.get("bot_id").is_some()
            || !matches!(
                event.get("type").and_then(Value::as_str),
                Some("message" | "app_mention")
            )
            || event
                .get("files")
                .and_then(Value::as_array)
                .is_some_and(|files| !files.is_empty())
        {
            return Err(malformed_provider(
                "Remote pairing requires a fresh owner message without attachments",
            ));
        }
        Ok(Some(SlackRemotePairDelivery {
            delivery_id: self.delivery_id.clone(),
            message_id: json_id_value(event, "ts")?,
            new_device,
        }))
    }

    fn app_home_opened_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<ProviderHomeOpened>, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi
            || self.payload.pointer("/event/type").and_then(Value::as_str)
                != Some("app_home_opened")
        {
            return Ok(None);
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team_id")?;
        if api_app_id != *application_id || team_id != identity.team_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack App Home event does not match the authenticated installation",
            ));
        }
        if self.payload.pointer("/event/tab").and_then(Value::as_str) != Some("home") {
            return Err(malformed_provider(
                "Slack App Home event does not target the Home tab",
            ));
        }
        let owner_user_id = json_id(&self.payload, "/event/user")?;
        Ok(Some(ProviderHomeOpened {
            delivery_id: self.delivery_id.clone(),
            provider: crate::ProviderIdentity::slack(
                stable_slack_id("installation", &[team_id.as_str(), application_id.as_str()])?,
                team_id,
                api_app_id,
            ),
            owner_user_id,
        }))
    }

    fn authenticated_app_home_action<'a>(
        &'a self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
        expected_action_id: &str,
    ) -> Result<Option<AuthenticatedAppHomeAction<'a>>, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive
            || self.payload.get("type").and_then(Value::as_str) != Some("block_actions")
        {
            return Ok(None);
        }
        let actions = self
            .payload
            .get("actions")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed_provider("Slack App Home action is malformed"))?;
        let Some(action_id) = actions
            .first()
            .and_then(|action| action.get("action_id"))
            .and_then(Value::as_str)
        else {
            return Ok(None);
        };
        let navigation_action = expected_action_id == MISSION_CONTROL_NAVIGATION_ACTION_ID
            && (action_id == format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_all_work")
                || action_id == format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_projects"));
        if action_id != expected_action_id && !navigation_action {
            return Ok(None);
        }
        let (origin_error, identity_error) =
            if expected_action_id == MISSION_CONTROL_NAVIGATION_ACTION_ID {
                (
                    "Slack Mission Control navigation is not from App Home",
                    "Slack Mission Control navigation changed installation identity",
                )
            } else if expected_action_id == MISSION_CONTROL_LIFECYCLE_ACTION_ID {
                (
                    "Slack Mission Control lifecycle action is not from App Home",
                    "Slack Mission Control lifecycle action changed installation identity",
                )
            } else if expected_action_id == MISSION_CONTROL_ENVIRONMENT_ACTION_ID {
                (
                    "Slack Mission Control environment action is not from App Home",
                    "Slack Mission Control environment action changed installation identity",
                )
            } else if expected_action_id == MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID {
                (
                    "Slack Mission Control notification selection is not from App Home",
                    "Slack Mission Control notification selection changed installation identity",
                )
            } else {
                (
                    "Slack Mission Control agent action is not from App Home",
                    "Slack Mission Control agent action changed installation identity",
                )
            };
        if actions.len() != 1
            || self
                .payload
                .pointer("/container/type")
                .and_then(Value::as_str)
                != Some("view")
            || self.payload.pointer("/view/type").and_then(Value::as_str) != Some("home")
        {
            return Err(malformed_provider(origin_error));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        if api_app_id != *application_id || team_id != identity.team_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                identity_error,
            ));
        }
        Ok(Some(AuthenticatedAppHomeAction {
            action: &actions[0],
            provider: crate::ProviderIdentity::slack(
                stable_slack_id("installation", &[team_id.as_str(), application_id.as_str()])?,
                team_id,
                api_app_id,
            ),
            owner_user_id: json_id(&self.payload, "/user/id")?,
        }))
    }

    fn mission_control_navigation_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<ProviderNavigationRequest>, RadioError> {
        let Some(authenticated) = self.authenticated_app_home_action(
            identity,
            application_id,
            MISSION_CONTROL_NAVIGATION_ACTION_ID,
        )?
        else {
            return Ok(None);
        };
        let AuthenticatedAppHomeAction {
            action,
            provider,
            owner_user_id,
        } = authenticated;
        let direct_value = action.get("value").and_then(Value::as_str);
        let selected_value = action
            .pointer("/selected_option/value")
            .and_then(Value::as_str);
        let correlation = match (direct_value, selected_value) {
            (Some(value), None) | (None, Some(value))
                if value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS =>
            {
                value
            }
            _ => {
                return Err(malformed_provider(
                    "Slack Mission Control navigation correlation is malformed",
                ));
            }
        };
        let route_correlation = RadioId::new(correlation.to_owned()).map_err(|_| {
            malformed_provider("Slack Mission Control navigation correlation is malformed")
        })?;
        let action_timestamp = json_id_value(action, "action_ts")?;
        let content_digest = Digest::of_json(&json!({
            "kind": "spacesuit-slack-mission-control-navigation-v1",
            "installationId": &provider.installation_id,
            "ownerUserId": &owner_user_id,
            "routeCorrelation": &route_correlation,
            "actionTimestamp": &action_timestamp,
        }))
        .map_err(|_| {
            malformed_provider("Slack Mission Control navigation cannot be canonicalized")
        })?;
        let request_id = stable_slack_id(
            "mission-control-navigation",
            &[
                provider.installation_id.as_str(),
                owner_user_id.as_str(),
                route_correlation.as_str(),
                action_timestamp.as_str(),
            ],
        )?;
        Ok(Some(ProviderNavigationRequest {
            delivery_id: self.delivery_id.clone(),
            request_id,
            provider,
            owner_user_id,
            route_correlation,
            content_digest,
        }))
    }

    fn mission_control_notification_policy_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<ProviderNotificationRequest>, RadioError> {
        let Some(AuthenticatedAppHomeAction {
            action,
            provider,
            owner_user_id,
        }) = self.authenticated_app_home_action(
            identity,
            application_id,
            MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID,
        )?
        else {
            return Ok(None);
        };
        if action.get("type").and_then(Value::as_str) != Some("static_select")
            || action.get("value").is_some()
            || action.get("selected_options").is_some()
        {
            return Err(malformed_provider(
                "Slack Mission Control notification selection is malformed",
            ));
        }
        let selected = action
            .pointer("/selected_option/value")
            .and_then(Value::as_str)
            .filter(|value| value.chars().count() <= MAX_SLACK_OPTION_VALUE_CHARACTERS)
            .ok_or_else(|| {
                malformed_provider("Slack Mission Control notification selection is malformed")
            })?;
        let route_correlation = RadioId::new(selected.to_owned()).map_err(|_| {
            malformed_provider("Slack Mission Control notification correlation is malformed")
        })?;
        Ok(Some(ProviderNotificationRequest {
            delivery_id: self.delivery_id.clone(),
            provider,
            owner_user_id,
            route_correlation,
        }))
    }

    fn settings_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<SlackSettingsRequest>, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive {
            return Ok(None);
        }
        if self
            .payload
            .pointer("/actions/0/action_id")
            .and_then(Value::as_str)
            == Some(MISSION_CONTROL_MORE_ACTION_ID)
            && let Some((MISSION_CONTROL_MORE_MODELS, correlation)) = self
                .payload
                .pointer("/actions/0/selected_option/value")
                .and_then(Value::as_str)
                .and_then(|value| value.split_once('|'))
        {
            let Some(AuthenticatedAppHomeAction {
                provider,
                owner_user_id,
                ..
            }) = self.authenticated_app_home_action(
                identity,
                application_id,
                MISSION_CONTROL_MORE_ACTION_ID,
            )?
            else {
                return Ok(None);
            };
            let trigger_id = self
                .payload
                .get("trigger_id")
                .and_then(Value::as_str)
                .filter(|value| {
                    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
                })
                .ok_or_else(|| malformed_provider("Slack Settings trigger is malformed"))?;
            let metadata = SlackSettingsMetadata {
                route_correlation: RadioId::new(correlation.to_owned())?,
                page: 0,
            };
            settings_metadata_json(&metadata)?;
            return Ok(Some(SlackSettingsRequest {
                delivery_id: self.delivery_id.clone(),
                provider,
                owner_user_id,
                metadata,
                action: SlackSettingsAction::Open {
                    trigger_id: Zeroizing::new(trigger_id.to_owned()),
                },
            }));
        }
        if self
            .payload
            .pointer("/view/callback_id")
            .and_then(Value::as_str)
            != Some(SETTINGS_MODAL_CALLBACK_ID)
        {
            return Ok(None);
        }
        let payload_type = self.payload.get("type").and_then(Value::as_str);
        if !matches!(payload_type, Some("block_actions" | "view_closed"))
            || self.payload.pointer("/view/type").and_then(Value::as_str) != Some("modal")
        {
            return Err(malformed_provider(
                "Slack Settings interaction is not from its modal",
            ));
        }
        let team_id = json_id(&self.payload, "/team/id")?;
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        if team_id != identity.team_id || api_app_id != *application_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack Settings changed installation identity",
            ));
        }
        let provider = crate::ProviderIdentity::slack(
            stable_slack_id("installation", &[team_id.as_str(), api_app_id.as_str()])?,
            team_id,
            api_app_id,
        );
        let owner_user_id = json_id(&self.payload, "/user/id")?;
        let encoded_metadata = self
            .payload
            .pointer("/view/private_metadata")
            .and_then(Value::as_str)
            .filter(|value| value.len() <= MAX_SETTINGS_METADATA_BYTES)
            .ok_or_else(|| malformed_provider("Slack Settings metadata is malformed"))?;
        let metadata: SlackSettingsMetadata = serde_json::from_str(encoded_metadata)
            .map_err(|_| malformed_provider("Slack Settings metadata is malformed"))?;
        settings_metadata_json(&metadata)?;
        let action = if payload_type == Some("view_closed") {
            SlackSettingsAction::Close {
                view_id: json_id(&self.payload, "/view/id")?,
            }
        } else {
            let view = slack_modal_ref(&self.payload)?;
            if self
                .payload
                .pointer("/container/type")
                .and_then(Value::as_str)
                != Some("view")
                || json_id(&self.payload, "/container/view_id")? != view.view_id
            {
                return Err(malformed_provider(
                    "Slack Settings action changed its native view",
                ));
            }
            let actions = self
                .payload
                .get("actions")
                .and_then(Value::as_array)
                .filter(|actions| actions.len() == 1)
                .ok_or_else(|| malformed_provider("Slack Settings action is malformed"))?;
            let action = &actions[0];
            match action.get("action_id").and_then(Value::as_str) {
                Some(SETTINGS_MODEL_ACTION_ID | SETTINGS_EFFORT_ACTION_ID) => {
                    let action_kind = if action["action_id"] == SETTINGS_MODEL_ACTION_ID {
                        ActionKind::SetModel
                    } else {
                        ActionKind::SetEffort
                    };
                    let choice = action
                        .pointer("/selected_option/value")
                        .and_then(Value::as_str)
                        .filter(|value| value.len() <= MAX_SLACK_OPTION_VALUE_CHARACTERS)
                        .ok_or_else(|| malformed_provider("Slack Settings choice is malformed"))?;
                    let choice = RadioId::new(choice.to_owned())?;
                    let message_id = json_id_value(action, "action_ts")?;
                    let provider_timestamp = slack_timestamp(&message_id)?;
                    // Use only the original authenticated event. Catalog resolution,
                    // delivery retries and replaceable view state cannot change identity.
                    let content_digest = Digest::of_json(&json!({
                        "kind": "spacesuit-slack-settings-v1", "provider": &provider,
                        "ownerUserId": &owner_user_id, "viewId": &view.view_id,
                        "action": action_kind, "choice": &choice, "actionTimestamp": &message_id,
                    }))
                    .map_err(|_| {
                        malformed_provider("Slack Settings action cannot be canonicalized")
                    })?;
                    let job_id = stable_slack_id("settings", &[content_digest.as_str()])?;
                    SlackSettingsAction::Select {
                        view,
                        action_kind,
                        choice,
                        job_id,
                        message_id,
                        provider_timestamp,
                        content_digest,
                    }
                }
                Some(SETTINGS_PREVIOUS_PAGE_ACTION_ID | SETTINGS_NEXT_PAGE_ACTION_ID) => {
                    let page = action
                        .get("value")
                        .and_then(Value::as_str)
                        .and_then(|value| value.parse::<u8>().ok())
                        .filter(|page| *page < 10)
                        .ok_or_else(|| malformed_provider("Slack Settings page is malformed"))?;
                    SlackSettingsAction::Page { view, page }
                }
                Some(SETTINGS_REFRESH_ACTION_ID) => SlackSettingsAction::Refresh { view },
                _ => return Err(malformed_provider("Slack Settings action is unsupported")),
            }
        };
        Ok(Some(SlackSettingsRequest {
            delivery_id: self.delivery_id.clone(),
            provider,
            owner_user_id,
            metadata,
            action,
        }))
    }

    fn mission_control_agent_control_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<SlackMissionControlAgentControl>, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive {
            return Ok(None);
        }
        let payload_type = self.payload.get("type").and_then(Value::as_str);
        if payload_type == Some("view_submission")
            && self
                .payload
                .pointer("/view/callback_id")
                .and_then(Value::as_str)
                == Some(MISSION_CONTROL_STEER_MODAL_CALLBACK_ID)
        {
            return self
                .mission_control_steer_submission(identity, application_id)
                .map(Some);
        }
        if payload_type != Some("block_actions") {
            return Ok(None);
        }
        let actions = self
            .payload
            .get("actions")
            .and_then(Value::as_array)
            .ok_or_else(|| malformed_provider("Slack App Home action is malformed"))?;
        let Some(action_id) = actions
            .first()
            .and_then(|action| action.get("action_id"))
            .and_then(Value::as_str)
        else {
            return Ok(None);
        };
        if !matches!(
            action_id,
            MISSION_CONTROL_STEER_ACTION_ID
                | MISSION_CONTROL_ANSWER_ACTION_ID
                | MISSION_CONTROL_REVIEW_ACTION_ID
                | MISSION_CONTROL_INTERRUPT_ACTION_ID
                | MISSION_CONTROL_STATUS_ACTION_ID
                | MISSION_CONTROL_MORE_ACTION_ID
        ) {
            return Ok(None);
        }
        let Some(authenticated) =
            self.authenticated_app_home_action(identity, application_id, action_id)?
        else {
            return Ok(None);
        };
        let AuthenticatedAppHomeAction {
            action,
            provider,
            owner_user_id,
        } = authenticated;
        let (route_correlation, normalized_action, normalized_kind) = match action_id {
            MISSION_CONTROL_STEER_ACTION_ID
            | MISSION_CONTROL_ANSWER_ACTION_ID
            | MISSION_CONTROL_REVIEW_ACTION_ID => {
                let interaction_correlation_ref = action
                    .get("value")
                    .and_then(Value::as_str)
                    .filter(|value| value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS)
                    .ok_or_else(|| {
                        malformed_provider(
                            "Slack Mission Control launcher correlation is malformed",
                        )
                    })
                    .and_then(|value| {
                        OpaqueRef::new(value.to_owned()).map_err(|_| {
                            malformed_provider(
                                "Slack Mission Control launcher correlation is malformed",
                            )
                        })
                    })?;
                let trigger_id = self
                    .payload
                    .get("trigger_id")
                    .and_then(Value::as_str)
                    .filter(|value| {
                        (1..=512).contains(&value.len()) && !value.chars().any(char::is_control)
                    })
                    .ok_or_else(|| {
                        malformed_provider("Slack Mission Control launcher has no valid trigger")
                    })?;
                let trigger_id = Zeroizing::new(trigger_id.to_owned());
                let (launcher, kind) = match action_id {
                    MISSION_CONTROL_ANSWER_ACTION_ID => (
                        SlackMissionControlAgentAction::OpenQuestion {
                            trigger_id,
                            interaction_correlation_ref,
                        },
                        "answer",
                    ),
                    MISSION_CONTROL_REVIEW_ACTION_ID => (
                        SlackMissionControlAgentAction::OpenApproval {
                            trigger_id,
                            interaction_correlation_ref,
                        },
                        "review",
                    ),
                    _ => (
                        SlackMissionControlAgentAction::OpenSteer {
                            trigger_id,
                            interaction_correlation_ref,
                        },
                        "steer",
                    ),
                };
                (None, launcher, kind)
            }
            MISSION_CONTROL_INTERRUPT_ACTION_ID => {
                let interaction_correlation_ref = action
                    .get("value")
                    .and_then(Value::as_str)
                    .filter(|value| value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS)
                    .ok_or_else(|| {
                        malformed_provider(
                            "Slack Mission Control interrupt correlation is malformed",
                        )
                    })
                    .and_then(|value| {
                        OpaqueRef::new(value.to_owned()).map_err(|_| {
                            malformed_provider(
                                "Slack Mission Control interrupt correlation is malformed",
                            )
                        })
                    })?;
                (
                    None,
                    SlackMissionControlAgentAction::Dispatch(InboundAction::interactive_interrupt(
                        interaction_correlation_ref,
                    )),
                    "interrupt",
                )
            }
            MISSION_CONTROL_STATUS_ACTION_ID => (
                Some(json_id_value(action, "value")?),
                SlackMissionControlAgentAction::Dispatch(InboundAction::Status),
                "status",
            ),
            MISSION_CONTROL_MORE_ACTION_ID => {
                let selected = action
                    .pointer("/selected_option/value")
                    .and_then(Value::as_str)
                    .filter(|value| value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS)
                    .ok_or_else(|| {
                        malformed_provider("Slack Mission Control More selection is malformed")
                    })?;
                let (operation, correlation) = selected.split_once('|').ok_or_else(|| {
                    malformed_provider("Slack Mission Control More selection is malformed")
                })?;
                let action = match operation {
                    MISSION_CONTROL_MORE_FORK => InboundAction::ForkThread,
                    MISSION_CONTROL_MORE_MODELS => InboundAction::ListModels,
                    MISSION_CONTROL_MORE_ARCHIVE => InboundAction::ArchiveThread,
                    _ => {
                        return Err(malformed_provider(
                            "Slack Mission Control More operation is unsupported",
                        ));
                    }
                };
                (
                    Some(RadioId::new(correlation.to_owned()).map_err(|_| {
                        malformed_provider("Slack Mission Control correlation is malformed")
                    })?),
                    SlackMissionControlAgentAction::Dispatch(action),
                    operation,
                )
            }
            _ => unreachable!("Mission Control action identity was closed above"),
        };
        let route_selector = route_correlation
            .as_ref()
            .map(RadioId::as_str)
            .or_else(|| {
                normalized_action
                    .interaction_correlation_ref()
                    .map(OpaqueRef::as_str)
            })
            .ok_or_else(|| malformed_provider("Slack Mission Control route is malformed"))?;
        let action_timestamp = json_id_value(action, "action_ts")?;
        let provider_timestamp = slack_timestamp(&action_timestamp)?;
        let content_digest = Digest::of_json(&json!({
            "kind": "spacesuit-slack-mission-control-agent-v1",
            "installationId": &provider.installation_id,
            "ownerUserId": &owner_user_id,
            "routeSelector": route_selector,
            "actionId": action_id,
            "normalizedAction": normalized_kind,
            "actionTimestamp": &action_timestamp,
        }))
        .map_err(|_| malformed_provider("Slack Mission Control action cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "mission-control-agent",
            &[
                provider.installation_id.as_str(),
                owner_user_id.as_str(),
                route_selector,
                normalized_kind,
                action_timestamp.as_str(),
            ],
        )?;
        Ok(Some(SlackMissionControlAgentControl {
            delivery_id: self.delivery_id.clone(),
            job_id,
            message_id: action_timestamp,
            provider_timestamp: Some(provider_timestamp),
            provider,
            owner_user_id,
            route_correlation,
            action: normalized_action,
            content_digest,
        }))
    }

    fn mission_control_lifecycle_control_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<ProviderLifecycleControl>, RadioError> {
        let Some(authenticated) = self.authenticated_app_home_action(
            identity,
            application_id,
            MISSION_CONTROL_LIFECYCLE_ACTION_ID,
        )?
        else {
            return Ok(None);
        };
        let AuthenticatedAppHomeAction {
            action: slack_action,
            provider,
            owner_user_id,
        } = authenticated;
        let selected = match slack_action.get("type").and_then(Value::as_str) {
            Some("button") => slack_action.get("value"),
            _ => slack_action.pointer("/selected_option/value"),
        }
        .and_then(Value::as_str)
        .filter(|value| value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS)
        .ok_or_else(|| {
            malformed_provider("Slack Mission Control lifecycle selection is malformed")
        })?;
        let (operation, correlation) = selected.split_once('|').ok_or_else(|| {
            malformed_provider("Slack Mission Control lifecycle selection is malformed")
        })?;
        let action = match operation {
            "stop" => HubLifecycleAction::Stop,
            "restart" => HubLifecycleAction::Restart,
            "delete" if slack_action.get("type").and_then(Value::as_str) == Some("button") => {
                HubLifecycleAction::Delete
            }
            _ => {
                return Err(malformed_provider(
                    "Slack Mission Control lifecycle operation is unsupported",
                ));
            }
        };
        let route_correlation = RadioId::new(correlation.to_owned()).map_err(|_| {
            malformed_provider("Slack Mission Control lifecycle correlation is malformed")
        })?;
        let action_timestamp = json_id_value(slack_action, "action_ts")?;
        let content_digest = Digest::of_json(&json!({
            "kind": "spacesuit-slack-mission-control-lifecycle-v1",
            "installationId": &provider.installation_id,
            "ownerUserId": &owner_user_id,
            "routeCorrelation": &route_correlation,
            "action": operation,
            "actionTimestamp": &action_timestamp,
        }))
        .map_err(|_| {
            malformed_provider("Slack Mission Control lifecycle action cannot be canonicalized")
        })?;
        let job_id = stable_slack_id(
            "mission-control-lifecycle",
            &[
                provider.installation_id.as_str(),
                owner_user_id.as_str(),
                route_correlation.as_str(),
                operation,
                action_timestamp.as_str(),
            ],
        )?;
        Ok(Some(ProviderLifecycleControl {
            delivery_id: self.delivery_id.clone(),
            job_id,
            provider,
            owner_user_id,
            route_correlation,
            action,
            content_digest,
        }))
    }

    fn new_task_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<SlackNewTaskRequest>, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive {
            return Ok(None);
        }
        let action_id = self
            .payload
            .pointer("/actions/0/action_id")
            .and_then(Value::as_str);
        let context = match action_id {
            Some(MISSION_CONTROL_NEW_TASK_ACTION_ID) => Some(ProviderCreationContext::Global),
            Some(MISSION_CONTROL_NEW_PROJECT_TASK_ACTION_ID) => {
                Some(ProviderCreationContext::Project)
            }
            Some(MISSION_CONTROL_ENVIRONMENT_ACTION_ID) => {
                Some(ProviderCreationContext::Environment)
            }
            _ => None,
        };
        if let Some(context) = context {
            let Some(authenticated) = self.authenticated_app_home_action(
                identity,
                application_id,
                action_id.expect("matched launcher action"),
            )?
            else {
                return Ok(None);
            };
            let environment = context == ProviderCreationContext::Environment;
            if json_id(&self.payload, "/container/view_id")? != json_id(&self.payload, "/view/id")?
                || authenticated.action.get("type").and_then(Value::as_str)
                    != Some(if environment {
                        "static_select"
                    } else {
                        "button"
                    })
                || (environment && authenticated.action.get("value").is_some())
                || (!environment && authenticated.action.get("selected_option").is_some())
            {
                return Err(interaction_error("Slack New task launcher is malformed"));
            }
            let value = if context == ProviderCreationContext::Environment {
                authenticated.action.pointer("/selected_option/value")
            } else {
                authenticated.action.get("value")
            };
            let launcher_correlation = new_task_correlation(value)?;
            let trigger_id = self
                .payload
                .get("trigger_id")
                .and_then(Value::as_str)
                .filter(|value| {
                    !value.is_empty() && value.len() <= 512 && !value.chars().any(char::is_control)
                })
                .ok_or_else(|| interaction_error("Slack New task trigger is malformed"))?;
            return Ok(Some(SlackNewTaskRequest {
                delivery_id: self.delivery_id.clone(),
                provider: authenticated.provider,
                owner_user_id: authenticated.owner_user_id,
                launcher_correlation,
                action: SlackNewTaskAction::Open {
                    context,
                    trigger_id: Zeroizing::new(trigger_id.to_owned()),
                },
            }));
        }
        if self
            .payload
            .pointer("/view/callback_id")
            .and_then(Value::as_str)
            != Some(NEW_TASK_MODAL_CALLBACK_ID)
        {
            return Ok(None);
        }
        let kind = self.payload.get("type").and_then(Value::as_str);
        if !matches!(
            kind,
            Some("block_actions" | "view_submission" | "view_closed")
        ) || self.payload.pointer("/view/type").and_then(Value::as_str) != Some("modal")
        {
            return Err(interaction_error(
                "Slack New task interaction is not from its modal",
            ));
        }
        let team_id = json_id(&self.payload, "/team/id")?;
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        if team_id != identity.team_id || api_app_id != *application_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack New task changed installation identity",
            ));
        }
        let provider = crate::ProviderIdentity::slack(
            stable_slack_id("installation", &[team_id.as_str(), api_app_id.as_str()])?,
            team_id,
            api_app_id,
        );
        let owner_user_id = json_id(&self.payload, "/user/id")?;
        let metadata: SlackNewTaskMetadata = serde_json::from_str(
            self.payload
                .pointer("/view/private_metadata")
                .and_then(Value::as_str)
                .filter(|value| value.len() <= MAX_NEW_TASK_METADATA_BYTES)
                .ok_or_else(|| interaction_error("Slack New task metadata is malformed"))?,
        )
        .map_err(|_| interaction_error("Slack New task metadata is malformed"))?;
        new_task_metadata_json(&metadata.launcher_correlation)?;
        let action = if kind == Some("view_closed") {
            SlackNewTaskAction::Close {
                view_id: json_id(&self.payload, "/view/id")?,
            }
        } else {
            let view = new_task_view_ref(&self.payload)?;
            let selection = new_task_selection(&self.payload, kind == Some("view_submission"))?;
            if kind == Some("view_submission") {
                if self.payload.get("actions").is_some() {
                    return Err(interaction_error(
                        "Slack New task submission contains an action",
                    ));
                }
                SlackNewTaskAction::Submit { view, selection }
            } else {
                if self
                    .payload
                    .pointer("/container/type")
                    .and_then(Value::as_str)
                    != Some("view")
                    || json_id(&self.payload, "/container/view_id")? != view.view_id
                {
                    return Err(interaction_error(
                        "Slack New task action changed its native view",
                    ));
                }
                let actions = self
                    .payload
                    .get("actions")
                    .and_then(Value::as_array)
                    .filter(|actions| actions.len() == 1)
                    .ok_or_else(|| interaction_error("Slack New task action is malformed"))?;
                match actions[0].get("action_id").and_then(Value::as_str) {
                    Some(NEW_TASK_REFRESH_ACTION_ID) => {
                        if actions[0].get("type").and_then(Value::as_str) != Some("button")
                            || actions[0].get("value").is_some()
                            || actions[0].get("selected_option").is_some()
                        {
                            return Err(interaction_error(
                                "Slack New task refresh action is malformed",
                            ));
                        }
                        SlackNewTaskAction::Refresh { view, selection }
                    }
                    Some(
                        NEW_TASK_PROJECT_ACTION_ID
                        | NEW_TASK_MODE_ACTION_ID
                        | NEW_TASK_TARGET_ACTION_ID
                        | NEW_TASK_SOURCE_ACTION_ID,
                    ) => {
                        let block_id = actions[0]
                            .get("block_id")
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                interaction_error("Slack New task action has no native input")
                            })?;
                        let (_, expected_action, expected_type) = new_task_field(block_id)?;
                        let field = self
                            .payload
                            .pointer("/view/state/values")
                            .and_then(|values| values.get(block_id))
                            .and_then(|block| block.get(expected_action))
                            .ok_or_else(|| {
                                interaction_error("Slack New task action changed its input")
                            })?;
                        if actions[0].get("action_id").and_then(Value::as_str)
                            != Some(expected_action)
                            || actions[0].get("type").and_then(Value::as_str) != Some(expected_type)
                            || actions[0].get("value").is_some()
                            || actions[0].pointer("/selected_option/value")
                                != field.pointer("/selected_option/value")
                        {
                            return Err(interaction_error(
                                "Slack New task action changed its input",
                            ));
                        }
                        SlackNewTaskAction::Change { view, selection }
                    }
                    Some(
                        NEW_TASK_PROJECT_PREVIOUS_ACTION_ID
                        | NEW_TASK_PROJECT_NEXT_ACTION_ID
                        | NEW_TASK_TARGET_PREVIOUS_ACTION_ID
                        | NEW_TASK_TARGET_NEXT_ACTION_ID
                        | NEW_TASK_SHARED_PREVIOUS_ACTION_ID
                        | NEW_TASK_SHARED_NEXT_ACTION_ID,
                    ) => {
                        if actions[0].get("type").and_then(Value::as_str) != Some("button")
                            || actions[0].get("selected_option").is_some()
                        {
                            return Err(interaction_error(
                                "Slack New task page action is malformed",
                            ));
                        }
                        SlackNewTaskAction::Page {
                            view,
                            selection,
                            page_correlation: new_task_correlation(actions[0].get("value"))?,
                        }
                    }
                    _ => return Err(interaction_error("Slack New task action is unsupported")),
                }
            }
        };
        Ok(Some(SlackNewTaskRequest {
            delivery_id: self.delivery_id.clone(),
            provider,
            owner_user_id,
            launcher_correlation: metadata.launcher_correlation,
            action,
        }))
    }

    fn mission_control_steer_submission(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<SlackMissionControlAgentControl, RadioError> {
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        if api_app_id != *application_id || team_id != identity.team_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack Mission Control steer changed installation identity",
            ));
        }
        let provider = crate::ProviderIdentity::slack(
            stable_slack_id("installation", &[team_id.as_str(), application_id.as_str()])?,
            team_id,
            api_app_id,
        );
        let owner_user_id = json_id(&self.payload, "/user/id")?;
        let metadata: SlackMissionControlSteerMetadata = serde_json::from_str(
            self.payload
                .pointer("/view/private_metadata")
                .and_then(Value::as_str)
                .filter(|value| value.chars().count() <= MAX_SLACK_MODAL_METADATA_CHARACTERS)
                .ok_or_else(|| {
                    malformed_provider("Slack Mission Control steer metadata is malformed")
                })?,
        )
        .map_err(|_| malformed_provider("Slack Mission Control steer metadata is malformed"))?;
        let text = BoundedText::new(
            self.payload
                .pointer("/view/state/values/spacesuit_radio_steer_input/spacesuit_radio_steer_text/value")
                .and_then(Value::as_str)
                .filter(|value| value.chars().count() <= MAX_STEER_MODAL_CHARACTERS)
                .ok_or_else(|| malformed_provider("Slack Mission Control steer text is malformed"))?
                .to_owned(),
        )?;
        let message_id = json_id(&self.payload, "/view/id")?;
        let content_digest = Digest::of_json(&json!({
            "kind": "spacesuit-slack-mission-control-steer-v1",
            "installationId": &provider.installation_id,
            "ownerUserId": &owner_user_id,
            "interactionCorrelationRef": &metadata.interaction_correlation_ref,
            "messageId": &message_id,
            "text": text.as_str(),
        }))
        .map_err(|_| malformed_provider("Slack Mission Control steer cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "mission-control-agent",
            &[
                provider.installation_id.as_str(),
                owner_user_id.as_str(),
                metadata.interaction_correlation_ref.as_str(),
                message_id.as_str(),
            ],
        )?;
        Ok(SlackMissionControlAgentControl {
            delivery_id: self.delivery_id.clone(),
            job_id,
            message_id,
            provider_timestamp: None,
            provider,
            owner_user_id,
            route_correlation: None,
            action: SlackMissionControlAgentAction::Dispatch(InboundAction::interactive_steer(
                text,
                metadata.interaction_correlation_ref,
            )),
            content_digest,
        })
    }

    fn route_candidate(
        &self,
        identity: &SlackAuthIdentity,
        application_id: &RadioId,
    ) -> Result<Option<ProviderRouteCandidate>, RadioError> {
        let (api_app_id, team_id) = match self.kind {
            SlackSocketPayloadKind::EventsApi => (
                json_id(&self.payload, "/api_app_id")?,
                json_id(&self.payload, "/team_id")?,
            ),
            SlackSocketPayloadKind::Interactive => (
                json_id(&self.payload, "/api_app_id")?,
                json_id(&self.payload, "/team/id")?,
            ),
        };
        if api_app_id != *application_id || team_id != identity.team_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack delivery does not match the authenticated installation",
            ));
        }
        if self
            .payload
            .get("is_ext_shared_channel")
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack delivery came from an externally shared conversation",
            ));
        }
        let provider = crate::ProviderIdentity::slack(
            stable_slack_id("installation", &[team_id.as_str(), application_id.as_str()])?,
            team_id,
            api_app_id,
        );
        let (owner_user_id, conversation_id, provider_thread_id, is_new_root) = match self.kind {
            SlackSocketPayloadKind::EventsApi => {
                let event = self
                    .payload
                    .get("event")
                    .and_then(Value::as_object)
                    .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
                if event.contains_key("bot_id") {
                    return Ok(None);
                }
                let owner_user_id = json_id_value(&Value::Object(event.clone()), "user")?;
                let conversation_id = json_id_value(&Value::Object(event.clone()), "channel")?;
                let message_id = json_id_value(&Value::Object(event.clone()), "ts")?;
                let provider_thread_id = event
                    .get("thread_ts")
                    .and_then(Value::as_str)
                    .map(|value| RadioId::new(value.to_owned()))
                    .transpose()?
                    .unwrap_or_else(|| message_id.clone());
                (
                    owner_user_id,
                    conversation_id,
                    provider_thread_id,
                    !event.contains_key("thread_ts"),
                )
            }
            SlackSocketPayloadKind::Interactive
                if self.payload.get("type").and_then(Value::as_str) == Some("view_submission") =>
            {
                let (conversation_id, provider_thread_id) = self.modal_route()?;
                (
                    json_id(&self.payload, "/user/id")?,
                    conversation_id,
                    provider_thread_id,
                    false,
                )
            }
            SlackSocketPayloadKind::Interactive => (
                json_id(&self.payload, "/user/id")?,
                json_id(&self.payload, "/container/channel_id")?,
                json_id(&self.payload, "/message/thread_ts")?,
                false,
            ),
        };
        Ok(Some(ProviderRouteCandidate {
            provider,
            owner_user_id,
            conversation_id,
            provider_thread_id,
            is_new_root,
        }))
    }

    fn steer_modal_metadata(&self) -> Result<SlackSteerModalMetadata, RadioError> {
        let value = self
            .payload
            .pointer("/view/private_metadata")
            .and_then(Value::as_str)
            .filter(|value| value.len() <= 3_000)
            .ok_or_else(|| interaction_error("Slack steer submission has no route metadata"))?;
        serde_json::from_str(value)
            .map_err(|_| interaction_error("Slack steer submission route metadata is malformed"))
    }

    fn question_modal_metadata(&self) -> Result<SlackQuestionModalMetadata, RadioError> {
        let value = self
            .payload
            .pointer("/view/private_metadata")
            .and_then(Value::as_str)
            .filter(|value| value.chars().count() <= MAX_SLACK_MODAL_METADATA_CHARACTERS)
            .ok_or_else(|| interaction_error("Slack question submission has no route metadata"))?;
        let mut metadata: SlackQuestionModalMetadata =
            serde_json::from_str(value).map_err(|_| {
                interaction_error("Slack question submission route metadata is malformed")
            })?;
        metadata.restore_view_choices(&self.payload["view"])?;
        validate_question_answer_schemas(&metadata.questions)?;
        OpaqueRef::new(metadata.correlation.clone())?;
        Ok(metadata)
    }

    fn approval_modal_metadata(&self) -> Result<SlackApprovalModalMetadata, RadioError> {
        let value = self
            .payload
            .pointer("/view/private_metadata")
            .and_then(Value::as_str)
            .filter(|value| value.chars().count() <= MAX_SLACK_MODAL_METADATA_CHARACTERS)
            .ok_or_else(|| interaction_error("Slack approval submission has no route metadata"))?;
        let metadata: SlackApprovalModalMetadata = serde_json::from_str(value).map_err(|_| {
            interaction_error("Slack approval submission route metadata is malformed")
        })?;
        OpaqueRef::new(metadata.correlation.clone())?;
        Ok(metadata)
    }

    fn modal_route(&self) -> Result<(RadioId, RadioId), RadioError> {
        match self
            .payload
            .pointer("/view/callback_id")
            .and_then(Value::as_str)
        {
            Some(STEER_MODAL_CALLBACK_ID) => {
                let metadata = self.steer_modal_metadata()?;
                Ok((metadata.conversation_id, metadata.provider_thread_id))
            }
            Some(QUESTION_MODAL_CALLBACK_ID) => {
                let metadata = self.question_modal_metadata()?;
                Ok((metadata.conversation_id, metadata.provider_thread_id))
            }
            Some(APPROVAL_MODAL_CALLBACK_ID) => {
                let metadata = self.approval_modal_metadata()?;
                Ok((metadata.conversation_id, metadata.provider_thread_id))
            }
            _ => Err(interaction_error(
                "Slack modal submission is not controller-authored",
            )),
        }
    }

    fn steer_modal_correlation(&self) -> Result<OpaqueRef, RadioError> {
        let value = self
            .payload
            .pointer("/view/private_metadata")
            .and_then(Value::as_str)
            .ok_or_else(|| interaction_error("Slack steer submission has no correlation"))?;
        let metadata = serde_json::from_str::<SlackSteerModalMetadata>(value)
            .map_err(|_| interaction_error("Slack steer route metadata is invalid"))?;
        OpaqueRef::new(metadata.correlation)
    }

    #[must_use]
    pub fn has_attachments(&self) -> bool {
        self.kind == SlackSocketPayloadKind::EventsApi
            && self
                .payload
                .pointer("/event/files")
                .and_then(Value::as_array)
                .is_some_and(|files| !files.is_empty())
    }

    pub fn normalize_attachment_intent(
        &self,
        binding: &ProviderRoute,
        bot_user_id: &RadioId,
        received_at: RadioTimestamp,
    ) -> Result<ProviderAttachmentIntent, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Err(malformed_provider(
                "Slack attachment payload is not an Events API message",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team_id")?;
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack attachment event is malformed"))?;
        let supported_subtype = !event.contains_key("subtype")
            || event.get("subtype").and_then(Value::as_str) == Some("file_share");
        let thread_id = event
            .get("thread_ts")
            .or_else(|| event.get("ts"))
            .and_then(Value::as_str);
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || event.get("channel").and_then(Value::as_str)
                != Some(binding.conversation_id.as_str())
            || thread_id != Some(binding.provider_thread_id.as_str())
            || event.contains_key("bot_id")
            || !supported_subtype
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack attachment event does not match the local Radio binding",
            ));
        }
        let user_id = RadioId::new(
            event
                .get("user")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment event has no user"))?
                .to_owned(),
        )?;
        if user_id != binding.owner_user_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack attachment event is not from the authorized owner",
            ));
        }
        let message_id = RadioId::new(
            event
                .get("ts")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment event has no timestamp"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&message_id)?;
        let raw_text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let event_kind = match event.get("type").and_then(Value::as_str) {
            Some("message") => SlackEventKind::Message,
            Some("app_mention") => SlackEventKind::AppMention,
            _ => {
                return Err(malformed_provider(
                    "Slack attachment event kind is unsupported",
                ));
            }
        };
        let (action_source, text) = parse_slack_attachment_text(event_kind, raw_text, bot_user_id)?;
        let files = event
            .get("files")
            .and_then(Value::as_array)
            .filter(|files| !files.is_empty())
            .ok_or_else(|| malformed_provider("Slack attachment event has no files"))?;
        let mut metadata = Vec::with_capacity(files.len());
        let mut digest_files = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            let attachment_id = json_id_value(file, "id")?;
            let declared_byte_length = file
                .get("size")
                .and_then(Value::as_u64)
                .ok_or_else(|| malformed_provider("Slack attachment has no byte length"))?;
            let mimetype = file
                .get("mimetype")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty() && value.len() <= 255)
                .ok_or_else(|| malformed_provider("Slack attachment has no bounded media type"))?;
            if executable_media_type(mimetype)
                || !matches!(
                    file.get("mode").and_then(Value::as_str),
                    Some("hosted" | "snippet")
                )
                || file.get("is_external").and_then(Value::as_bool) == Some(true)
            {
                return Err(provider_error(
                    RadioErrorCode::ProviderAttachment,
                    false,
                    "Slack attachment is not an allowed hosted inert file",
                ));
            }
            let url = file
                .get("url_private_download")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack attachment has no download reference"))?;
            validate_slack_file_url(url)?;
            metadata.push(ProviderAttachmentMetadata::new(
                attachment_id.clone(),
                declared_byte_length,
                format!("attachment-{}", index + 1),
            )?);
            digest_files.push(json!({
                "attachmentId": attachment_id,
                "byteLength": declared_byte_length,
                "mediaType": mimetype,
            }));
        }
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "text": text.as_ref().map(BoundedText::as_str),
            "attachments": digest_files,
        }))
        .map_err(|_| malformed_provider("Slack attachment intent cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "job",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderAttachmentIntent::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            action_source,
            text,
            metadata,
            content_digest,
            serde_json::to_vec(&self.payload)
                .map_err(|_| malformed_provider("Slack attachment intent could not be encoded"))?,
        )
    }

    fn normalize_hub_lifecycle(
        &self,
        candidate: &ProviderRouteCandidate,
        bot_user_id: &RadioId,
    ) -> Result<Option<SlackHubLifecycleDelivery>, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Ok(None);
        }
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
        if event.contains_key("subtype") {
            return Ok(None);
        }
        if !matches!(
            event.get("type").and_then(Value::as_str),
            Some("message" | "app_mention")
        ) {
            return Ok(None);
        }
        let text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let has_attachments = event
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty());
        let Some((action, environment_id)) =
            parse_slack_hub_lifecycle(text, bot_user_id, has_attachments)?
        else {
            return Ok(None);
        };
        let message_id = json_id_value(&Value::Object(event.clone()), "ts")?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "text": text,
            "attachments": [],
        }))
        .map_err(|_| malformed_provider("Slack lifecycle intent cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "job",
            &[
                candidate.provider.installation_id.as_str(),
                candidate.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        Ok(Some(SlackHubLifecycleDelivery {
            delivery_id: self.delivery_id.clone(),
            job_id,
            provider_thread_id: candidate.provider_thread_id.clone(),
            principal_id: candidate.owner_user_id.clone(),
            is_new_root: candidate.is_new_root,
            expected_environment_generation: None,
            expected_app_server_process_generation: None,
            controller_capability_revision: None,
            content_digest,
            action,
            environment_id,
        }))
    }

    fn normalize_hub_resume(
        &self,
        candidate: &ProviderRouteCandidate,
        bot_user_id: &RadioId,
    ) -> Result<Option<SlackHubResumeDelivery>, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Ok(None);
        }
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
        if event.contains_key("subtype")
            || !matches!(
                event.get("type").and_then(Value::as_str),
                Some("message" | "app_mention")
            )
        {
            return Ok(None);
        }
        let text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let has_attachments = event
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty());
        let Some(codex_thread_id) = parse_slack_hub_resume(text, bot_user_id, has_attachments)?
        else {
            return Ok(None);
        };
        Ok(Some(SlackHubResumeDelivery {
            delivery_id: self.delivery_id.clone(),
            provider_thread_id: candidate.provider_thread_id.clone(),
            principal_id: candidate.owner_user_id.clone(),
            is_new_root: candidate.is_new_root,
            codex_thread_id,
        }))
    }

    pub fn normalize_message(
        &self,
        binding: &ProviderRoute,
        bot_user_id: &RadioId,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.kind != SlackSocketPayloadKind::EventsApi {
            return Err(malformed_provider(
                "Slack payload is not an Events API message",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team_id")?;
        let event = self
            .payload
            .get("event")
            .and_then(Value::as_object)
            .ok_or_else(|| malformed_provider("Slack event payload is malformed"))?;
        let thread_id = event
            .get("thread_ts")
            .or_else(|| event.get("ts"))
            .and_then(Value::as_str);
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || event.get("channel").and_then(Value::as_str)
                != Some(binding.conversation_id.as_str())
            || thread_id != Some(binding.provider_thread_id.as_str())
            || event.contains_key("bot_id")
            || event.contains_key("subtype")
        {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack event does not match the local Radio binding",
            ));
        }
        if event
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| !files.is_empty())
        {
            return Err(provider_error(
                RadioErrorCode::ProviderAttachment,
                false,
                "Slack attachments require controller-owned staging before normalization",
            ));
        }
        let user_id = RadioId::new(
            event
                .get("user")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack message has no user identity"))?
                .to_owned(),
        )?;
        if user_id != binding.owner_user_id {
            return Err(provider_error(
                RadioErrorCode::Identity,
                false,
                "Slack message is not from the authorized owner",
            ));
        }
        let message_id = RadioId::new(
            event
                .get("ts")
                .and_then(Value::as_str)
                .ok_or_else(|| malformed_provider("Slack message has no timestamp identity"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&message_id)?;
        let text = event
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let event_kind = match event.get("type").and_then(Value::as_str) {
            Some("message") => SlackEventKind::Message,
            Some("app_mention") => SlackEventKind::AppMention,
            _ => return Err(malformed_provider("Slack event kind is unsupported")),
        };
        let (action_source, action) =
            parse_slack_message(event_kind, text, bot_user_id, Vec::new())?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "text": text,
            "attachments": [],
        }))
        .map_err(|_| malformed_provider("Slack message intent cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "job",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        let conversation = ProviderConversation::private(
            binding.provider.clone(),
            binding.conversation_id.clone(),
            binding.provider_thread_id.clone(),
        );
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            conversation,
            action_source,
            action,
            content_digest,
        )
    }

    fn interactive_kind(&self) -> Result<SlackInteractiveKind, RadioError> {
        if self.kind != SlackSocketPayloadKind::Interactive {
            return Err(interaction_error("Slack payload is not interactive"));
        }
        match self.payload.get("type").and_then(Value::as_str) {
            Some("view_submission")
                if self
                    .payload
                    .pointer("/view/callback_id")
                    .and_then(Value::as_str)
                    == Some(APPROVAL_MODAL_CALLBACK_ID) =>
            {
                Ok(SlackInteractiveKind::ApprovalSubmission)
            }
            Some("view_submission")
                if self
                    .payload
                    .pointer("/view/callback_id")
                    .and_then(Value::as_str)
                    == Some(STEER_MODAL_CALLBACK_ID) =>
            {
                Ok(SlackInteractiveKind::SteerSubmission)
            }
            Some("view_submission")
                if self
                    .payload
                    .pointer("/view/callback_id")
                    .and_then(Value::as_str)
                    == Some(QUESTION_MODAL_CALLBACK_ID) =>
            {
                Ok(SlackInteractiveKind::QuestionSubmission)
            }
            Some("block_actions") => {
                let action_id = self
                    .payload
                    .get("actions")
                    .and_then(Value::as_array)
                    .filter(|actions| actions.len() == 1)
                    .and_then(|actions| actions[0].get("action_id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| interaction_error("Slack interaction has no action identity"))?;
                match action_id {
                    APPROVE_ACTION_ID | DENY_ACTION_ID => Ok(SlackInteractiveKind::Approval),
                    QUESTION_ACTION_ID => Ok(SlackInteractiveKind::QuestionLauncher),
                    STEER_ACTION_ID => Ok(SlackInteractiveKind::SteerLauncher),
                    INTERRUPT_ACTION_ID => Ok(SlackInteractiveKind::Interrupt),
                    MODEL_SELECT_ACTION_ID => Ok(SlackInteractiveKind::ModelSelection),
                    EFFORT_SELECT_ACTION_ID => Ok(SlackInteractiveKind::EffortSelection),
                    _ => Err(interaction_error(
                        "Slack interaction is not a controller-authored action",
                    )),
                }
            }
            _ => Err(interaction_error(
                "Slack interactive payload shape is unsupported",
            )),
        }
    }

    fn steer_modal_request(
        &self,
        binding: &ProviderRoute,
    ) -> Result<(Zeroizing<String>, OpaqueRef), RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::SteerLauncher {
            return Err(interaction_error("Slack action is not the steer launcher"));
        }
        self.validate_block_action_binding(binding)?;
        let trigger_id = self
            .payload
            .get("trigger_id")
            .and_then(Value::as_str)
            .filter(|value| {
                (1..=512).contains(&value.len()) && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| interaction_error("Slack steer action has no valid trigger"))?;
        let correlation = self.block_action_correlation()?;
        Ok((Zeroizing::new(trigger_id.to_owned()), correlation))
    }

    fn question_modal_request(
        &self,
        binding: &ProviderRoute,
    ) -> Result<
        (
            Zeroizing<String>,
            OpaqueRef,
            Vec<ProviderInteractiveQuestion>,
        ),
        RadioError,
    > {
        if self.interactive_kind()? != SlackInteractiveKind::QuestionLauncher {
            return Err(interaction_error(
                "Slack action is not the question launcher",
            ));
        }
        self.validate_block_action_binding(binding)?;
        let trigger_id = self
            .payload
            .get("trigger_id")
            .and_then(Value::as_str)
            .filter(|value| {
                (1..=512).contains(&value.len()) && !value.chars().any(char::is_control)
            })
            .ok_or_else(|| interaction_error("Slack question action has no valid trigger"))?;
        let action_value = self
            .payload
            .get("actions")
            .and_then(Value::as_array)
            .filter(|actions| actions.len() == 1)
            .and_then(|actions| actions[0].get("value"))
            .and_then(Value::as_str)
            .filter(|value| value.chars().count() <= MAX_SLACK_ACTION_VALUE_CHARACTERS)
            .ok_or_else(|| interaction_error("Slack question action has no bounded payload"))?;
        let payload: SlackQuestionLauncherPayload = serde_json::from_str(action_value)
            .map_err(|_| interaction_error("Slack question action payload is malformed"))?;
        let correlation = OpaqueRef::new(payload.correlation)?;
        if !payload.questions.is_empty() {
            validate_provider_questions(&payload.questions)?;
        }
        Ok((
            Zeroizing::new(trigger_id.to_owned()),
            correlation,
            payload.questions,
        ))
    }

    fn validate_block_action_binding(
        &self,
        binding: &ProviderRoute,
    ) -> Result<RadioId, RadioError> {
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        let channel_id = json_id(&self.payload, "/container/channel_id")?;
        let thread_id = json_id(&self.payload, "/message/thread_ts")?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
            || channel_id != binding.conversation_id
            || thread_id != binding.provider_thread_id
        {
            return Err(interaction_error(
                "Slack interaction does not match the local Radio binding",
            ));
        }
        Ok(user_id)
    }

    fn block_action_correlation(&self) -> Result<OpaqueRef, RadioError> {
        OpaqueRef::new(
            self.payload
                .get("actions")
                .and_then(Value::as_array)
                .filter(|actions| actions.len() == 1)
                .and_then(|actions| actions[0].get("value"))
                .and_then(Value::as_str)
                .ok_or_else(|| interaction_error("Slack action has no correlation"))?
                .to_owned(),
        )
    }

    /// Normalize one fixed controller-authored action. Raw Slack Block Kit
    /// objects remain private to this adapter.
    pub fn normalize_interaction(
        &self,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        match self.interactive_kind()? {
            SlackInteractiveKind::ApprovalSubmission => {
                return self.normalize_approval_submission(binding, received_at);
            }
            SlackInteractiveKind::SteerSubmission => {
                return self.normalize_steer_submission(binding, received_at);
            }
            SlackInteractiveKind::QuestionSubmission => {
                return self.normalize_question_submission(binding, received_at);
            }
            _ => {}
        }
        if self.kind != SlackSocketPayloadKind::Interactive
            || self.payload.get("type").and_then(Value::as_str) != Some("block_actions")
        {
            return Err(interaction_error(
                "Slack payload is not an approval interaction",
            ));
        }
        let user_id = self.validate_block_action_binding(binding)?;
        let actions = self
            .payload
            .get("actions")
            .and_then(Value::as_array)
            .filter(|actions| actions.len() == 1)
            .ok_or_else(|| interaction_error("Slack approval must contain one action"))?;
        let action = &actions[0];
        let action_id = action
            .get("action_id")
            .and_then(Value::as_str)
            .ok_or_else(|| interaction_error("Slack approval action has no identity"))?;
        let (normalized_action, action_value) = match action_id {
            APPROVE_ACTION_ID => {
                let correlation = self.block_action_correlation()?;
                (
                    InboundAction::InnerApprovalResponse {
                        interaction_correlation_ref: correlation.clone(),
                        decision: ApprovalDecision::ApproveWithinFrozenPlan,
                    },
                    correlation.as_str().to_owned(),
                )
            }
            DENY_ACTION_ID => {
                let correlation = self.block_action_correlation()?;
                (
                    InboundAction::InnerApprovalResponse {
                        interaction_correlation_ref: correlation.clone(),
                        decision: ApprovalDecision::Deny,
                    },
                    correlation.as_str().to_owned(),
                )
            }
            INTERRUPT_ACTION_ID => {
                let correlation = self.block_action_correlation()?;
                (
                    InboundAction::interactive_interrupt(correlation.clone()),
                    correlation.as_str().to_owned(),
                )
            }
            MODEL_SELECT_ACTION_ID | EFFORT_SELECT_ACTION_ID => {
                let selected = RadioId::new(
                    action
                        .pointer("/selected_option/value")
                        .and_then(Value::as_str)
                        .ok_or_else(|| interaction_error("Slack selection has no selected option"))?
                        .to_owned(),
                )
                .map_err(|_| interaction_error("Slack selection is not a canonical ID"))?;
                let normalized = if action_id == MODEL_SELECT_ACTION_ID {
                    InboundAction::SetModel {
                        model_id: selected.clone(),
                    }
                } else {
                    InboundAction::SetEffort {
                        effort: selected.clone(),
                    }
                };
                (normalized, selected.as_str().to_owned())
            }
            _ => {
                return Err(interaction_error(
                    "Slack interaction is not a direct controller action",
                ));
            }
        };
        let controller_message_id = json_id(&self.payload, "/container/message_ts")?;
        let action_timestamp = RadioId::new(
            action
                .get("action_ts")
                .and_then(Value::as_str)
                .ok_or_else(|| interaction_error("Slack approval has no timestamp"))?
                .to_owned(),
        )?;
        let provider_timestamp = slack_timestamp(&action_timestamp)?;
        let content_digest = Digest::of_json(&json!({
            "controllerMessageId": &controller_message_id,
            "actionTimestamp": &action_timestamp,
            "actionId": action_id,
            "actionValue": action_value,
        }))
        .map_err(|_| interaction_error("Slack approval cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                action_timestamp.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            action_timestamp,
            correlation_id,
            received_at,
            provider_timestamp,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            normalized_action,
            content_digest,
        )
    }

    fn normalize_steer_submission(
        &self,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::SteerSubmission {
            return Err(interaction_error("Slack payload is not a steer submission"));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
        {
            return Err(interaction_error(
                "Slack steer submission does not match the local Radio binding",
            ));
        }
        if let Ok(metadata) = self.steer_modal_metadata()
            && (metadata.conversation_id != binding.conversation_id
                || metadata.provider_thread_id != binding.provider_thread_id)
        {
            return Err(interaction_error(
                "Slack steer submission does not match the local Radio binding",
            ));
        }
        let interaction_correlation_ref = self.steer_modal_correlation()?;
        let text = BoundedText::new(
            self.payload
                .pointer("/view/state/values/spacesuit_radio_steer_input/spacesuit_radio_steer_text/value")
                .and_then(Value::as_str)
                .filter(|value| value.chars().count() <= MAX_STEER_MODAL_CHARACTERS)
                .ok_or_else(|| interaction_error("Slack steer text is outside its bound"))?
                .to_owned(),
        )?;
        let message_id = json_id(&self.payload, "/view/id")?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "correlation": interaction_correlation_ref.as_str(),
            "text": text.as_str(),
        }))
        .map_err(|_| interaction_error("Slack steer submission cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at.clone(),
            received_at,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::interactive_steer(text, interaction_correlation_ref),
            content_digest,
        )
    }

    fn question_submission_errors(&self, binding: &ProviderRoute) -> Option<Value> {
        if self.interactive_kind().ok()? != SlackInteractiveKind::QuestionSubmission
            || json_id(&self.payload, "/api_app_id").ok()? != binding.provider.application_id
            || json_id(&self.payload, "/team/id").ok()? != binding.provider.tenant_id
            || json_id(&self.payload, "/user/id").ok()? != binding.owner_user_id
        {
            return None;
        }
        let metadata = self.question_modal_metadata().ok()?;
        if metadata.conversation_id != binding.conversation_id
            || metadata.provider_thread_id != binding.provider_thread_id
        {
            return None;
        }
        let errors: serde_json::Map<String, Value> = metadata
            .questions
            .iter()
            .enumerate()
            .map(|(index, question)| {
                (
                    question_block_id(index),
                    json!(if question.allow_other {
                        "Choose one option or enter your own answer, leaving the other field empty."
                    } else {
                        "Provide an explicit answer for this question."
                    }),
                )
            })
            .collect();
        Some(json!({"response_action":"errors", "errors":errors}))
    }

    fn normalize_question_submission(
        &self,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::QuestionSubmission {
            return Err(interaction_error(
                "Slack payload is not a question submission",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
        {
            return Err(interaction_error(
                "Slack question submission does not match the local Radio binding",
            ));
        }
        let metadata = self.question_modal_metadata()?;
        if metadata.conversation_id != binding.conversation_id
            || metadata.provider_thread_id != binding.provider_thread_id
        {
            return Err(interaction_error(
                "Slack question submission does not match the local Radio binding",
            ));
        }
        let interaction_correlation_ref = OpaqueRef::new(metadata.correlation)?;
        let answers = parse_question_answers(&self.payload, &metadata.questions)?;
        let message_id = json_id(&self.payload, "/view/id")?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "correlation": interaction_correlation_ref.as_str(),
            "answers": &answers,
        }))
        .map_err(|_| interaction_error("Slack question submission cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at.clone(),
            received_at,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::RequestUserInputResponse {
                interaction_correlation_ref,
                answers,
            },
            content_digest,
        )
    }

    fn normalize_approval_submission(
        &self,
        binding: &ProviderRoute,
        received_at: RadioTimestamp,
    ) -> Result<ProviderInboundEnvelope, RadioError> {
        if self.interactive_kind()? != SlackInteractiveKind::ApprovalSubmission {
            return Err(interaction_error(
                "Slack payload is not an approval submission",
            ));
        }
        let api_app_id = json_id(&self.payload, "/api_app_id")?;
        let team_id = json_id(&self.payload, "/team/id")?;
        let user_id = json_id(&self.payload, "/user/id")?;
        let metadata = self.approval_modal_metadata()?;
        if api_app_id != binding.provider.application_id
            || team_id != binding.provider.tenant_id
            || user_id != binding.owner_user_id
            || metadata.conversation_id != binding.conversation_id
            || metadata.provider_thread_id != binding.provider_thread_id
        {
            return Err(interaction_error(
                "Slack approval submission does not match the local Radio binding",
            ));
        }
        let values = self
            .payload
            .pointer("/view/state/values")
            .and_then(Value::as_object)
            .filter(|values| values.len() == 1)
            .and_then(|values| values.get(APPROVAL_INPUT_BLOCK_ID))
            .and_then(Value::as_object)
            .filter(|values| values.len() == 1)
            .and_then(|values| values.get(APPROVAL_INPUT_ACTION_ID))
            .filter(|value| value.get("type").and_then(Value::as_str) == Some("radio_buttons"))
            .ok_or_else(|| {
                interaction_error("Slack approval submission has no explicit decision")
            })?;
        let decision = match values
            .pointer("/selected_option/value")
            .and_then(Value::as_str)
        {
            Some("approve") => ApprovalDecision::ApproveWithinFrozenPlan,
            Some("deny") => ApprovalDecision::Deny,
            _ => return Err(interaction_error("Slack approval decision is unsupported")),
        };
        let interaction_correlation_ref = OpaqueRef::new(metadata.correlation)?;
        let message_id = json_id(&self.payload, "/view/id")?;
        let content_digest = Digest::of_json(&json!({
            "messageId": &message_id,
            "correlation": interaction_correlation_ref.as_str(),
            "decision": decision,
        }))
        .map_err(|_| interaction_error("Slack approval submission cannot be canonicalized"))?;
        let job_id = stable_slack_id(
            "interaction",
            &[
                binding.provider.installation_id.as_str(),
                binding.conversation_id.as_str(),
                message_id.as_str(),
            ],
        )?;
        let correlation_id = stable_slack_id("correlation", &[job_id.as_str()])?;
        ProviderInboundEnvelope::new(
            job_id,
            self.delivery_id.clone(),
            message_id,
            correlation_id,
            received_at.clone(),
            received_at,
            RemotePrincipal::owner(binding.provider.clone(), user_id),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            ActionSource::HubAuthoredInteraction,
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref,
                decision,
            },
            content_digest,
        )
    }
}

fn parse_socket_frame(text: &str) -> Result<SlackSocketFrame, RadioError> {
    if text.len() > MAX_SLACK_FRAME_BYTES {
        return Err(malformed_provider(
            "Slack Socket Mode frame exceeds its bound",
        ));
    }
    let value: Value = serde_json::from_str(text)
        .map_err(|_| malformed_provider("Slack Socket Mode frame is not JSON"))?;
    match value.get("type").and_then(Value::as_str) {
        Some("hello") => Ok(SlackSocketFrame::Hello {
            application_id: json_id(&value, "/connection_info/app_id")?,
        }),
        Some("disconnect") => Ok(SlackSocketFrame::Disconnect),
        Some(kind @ ("events_api" | "interactive")) => {
            let delivery_id = json_id(&value, "/envelope_id")?;
            let payload = value
                .get("payload")
                .cloned()
                .ok_or_else(|| malformed_provider("Slack Socket Mode delivery has no payload"))?;
            Ok(SlackSocketFrame::Delivery(SlackSocketDelivery {
                delivery_id,
                #[cfg(any(unix, test))]
                retry: value
                    .get("retry_attempt")
                    .and_then(Value::as_u64)
                    .is_some_and(|attempt| attempt > 0),
                kind: if kind == "events_api" {
                    SlackSocketPayloadKind::EventsApi
                } else {
                    SlackSocketPayloadKind::Interactive
                },
                payload,
            }))
        }
        _ => Err(malformed_provider(
            "Slack Socket Mode frame kind is unsupported",
        )),
    }
}

#[cfg(any(unix, test))]
fn remote_pair_notice(binding: &ProviderRoute, text: &str) -> Value {
    json!({
        "channel": binding.conversation_id,
        "thread_ts": binding.provider_thread_id,
        "user": binding.owner_user_id,
        "text": text,
        "mrkdwn": false,
    })
}

#[cfg(any(unix, test))]
fn remote_pair_receipt(response: Value) -> Result<(), RadioError> {
    let response = validate_api_response("chat.postEphemeral", response, None)?;
    slack_timestamp(&json_id(&response, "/message_ts")?)?;
    Ok(())
}

#[cfg(all(test, unix))]
pub(crate) fn normalize_test_socket_message(
    text: &str,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
    binding: &ProviderRoute,
    received_at: RadioTimestamp,
) -> Result<ProviderInboundEnvelope, RadioError> {
    let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(text)? else {
        return Err(malformed_provider(
            "test Slack Socket Mode frame is not a delivery",
        ));
    };
    let candidate = delivery
        .route_candidate(identity, application_id)?
        .ok_or_else(|| malformed_provider("test Slack delivery has no route candidate"))?;
    if !candidate.matches(binding) {
        return Err(malformed_provider(
            "test Slack delivery does not match its expected route",
        ));
    }
    delivery.normalize_message(binding, &identity.bot_user_id, received_at)
}

#[cfg(all(test, unix))]
pub(crate) fn test_slack_installation_id(team_id: &RadioId, application_id: &RadioId) -> RadioId {
    stable_slack_id("installation", &[team_id.as_str(), application_id.as_str()])
        .expect("static test Slack installation identity is canonical")
}

#[cfg(all(test, unix))]
pub(crate) fn classify_test_hub_resume(
    text: &str,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
) -> Result<(ProviderRouteCandidate, SlackHubResumeDelivery), RadioError> {
    let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(text)? else {
        return Err(malformed_provider(
            "test Slack Socket Mode frame is not a delivery",
        ));
    };
    let candidate = delivery
        .route_candidate(identity, application_id)?
        .ok_or_else(|| malformed_provider("test Slack delivery has no route candidate"))?;
    let resume = delivery
        .normalize_hub_resume(&candidate, &identity.bot_user_id)?
        .ok_or_else(|| malformed_provider("test Slack delivery is not a resume command"))?;
    Ok((candidate, resume))
}

enum ControllerBlocks<'a> {
    Approval(&'a OpaqueRef),
    Questions {
        correlation: &'a OpaqueRef,
        questions: &'a [ProviderInteractiveQuestion],
    },
    ActiveTurn {
        steer: &'a OpaqueRef,
        interrupt: &'a OpaqueRef,
    },
    ModelCatalog,
}

#[cfg(test)]
fn render_message_requests(envelope: &ProviderOutboundEnvelope) -> Result<Vec<Value>, RadioError> {
    render_message_requests_with_owner_notification(envelope, None, None)
}

fn render_message_requests_with_owner_notification(
    envelope: &ProviderOutboundEnvelope,
    notification_owner: Option<&RadioId>,
    notification_context: Option<(&str, &str)>,
) -> Result<Vec<Value>, RadioError> {
    let question_preview;
    let user_answer;
    let (text, notification_hint, interaction) = match &envelope.presentation {
        OutboundPresentation::QuestionClosed { .. } => {
            return Err(malformed_provider(
                "question closure requires a confirmed message edit",
            ));
        }
        OutboundPresentation::ConversationMessage {
            role: crate::ConversationRole::User,
            text,
            ..
        } => {
            user_answer = crate::driver::async_questions::answer_text(text.as_str());
            (
                user_answer.as_deref().unwrap_or(text.as_str()),
                envelope.notification_hint,
                None,
            )
        }
        OutboundPresentation::Receipt { text }
        | OutboundPresentation::ConversationMessage { text, .. }
        | OutboundPresentation::Progress { text }
        | OutboundPresentation::Final { text, .. }
        | OutboundPresentation::Failure { text }
        | OutboundPresentation::Rejection { text }
        | OutboundPresentation::Status { text } => {
            (text.as_str(), envelope.notification_hint, None)
        }
        OutboundPresentation::ModelCatalog { text, .. } => (
            text.as_str(),
            NotificationHint::None,
            Some(ControllerBlocks::ModelCatalog),
        ),
        OutboundPresentation::InnerApproval {
            interaction_correlation_ref,
            text,
        } => (
            text.as_str(),
            NotificationHint::Attention,
            Some(ControllerBlocks::Approval(interaction_correlation_ref)),
        ),
        OutboundPresentation::RequestUserInput {
            interaction_correlation_ref,
            questions,
        } => {
            question_preview = question_notification_preview(questions)?;
            (
                question_preview.as_str(),
                NotificationHint::Attention,
                Some(ControllerBlocks::Questions {
                    correlation: interaction_correlation_ref,
                    questions,
                }),
            )
        }
        OutboundPresentation::ActiveTurn {
            text,
            steer_interaction_correlation_ref,
            interrupt_interaction_correlation_ref,
        } => (
            text.as_str(),
            NotificationHint::None,
            Some(ControllerBlocks::ActiveTurn {
                steer: steer_interaction_correlation_ref,
                interrupt: interrupt_interaction_correlation_ref,
            }),
        ),
    };
    let notification_prefix = notification_owner.map(|owner| format!("<@{owner}> "));
    let chunk_limit = notification_prefix
        .as_ref()
        .map_or(MAX_SLACK_MESSAGE_CHARACTERS, |prefix| {
            MAX_SLACK_MESSAGE_CHARACTERS.saturating_sub(prefix.chars().count())
        });
    let is_final = matches!(
        envelope.presentation,
        OutboundPresentation::Final { .. } | OutboundPresentation::ConversationMessage { .. }
    );
    let chunks = if is_final {
        split_final_text(text)
    } else {
        split_chars(text, chunk_limit)
    };
    let final_partition = is_final.then(|| final_text_partition_digest(text, &chunks));
    let mut requests = Vec::with_capacity(chunks.len().max(1));
    let last_index = chunks.len().saturating_sub(1);
    let mut source_start = 0;
    for (index, chunk) in chunks.into_iter().enumerate() {
        let source_end = source_start + chunk.len();
        let client_message_id = final_partition.as_ref().map_or_else(
            || deterministic_client_message_id(&envelope.presentation_id, index),
            |partition| {
                final_text_client_message_id(
                    &envelope.presentation_id,
                    partition,
                    source_start,
                    source_end,
                )
            },
        );
        source_start = source_end;
        let provider_mentions_owner = index == 0 && notification_prefix.is_some();
        let request_text = notification_prefix
            .as_ref()
            .filter(|_| provider_mentions_owner)
            .map_or_else(
                || escape_slack_text(chunk),
                |prefix| format!("{prefix}{}", escape_slack_text(chunk)),
            );
        let mut request = json!({
            "channel": envelope.conversation.conversation_id.as_str(),
            "thread_ts": envelope.conversation.thread_id.as_str(),
            "client_msg_id": client_message_id,
            "text": request_text,
            "mrkdwn": provider_mentions_owner,
            "unfurl_links": false,
            "unfurl_media": false,
            "link_names": false,
            "metadata": {
                "event_type": "spacesuit_radio_v1",
                "event_payload": {
                    "presentation_id": envelope.presentation_id.as_str(),
                    "attention": notification_hint == NotificationHint::Attention,
                }
            }
        });
        if is_final {
            request["parse"] = json!("none");
            let mut blocks = Vec::new();
            if let OutboundPresentation::ConversationMessage { role, .. } = &envelope.presentation {
                let speaker = match role {
                    crate::ConversationRole::User => "You",
                    crate::ConversationRole::Assistant => "Codex",
                };
                blocks.push(json!({"type":"context","elements":[{"type":"plain_text","text":speaker,"emoji":false}]}));
            }
            if let Some(prefix) = notification_prefix
                .as_ref()
                .filter(|_| provider_mentions_owner)
            {
                blocks.push(json!({
                    "type": "context",
                    "elements": [{"type": "mrkdwn", "text": prefix}]
                }));
            }
            if chunk.contains("<@") || chunk.contains("<!") {
                blocks.push(json!({
                    "type": "context",
                    "elements": [{"type": "plain_text", "text": "Original text (shown literally)", "emoji": false}]
                }));
                blocks.extend(split_chars(chunk, MAX_SLACK_BLOCK_TEXT_CHARACTERS).into_iter().map(|part| {
                    json!({"type": "section", "text": {"type": "plain_text", "text": part, "emoji": false}})
                }));
            } else {
                blocks.push(json!({"type": "markdown", "text": chunk}));
            }
            request["blocks"] = json!(blocks);
        }
        if index == last_index
            && let Some(interaction) = &interaction
        {
            request["blocks"] = match interaction {
                ControllerBlocks::Approval(correlation) => approval_blocks(text, correlation),
                ControllerBlocks::Questions {
                    correlation,
                    questions,
                } => question_launcher_blocks(text, correlation, questions)?,
                ControllerBlocks::ActiveTurn { steer, interrupt } => {
                    active_turn_blocks(text, steer, interrupt)
                }
                ControllerBlocks::ModelCatalog => model_catalog_blocks(chunk),
            };
            // Slack displays blocks instead of the fallback text. Keep the
            // deliberate owner mention in that displayed surface as well.
            if let Some(prefix) = notification_prefix
                .as_ref()
                .filter(|_| provider_mentions_owner)
                && let Some(blocks) = request["blocks"].as_array_mut()
            {
                blocks.push(json!({
                    "type": "context",
                    "elements": [{"type": "mrkdwn", "text": prefix}]
                }));
            }
        }
        requests.push(request);
    }
    if let (Some(request), Some(context)) = (requests.first_mut(), notification_context) {
        add_notification_context(request, envelope, notification_prefix.as_deref(), context);
    }
    Ok(requests)
}

fn post_reply_parts(
    conversation: &ProviderConversation,
    requests: Vec<Value>,
    artifacts: &[ResultArtifactSource],
    mut post: impl FnMut(&'static str, &Value) -> Result<Value, RadioError>,
    mut upload: impl FnMut(&ResultArtifactSource) -> Result<RadioId, RadioError>,
) -> Result<RadioId, RadioError> {
    let mut message_id = None;
    for request in requests {
        message_id.get_or_insert(json_id(&post("chat.postMessage", &request)?, "/ts")?);
    }
    let message_id =
        message_id.ok_or_else(|| malformed_provider("Slack posted no presentation"))?;
    if !artifacts.is_empty() {
        let files = artifacts.iter().map(|artifact| {
            Ok(json!({"id": upload(artifact)?, "title": artifact.descriptor.display_name.as_str()}))
        }).collect::<Result<Vec<_>, RadioError>>()?;
        post(
            "files.completeUploadExternal",
            &json!({
                "files": files,
                "channel_id": conversation.conversation_id.as_str(),
                "thread_ts": conversation.thread_id.as_str(),
            }),
        )?;
    }
    Ok(message_id)
}

fn add_notification_context(
    request: &mut Value,
    envelope: &ProviderOutboundEnvelope,
    notification_prefix: Option<&str>,
    (project, task): (&str, &str),
) {
    let reason = match &envelope.presentation {
        OutboundPresentation::RequestUserInput { .. } => "Answer needed",
        OutboundPresentation::InnerApproval { .. } => "Review needed",
        OutboundPresentation::Final { .. } => "Reply ready",
        OutboundPresentation::Failure { .. } => "Task failed",
        OutboundPresentation::Rejection { .. } => "Request rejected",
        OutboundPresentation::Status { .. }
            if envelope.notification_hint == NotificationHint::Attention =>
        {
            "Needs attention"
        }
        _ => return,
    };
    if project.chars().count() > 80 || task.chars().count() > 96 {
        return;
    }
    let context = format!("Project: {project} · Task: {task} · {reason}");
    if context.chars().count() + 1 > 240 {
        return;
    }
    let escaped_context = format!("{}\n", escape_slack_text(&context));
    let context_characters = escaped_context.chars().count();
    let Some(text) = request.get("text").and_then(Value::as_str) else {
        return;
    };
    // Source chunks and identities are already fixed. Optional context must
    // never make an otherwise unchanged delivery fail or truncate at Slack.
    if context_characters > 1_000
        || text.chars().count() + context_characters > 40_000
        || notification_prefix.is_some_and(|prefix| !text.starts_with(prefix))
        || request
            .get("blocks")
            .is_some_and(|blocks| blocks.as_array().is_none_or(|blocks| blocks.len() >= 50))
    {
        return;
    }
    if let Some(Value::String(text)) = request.get_mut("text") {
        text.insert_str(notification_prefix.map_or(0, str::len), &escaped_context);
    }
    if let Some(blocks) = request.get_mut("blocks").and_then(Value::as_array_mut) {
        blocks.insert(
            0,
            json!({
                "type": "context",
                "elements": [{"type": "plain_text", "text": context, "emoji": false}]
            }),
        );
    }
}

fn approval_blocks(text: &str, correlation: &OpaqueRef) -> Value {
    json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_approval_text",
            "text": {
                "type": "plain_text",
                "text": prefix_chars(text, MAX_SLACK_BLOCK_TEXT_CHARACTERS),
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_approval_actions",
            "elements": [
                {
                    "type": "button",
                    "action_id": APPROVE_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Approve", "emoji": false},
                    "style": "primary",
                    "value": correlation.as_str()
                },
                {
                    "type": "button",
                    "action_id": DENY_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Deny", "emoji": false},
                    "style": "danger",
                    "value": correlation.as_str()
                }
            ]
        }
    ])
}

fn question_notification_preview(
    questions: &[ProviderInteractiveQuestion],
) -> Result<String, RadioError> {
    let first = questions
        .first()
        .ok_or_else(|| interaction_error("Slack question count is outside its bound"))?;
    let preview = if questions.len() == 1 {
        format!("Your answer needed: {}", first.text.as_str())
    } else {
        format!(
            "Your answers needed ({} questions). First question: {}",
            questions.len(),
            first.text.as_str(),
        )
    };
    const TRUNCATION: &str = "… [truncated]";
    if preview.chars().count() > MAX_QUESTION_PREVIEW_CHARACTERS {
        Ok(format!(
            "{}{TRUNCATION}",
            prefix_chars(
                &preview,
                MAX_QUESTION_PREVIEW_CHARACTERS - TRUNCATION.chars().count(),
            ),
        ))
    } else {
        Ok(preview)
    }
}

fn question_launcher_blocks(
    preview: &str,
    correlation: &OpaqueRef,
    questions: &[ProviderInteractiveQuestion],
) -> Result<Value, RadioError> {
    validate_provider_questions(questions)?;
    let payload = serde_json::to_string(&SlackQuestionLauncherPayload {
        correlation: correlation.as_str().to_owned(),
        questions: Vec::new(),
    })
    .map_err(|_| interaction_error("Slack question action payload could not be encoded"))?;
    if payload.chars().count() > MAX_SLACK_ACTION_VALUE_CHARACTERS {
        return Err(interaction_error(
            "Slack question action payload exceeds its provider bound",
        ));
    }
    Ok(json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_question_text",
            "text": {
                "type": "plain_text",
                "text": preview,
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_question_actions",
            "elements": [{
                "type": "button",
                "action_id": QUESTION_ACTION_ID,
                "text": {"type": "plain_text", "text": "Answer questions", "emoji": false},
                "value": payload
            }]
        }
    ]))
}

fn active_turn_blocks(
    text: &str,
    steer_correlation: &OpaqueRef,
    interrupt_correlation: &OpaqueRef,
) -> Value {
    json!([
        {
            "type": "section",
            "block_id": "spacesuit_radio_active_turn_text",
            "text": {
                "type": "plain_text",
                "text": prefix_chars(text, MAX_SLACK_BLOCK_TEXT_CHARACTERS),
                "emoji": false
            }
        },
        {
            "type": "actions",
            "block_id": "spacesuit_radio_active_turn_actions",
            "elements": [
                {
                    "type": "button",
                    "action_id": STEER_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Steer", "emoji": false},
                    "value": steer_correlation.as_str()
                },
                {
                    "type": "button",
                    "action_id": INTERRUPT_ACTION_ID,
                    "text": {"type": "plain_text", "text": "Interrupt", "emoji": false},
                    "style": "danger",
                    "value": interrupt_correlation.as_str()
                }
            ]
        },
        {
            "type": "context",
            "elements": [{"type": "mrkdwn", "text": "Reply to send now. To save a message for a later turn, mention the app and type `queue` followed by your message."}]
        }
    ])
}

fn new_task_correlation(value: Option<&Value>) -> Result<RadioId, RadioError> {
    let value = value
        .and_then(Value::as_str)
        .filter(|value| value.len() == 83 && value.starts_with("mcc."))
        .ok_or_else(|| interaction_error("Slack New task correlation is malformed"))?;
    RadioId::new(value.to_owned())
}

fn new_task_metadata_json(correlation: &RadioId) -> Result<String, RadioError> {
    new_task_correlation(Some(&json!(correlation)))?;
    let encoded = serde_json::to_string(&SlackNewTaskMetadata {
        launcher_correlation: correlation.clone(),
    })
    .map_err(|_| interaction_error("Slack New task metadata cannot be encoded"))?;
    if encoded.len() > MAX_NEW_TASK_METADATA_BYTES {
        return Err(interaction_error(
            "Slack New task metadata is outside its bound",
        ));
    }
    Ok(encoded)
}

fn new_task_view_ref(value: &Value) -> Result<SlackNewTaskViewRef, RadioError> {
    let validated = slack_modal_ref(value)?;
    let input_blocks = value
        .pointer("/view/state/values")
        .and_then(Value::as_object)
        .map(|values| values.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    if input_blocks.len() > 6
        || input_blocks
            .iter()
            .any(|block| new_task_field(block).is_err())
    {
        return Err(interaction_error(
            "Slack New task input coordinates are malformed",
        ));
    }
    Ok(SlackNewTaskViewRef {
        view_id: validated.view_id,
        hash: validated.hash,
        input_blocks,
    })
}

fn new_task_field(
    block_id: &str,
) -> Result<(&'static str, &'static str, &'static str), RadioError> {
    for (base, action) in [
        (NEW_TASK_PROJECT_BLOCK_ID, NEW_TASK_PROJECT_ACTION_ID),
        (NEW_TASK_TARGET_BLOCK_ID, NEW_TASK_TARGET_ACTION_ID),
    ] {
        if let Some(token) = block_id
            .strip_prefix(base)
            .and_then(|suffix| suffix.strip_prefix('_'))
        {
            new_task_correlation(Some(&json!(token)))?;
            return Ok((base, action, "static_select"));
        }
    }
    match block_id {
        NEW_TASK_SESSION_BLOCK_ID => Ok((
            NEW_TASK_SESSION_BLOCK_ID,
            NEW_TASK_SESSION_ACTION_ID,
            "plain_text_input",
        )),
        NEW_TASK_MODE_BLOCK_ID => Ok((
            NEW_TASK_MODE_BLOCK_ID,
            NEW_TASK_MODE_ACTION_ID,
            "radio_buttons",
        )),
        NEW_TASK_SOURCE_BLOCK_ID => Ok((
            NEW_TASK_SOURCE_BLOCK_ID,
            NEW_TASK_SOURCE_ACTION_ID,
            "static_select",
        )),
        NEW_TASK_BRANCH_BLOCK_ID => Ok((
            NEW_TASK_BRANCH_BLOCK_ID,
            NEW_TASK_BRANCH_ACTION_ID,
            "plain_text_input",
        )),
        NEW_TASK_PR_BLOCK_ID => Ok((
            NEW_TASK_PR_BLOCK_ID,
            NEW_TASK_PR_ACTION_ID,
            "plain_text_input",
        )),
        _ => Err(interaction_error(
            "Slack New task contains an unsupported field",
        )),
    }
}

fn new_task_selection(
    value: &Value,
    submission: bool,
) -> Result<ProviderCreationSelection, RadioError> {
    let values = value
        .pointer("/view/state/values")
        .and_then(Value::as_object)
        .ok_or_else(|| interaction_error("Slack New task state is malformed"))?;
    let mut fields = BTreeMap::new();
    for (block_id, block) in values {
        let (base, action_id, expected_type) = new_task_field(block_id)?;
        if fields.insert(base, block).is_some() {
            return Err(interaction_error("Slack New task repeats an input field"));
        }
        let block = block
            .as_object()
            .filter(|block| block.len() == 1)
            .ok_or_else(|| interaction_error("Slack New task field is malformed"))?;
        let field = block
            .get(action_id)
            .and_then(Value::as_object)
            .ok_or_else(|| interaction_error("Slack New task field is malformed"))?;
        let value_key = if expected_type == "plain_text_input" {
            "value"
        } else {
            "selected_option"
        };
        if field.get("type").and_then(Value::as_str) != Some(expected_type)
            || field.keys().any(|key| key != "type" && key != value_key)
        {
            return Err(interaction_error("Slack New task field type is malformed"));
        }
    }
    let selected = |block: &str, action: &str| -> Result<Option<&str>, RadioError> {
        let option = fields
            .get(block)
            .and_then(|value| value.get(action))
            .and_then(|value| value.get("selected_option"));
        match option {
            None | Some(Value::Null) => Ok(None),
            Some(option) => option
                .get("value")
                .and_then(Value::as_str)
                .map(Some)
                .ok_or_else(|| interaction_error("Slack New task choice is malformed")),
        }
    };
    let correlation = |block, action| -> Result<Option<RadioId>, RadioError> {
        selected(block, action)?
            .map(|value| new_task_correlation(Some(&json!(value))))
            .transpose()
    };
    let mode = match selected(NEW_TASK_MODE_BLOCK_ID, NEW_TASK_MODE_ACTION_ID)? {
        Some("fresh") => ProviderCreationMode::Fresh,
        Some("reuse") => ProviderCreationMode::Reuse,
        _ => {
            return Err(interaction_error(
                "Slack New task environment mode is malformed",
            ));
        }
    };
    let text = |block, action, maximum| -> Result<String, RadioError> {
        match fields
            .get(block)
            .and_then(|value| value.get(action))
            .and_then(|value| value.get("value"))
        {
            None | Some(Value::Null) => Ok(String::new()),
            Some(Value::String(value))
                if value.len() <= maximum && !value.chars().any(char::is_control) =>
            {
                Ok(value.clone())
            }
            _ => Err(interaction_error(
                "Slack New task source is outside its bound",
            )),
        }
    };
    let source = if mode == ProviderCreationMode::Reuse {
        ProviderCreationSource::Configured
    } else {
        match selected(NEW_TASK_SOURCE_BLOCK_ID, NEW_TASK_SOURCE_ACTION_ID)? {
            None | Some("configured") => ProviderCreationSource::Configured,
            Some("branch") => ProviderCreationSource::Branch(text(
                NEW_TASK_BRANCH_BLOCK_ID,
                NEW_TASK_BRANCH_ACTION_ID,
                256,
            )?),
            Some("pull-request") => ProviderCreationSource::PullRequest(text(
                NEW_TASK_PR_BLOCK_ID,
                NEW_TASK_PR_ACTION_ID,
                20,
            )?),
            _ => return Err(interaction_error("Slack New task source kind is malformed")),
        }
    };
    if submission
        && ((mode == ProviderCreationMode::Reuse
            && (fields.contains_key(NEW_TASK_SOURCE_BLOCK_ID)
                || fields.contains_key(NEW_TASK_SESSION_BLOCK_ID)))
            || (fields.contains_key(NEW_TASK_BRANCH_BLOCK_ID)
                && !matches!(source, ProviderCreationSource::Branch(_)))
            || (fields.contains_key(NEW_TASK_PR_BLOCK_ID)
                && !matches!(source, ProviderCreationSource::PullRequest(_))))
    {
        return Err(interaction_error(
            "Slack New task contains a source outside its selected mode",
        ));
    }
    Ok(ProviderCreationSelection {
        project: correlation(NEW_TASK_PROJECT_BLOCK_ID, NEW_TASK_PROJECT_ACTION_ID)?,
        mode,
        target: correlation(NEW_TASK_TARGET_BLOCK_ID, NEW_TASK_TARGET_ACTION_ID)?,
        source,
        session_name: if mode == ProviderCreationMode::Fresh {
            text(NEW_TASK_SESSION_BLOCK_ID, NEW_TASK_SESSION_ACTION_ID, 64)?
        } else {
            String::new()
        },
    })
}

#[cfg_attr(not(unix), allow(dead_code))]
fn new_task_text(value: &str) -> Value {
    json!({"type": "plain_text", "text": value, "emoji": false})
}

#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn render_slack_creation_progress(text: &str) -> Result<Value, RadioError> {
    crate::slack_render::render_provider_view(
        crate::provider_requests::ProviderViewPresentation::CreationProgress { text },
    )
}

pub(crate) fn render_slack_creation_progress_native(text: &str) -> Result<Value, RadioError> {
    if text.is_empty() || text.chars().count() > 1_500 {
        return Err(interaction_error(
            "Slack creation status is outside its native bound",
        ));
    }
    Ok(json!({"text": text, "blocks": [{"type": "section", "text": new_task_text(text)}]}))
}

#[cfg_attr(not(unix), allow(dead_code))]
fn new_task_error_payload(
    view: &SlackNewTaskViewRef,
    field: MissionControlCreationField,
    message: &str,
) -> Result<Value, RadioError> {
    if message.is_empty()
        || message.chars().count() > 1_000
        || message.chars().any(char::is_control)
    {
        return Err(interaction_error(
            "Slack New task error is outside its native bound",
        ));
    }
    let base = match field {
        MissionControlCreationField::Project => NEW_TASK_PROJECT_BLOCK_ID,
        MissionControlCreationField::Mode => NEW_TASK_MODE_BLOCK_ID,
        MissionControlCreationField::Target => NEW_TASK_TARGET_BLOCK_ID,
        MissionControlCreationField::Session => NEW_TASK_SESSION_BLOCK_ID,
        MissionControlCreationField::Source => NEW_TASK_SOURCE_BLOCK_ID,
    };
    let block = view
        .input_blocks
        .iter()
        .find(|block| new_task_field(block).is_ok_and(|(known, _, _)| known == base))
        .map(String::as_str)
        .unwrap_or(NEW_TASK_MODE_BLOCK_ID);
    Ok(json!({"response_action": "errors", "errors": {block: message}}))
}

#[cfg_attr(not(unix), allow(dead_code))]
fn push_new_task_page(
    blocks: &mut Vec<Value>,
    page: &MissionControlCreationPage<'_>,
    project: bool,
    mode: ProviderCreationMode,
) -> Result<(), RadioError> {
    if page.choices.len() > 100
        || page.label.chars().count() > 150
        || page.choices.iter().filter(|choice| choice.selected).count() > 1
    {
        return Err(interaction_error(
            "Slack New task page is outside its native bound",
        ));
    }
    let mut identities = BTreeSet::new();
    let mut options = Vec::with_capacity(page.choices.len());
    for choice in page.choices {
        new_task_correlation(Some(&json!(choice.value)))?;
        if choice.label.is_empty()
            || choice.label.chars().count() > 75
            || choice
                .description
                .as_ref()
                .is_some_and(|value| value.is_empty() || value.chars().count() > 75)
            || !identities.insert(&choice.value)
        {
            return Err(interaction_error(
                "Slack New task option is outside its native bound",
            ));
        }
        let mut option = json!({"text": new_task_text(&choice.label), "value": choice.value});
        if let Some(description) = &choice.description {
            option["description"] = new_task_text(description);
        }
        options.push(option);
    }
    let (block_id, action_id, label, previous_id, next_id) = if project {
        (
            NEW_TASK_PROJECT_BLOCK_ID,
            NEW_TASK_PROJECT_ACTION_ID,
            "Project",
            NEW_TASK_PROJECT_PREVIOUS_ACTION_ID,
            NEW_TASK_PROJECT_NEXT_ACTION_ID,
        )
    } else {
        (
            NEW_TASK_TARGET_BLOCK_ID,
            NEW_TASK_TARGET_ACTION_ID,
            if mode == ProviderCreationMode::Fresh {
                "Registered host and template"
            } else {
                "Existing environment"
            },
            NEW_TASK_TARGET_PREVIOUS_ACTION_ID,
            NEW_TASK_TARGET_NEXT_ACTION_ID,
        )
    };
    if !options.is_empty() {
        let mut select = json!({"type": "static_select", "action_id": action_id, "placeholder": new_task_text(label), "options": options});
        if let Some(index) = page.choices.iter().position(|choice| choice.selected) {
            select["initial_option"] = options[index].clone();
        }
        // Slack preserves input values across views.update for unchanged
        // block/action IDs. Scope the block to this signed option page so a
        // project or mode change cannot retain an obsolete target selection.
        let block_id = format!("{block_id}_{}", page.choices[0].value);
        blocks.push(json!({"type": "input", "block_id": block_id, "dispatch_action": true, "label": new_task_text(label), "element": select}));
    }
    if !page.label.is_empty() {
        blocks.push(json!({"type": "context", "elements": [new_task_text(page.label)]}));
    }
    let mut actions = Vec::new();
    for (token, action_id, label) in [
        (
            page.previous,
            previous_id,
            if project {
                "Previous projects"
            } else {
                "Previous choices"
            },
        ),
        (
            page.next,
            next_id,
            if project {
                "Next projects"
            } else {
                "Next choices"
            },
        ),
    ] {
        if let Some(token) = token {
            new_task_correlation(Some(&json!(token)))?;
            actions.push(json!({"type": "button", "action_id": action_id, "text": new_task_text(label), "value": token}));
        }
    }
    if !actions.is_empty() {
        blocks.push(json!({"type": "actions", "elements": actions}));
    }
    Ok(())
}

#[cfg_attr(not(unix), allow(dead_code))]
fn push_new_task_shared_page(
    blocks: &mut Vec<Value>,
    page: &MissionControlCreationTaskPage<'_>,
) -> Result<(), RadioError> {
    if page.tasks.len() > 8
        || page.label.chars().count() > 150
        || page.tasks.iter().any(|task| {
            task.title.is_empty()
                || task.title.chars().count() > 180
                || task.detail.chars().count() > 240
        })
    {
        return Err(interaction_error(
            "Slack shared task page is outside its native bound",
        ));
    }
    blocks.push(
        json!({"type": "section", "text": new_task_text("Existing tasks in this environment")}),
    );
    if page.tasks.is_empty() {
        blocks.push(json!({"type": "context", "elements": [new_task_text("No existing tasks in this environment.")]}));
    }
    for task in page.tasks {
        let text = if task.detail.is_empty() {
            task.title.clone()
        } else {
            format!("{}\n{}", task.title, task.detail)
        };
        blocks.push(json!({"type": "section", "text": new_task_text(&text)}));
    }
    if !page.label.is_empty() {
        blocks.push(json!({"type": "context", "elements": [new_task_text(page.label)]}));
    }
    let mut actions = Vec::new();
    for (token, action_id, label) in [
        (
            page.previous,
            NEW_TASK_SHARED_PREVIOUS_ACTION_ID,
            "Previous shared tasks",
        ),
        (
            page.next,
            NEW_TASK_SHARED_NEXT_ACTION_ID,
            "Next shared tasks",
        ),
    ] {
        if let Some(token) = token {
            new_task_correlation(Some(&json!(token)))?;
            actions.push(json!({"type": "button", "action_id": action_id, "text": new_task_text(label), "value": token}));
        }
    }
    if !actions.is_empty() {
        blocks.push(json!({"type": "actions", "elements": actions}));
    }
    Ok(())
}

#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn render_slack_new_task_view(
    launcher_correlation: &RadioId,
    view: &MissionControlCreationView<'_>,
) -> Result<Value, RadioError> {
    crate::slack_render::render_provider_view(
        crate::provider_requests::ProviderViewPresentation::NewTask {
            correlation: launcher_correlation,
            view,
        },
    )
}

pub(crate) fn render_slack_new_task_view_native(
    launcher_correlation: &RadioId,
    view: &MissionControlCreationView<'_>,
) -> Result<Value, RadioError> {
    let fresh = view.selection.mode == ProviderCreationMode::Fresh;
    if view.notice.is_some_and(|text| text.chars().count() > 1_000)
        || view
            .configured_source
            .is_some_and(|text| text.chars().count() > 256)
        || (view.can_submit
            && (view.selection.project.is_none() || view.selection.target.is_none()))
        || (view.shared_tasks.is_some() != (!fresh && view.selection.target.is_some()))
    {
        return Err(interaction_error(
            "Slack New task view is outside its bound",
        ));
    }
    let mut blocks = Vec::new();
    push_new_task_page(&mut blocks, &view.projects, true, view.selection.mode)?;
    let modes = [
        json!({"text": new_task_text("Fresh environment"), "value": "fresh", "description": new_task_text("Recommended · independent workspace and Codex history")}),
        json!({"text": new_task_text("Reuse an environment"), "value": "reuse", "description": new_task_text("Shares files with existing tasks")}),
    ];
    blocks.push(json!({"type": "input", "block_id": NEW_TASK_MODE_BLOCK_ID, "dispatch_action": true,
        "label": new_task_text("Environment"), "element": {"type": "radio_buttons", "action_id": NEW_TASK_MODE_ACTION_ID,
        "options": modes, "initial_option": modes[usize::from(!fresh)]}}));
    push_new_task_page(&mut blocks, &view.targets, false, view.selection.mode)?;
    if fresh {
        if view.selection.session_name.len() > 64
            || !view
                .selection
                .session_name
                .bytes()
                .all(|byte| (b' '..=b'~').contains(&byte))
        {
            return Err(interaction_error("Slack session name is outside its bound"));
        }
        let mut session = json!({"type": "plain_text_input", "action_id": NEW_TASK_SESSION_ACTION_ID,
            "max_length": 64, "placeholder": new_task_text("default")});
        if !view.selection.session_name.is_empty() {
            session["initial_value"] = json!(view.selection.session_name);
        }
        blocks.push(json!({"type": "input", "block_id": NEW_TASK_SESSION_BLOCK_ID, "optional": true,
            "label": new_task_text("Session name"), "element": session,
            "hint": new_task_text("Leave blank for default. An existing session will be reported.")}));
        let options = [
            json!({"text": new_task_text("Use spacesuit.yaml at launch"), "value": "configured"}),
            json!({"text": new_task_text("Branch"), "value": "branch"}),
            json!({"text": new_task_text("Pull request"), "value": "pull-request"}),
        ];
        let selected = match &view.selection.source {
            ProviderCreationSource::Configured => 0,
            ProviderCreationSource::Branch(_) => 1,
            ProviderCreationSource::PullRequest(_) => 2,
        };
        blocks.push(json!({"type": "input", "block_id": NEW_TASK_SOURCE_BLOCK_ID, "dispatch_action": true,
            "label": new_task_text("Start from"), "element": {"type": "static_select", "action_id": NEW_TASK_SOURCE_ACTION_ID,
            "options": options, "initial_option": options[selected]}}));
        match &view.selection.source {
            ProviderCreationSource::Configured => {
                let text = if view.selection.target.is_some() {
                    format!(
                        "Last registered source: {}. Launch reads the current spacesuit.yaml.",
                        view.configured_source.unwrap_or("Repository default")
                    )
                } else {
                    "Launch reads the current spacesuit.yaml. Select a registered host and template to see its last registered source.".to_owned()
                };
                blocks.push(json!({"type": "context", "elements": [new_task_text(&text)]}));
            }
            ProviderCreationSource::Branch(value) | ProviderCreationSource::PullRequest(value) => {
                let branch = matches!(view.selection.source, ProviderCreationSource::Branch(_));
                let (block_id, action_id, label, maximum) = if branch {
                    (
                        NEW_TASK_BRANCH_BLOCK_ID,
                        NEW_TASK_BRANCH_ACTION_ID,
                        "Branch name",
                        256,
                    )
                } else {
                    (NEW_TASK_PR_BLOCK_ID, NEW_TASK_PR_ACTION_ID, "PR number", 20)
                };
                if value.len() > maximum || value.chars().any(char::is_control) {
                    return Err(interaction_error(
                        "Slack New task source is outside its bound",
                    ));
                }
                let mut input = json!({"type": "plain_text_input", "action_id": action_id, "max_length": maximum});
                if !value.is_empty() {
                    input["initial_value"] = json!(value);
                }
                blocks.push(json!({"type": "input", "block_id": block_id, "label": new_task_text(label), "element": input}));
            }
        }
        blocks.push(json!({"type": "context", "elements": [new_task_text("Clones the selected source into an independent workspace with fresh Codex history.")]}));
    } else {
        if view.selection.source != ProviderCreationSource::Configured
            || !view.selection.session_name.is_empty()
        {
            return Err(interaction_error(
                "Slack Reuse cannot override the environment source",
            ));
        }
        blocks.push(json!({"type": "section", "text": new_task_text("Shares files with existing tasks. The new conversation uses this environment’s existing workspace and Git state.")}));
        if let Some(page) = &view.shared_tasks {
            push_new_task_shared_page(&mut blocks, page)?;
        }
    }
    blocks.push(json!({"type": "context", "elements": [new_task_text("Creates an empty task conversation. Send your first message there after Ready.")]}));
    if let Some(notice) = view.notice.filter(|text| !text.is_empty()) {
        blocks.push(json!({"type": "section", "text": new_task_text(notice)}));
    }
    blocks.push(json!({"type": "actions", "elements": [{"type": "button", "action_id": NEW_TASK_REFRESH_ACTION_ID, "text": new_task_text("Refresh choices")}]}));
    // Slack requires a submit control whenever a modal contains input blocks.
    // Incomplete selections are rejected by the existing submission handler.
    let result = json!({"type": "modal", "callback_id": NEW_TASK_MODAL_CALLBACK_ID,
        "private_metadata": new_task_metadata_json(launcher_correlation)?, "notify_on_close": true,
        "title": new_task_text("New task"), "close": new_task_text("Cancel"),
        "submit": new_task_text("Create task"), "blocks": blocks});
    Ok(result)
}

fn settings_metadata_json(metadata: &SlackSettingsMetadata) -> Result<String, RadioError> {
    if metadata.page >= 10 || metadata.route_correlation.as_str().len() != 83 {
        return Err(interaction_error(
            "Slack Settings metadata is outside its bound",
        ));
    }
    let encoded = serde_json::to_string(metadata)
        .map_err(|_| interaction_error("Slack Settings metadata cannot be encoded"))?;
    if encoded.len() > MAX_SETTINGS_METADATA_BYTES {
        return Err(interaction_error(
            "Slack Settings metadata is outside its bound",
        ));
    }
    Ok(encoded)
}

fn slack_modal_ref(value: &Value) -> Result<SlackModalRef, RadioError> {
    let view_id = json_id(value, "/view/id")?;
    let hash = value
        .pointer("/view/hash")
        .and_then(Value::as_str)
        .filter(|hash| {
            !hash.is_empty()
                && hash.len() <= MAX_SETTINGS_VIEW_HASH_BYTES
                && !hash.chars().any(char::is_control)
        })
        .ok_or_else(|| interaction_error("Slack view hash is malformed"))?;
    Ok(SlackModalRef {
        view_id,
        hash: hash.to_owned(),
    })
}

#[cfg(any(unix, test))]
fn updated_modal_hash(target: &SlackModalRef, response: &Value) -> Result<String, RadioError> {
    let updated = slack_modal_ref(response)?;
    if updated.view_id != target.view_id {
        return Err(interaction_error("Slack update changed its native view"));
    }
    Ok(updated.hash)
}

#[cfg(any(unix, test))]
fn render_settings_view(
    metadata: &SlackSettingsMetadata,
    view: &SettingsView<'_>,
) -> Result<Value, RadioError> {
    crate::slack_render::render_provider_view(
        crate::provider_requests::ProviderViewPresentation::Settings {
            correlation: &metadata.route_correlation,
            page: metadata.page,
            view,
        },
    )
}

pub(crate) fn render_settings_view_native(
    metadata: &SlackSettingsMetadata,
    view: &SettingsView<'_>,
) -> Result<Value, RadioError> {
    let text = |text: &str| json!({"type": "plain_text", "text": text, "emoji": false});
    let section = |value: &str| json!({"type": "section", "text": text(value)});
    let mut blocks = Vec::new();
    if view.state == SettingsViewState::Loading {
        blocks.push(section("Loading current model and reasoning effort…"));
    } else {
        blocks.push(section(&format!(
            "Current model: {}\nCurrent reasoning effort: {}",
            view.current_model.unwrap_or("Unavailable"),
            view.current_effort
                .unwrap_or(if view.state == SettingsViewState::Unavailable {
                    "Unavailable"
                } else {
                    "Unset"
                }),
        )));
        blocks.push(json!({"type": "context", "elements": [text("Changes apply independently to the next turn.")]}));
        if view.state == SettingsViewState::Pending {
            blocks.push(section("Change pending confirmation…"));
        } else if view.state == SettingsViewState::Unavailable {
            blocks.push(section(
                "Settings are unavailable. Refresh or reopen Settings from Home.",
            ));
        }
        if let Some(notice) = view.notice {
            if notice.is_empty() || notice.chars().count() > MAX_SLACK_BLOCK_TEXT_CHARACTERS {
                return Err(interaction_error(
                    "Slack Settings notice is outside its bound",
                ));
            }
            blocks.push(section(notice));
        }
        if view.state == SettingsViewState::Ready {
            if !(1..=10).contains(&view.page_count) || metadata.page >= view.page_count {
                return Err(interaction_error(
                    "Slack Settings page is outside its catalog",
                ));
            }
            for (label, action_id, choices) in [
                ("Model", SETTINGS_MODEL_ACTION_ID, view.model_choices),
                (
                    "Reasoning effort",
                    SETTINGS_EFFORT_ACTION_ID,
                    view.effort_choices,
                ),
            ] {
                if choices.is_empty() {
                    blocks.push(section(if action_id == SETTINGS_EFFORT_ACTION_ID {
                        "Reasoning effort selection is unavailable for the current model."
                    } else {
                        "Model choices are unavailable."
                    }));
                    continue;
                }
                if choices.len() > MAX_SLACK_STATIC_SELECT_OPTIONS
                    || choices.iter().filter(|choice| choice.selected).count() > 1
                    || choices
                        .iter()
                        .map(|choice| &choice.value)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != choices.len()
                    || choices.iter().any(|choice| {
                        choice.label.is_empty()
                            || choice.value.as_str().len() > MAX_SLACK_OPTION_VALUE_CHARACTERS
                    })
                {
                    return Err(interaction_error(
                        "Slack Settings choices exceed native menu limits",
                    ));
                }
                let options = choices.iter().map(|choice| json!({"text": text(prefix_chars(&choice.label, MAX_SLACK_OPTION_TEXT_CHARACTERS)), "value": choice.value})).collect::<Vec<_>>();
                let mut select = json!({"type": "static_select", "action_id": action_id, "placeholder": text(label), "options": options});
                if let Some(index) = choices.iter().position(|choice| choice.selected) {
                    select["initial_option"] = select["options"][index].clone();
                }
                // Fresh opaque choices also replace block identity, so the native
                // view cannot retain a previous input over confirmed current values.
                blocks.push(json!({"type": "section", "block_id": format!("{action_id}_{}", choices[0].value), "text": text(label), "accessory": select}));
            }
        }
        if matches!(
            view.state,
            SettingsViewState::Ready | SettingsViewState::Unavailable
        ) {
            let mut actions = Vec::new();
            if view.state == SettingsViewState::Ready && metadata.page > 0 {
                actions.push(json!({"type": "button", "action_id": SETTINGS_PREVIOUS_PAGE_ACTION_ID, "text": text("Previous models"), "value": (metadata.page - 1).to_string()}));
            }
            if view.state == SettingsViewState::Ready && metadata.page + 1 < view.page_count {
                actions.push(json!({"type": "button", "action_id": SETTINGS_NEXT_PAGE_ACTION_ID, "text": text("Next models"), "value": (metadata.page + 1).to_string()}));
            }
            actions.push(json!({"type": "button", "action_id": SETTINGS_REFRESH_ACTION_ID, "text": text("Refresh")}));
            blocks.push(json!({"type": "actions", "elements": actions}));
        }
    }
    if blocks
        .iter()
        .filter_map(|block| block.pointer("/text/text").and_then(Value::as_str))
        .any(|text| text.chars().count() > MAX_SLACK_BLOCK_TEXT_CHARACTERS)
    {
        return Err(interaction_error(
            "Slack Settings text exceeds its native bound",
        ));
    }
    Ok(
        json!({"type": "modal", "callback_id": SETTINGS_MODAL_CALLBACK_ID, "notify_on_close": true,
            "title": text("Settings"), "close": text("Close"),
            "private_metadata": settings_metadata_json(metadata)?, "blocks": blocks,
        }),
    )
}

fn model_catalog_blocks(text: &str) -> Value {
    let mut blocks = split_chars(text, MAX_SLACK_BLOCK_TEXT_CHARACTERS)
        .into_iter()
        .map(|part| json!({"type": "section", "text": {"type": "plain_text", "text": part, "emoji": false}}))
        .collect::<Vec<_>>();
    blocks.push(json!({
        "type": "context",
        "elements": [{"type": "plain_text", "text": "Open task Settings from Home to change model or reasoning effort.", "emoji": false}],
    }));
    Value::Array(blocks)
}

#[cfg(any(unix, test))]
pub(crate) fn validate_home_question_modal(
    correlation: &OpaqueRef,
    questions: &[ProviderInteractiveQuestion],
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<(), RadioError> {
    validate_home_pending_correlation(correlation)?;
    encode_question_modal_metadata(correlation, questions, conversation_id, provider_thread_id)?;
    Ok(())
}

#[cfg(any(unix, test))]
fn validate_home_pending_correlation(correlation: &OpaqueRef) -> Result<(), RadioError> {
    if correlation.as_str().chars().count() > MAX_SLACK_ACTION_VALUE_CHARACTERS {
        return Err(interaction_error(
            "Slack pending-request correlation exceeds its provider bound",
        ));
    }
    Ok(())
}

#[cfg(any(unix, test))]
fn encode_question_modal_metadata(
    correlation: &OpaqueRef,
    questions: &[ProviderInteractiveQuestion],
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<String, RadioError> {
    validate_provider_questions(questions)?;
    let mut schema = SlackQuestionModalMetadata {
        correlation: correlation.as_str().to_owned(),
        conversation_id: conversation_id.clone(),
        provider_thread_id: provider_thread_id.clone(),
        choices_digest: None,
        questions: questions
            .iter()
            .map(|q| SlackQuestionAnswerSchema {
                question_id: q.question_id.clone(),
                response_mode: q.response_mode,
                options: q.options.clone(),
                allow_other: q.choice_details.as_ref().is_some_and(|d| d.allow_other),
            })
            .collect(),
    };
    let encode = |schema: &SlackQuestionModalMetadata| {
        serde_json::to_string(schema)
            .map_err(|_| interaction_error("Slack question route metadata could not be encoded"))
    };
    let mut metadata = encode(&schema)?;
    if metadata.chars().count() > MAX_SLACK_MODAL_METADATA_CHARACTERS {
        schema.choices_digest = Some(question_schema_digest(&schema.questions)?);
        for q in &mut schema.questions {
            q.options = None;
        }
        metadata = encode(&schema)?;
    }
    if metadata.chars().count() > MAX_SLACK_MODAL_METADATA_CHARACTERS {
        return Err(interaction_error(
            "Slack question route metadata exceeds its provider bound",
        ));
    }
    Ok(metadata)
}

#[cfg(any(unix, test))]
fn render_question_modal_request(
    trigger_id: &str,
    correlation: &OpaqueRef,
    questions: &[ProviderInteractiveQuestion],
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<Value, RadioError> {
    if !(1..=512).contains(&trigger_id.len()) || trigger_id.chars().any(char::is_control) {
        return Err(interaction_error(
            "Slack question modal trigger is malformed",
        ));
    }
    let metadata = encode_question_modal_metadata(
        correlation,
        questions,
        conversation_id,
        provider_thread_id,
    )?;

    let mut blocks = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        let allow_other = question
            .choice_details
            .as_ref()
            .is_some_and(|details| details.allow_other);
        let long_title = question.text.as_str().chars().count() > MAX_SLACK_MODAL_LABEL_CHARACTERS;
        if question.choice_details.is_some() || long_title {
            for text in split_chars(question.text.as_str(), MAX_SLACK_BLOCK_TEXT_CHARACTERS) {
                blocks.push(json!({"type":"section", "text":{"type":"plain_text", "text":text, "emoji":false}}));
            }
        }
        if let Some(details) = &question.choice_details {
            for (label, description) in question
                .options
                .as_deref()
                .unwrap_or_default()
                .iter()
                .zip(&details.option_descriptions)
            {
                if let Some(description) = description {
                    for text in split_chars(
                        &format!("{}: {}", label.as_str(), description.as_str()),
                        MAX_SLACK_BLOCK_TEXT_CHARACTERS,
                    ) {
                        blocks.push(json!({"type":"section", "text":{"type":"plain_text", "text":text, "emoji":false}}));
                    }
                }
            }
        }
        for (option_index, option) in question
            .options
            .as_deref()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if option.as_str().chars().count() > MAX_SLACK_OPTION_TEXT_CHARACTERS {
                for (part_index, part) in split_chars(
                    &format!("Option {}. {}", option_index + 1, option.as_str()),
                    MAX_SLACK_BLOCK_TEXT_CHARACTERS,
                )
                .into_iter()
                .enumerate()
                {
                    blocks.push(json!({"type":"section","block_id":format!("question_{index}_option_{option_index}_{part_index}"),"text":{"type":"plain_text","text":part,"emoji":false}}));
                }
            }
        }
        let element = match question.response_mode {
            ProviderQuestionResponseMode::FreeText => json!({
                "type": "plain_text_input",
                "action_id": QUESTION_INPUT_ACTION_ID,
                "multiline": true,
                "max_length": MAX_SLACK_QUESTION_ANSWER_CHARACTERS,
            }),
            ProviderQuestionResponseMode::SingleChoice => json!({
                "type": "static_select",
                "action_id": QUESTION_INPUT_ACTION_ID,
                "placeholder": {
                    "type": "plain_text",
                    "text": "Choose an answer",
                    "emoji": false,
                },
                "options": slack_question_options(question),
            }),
            ProviderQuestionResponseMode::MultipleChoice => json!({
                "type": "multi_static_select",
                "action_id": QUESTION_INPUT_ACTION_ID,
                "placeholder": {
                    "type": "plain_text",
                    "text": "Choose one or more answers",
                    "emoji": false,
                },
                "options": slack_question_options(question),
                "max_selected_items": 10,
            }),
        };
        let mut input = json!({
            "type": "input",
            "block_id": question_block_id(index),
            "label": {
                "type": "plain_text",
                "text": if question.choice_details.is_some() || long_title { "Answer" } else { question.text.as_str() },
                "emoji": false,
            },
            "element": element,
        });
        if allow_other {
            input["optional"] = json!(true);
            input["hint"] = json!({"type":"plain_text", "text":"Choose an option or enter your own answer below. Fill only one.", "emoji":false});
        }
        blocks.push(input);
        if allow_other {
            blocks.push(json!({
                "type":"input", "block_id":question_other_block_id(index), "optional":true,
                "label":{"type":"plain_text", "text":"Your own answer", "emoji":false},
                "element":{"type":"plain_text_input", "action_id":QUESTION_INPUT_ACTION_ID,
                    "multiline":true, "max_length":MAX_SLACK_QUESTION_ANSWER_CHARACTERS}
            }));
        }
    }

    Ok(json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "callback_id": QUESTION_MODAL_CALLBACK_ID,
            "private_metadata": metadata,
            "title": {"type": "plain_text", "text": "Answer questions", "emoji": false},
            "submit": {"type": "plain_text", "text": "Submit", "emoji": false},
            "close": {"type": "plain_text", "text": "Cancel", "emoji": false},
            "blocks": blocks,
        }
    }))
}

#[cfg(any(unix, test))]
pub(crate) fn validate_home_approval_modal(
    correlation: &OpaqueRef,
    text: &BoundedText,
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<(), RadioError> {
    encode_approval_modal_metadata(correlation, text, conversation_id, provider_thread_id)?;
    Ok(())
}

#[cfg(any(unix, test))]
fn encode_approval_modal_metadata(
    correlation: &OpaqueRef,
    text: &BoundedText,
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<String, RadioError> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Metadata<'a> {
        correlation: &'a str,
        conversation_id: &'a RadioId,
        provider_thread_id: &'a RadioId,
    }
    validate_home_pending_correlation(correlation)?;
    // Two additional blocks hold the review guidance and explicit decision.
    if text
        .as_str()
        .chars()
        .count()
        .div_ceil(MAX_SLACK_BLOCK_TEXT_CHARACTERS)
        + 2
        > 100
    {
        return Err(interaction_error(
            "Slack approval text exceeds its provider bound",
        ));
    }
    let metadata = serde_json::to_string(&Metadata {
        correlation: correlation.as_str(),
        conversation_id,
        provider_thread_id,
    })
    .map_err(|_| interaction_error("Slack approval route metadata could not be encoded"))?;
    if metadata.chars().count() > MAX_SLACK_MODAL_METADATA_CHARACTERS {
        return Err(interaction_error(
            "Slack approval route metadata exceeds its provider bound",
        ));
    }
    Ok(metadata)
}

#[cfg(any(unix, test))]
fn render_approval_modal_request(
    trigger_id: &str,
    correlation: &OpaqueRef,
    text: &BoundedText,
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<Value, RadioError> {
    if !(1..=512).contains(&trigger_id.len()) || trigger_id.chars().any(char::is_control) {
        return Err(interaction_error(
            "Slack approval modal trigger is malformed",
        ));
    }
    let metadata =
        encode_approval_modal_metadata(correlation, text, conversation_id, provider_thread_id)?;
    let mut blocks = split_chars(text.as_str(), MAX_SLACK_BLOCK_TEXT_CHARACTERS)
        .into_iter()
        .map(|text| {
            json!({
                "type": "section",
                "text": {"type": "plain_text", "text": text, "emoji": false},
            })
        })
        .collect::<Vec<_>>();
    blocks.push(json!({
        "type": "context",
        "elements": [{"type": "plain_text", "text": "Request text supplied by the agent. Review it, then choose Approve or Deny. Closing this view leaves the request pending.", "emoji": false}],
    }));
    blocks.push(json!({
        "type": "input",
        "block_id": APPROVAL_INPUT_BLOCK_ID,
        "label": {"type": "plain_text", "text": "Decision", "emoji": false},
        "element": {
            "type": "radio_buttons",
            "action_id": APPROVAL_INPUT_ACTION_ID,
            "options": [
                {"text": {"type": "plain_text", "text": "Approve", "emoji": false}, "value": "approve"},
                {"text": {"type": "plain_text", "text": "Deny", "emoji": false}, "value": "deny"},
            ],
        },
    }));
    Ok(json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "callback_id": APPROVAL_MODAL_CALLBACK_ID,
            "private_metadata": metadata,
            "title": {"type": "plain_text", "text": "Review request", "emoji": false},
            "submit": {"type": "plain_text", "text": "Submit", "emoji": false},
            "close": {"type": "plain_text", "text": "Cancel", "emoji": false},
            "blocks": blocks,
        },
    }))
}

#[cfg(any(unix, test))]
fn render_pending_unavailable_modal_request(trigger_id: &str) -> Result<Value, RadioError> {
    if !(1..=512).contains(&trigger_id.len()) || trigger_id.chars().any(char::is_control) {
        return Err(interaction_error(
            "Slack pending-request modal trigger is malformed",
        ));
    }
    Ok(json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "title": {"type": "plain_text", "text": "Request unavailable", "emoji": false},
            "close": {"type": "plain_text", "text": "Close", "emoji": false},
            "blocks": [{
                "type": "section",
                "text": {"type": "plain_text", "text": "This request's display is no longer available here. Open the task conversation to check its current status and respond there.", "emoji": false},
            }],
        },
    }))
}

#[cfg(any(unix, test))]
fn slack_question_options(question: &ProviderInteractiveQuestion) -> Vec<Value> {
    question
        .options
        .as_deref()
        .unwrap_or_default()
        .iter()
        .enumerate()
        .map(|(index, option)| {
            let label = if option.as_str().chars().count() > MAX_SLACK_OPTION_TEXT_CHARACTERS {
                let prefix = format!("Option {}. ", index + 1);
                format!(
                    "{}{}…",
                    prefix,
                    prefix_chars(
                        option.as_str(),
                        MAX_SLACK_OPTION_TEXT_CHARACTERS - prefix.len() - 1
                    )
                )
            } else {
                option.as_str().to_owned()
            };
            json!({
                "text": {
                    "type": "plain_text",
                    "text": label,
                    "emoji": false,
                },
                "value": index.to_string(),
            })
        })
        .collect()
}

fn question_block_id(index: usize) -> String {
    format!("{QUESTION_BLOCK_PREFIX}{index}")
}

fn question_other_block_id(index: usize) -> String {
    format!("{QUESTION_BLOCK_PREFIX}{index}_other")
}

fn validate_provider_questions(
    questions: &[ProviderInteractiveQuestion],
) -> Result<(), RadioError> {
    if !(1..=32).contains(&questions.len()) {
        return Err(interaction_error(
            "Slack question count is outside its bound",
        ));
    }
    let mut question_ids = BTreeSet::new();
    let mut block_count = questions.len();
    for question in questions {
        question.validate()?;
        match question.response_mode {
            ProviderQuestionResponseMode::SingleChoice
            | ProviderQuestionResponseMode::MultipleChoice
                if question
                    .options
                    .as_ref()
                    .is_none_or(|options| !(1..=20).contains(&options.len())) =>
            {
                return Err(malformed_provider(
                    "choice question options are outside their bound",
                ));
            }
            ProviderQuestionResponseMode::FreeText if question.options.is_some() => {
                return Err(malformed_provider(
                    "free-text question cannot contain options",
                ));
            }
            _ => {}
        }
        if !question_ids.insert(&question.question_id) {
            return Err(interaction_error(
                "Slack question payload repeats a question identity",
            ));
        }
        if question.choice_details.is_none()
            && question.text.as_str().chars().count() > MAX_SLACK_MODAL_LABEL_CHARACTERS
        {
            block_count += question
                .text
                .as_str()
                .chars()
                .count()
                .div_ceil(MAX_SLACK_BLOCK_TEXT_CHARACTERS);
        }
        for (index, option) in question
            .options
            .as_deref()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if option.as_str().chars().count() > MAX_SLACK_OPTION_TEXT_CHARACTERS {
                block_count += (format!("Option {}. ", index + 1).len()
                    + option.as_str().chars().count())
                .div_ceil(MAX_SLACK_BLOCK_TEXT_CHARACTERS);
            }
        }
        if let Some(details) = &question.choice_details {
            block_count += question
                .text
                .as_str()
                .chars()
                .count()
                .div_ceil(MAX_SLACK_BLOCK_TEXT_CHARACTERS)
                + usize::from(details.allow_other);
            for (label, description) in question
                .options
                .as_deref()
                .unwrap_or_default()
                .iter()
                .zip(&details.option_descriptions)
            {
                if let Some(description) = description {
                    block_count +=
                        (label.as_str().chars().count() + 2 + description.as_str().chars().count())
                            .div_ceil(MAX_SLACK_BLOCK_TEXT_CHARACTERS);
                }
            }
        }
    }
    if block_count > 100 {
        return Err(interaction_error(
            "Slack question descriptions exceed the modal block limit",
        ));
    }
    Ok(())
}

fn question_schema_digest(questions: &[SlackQuestionAnswerSchema]) -> Result<Digest, RadioError> {
    Digest::of_json(&json!(questions))
        .map_err(|_| interaction_error("Slack question schema could not be fingerprinted"))
}

impl SlackQuestionModalMetadata {
    fn restore_view_choices(&mut self, view: &Value) -> Result<(), RadioError> {
        let Some(expected) = self.choices_digest.take() else {
            return Ok(());
        };
        let invalid = || interaction_error("Slack question choices do not match the opened view");
        let blocks = view["blocks"]
            .as_array()
            .filter(|items| items.len() <= 100)
            .ok_or_else(invalid)?;
        for (q, schema) in self.questions.iter_mut().enumerate() {
            if schema.options.is_some() {
                return Err(invalid());
            }
            if schema.response_mode == ProviderQuestionResponseMode::FreeText {
                continue;
            }
            let input = blocks
                .iter()
                .find(|b| b["block_id"] == question_block_id(q))
                .ok_or_else(invalid)?;
            let options = input["element"]["options"]
                .as_array()
                .filter(|items| (1..=20).contains(&items.len()))
                .ok_or_else(invalid)?;
            let mut labels = Vec::new();
            for (i, option) in options.iter().enumerate() {
                if option["value"].as_str() != Some(i.to_string().as_str()) {
                    return Err(invalid());
                }
                let prefix = format!("question_{q}_option_{i}_");
                let mut text = String::new();
                for (n, part) in blocks
                    .iter()
                    .filter(|b| {
                        b["block_id"]
                            .as_str()
                            .is_some_and(|id| id.starts_with(&prefix))
                    })
                    .enumerate()
                {
                    if part["block_id"] != format!("{prefix}{n}") {
                        return Err(invalid());
                    }
                    text.push_str(part["text"]["text"].as_str().ok_or_else(invalid)?);
                }
                let label = if text.is_empty() {
                    option["text"]["text"].as_str().ok_or_else(invalid)?
                } else {
                    text.strip_prefix(&format!("Option {}. ", i + 1))
                        .ok_or_else(invalid)?
                };
                labels.push(BoundedText::new(label)?);
            }
            schema.options = Some(labels);
        }
        if question_schema_digest(&self.questions)? != expected {
            return Err(invalid());
        }
        Ok(())
    }
}

fn validate_question_answer_schemas(
    questions: &[SlackQuestionAnswerSchema],
) -> Result<(), RadioError> {
    if !(1..=32).contains(&questions.len()) {
        return Err(interaction_error(
            "Slack question schema count is outside its bound",
        ));
    }
    let mut question_ids = BTreeSet::new();
    for question in questions {
        if !question_ids.insert(question.question_id.clone()) {
            return Err(interaction_error(
                "Slack question schema repeats a question identity",
            ));
        }
        let valid_options = match question.response_mode {
            ProviderQuestionResponseMode::FreeText => question.options.is_none(),
            ProviderQuestionResponseMode::SingleChoice
            | ProviderQuestionResponseMode::MultipleChoice => question
                .options
                .as_ref()
                .is_some_and(|options| (1..=20).contains(&options.len())),
        };
        if !valid_options
            || (question.allow_other
                && question.response_mode != ProviderQuestionResponseMode::SingleChoice)
        {
            return Err(interaction_error("Slack question schema is malformed"));
        }
    }
    Ok(())
}

fn parse_question_answers(
    payload: &Value,
    questions: &[SlackQuestionAnswerSchema],
) -> Result<Vec<QuestionAnswer>, RadioError> {
    validate_question_answer_schemas(questions)?;
    let state = payload
        .pointer("/view/state/values")
        .and_then(Value::as_object)
        .filter(|state| {
            state.len()
                == questions.len()
                    + questions
                        .iter()
                        .filter(|question| question.allow_other)
                        .count()
        })
        .ok_or_else(|| interaction_error("Slack question submission is incomplete"))?;
    questions
        .iter()
        .enumerate()
        .map(|(index, question)| {
            let block = state
                .get(&question_block_id(index))
                .and_then(Value::as_object)
                .filter(|block| block.len() == 1)
                .ok_or_else(|| interaction_error("Slack question answer block is malformed"))?;
            let answer = block
                .get(QUESTION_INPUT_ACTION_ID)
                .ok_or_else(|| interaction_error("Slack question answer is missing"))?;
            let values = match question.response_mode {
                ProviderQuestionResponseMode::FreeText => {
                    if answer.get("type").and_then(Value::as_str) != Some("plain_text_input") {
                        return Err(interaction_error("Slack free-text answer is malformed"));
                    }
                    vec![BoundedText::new(
                        answer
                            .get("value")
                            .and_then(Value::as_str)
                            .filter(|value| {
                                (1..=MAX_SLACK_QUESTION_ANSWER_CHARACTERS)
                                    .contains(&value.chars().count())
                            })
                            .ok_or_else(|| {
                                interaction_error("Slack free-text answer is outside its bound")
                            })?
                            .to_owned(),
                    )?]
                }
                ProviderQuestionResponseMode::SingleChoice => {
                    if answer.get("type").and_then(Value::as_str) != Some("static_select") {
                        return Err(interaction_error("Slack choice answer is malformed"));
                    }
                    let selected = answer
                        .get("selected_option")
                        .filter(|value| !value.is_null());
                    let other = if question.allow_other {
                        let other = state
                            .get(&question_other_block_id(index))
                            .and_then(Value::as_object)
                            .filter(|block| block.len() == 1)
                            .and_then(|block| block.get(QUESTION_INPUT_ACTION_ID))
                            .filter(|answer| {
                                answer.get("type").and_then(Value::as_str)
                                    == Some("plain_text_input")
                            })
                            .ok_or_else(|| {
                                interaction_error("Slack alternative answer is malformed")
                            })?;
                        match other.get("value") {
                            Some(Value::Null) => None,
                            Some(Value::String(value)) if value.is_empty() => None,
                            Some(Value::String(value))
                                if !value.trim().is_empty()
                                    && value.chars().count()
                                        <= MAX_SLACK_QUESTION_ANSWER_CHARACTERS =>
                            {
                                Some(BoundedText::new(value.clone())?)
                            }
                            _ => {
                                return Err(interaction_error(
                                    "Slack alternative answer is outside its bound",
                                ));
                            }
                        }
                    } else {
                        None
                    };
                    match (selected, other) {
                        (Some(selected), None) => {
                            vec![selected_question_option(selected, question)?]
                        }
                        (None, Some(other)) => vec![other],
                        _ => {
                            return Err(interaction_error(
                                "Choose exactly one listed or alternative answer",
                            ));
                        }
                    }
                }
                ProviderQuestionResponseMode::MultipleChoice => {
                    if answer.get("type").and_then(Value::as_str) != Some("multi_static_select") {
                        return Err(interaction_error("Slack choice answer is malformed"));
                    }
                    let selected = answer
                        .get("selected_options")
                        .and_then(Value::as_array)
                        .filter(|values| (1..=10).contains(&values.len()))
                        .ok_or_else(|| {
                            interaction_error("Slack multiple-choice answer is outside its bound")
                        })?;
                    let mut indexes = BTreeSet::new();
                    let mut values = Vec::with_capacity(selected.len());
                    for selected in selected {
                        let (index, value) = selected_question_option_at(selected, question)?;
                        if !indexes.insert(index) {
                            return Err(interaction_error(
                                "Slack multiple-choice answer repeats an option",
                            ));
                        }
                        values.push(value);
                    }
                    values
                }
            };
            Ok(QuestionAnswer {
                question_id: question.question_id.clone(),
                values,
            })
        })
        .collect()
}

fn selected_question_option(
    selected: &Value,
    question: &SlackQuestionAnswerSchema,
) -> Result<BoundedText, RadioError> {
    selected_question_option_at(selected, question).map(|(_, value)| value)
}

fn selected_question_option_at(
    selected: &Value,
    question: &SlackQuestionAnswerSchema,
) -> Result<(usize, BoundedText), RadioError> {
    let encoded = selected
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| interaction_error("Slack choice answer has no option identity"))?;
    let index = encoded
        .parse::<usize>()
        .ok()
        .filter(|index| index.to_string() == encoded)
        .ok_or_else(|| interaction_error("Slack choice answer option is malformed"))?;
    let value = question
        .options
        .as_ref()
        .and_then(|options| options.get(index))
        .cloned()
        .ok_or_else(|| interaction_error("Slack choice answer option is unknown"))?;
    Ok((index, value))
}

fn render_steer_modal_request(
    trigger_id: &str,
    correlation: &OpaqueRef,
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<Value, RadioError> {
    let metadata = serde_json::to_string(&SlackSteerModalMetadata {
        correlation: correlation.as_str().to_owned(),
        conversation_id: conversation_id.clone(),
        provider_thread_id: provider_thread_id.clone(),
    })
    .map_err(|_| interaction_error("Slack steer route metadata could not be encoded"))?;
    Ok(json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "callback_id": STEER_MODAL_CALLBACK_ID,
            "private_metadata": metadata,
            "title": {"type": "plain_text", "text": "Steer agent", "emoji": false},
            "submit": {"type": "plain_text", "text": "Steer", "emoji": false},
            "close": {"type": "plain_text", "text": "Cancel", "emoji": false},
            "blocks": [{
                "type": "input",
                "block_id": STEER_INPUT_BLOCK_ID,
                "label": {"type": "plain_text", "text": "Additional guidance", "emoji": false},
                "element": {
                    "type": "plain_text_input",
                    "action_id": STEER_INPUT_ACTION_ID,
                    "multiline": true,
                    "max_length": MAX_STEER_MODAL_CHARACTERS
                }
            }]
        }
    }))
}

#[cfg(unix)]
fn render_mission_control_steer_modal_request(
    trigger_id: &str,
    interaction_correlation_ref: &OpaqueRef,
) -> Result<Value, RadioError> {
    if !(1..=512).contains(&trigger_id.len()) || trigger_id.chars().any(char::is_control) {
        return Err(interaction_error(
            "Slack Mission Control steer trigger is malformed",
        ));
    }
    let metadata = serde_json::to_string(&SlackMissionControlSteerMetadata {
        interaction_correlation_ref: interaction_correlation_ref.clone(),
    })
    .map_err(|_| interaction_error("Slack Mission Control steer route could not be encoded"))?;
    if metadata.chars().count() > MAX_SLACK_MODAL_METADATA_CHARACTERS {
        return Err(interaction_error(
            "Slack Mission Control steer route exceeds its bound",
        ));
    }
    Ok(json!({
        "trigger_id": trigger_id,
        "view": {
            "type": "modal",
            "callback_id": MISSION_CONTROL_STEER_MODAL_CALLBACK_ID,
            "private_metadata": metadata,
            "title": {"type": "plain_text", "text": "Steer agent", "emoji": false},
            "submit": {"type": "plain_text", "text": "Steer", "emoji": false},
            "close": {"type": "plain_text", "text": "Cancel", "emoji": false},
            "blocks": [{
                "type": "input",
                "block_id": STEER_INPUT_BLOCK_ID,
                "label": {"type": "plain_text", "text": "Additional guidance", "emoji": false},
                "element": {
                    "type": "plain_text_input",
                    "action_id": STEER_INPUT_ACTION_ID,
                    "multiline": true,
                    "max_length": MAX_STEER_MODAL_CHARACTERS
                }
            }]
        }
    }))
}

fn prefix_chars(value: &str, limit: usize) -> &str {
    value
        .char_indices()
        .nth(limit)
        .map_or(value, |(index, _)| &value[..index])
}

fn split_chars(value: &str, limit: usize) -> Vec<&str> {
    if value.is_empty() {
        return vec![""];
    }
    let mut values = Vec::new();
    let mut start = 0;
    let mut count = 0;
    for (index, _) in value.char_indices() {
        if count == limit {
            values.push(&value[start..index]);
            start = index;
            count = 0;
        }
        count += 1;
    }
    values.push(&value[start..]);
    values
}

fn split_final_text(value: &str) -> Vec<&str> {
    // Reserve the largest RadioId owner prefix even when notifications are off.
    // The remaining 1,000 provider characters are for optional current context.
    let limit = MAX_SLACK_MESSAGE_CHARACTERS - (256 + 4);
    let mut parts = Vec::new();
    let mut start = 0;
    loop {
        let mut end = value.len();
        let mut wire_characters = 0;
        for (count, (index, character)) in value[start..].char_indices().enumerate() {
            let cost = match character {
                '&' => 5,
                '<' | '>' => 4,
                '@' if ["@channel", "@here", "@everyone"]
                    .iter()
                    .any(|mention| value[start + index..].starts_with(mention)) =>
                {
                    2
                }
                _ => 1,
            };
            if count == MAX_SLACK_MARKDOWN_BLOCK_CHARACTERS || wire_characters + cost > limit {
                let candidate = &value[start..start + index];
                let midpoint = candidate
                    .char_indices()
                    .nth(count / 2)
                    .map_or(0, |(i, _)| i);
                let paragraph = ["\n\n", "\n\r\n"]
                    .into_iter()
                    .filter_map(|separator| candidate.rfind(separator).map(|i| i + separator.len()))
                    .max()
                    .filter(|boundary| *boundary >= midpoint);
                let line = || {
                    candidate
                        .rfind('\n')
                        .map(|i| i + 1)
                        .filter(|boundary| *boundary >= midpoint)
                };
                let word = || {
                    candidate
                        .char_indices()
                        .rev()
                        .find(|(_, c)| c.is_whitespace())
                        .map(|(i, c)| i + c.len_utf8())
                        .filter(|boundary| *boundary >= midpoint)
                };
                end = start
                    + paragraph
                        .or_else(line)
                        .or_else(word)
                        .unwrap_or(candidate.len());
                break;
            }
            wire_characters += cost;
        }
        parts.push(&value[start..end]);
        if end == value.len() {
            break;
        }
        start = end;
    }
    parts
}

fn final_text_partition_digest(value: &str, parts: &[&str]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(Sha256::digest(value.as_bytes()));
    hasher.update((parts.len() as u64).to_be_bytes());
    let mut start = 0_u64;
    for part in parts {
        let end = start + part.len() as u64;
        hasher.update(start.to_be_bytes());
        hasher.update(end.to_be_bytes());
        start = end;
    }
    hasher.finalize().into()
}

fn final_text_client_message_id(
    presentation_id: &RadioId,
    partition: &[u8; 32],
    start: usize,
    end: usize,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"spacesuit.slack-native-final/v1");
    hasher.update([0]);
    hasher.update(presentation_id.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(partition);
    hasher.update((start as u64).to_be_bytes());
    hasher.update((end as u64).to_be_bytes());
    client_message_uuid(hasher.finalize().into())
}

#[cfg(any(unix, test))]
fn creation_ready_post_result(
    value: Value,
    conversation: &RadioId,
    root: &RadioId,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
    marker: &str,
    retry_after_seconds: Option<u64>,
) -> Result<SlackCreationReadyUpdate, RadioError> {
    if value.get("ok").and_then(Value::as_bool) == Some(false) {
        let rejection = match value.get("error").and_then(Value::as_str) {
            Some("ratelimited" | "rate_limited") => Some(true),
            Some(
                "invalid_auth"
                | "not_authed"
                | "account_inactive"
                | "token_revoked"
                | "token_expired"
                | "missing_scope"
                | "not_allowed_token_type"
                | "access_denied"
                | "no_permission"
                | "posting_to_channel_denied"
                | "channel_not_found"
                | "invalid_channel"
                | "not_in_channel"
                | "cannot_reply_to_message"
                | "thread_not_found"
                | "is_archived"
                | "invalid_arguments"
                | "invalid_blocks"
                | "invalid_blocks_format"
                | "missing_argument"
                | "invalid_arg_name"
                | "msg_too_long",
            ) => Some(false),
            _ => None,
        };
        if let Some(retryable) = rejection {
            return Ok(SlackCreationReadyUpdate::Rejected { retryable });
        }
    }
    let value = validate_api_response("chat.postMessage", value, retry_after_seconds)?;
    if json_id(&value, "/channel")? != *conversation
        || json_id(&value, "/ts")? != json_id(&value, "/message/ts")?
    {
        return Err(malformed_provider(
            "Slack Ready reply did not confirm its exact message",
        ));
    }
    creation_ready_reply_timestamp(
        value
            .get("message")
            .ok_or_else(ready_publication_unconfirmed)?,
        conversation,
        root,
        identity,
        application_id,
        marker,
    )
    .map(SlackCreationReadyUpdate::Confirmed)
}

#[cfg(any(unix, test))]
fn ready_publication_unconfirmed() -> RadioError {
    provider_error(
        RadioErrorCode::ProviderDelivery,
        true,
        "Slack Ready publication has no verified message; task input remains pending",
    )
}

#[cfg(any(unix, test))]
fn confirmed_creation_ready_reply(
    value: &Value,
    conversation: &RadioId,
    root: &RadioId,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
    marker: &str,
) -> Result<RadioTimestamp, RadioError> {
    let messages = value
        .get("messages")
        .and_then(Value::as_array)
        .filter(|messages| messages.len() <= 100)
        .ok_or_else(ready_publication_unconfirmed)?;
    let mut matching = messages.iter().filter(|message| {
        message.get("ts").and_then(Value::as_str) != Some(root.as_str())
            && message
                .get("blocks")
                .and_then(Value::as_array)
                .is_some_and(|blocks| {
                    blocks
                        .iter()
                        .any(|block| block.get("block_id").and_then(Value::as_str) == Some(marker))
                })
    });
    let message = matching.next().ok_or_else(ready_publication_unconfirmed)?;
    if matching.next().is_some() {
        return Err(ready_publication_unconfirmed());
    }
    creation_ready_reply_timestamp(
        message,
        conversation,
        root,
        identity,
        application_id,
        marker,
    )
}

#[cfg(any(unix, test))]
fn creation_ready_reply_timestamp(
    message: &Value,
    conversation: &RadioId,
    root: &RadioId,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
    marker: &str,
) -> Result<RadioTimestamp, RadioError> {
    validate_creation_ready_message(message, conversation, identity, application_id, marker)?;
    if message.get("thread_ts").and_then(Value::as_str) != Some(root.as_str()) {
        return Err(ready_publication_unconfirmed());
    }
    let timestamp = slack_timestamp(&json_id(message, "/ts")?)?;
    if timestamp.instant() <= slack_timestamp(root)?.instant() {
        return Err(ready_publication_unconfirmed());
    }
    Ok(timestamp)
}

#[cfg(any(unix, test))]
fn validate_creation_ready_message(
    message: &Value,
    conversation: &RadioId,
    identity: &SlackAuthIdentity,
    application_id: &RadioId,
    marker: &str,
) -> Result<(), RadioError> {
    let matches = |key, expected| message.get(key).and_then(Value::as_str) == Some(expected);
    if !matches("type", "message")
        || !matches("user", identity.bot_user_id.as_str())
        || !matches("bot_id", identity.bot_id.as_str())
        || !matches("app_id", application_id.as_str())
        || !matches("text", SLACK_CREATION_READY_TEXT)
        || message
            .get("channel")
            .and_then(Value::as_str)
            .is_some_and(|channel| channel != conversation.as_str())
        || message
            .get("subtype")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind != "bot_message")
        || message.get("hidden").and_then(Value::as_bool) == Some(true)
        || message
            .get("blocks")
            .and_then(Value::as_array)
            .is_none_or(|blocks| {
                blocks.len() != 1
                    || blocks[0].get("type").and_then(Value::as_str) != Some("section")
                    || blocks[0].get("block_id").and_then(Value::as_str) != Some(marker)
                    || blocks[0].pointer("/text/type").and_then(Value::as_str) != Some("plain_text")
                    || blocks[0].pointer("/text/text").and_then(Value::as_str)
                        != Some(SLACK_CREATION_READY_TEXT)
            })
    {
        return Err(ready_publication_unconfirmed());
    }
    Ok(())
}

pub(crate) fn slack_timestamp(value: &RadioId) -> Result<RadioTimestamp, RadioError> {
    let (seconds, fraction) = value
        .as_str()
        .split_once('.')
        .ok_or_else(|| malformed_provider("Slack message timestamp is malformed"))?;
    let seconds = seconds
        .parse::<i64>()
        .map_err(|_| malformed_provider("Slack message timestamp is malformed"))?;
    if fraction.is_empty()
        || fraction.len() > 9
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(malformed_provider("Slack message timestamp is malformed"));
    }
    let nanoseconds = format!("{fraction:0<9}")
        .parse::<i32>()
        .map_err(|_| malformed_provider("Slack message timestamp is malformed"))?;
    let timestamp = jiff::Timestamp::new(seconds, nanoseconds)
        .map_err(|_| malformed_provider("Slack message timestamp is outside its bound"))?;
    RadioTimestamp::new(timestamp.to_string())
}

fn stable_slack_id(namespace: &str, components: &[&str]) -> Result<RadioId, RadioError> {
    let mut value = namespace.as_bytes().to_vec();
    for component in components {
        value.push(0);
        value.extend_from_slice(component.as_bytes());
    }
    let digest = Digest::of_bytes(&value);
    RadioId::new(format!("{namespace}:{}", &digest.as_str()[7..]))
}

/// Resolve the configured Slack display name without changing project identity.
pub fn slack_project_channel_name(
    project: &str,
    configured: Option<&str>,
) -> Result<String, RadioError> {
    let source = configured.unwrap_or("project-${project.name}");
    if !(1..=256).contains(&source.chars().count()) {
        return Err(provider_error(
            RadioErrorCode::Unsupported,
            false,
            "radio.slack.channel_name must contain 1 to 256 characters",
        ));
    }
    let source = source.replace("${project.name}", project);
    if source.contains("${") {
        return Err(provider_error(
            RadioErrorCode::Unsupported,
            false,
            "radio.slack.channel_name supports only complete ${project.name} references",
        ));
    }
    let mut name = String::new();
    let mut separator = false;
    for character in source.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            if separator {
                name.push('-');
            }
            name.push(character.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    let name = name.trim_matches('-').to_owned();
    if name.len() > 80 || !name.bytes().any(|byte| byte.is_ascii_alphanumeric()) {
        return Err(provider_error(
            RadioErrorCode::Unsupported,
            false,
            "radio.slack.channel_name must normalize to at most 80 lowercase letters, digits, hyphens or underscores, including a letter or digit",
        ));
    }
    Ok(name)
}

#[cfg(all(test, unix))]
pub(crate) fn collaboration_test_transport(
    responses: Vec<(&'static str, Value)>,
) -> (SlackTransport, std::thread::JoinHandle<Vec<Value>>) {
    let (connection, server) = project_setup_test_connection(responses);
    (connection.transport, server)
}

#[cfg(all(test, unix))]
pub(crate) fn project_setup_test_connection(
    responses: Vec<(&'static str, Value)>,
) -> (SlackConnection, std::thread::JoinHandle<Vec<Value>>) {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::{TcpListener, TcpStream},
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
    let (peer, _) = socket.accept().unwrap();
    let server = std::thread::spawn(move || {
        let _peer = peer;
        listener.set_nonblocking(true).unwrap();
        let mut requests = Vec::new();
        for (method, response) in responses {
            let deadline = Instant::now() + Duration::from_secs(5);
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error)
                        if error.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(error) => panic!("expected Slack method {method}: {error}"),
                }
            };
            // Accepted sockets inherit nonblocking mode on BSD platforms.
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let query_method = matches!(
                method,
                "conversations.info"
                    | "conversations.list"
                    | "conversations.members"
                    | "conversations.history"
                    | "conversations.replies"
            );
            let mut request_line = line.split_whitespace();
            assert_eq!(
                request_line.next(),
                Some(if query_method { "GET" } else { "POST" })
            );
            let target = request_line.next().unwrap().to_owned();
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            assert_eq!(path, format!("/{method}"));
            let mut length = 0;
            let mut chunked = false;
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                let line = line.to_ascii_lowercase();
                if let Some(value) = line.strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                chunked |= line.trim() == "transfer-encoding: chunked";
            }
            let mut body = Vec::new();
            if chunked {
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    let size = usize::from_str_radix(line.trim(), 16).unwrap();
                    if size == 0 {
                        break;
                    }
                    let start = body.len();
                    body.resize(start + size, 0);
                    reader.read_exact(&mut body[start..]).unwrap();
                    let mut newline = [0; 2];
                    reader.read_exact(&mut newline).unwrap();
                }
            } else {
                body.resize(length, 0);
                reader.read_exact(&mut body).unwrap();
            }
            if query_method {
                assert!(body.is_empty());
                // Keep wire encoding visible so cursor assertions catch escaping errors.
                let fields: serde_json::Map<String, Value> = query
                    .split('&')
                    .map(|field| {
                        let (name, value) = field.split_once('=').unwrap();
                        (name.to_owned(), json!(value))
                    })
                    .collect();
                requests.push(Value::Object(fields));
            } else {
                assert!(query.is_empty());
                requests.push(serde_json::from_slice(&body).unwrap());
            }
            if response.is_null() {
                continue;
            } // Effect happened; reply was lost.
            let body = serde_json::to_vec(&response).unwrap();
            let (status, retry_after) = match response.get("test_http_429").and_then(Value::as_u64)
            {
                Some(seconds) => ("429 Too Many Requests", seconds),
                None => ("200 OK", 7),
            };
            write!(reader.get_mut(), "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nx-oauth-scopes: {}\r\nRetry-After: {retry_after}\r\nConnection: close\r\n\r\n", body.len(), BOT_TOKEN_SCOPES.join(",")).unwrap();
            reader.get_mut().write_all(&body).unwrap();
        }
        requests
    });
    let identity = SlackAuthIdentity {
        team_id: RadioId::new("T123").unwrap(),
        bot_user_id: RadioId::new("UBOT").unwrap(),
        bot_id: RadioId::new("BBOT").unwrap(),
    };
    let mut connection = SlackConnection::local_test_connection(
        client,
        address,
        identity,
        RadioId::new("A123").unwrap(),
    );
    connection.transport.agent = ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(2)))
        .http_status_as_error(false)
        .build()
        .into();
    connection.transport.test_api_root = Some(format!("http://{address}"));
    (connection, server)
}

fn deterministic_client_message_id(presentation_id: &RadioId, chunk_index: usize) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"spacesuit.slack-client-message/v1");
    hasher.update([0]);
    hasher.update(presentation_id.as_str().as_bytes());
    hasher.update([0]);
    hasher.update(chunk_index.to_be_bytes());
    client_message_uuid(hasher.finalize().into())
}

fn client_message_uuid(mut digest: [u8; 32]) -> String {
    digest[6] = (digest[6] & 0x0f) | 0x50;
    digest[8] = (digest[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        digest[0],
        digest[1],
        digest[2],
        digest[3],
        digest[4],
        digest[5],
        digest[6],
        digest[7],
        digest[8],
        digest[9],
        digest[10],
        digest[11],
        digest[12],
        digest[13],
        digest[14],
        digest[15],
    )
}

fn json_id(value: &Value, pointer: &str) -> Result<RadioId, RadioError> {
    RadioId::new(
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .ok_or_else(|| malformed_provider("Slack response omitted an identity"))?
            .to_owned(),
    )
}

fn parse_scope_header(value: &str) -> Result<BTreeSet<String>, RadioError> {
    let values: Vec<_> = value.split(',').map(str::trim).collect();
    let scopes: BTreeSet<_> = values
        .iter()
        .filter(|scope| !scope.is_empty())
        .map(|scope| (*scope).to_owned())
        .collect();
    if scopes.is_empty()
        || scopes.len() != values.len()
        || scopes.iter().any(|scope| {
            scope.len() > 128
                || !scope.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b':' | b'.' | b'_' | b'-')
                })
        })
    {
        return Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack reported malformed token scope metadata",
        ));
    }
    Ok(scopes)
}

fn ensure_scope_equality<const N: usize>(
    actual: &BTreeSet<String>,
    expected: &[&str; N],
) -> Result<(), RadioError> {
    let expected: BTreeSet<_> = expected.iter().map(|scope| (*scope).to_owned()).collect();
    if actual == &expected {
        Ok(())
    } else {
        Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack token grants do not equal the frozen Radio scope set",
        ))
    }
}

fn validate_permalink_coordinates(
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<(), RadioError> {
    if !conversation_id
        .as_str()
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric())
        || !provider_thread_id
            .as_str()
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
    {
        return Err(malformed_provider(
            "Slack thread permalink coordinates are malformed",
        ));
    }
    slack_timestamp(provider_thread_id).map(|_| ())
}

#[cfg(any(unix, test))]
fn thread_permalink_response(
    value: &Value,
    conversation_id: &RadioId,
    provider_thread_id: &RadioId,
) -> Result<String, RadioError> {
    validate_permalink_coordinates(conversation_id, provider_thread_id)?;
    let permalink = value
        .get("permalink")
        .and_then(Value::as_str)
        .filter(|url| url.len() <= 3_000 && url.is_ascii())
        .ok_or_else(|| malformed_provider("Slack thread permalink is missing or malformed"))?;
    let request = permalink
        .into_client_request()
        .map_err(|_| malformed_provider("Slack thread permalink is not a valid URL"))?;
    let uri = request.uri();
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    let expected_path = format!(
        "/archives/{}/p{}",
        conversation_id.as_str(),
        provider_thread_id.as_str().replace('.', "")
    );
    let query_matches = uri.query().is_none_or(|query| {
        query == format!("thread_ts={provider_thread_id}&cid={conversation_id}")
            || query == format!("cid={conversation_id}&thread_ts={provider_thread_id}")
    });
    if json_id(value, "/channel")? != *conversation_id
        || uri.scheme_str() != Some("https")
        || !(host == "slack.com" || host.ends_with(".slack.com"))
        || uri.port_u16().is_some_and(|port| port != 443)
        || permalink
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
        || permalink.contains(['@', '#', '\\'])
        || uri.path() != expected_path
        || !query_matches
    {
        return Err(provider_error(
            RadioErrorCode::Identity,
            false,
            "Slack returned a permalink outside the exact retained thread",
        ));
    }
    Ok(permalink.to_owned())
}

fn validate_api_response(
    method: &'static str,
    value: Value,
    retry_after_seconds: Option<u64>,
) -> Result<Value, RadioError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        if value.get("warning").and_then(Value::as_str) == Some("message_truncated")
            || value
                .pointer("/response_metadata/warnings")
                .and_then(Value::as_array)
                .is_some_and(|warnings| {
                    warnings
                        .iter()
                        .any(|warning| warning.as_str() == Some("message_truncated"))
                })
        {
            return Err(provider_error(
                RadioErrorCode::ProviderDelivery,
                false,
                "Slack truncated the reply; complete delivery was not confirmed",
            ));
        }
        return Ok(value);
    }
    let (code, retryable, message) = match value.get("error").and_then(Value::as_str) {
        Some("ratelimited" | "rate_limited") => (
            RadioErrorCode::ProviderRateLimit,
            true,
            "Slack rate-limited the Radio operation",
        ),
        Some(
            "invalid_auth"
            | "not_authed"
            | "account_inactive"
            | "token_revoked"
            | "token_expired"
            | "missing_scope"
            | "not_allowed_token_type",
        ) => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack rejected the Radio credential or required scope",
        ),
        Some("access_denied" | "no_permission" | "posting_to_channel_denied") => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack denied the Radio operation",
        ),
        Some("channel_not_found" | "invalid_channel" | "not_in_channel") => (
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack denied the bound Radio conversation",
        ),
        Some("message_not_found") if method == "chat.getPermalink" => (
            RadioErrorCode::ProviderUnavailable,
            false,
            "Slack could not find the retained thread root",
        ),
        Some("file_type_not_allowed") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack rejected the result file type",
        ),
        Some("file_upload_size_restricted" | "snippet_too_large") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack rejected the result file size",
        ),
        Some("file_uploads_disabled" | "file_uploads_except_images_disabled") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack workspace policy rejected the result file",
        ),
        Some("storage_limit_reached") => (
            RadioErrorCode::ProviderAttachment,
            false,
            "Slack file storage is full",
        ),
        Some("invalid_arguments") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected invalid Radio API arguments",
        ),
        Some("missing_argument") => (
            RadioErrorCode::Malformed,
            false,
            "Slack reported a missing Radio API argument",
        ),
        Some("invalid_arg_name") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected a Radio API argument name",
        ),
        Some("invalid_post_type" | "missing_post_type") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected the Radio API content type",
        ),
        Some("invalid_charset") => (
            RadioErrorCode::Malformed,
            false,
            "Slack rejected the Radio API charset",
        ),
        Some("invalid_array_arg" | "invalid_form_data") => match method {
            "files.getUploadURLExternal" => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected result-upload request arguments",
            ),
            "files.completeUploadExternal" => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected result-completion request arguments",
            ),
            _ => (
                RadioErrorCode::Malformed,
                false,
                "Slack rejected malformed Radio API arguments",
            ),
        },
        Some("request_timeout" | "service_unavailable" | "internal_error" | "fatal_error") => (
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack could not complete the Radio operation",
        ),
        _ => (
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack API rejected the Radio operation",
        ),
    };
    if code == RadioErrorCode::ProviderRateLimit {
        Err(rate_limit_error(message, retry_after_seconds))
    } else {
        Err(provider_error(code, retryable, message))
    }
}

#[cfg(any(unix, test))]
fn validate_history_api_response(
    value: Value,
    retry_after_seconds: Option<u64>,
) -> Result<Value, RadioError> {
    if value.get("ok").and_then(Value::as_bool) == Some(true) {
        return Ok(value);
    }
    match value.get("error").and_then(Value::as_str) {
        Some("thread_not_found") => {
            return Err(provider_error(
                RadioErrorCode::ProviderGap,
                false,
                "Slack no longer has the bound thread",
            ));
        }
        Some("invalid_cursor") => {
            return Err(provider_error(
                RadioErrorCode::ProviderUnavailable,
                true,
                EXPIRED_HISTORY_CURSOR,
            ));
        }
        Some(
            "access_denied" | "channel_not_found" | "ekm_access_denied" | "missing_scope"
            | "not_in_channel" | "restricted_action",
        ) => {
            return Err(provider_error(
                RadioErrorCode::ProviderUnauthorized,
                false,
                "Slack history access is unavailable",
            ));
        }
        _ => {}
    }
    validate_api_response("conversations.replies", value, retry_after_seconds)
}

fn validate_http_status(response: &ureq::http::Response<ureq::Body>) -> Result<(), RadioError> {
    let status = response.status().as_u16();
    let retry_after_seconds = if status == 429 {
        retry_after_seconds(response)?
    } else {
        None
    };
    validate_http_status_code(status, retry_after_seconds)
}

fn validate_http_status_code(
    status: u16,
    retry_after_seconds: Option<u64>,
) -> Result<(), RadioError> {
    match status {
        200..=299 => Ok(()),
        401 | 403 => Err(provider_error(
            RadioErrorCode::ProviderUnauthorized,
            false,
            "Slack rejected the HTTP authorization",
        )),
        429 => Err(rate_limit_error(
            "Slack rate-limited the HTTP operation",
            retry_after_seconds,
        )),
        _ => Err(provider_error(
            RadioErrorCode::ProviderUnavailable,
            true,
            "Slack HTTP operation failed",
        )),
    }
}

fn retry_after_seconds(
    response: &ureq::http::Response<ureq::Body>,
) -> Result<Option<u64>, RadioError> {
    let Some(value) = response.headers().get("retry-after") else {
        return Ok(None);
    };
    parse_retry_after_seconds(value.to_str().ok())
}

fn parse_retry_after_seconds(value: Option<&str>) -> Result<Option<u64>, RadioError> {
    parse_retry_after_with_limit(value, MAX_SLACK_RETRY_AFTER_SECONDS)
}

fn parse_retry_after_with_limit(
    value: Option<&str>,
    maximum: u64,
) -> Result<Option<u64>, RadioError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let seconds = value
        .parse::<u64>()
        .ok()
        .filter(|seconds| (1..=maximum).contains(seconds))
        .ok_or_else(|| {
            provider_error(
                RadioErrorCode::ProviderRateLimit,
                false,
                "Slack Retry-After is invalid or exceeds the local bound",
            )
        })?;
    Ok(Some(seconds))
}

fn map_http_error(error: ureq::Error) -> RadioError {
    let code = match error {
        ureq::Error::StatusCode(401 | 403) => RadioErrorCode::ProviderUnauthorized,
        ureq::Error::StatusCode(429) => RadioErrorCode::ProviderRateLimit,
        _ => RadioErrorCode::ProviderUnavailable,
    };
    provider_error(
        code,
        matches!(
            code,
            RadioErrorCode::ProviderRateLimit | RadioErrorCode::ProviderUnavailable
        ),
        "Slack HTTP operation failed",
    )
}

fn credential_store_error() -> RadioError {
    provider_error(
        RadioErrorCode::ProviderUnauthorized,
        false,
        "Slack credential store operation failed",
    )
}

fn malformed_provider(message: &'static str) -> RadioError {
    provider_error(RadioErrorCode::Malformed, false, message)
}

fn interaction_error(message: &'static str) -> RadioError {
    provider_error(RadioErrorCode::ProviderInteraction, false, message)
}

fn rate_limit_error(message: &'static str, retry_after_seconds: Option<u64>) -> RadioError {
    let error = provider_error(RadioErrorCode::ProviderRateLimit, true, message);
    match retry_after_seconds {
        Some(seconds) => error.with_retry_after_seconds(seconds),
        None => error,
    }
}

fn provider_error(code: RadioErrorCode, retryable: bool, message: &'static str) -> RadioError {
    RadioError::new(code, retryable, message)
}

#[cfg(unix)]
impl SlackSettingsRequest {
    pub(crate) fn owner_request(&self) -> Result<ProviderInteractionRequest, RadioError> {
        let operation = match &self.action {
            SlackSettingsAction::Open { .. } => ProviderSettingsOperation::Open,
            SlackSettingsAction::Select {
                action_kind,
                choice,
                ..
            } => ProviderSettingsOperation::Select {
                setting: match action_kind {
                    ActionKind::SetModel => ProviderSetting::Model,
                    ActionKind::SetEffort => ProviderSetting::Effort,
                    _ => return Err(interaction_error("Unknown setting")),
                },
                choice: OpaqueRef::new(choice.as_str())?,
            },
            SlackSettingsAction::Page { page, .. } => {
                ProviderSettingsOperation::Page { page: *page }
            }
            SlackSettingsAction::Refresh { .. } => ProviderSettingsOperation::Refresh,
            SlackSettingsAction::Close { .. } => ProviderSettingsOperation::Close,
        };
        ProviderInteractionRequest::new(
            self.delivery_id.clone(),
            RemotePrincipal::owner(self.provider.clone(), self.owner_user_id.clone()),
            ProviderInteractionIntent::Settings {
                interaction_correlation_ref: OpaqueRef::new(
                    self.metadata.route_correlation.as_str(),
                )?,
                operation,
            },
        )
    }
}

#[cfg(unix)]
pub(crate) fn creation_job_identity(
    provider: &crate::ProviderIdentity,
    owner: &RadioId,
    native_view_id: &RadioId,
) -> Result<RadioId, RadioError> {
    let digest = Digest::of_json(&json!({"kind": "spacesuit-new-task/v1", "provider": provider, "owner": owner, "nativeSubmission": native_view_id}))
        .map_err(|_| provider_error(RadioErrorCode::Integrity, false, "creation identity cannot be canonicalized"))?;
    RadioId::new(format!("creation-{}", &digest.as_str()[7..]))
}

#[cfg(unix)]
impl SlackNewTaskRequest {
    pub(crate) fn owner_request(&self) -> Result<ProviderInteractionRequest, RadioError> {
        let correlation = OpaqueRef::new(self.launcher_correlation.as_str())?;
        let intent = {
            let operation = match &self.action {
                SlackNewTaskAction::Open { context, .. } => {
                    ProviderCreationOperation::Open { context: *context }
                }
                SlackNewTaskAction::Change { selection, .. } => ProviderCreationOperation::Change {
                    selection: selection.clone(),
                },
                SlackNewTaskAction::Refresh { selection, .. } => {
                    ProviderCreationOperation::Refresh {
                        selection: selection.clone(),
                    }
                }
                SlackNewTaskAction::Page {
                    selection,
                    page_correlation,
                    ..
                } => ProviderCreationOperation::Page {
                    selection: selection.clone(),
                    page_correlation: OpaqueRef::new(page_correlation.as_str())?,
                },
                SlackNewTaskAction::Submit { selection, .. } => ProviderCreationOperation::Submit {
                    selection: selection.clone(),
                },
                SlackNewTaskAction::Close { .. } => ProviderCreationOperation::Close,
            };
            ProviderInteractionIntent::NewTask {
                interaction_correlation_ref: correlation,
                operation,
            }
        };
        let request_id = match &self.action {
            SlackNewTaskAction::Submit { view, .. } => {
                creation_job_identity(&self.provider, &self.owner_user_id, &view.view_id)?
            }
            _ => self.delivery_id.clone(),
        };
        ProviderInteractionRequest::new(
            request_id,
            RemotePrincipal::owner(self.provider.clone(), self.owner_user_id.clone()),
            intent,
        )
    }
}

#[cfg(unix)]
impl SlackRouteReceive {
    pub(crate) fn owner_request(&self) -> Result<Option<ProviderInteractionRequest>, RadioError> {
        let (request_id, provider, owner, intent) = match self {
            Self::Settings(request) => return request.owner_request().map(Some),
            Self::NewTask(request) => return request.owner_request().map(Some),
            Self::AppHomeOpened(request) => (
                &request.delivery_id,
                &request.provider,
                &request.owner_user_id,
                ProviderInteractionIntent::Home,
            ),
            Self::MissionControlNavigation(request) => (
                &request.request_id,
                &request.provider,
                &request.owner_user_id,
                ProviderInteractionIntent::Navigation {
                    interaction_correlation_ref: OpaqueRef::new(
                        request.route_correlation.as_str(),
                    )?,
                },
            ),
            Self::MissionControlNotificationPolicy(request) => (
                &request.delivery_id,
                &request.provider,
                &request.owner_user_id,
                ProviderInteractionIntent::NotificationPolicy {
                    interaction_correlation_ref: OpaqueRef::new(
                        request.route_correlation.as_str(),
                    )?,
                },
            ),
            Self::MissionControlLifecycleControl(request) => {
                let interaction_correlation_ref =
                    OpaqueRef::new(request.route_correlation.as_str())?;
                let intent = match request.action {
                    HubLifecycleAction::Stop => ProviderInteractionIntent::StopEnvironment {
                        interaction_correlation_ref,
                    },
                    HubLifecycleAction::Restart => ProviderInteractionIntent::RestartEnvironment {
                        interaction_correlation_ref,
                    },
                    HubLifecycleAction::Delete => ProviderInteractionIntent::DeleteEnvironment {
                        interaction_correlation_ref,
                    },
                };
                (
                    &request.job_id,
                    &request.provider,
                    &request.owner_user_id,
                    intent,
                )
            }
            _ => return Ok(None),
        };
        ProviderInteractionRequest::new(
            request_id.clone(),
            RemotePrincipal::owner(provider.clone(), owner.clone()),
            intent,
        )
        .map(Some)
    }

    pub(crate) fn owner_delivery_id(&self) -> Option<&RadioId> {
        match self {
            Self::Settings(request) => Some(&request.delivery_id),
            Self::NewTask(request) => Some(&request.delivery_id),
            Self::AppHomeOpened(request) => Some(&request.delivery_id),
            Self::MissionControlNavigation(request) => Some(&request.delivery_id),
            Self::MissionControlNotificationPolicy(request) => Some(&request.delivery_id),
            Self::MissionControlLifecycleControl(request) => Some(&request.delivery_id),
            _ => None,
        }
    }
}

#[cfg(unix)]
impl ProviderAgentControlSource for SlackMissionControlAgentControl {
    fn provider_control(&self) -> ProviderAgentControl {
        let action = match &self.action {
            SlackMissionControlAgentAction::Dispatch(action) => {
                ProviderAgentAction::Dispatch(action.clone())
            }
            SlackMissionControlAgentAction::OpenSteer {
                interaction_correlation_ref,
                ..
            } => ProviderAgentAction::OpenSteer {
                interaction_correlation_ref: interaction_correlation_ref.clone(),
            },
            SlackMissionControlAgentAction::OpenQuestion {
                interaction_correlation_ref,
                ..
            } => ProviderAgentAction::OpenQuestion {
                interaction_correlation_ref: interaction_correlation_ref.clone(),
            },
            SlackMissionControlAgentAction::OpenApproval {
                interaction_correlation_ref,
                ..
            } => ProviderAgentAction::OpenApproval {
                interaction_correlation_ref: interaction_correlation_ref.clone(),
            },
        };
        ProviderAgentControl {
            provider: self.provider.clone(),
            owner_user_id: self.owner_user_id.clone(),
            route_correlation: self.route_correlation.clone(),
            action,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use spacesuit_core::configuration::Digest;
    use std::time::Instant;

    #[cfg(unix)]
    use super::{
        MISSION_CONTROL_STEER_MODAL_CALLBACK_ID, render_mission_control_steer_modal_request,
    };
    use super::{
        SlackCredentials, SlackSocketFrame, ensure_scope_equality, normalize_history_messages,
        parse_retry_after_seconds, parse_scope_header, parse_socket_frame, render_message_requests,
        render_message_requests_with_owner_notification, render_question_modal_request,
        render_steer_modal_request, validate_api_response, validate_history_api_response,
        validate_http_status_code,
    };
    #[cfg(unix)]
    use crate::slack::{MISSION_CONTROL_INTERRUPT_ACTION_ID, MISSION_CONTROL_STEER_ACTION_ID};
    use crate::{
        ActionSource, ApprovalDecision, BoundedText, HubLifecycleAction, InboundAction,
        NotificationHint, OpaqueRef, OutboundPresentation, ProviderConversation,
        ProviderHistoryItem, ProviderIdentity, ProviderInteractiveQuestion, ProviderModelOption,
        ProviderOutboundEnvelope, ProviderQuestionResponseMode, ProviderReconciliation,
        ProviderRoute, RadioErrorCode, RadioId, RadioTimestamp, SlackMissionControlAgentAction,
        slack::{
            MISSION_CONTROL_ENVIRONMENT_ACTION_ID, MISSION_CONTROL_LIFECYCLE_ACTION_ID,
            MISSION_CONTROL_NAVIGATION_ACTION_ID, MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID,
            MISSION_CONTROL_STATUS_ACTION_ID,
        },
    };

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn binding() -> ProviderRoute {
        ProviderRoute {
            binding_id: id("binding-1"),
            provider: ProviderIdentity::slack(
                super::stable_slack_id("installation", &["T123", "A123"]).unwrap(),
                id("T123"),
                id("A123"),
            ),
            owner_user_id: id("U123"),
            conversation_id: id("C123"),
            provider_thread_id: id("1700000000.000001"),
        }
    }

    #[cfg(unix)]
    fn setup_channel(name: &str) -> Value {
        json!({"id": "CSETUP", "name": name, "creator": "UBOT", "is_private": true,
            "is_shared": false, "is_ext_shared": false, "is_archived": false, "is_member": true,
            "shared_team_ids": ["T123"]})
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_recovers_lost_create_and_verifies_owner_without_another_channel() {
        let name = "project-project-1";
        let channel = setup_channel(name);
        let (connection, server) = super::project_setup_test_connection(vec![
            ("conversations.list", json!({"ok": true, "channels": []})),
            ("conversations.create", Value::Null),
            (
                "conversations.list",
                json!({"ok": true, "channels": [channel.clone()]}),
            ),
            (
                "conversations.invite",
                json!({"ok": false, "error": "already_in_channel"}),
            ),
            (
                "conversations.info",
                json!({"ok": true, "channel": channel}),
            ),
            (
                "conversations.members",
                json!({"ok": true, "members": ["UBOT"], "response_metadata": {"next_cursor": "page+/2=="}}),
            ),
            (
                "conversations.members",
                json!({"ok": true, "members": ["UOWNER"]}),
            ),
        ]);
        assert!(
            connection
                .ensure_project_channel(&id("project-1"), None, None)
                .unwrap_err()
                .retryable
        );
        let channel = connection
            .ensure_project_channel(&id("project-1"), None, None)
            .unwrap();
        assert_eq!(channel, id("CSETUP"));
        connection
            .ensure_project_owner(&channel, &id("UOWNER"))
            .unwrap();
        let requests = server.join().unwrap();
        assert_eq!(
            requests[0],
            json!({"types": "private_channel", "exclude_archived": "false", "limit": "200", "cursor": ""})
        );
        assert_eq!(requests[1], json!({"name": name, "is_private": true}));
        assert_eq!(requests[3]["users"], "UOWNER");
        assert_eq!(requests[4], json!({"channel": "CSETUP"}));
        assert_eq!(
            requests[6],
            json!({"channel": "CSETUP", "limit": "200", "cursor": "page%2B%2F2%3D%3D"})
        );
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_recovers_archive_and_rejects_shared_or_foreign_channel_adoption() {
        let mut archived = setup_channel("project-project-1");
        archived["is_archived"] = json!(true);
        let (connection, server) = super::project_setup_test_connection(vec![
            (
                "conversations.info",
                json!({"ok": true, "channel": archived}),
            ),
            ("conversations.unarchive", json!({"ok": true})),
        ]);
        assert_eq!(
            connection
                .ensure_project_channel(&id("project-1"), None, Some(&id("CSETUP")))
                .unwrap(),
            id("CSETUP")
        );
        assert_eq!(server.join().unwrap()[1]["channel"], "CSETUP");

        let first_name = "project-project-1";
        let mut foreign = setup_channel(first_name);
        foreign["creator"] = json!("UOTHER");
        let (connection, server) = super::project_setup_test_connection(vec![(
            "conversations.list",
            json!({"ok": true, "channels": [foreign]}),
        )]);
        assert_eq!(
            connection
                .ensure_project_channel(&id("project-1"), None, None)
                .unwrap_err()
                .code,
            RadioErrorCode::Conflict
        );
        assert_eq!(server.join().unwrap().len(), 1);

        let mut shared = setup_channel(first_name);
        shared["is_ext_shared"] = json!(true);
        let (connection, server) = super::project_setup_test_connection(vec![(
            "conversations.info",
            json!({"ok": true, "channel": shared}),
        )]);
        assert_eq!(
            connection
                .ensure_project_channel(&id("project-1"), None, Some(&id("CSETUP")))
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        server.join().unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_requires_owner_restore_when_slack_rejects_bot_unarchive() {
        for retained in [None, Some(id("CSETUP"))] {
            let mut archived = setup_channel("project-project-1");
            archived["is_archived"] = json!(true);
            let initial = if retained.is_some() {
                (
                    "conversations.info",
                    json!({"ok": true, "channel": archived}),
                )
            } else {
                (
                    "conversations.list",
                    json!({"ok": true, "channels": [archived]}),
                )
            };
            let (connection, server) = super::project_setup_test_connection(vec![
                initial,
                (
                    "conversations.unarchive",
                    json!({"ok": false, "error": "not_allowed_token_type"}),
                ),
            ]);
            assert_eq!(
                connection
                    .ensure_project_channel(&id("project-1"), None, retained.as_ref())
                    .unwrap_err()
                    .code,
                RadioErrorCode::Conflict
            );
            let requests = server.join().unwrap();
            assert_eq!(requests.len(), 2);
            assert_eq!(requests[1]["channel"], "CSETUP");
        }
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_recovers_an_unavailable_channel_and_retains_retry_after() {
        let replacement_name = "project-project-1";
        let (connection, server) = super::project_setup_test_connection(vec![
            (
                "conversations.info",
                json!({"ok": false, "error": "channel_not_found"}),
            ),
            ("conversations.list", json!({"ok": true, "channels": []})),
            (
                "conversations.create",
                json!({"ok": true, "channel": setup_channel(replacement_name)}),
            ),
            (
                "conversations.invite",
                json!({"ok": false, "error": "ratelimited"}),
            ),
        ]);
        let channel = connection
            .ensure_project_channel(&id("project-1"), None, Some(&id("COLD")))
            .unwrap();
        assert_eq!(channel, id("CSETUP"));
        let error = connection
            .ensure_project_owner(&channel, &id("UOWNER"))
            .unwrap_err();
        assert!(error.retryable);
        assert_eq!(error.retry_after_seconds(), Some(7));
        server.join().unwrap();
    }

    // TC-ACC-RADIO-003: configured display text resolves before provider I/O.
    #[test]
    fn project_channel_templates_expand_before_normalization_and_enforce_slack_bounds() {
        for (project, configured, expected) in [
            ("alpha", None, "project-alpha"),
            ("Beta.App", None, "project-beta-app"),
            ("alpha", Some("project-${project.name}"), "project-alpha"),
            ("beta", Some("project-${project.name}"), "project-beta"),
            (
                "Beta.App",
                Some("Team ${project.name} & QA"),
                "team-beta-app-qa",
            ),
            (
                "alpha",
                Some("${project.name}-${project.name}"),
                "alpha-alpha",
            ),
            ("unused", Some("Project Spacesuit"), "project-spacesuit"),
            ("unused", Some("  Team @ & QA!  "), "team-qa"),
            ("unused", Some("My_Project--2"), "my_project--2"),
            ("unused", Some("Project 🚀 Review"), "project-review"),
        ] {
            assert_eq!(
                super::slack_project_channel_name(project, configured).unwrap(),
                expected
            );
        }
        for invalid in [
            "",
            "   ",
            "!!!",
            "___",
            "🚀",
            "project-${unknown}",
            "project-${project.name",
            "project-${}",
            "${${project.name}}",
        ] {
            assert!(super::slack_project_channel_name("alpha", Some(invalid)).is_err());
        }
        assert!(super::slack_project_channel_name("alpha", Some(&"a".repeat(80))).is_ok());
        assert!(super::slack_project_channel_name("alpha", Some(&"a".repeat(81))).is_err());
        assert_eq!(
            super::slack_project_channel_name(&"a".repeat(72), Some("project-${project.name}"))
                .unwrap()
                .len(),
            80
        );
        assert!(
            super::slack_project_channel_name(&"a".repeat(73), Some("project-${project.name}"))
                .is_err()
        );
        assert!(
            super::slack_project_channel_name("alpha", Some(&format!("a{}", "!".repeat(256))))
                .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_uses_default_and_configured_normalized_names() {
        for (project, configured, expected) in [
            ("project-one", None, "project-project-one"),
            ("another_project", None, "project-another_project"),
            ("spacesuit", None, "project-spacesuit"),
            ("alpha", Some("team-${project.name}"), "team-alpha"),
            ("beta", Some("team-${project.name}"), "team-beta"),
            (
                "any-project",
                Some("Project Review & QA"),
                "project-review-qa",
            ),
        ] {
            let (connection, server) = super::project_setup_test_connection(vec![
                ("conversations.list", json!({"ok": true, "channels": []})),
                (
                    "conversations.create",
                    json!({"ok": true, "channel": setup_channel(expected)}),
                ),
            ]);
            connection
                .ensure_project_channel(&id(project), configured, None)
                .unwrap();
            assert_eq!(server.join().unwrap()[1]["name"], expected);
        }
        for invalid in ["!!!", "project-${unknown}", "project-${project.name"] {
            let (connection, server) = super::project_setup_test_connection(vec![]);
            assert_eq!(
                connection
                    .ensure_project_channel(&id("alpha"), Some(invalid), None)
                    .unwrap_err()
                    .code,
                RadioErrorCode::Unsupported
            );
            assert!(server.join().unwrap().is_empty());
        }
    }

    // TC-ACC-RADIO-003: rename and lost replies retain immutable conversation identity.
    #[cfg(unix)]
    #[test]
    fn project_setup_renames_retained_channel_and_recovers_lost_rename_reply() {
        for lost_reply in [false, true] {
            let renamed = setup_channel("project-review-qa");
            let response = if lost_reply {
                Value::Null
            } else {
                json!({"ok": true, "channel": renamed.clone()})
            };
            let (connection, server) = super::project_setup_test_connection(vec![
                (
                    "conversations.info",
                    json!({"ok": true, "channel": setup_channel("project-original")}),
                ),
                ("conversations.rename", response),
                (
                    "conversations.info",
                    json!({"ok": true, "channel": renamed}),
                ),
            ]);
            let first = connection.ensure_project_channel(
                &id("alpha"),
                Some("Project Review & QA"),
                Some(&id("CSETUP")),
            );
            if lost_reply {
                assert!(first.unwrap_err().retryable);
            } else {
                assert_eq!(first.unwrap(), id("CSETUP"));
            }
            assert_eq!(
                connection
                    .ensure_project_channel(
                        &id("alpha"),
                        Some("Project Review & QA"),
                        Some(&id("CSETUP"))
                    )
                    .unwrap(),
                id("CSETUP")
            );
            let requests = server.join().unwrap();
            assert_eq!(requests.len(), 3);
            assert_eq!(
                requests[1],
                json!({"channel": "CSETUP", "name": "project-review-qa"})
            );
        }
    }

    // TC-SEC-RADIO-004: names cannot grant authority or redirect retained channels.
    #[cfg(unix)]
    #[test]
    fn project_setup_rename_rejects_foreign_channels_collisions_and_wrong_replies() {
        for (field, value) in [
            ("creator", json!("UOTHER")),
            ("is_private", json!(false)),
            ("is_ext_shared", json!(true)),
            ("id", json!("COTHER")),
        ] {
            let mut foreign = setup_channel("project-original");
            foreign[field] = value;
            let (connection, server) = super::project_setup_test_connection(vec![(
                "conversations.info",
                json!({"ok": true, "channel": foreign}),
            )]);
            assert_eq!(
                connection
                    .ensure_project_channel(
                        &id("alpha"),
                        Some("Project Rename"),
                        Some(&id("CSETUP"))
                    )
                    .unwrap_err()
                    .code,
                RadioErrorCode::Authority
            );
            assert_eq!(server.join().unwrap().len(), 1);
        }
        let mut wrong_id = setup_channel("project-rename");
        wrong_id["id"] = json!("COTHER");
        for (response, expected_code) in [
            (
                json!({"ok": false, "error": "name_taken"}),
                RadioErrorCode::Conflict,
            ),
            (
                json!({"ok": true, "channel": wrong_id}),
                RadioErrorCode::Authority,
            ),
            (
                json!({"ok": true, "channel": setup_channel("different-name")}),
                RadioErrorCode::Identity,
            ),
        ] {
            let (connection, server) = super::project_setup_test_connection(vec![
                (
                    "conversations.info",
                    json!({"ok": true, "channel": setup_channel("project-original")}),
                ),
                ("conversations.rename", response),
            ]);
            assert_eq!(
                connection
                    .ensure_project_channel(
                        &id("alpha"),
                        Some("Project Rename"),
                        Some(&id("CSETUP"))
                    )
                    .unwrap_err()
                    .code,
                expected_code
            );
            assert_eq!(server.join().unwrap().len(), 2);
        }
    }

    #[cfg(unix)]
    #[test]
    fn project_setup_name_taken_reports_conflict_and_requires_configured_human() {
        let (connection, server) = super::project_setup_test_connection(vec![
            ("conversations.list", json!({"ok": true, "channels": []})),
            (
                "conversations.create",
                json!({"ok": false, "error": "name_taken"}),
            ),
        ]);
        let error = connection
            .ensure_project_channel(&id("project-1"), None, None)
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Conflict);
        assert!(!error.retryable);
        assert_eq!(
            connection
                .ensure_project_owner(&id("CSETUP"), &id("UBOT"))
                .unwrap_err()
                .code,
            RadioErrorCode::Authority
        );
        assert_eq!(server.join().unwrap().len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn capability_profile_requires_observed_application_and_exact_installation() {
        use std::net::{TcpListener, TcpStream};
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
        let (_server, _) = socket.accept().unwrap();
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let mut connection = super::SlackConnection::local_test_connection(
            client,
            socket.local_addr().unwrap(),
            identity,
            id("A123"),
        );
        let provider = binding().provider;
        connection.application_id = None;
        assert!(connection.accepted_capabilities(&provider).is_err());
        connection.application_id = Some(id("other-application"));
        assert!(connection.accepted_capabilities(&provider).is_err());
        connection.application_id = Some(id("A123"));
        let accepted = connection.accepted_capabilities(&provider).unwrap();
        assert_eq!(accepted.provider, provider);
        let mut crossed = provider;
        crossed.provider_kind = id("different-provider");
        assert!(connection.accepted_capabilities(&crossed).is_err());
    }

    #[test]
    fn creation_ready_readback_requires_the_exact_native_reply_and_keeps_its_timestamp() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("U-BOT"),
            bot_id: id("B123"),
        };
        let root = id("1700000000.000001");
        let marker = "spacesuit-ready-exact-job";
        let value = json!({"ok": true, "has_more": true, "messages": [{
            "type": "message", "user": "U-BOT", "bot_id": "B123", "app_id": "A123",
            "ts": "1700000000.000003", "thread_ts": root, "text": super::SLACK_CREATION_READY_TEXT,
            "blocks": [{"type": "section", "block_id": marker,
                "text": {"type": "plain_text", "text": super::SLACK_CREATION_READY_TEXT}}]
        }]});
        let read = |value: &Value| {
            super::confirmed_creation_ready_reply(
                value,
                &id("C123"),
                &root,
                &identity,
                &id("A123"),
                marker,
            )
        };
        assert_eq!(
            read(&value).unwrap(),
            super::slack_timestamp(&id("1700000000.000003")).unwrap()
        );
        for path in [
            "/messages/0/type",
            "/messages/0/user",
            "/messages/0/bot_id",
            "/messages/0/app_id",
            "/messages/0/ts",
            "/messages/0/thread_ts",
            "/messages/0/text",
            "/messages/0/blocks/0/block_id",
            "/messages/0/blocks/0/text/text",
        ] {
            let mut crossed = value.clone();
            *crossed.pointer_mut(path).unwrap() = json!("crossed");
            assert!(read(&crossed).is_err(), "{path}");
        }
        for timestamp in ["1700000000.000000", "1700000000.000001"] {
            let mut early = value.clone();
            early["messages"][0]["ts"] = json!(timestamp);
            assert!(read(&early).is_err());
        }
        for field in ["ts", "thread_ts", "bot_id", "app_id", "blocks"] {
            let mut missing = value.clone();
            missing["messages"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert!(read(&missing).is_err());
        }
        assert!(read(&json!({"ok": true, "messages": []})).is_err());
        let message = value["messages"][0].clone();
        assert!(read(&json!({"messages": [message.clone(), message.clone()]})).is_err());
        assert!(read(&json!({"messages": vec![message.clone(); 101]})).is_err());
    }

    #[test]
    fn creation_ready_write_retries_only_a_definitive_rejection() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("U-BOT"),
            bot_id: id("B123"),
        };
        let read = |value| {
            super::creation_ready_post_result(
                value,
                &id("C123"),
                &id("1700000000.000001"),
                &identity,
                &id("A123"),
                "spacesuit-ready-exact-job",
                None,
            )
        };
        let value = json!({"ok": true, "channel":"C123", "ts":"1700000000.000003", "message": {
            "type":"message", "user":"U-BOT", "bot_id":"B123", "app_id":"A123",
            "ts":"1700000000.000003", "thread_ts":"1700000000.000001",
            "text":super::SLACK_CREATION_READY_TEXT,
            "blocks":[{"type":"section", "block_id":"spacesuit-ready-exact-job",
                "text":{"type":"plain_text", "text":super::SLACK_CREATION_READY_TEXT}}],
        }});
        assert_eq!(
            read(value.clone()).unwrap(),
            super::SlackCreationReadyUpdate::Confirmed(
                super::slack_timestamp(&id("1700000000.000003")).unwrap()
            )
        );
        for path in [
            "/ts",
            "/channel",
            "/message/ts",
            "/message/thread_ts",
            "/message/bot_id",
            "/message/blocks/0/block_id",
        ] {
            let mut crossed = value.clone();
            *crossed.pointer_mut(path).unwrap() = json!("crossed");
            assert!(read(crossed).is_err(), "{path}");
        }
        assert_eq!(
            read(json!({"ok": false, "error": "ratelimited"})).unwrap(),
            super::SlackCreationReadyUpdate::Rejected { retryable: true }
        );
        assert_eq!(
            read(json!({"ok": false, "error": "missing_scope"})).unwrap(),
            super::SlackCreationReadyUpdate::Rejected { retryable: false }
        );
        for ambiguous in [
            json!({"ok": false, "error": "internal_error"}),
            json!({"ok": false, "error": "request_timeout"}),
            json!({"error": "ratelimited"}),
            json!({"ok": true}),
            json!({"ok": true, "channel": "OTHER", "ts": "1700000000.000001"}),
        ] {
            assert!(read(ambiguous).is_err());
        }
    }

    #[test]
    fn creation_history_cutoff_filters_early_input_before_normalization_but_keeps_the_real_anchor()
    {
        let binding = binding();
        let cutoff = super::slack_timestamp(&id("1700000002.000003")).unwrap();
        let messages = vec![
            json!({"type":"message", "user":"U123", "ts":"1700000004.000001", "thread_ts":binding.provider_thread_id, "text":"later input"}),
            json!({"type":"message", "user":"U123", "ts":"1700000002.000003", "thread_ts":binding.provider_thread_id, "files":[{"id":"incomplete-attachment"}]}),
            json!({"type":"message", "user":"U123", "ts":"1700000001.000001", "thread_ts":binding.provider_thread_id, "text":"early input"}),
            json!({"type":"message", "bot_id":"B123", "ts":binding.provider_thread_id, "text":super::SLACK_CREATION_READY_TEXT}),
            json!({"type":"message", "user":"U123", "ts":"1700000003.000001", "thread_ts":binding.provider_thread_id, "text":"first valid input"}),
        ];
        let reconcile = |messages| {
            super::normalize_history_messages_after(
                messages,
                &binding,
                &id("B123"),
                &binding.provider_thread_id,
                true,
                RadioTimestamp::new("2026-09-07T00:00:00Z").unwrap(),
                Some(&cutoff),
            )
        };
        let ProviderReconciliation::Complete { items, watermark } =
            reconcile(messages.clone()).unwrap()
        else {
            panic!("complete anchored history required")
        };
        assert_eq!(items.len(), 2);
        assert!(
            items
                .iter()
                .all(|item| matches!(item, crate::ProviderHistoryItem::Delivery(_)))
        );
        assert_eq!(watermark.unwrap().message_id, id("1700000004.000001"));
        let mut without_root = messages;
        without_root.remove(3);
        assert!(matches!(
            reconcile(without_root).unwrap(),
            ProviderReconciliation::Gap
        ));
    }

    #[test]
    fn remote_pair_command_requires_exact_fresh_message_and_private_reply() {
        let frame = json!({"type":"events_api", "envelope_id":"delivery-pair", "payload":{
            "api_app_id":"A123", "team_id":"T123", "event":{"type":"message", "user":"U123",
            "channel":"C123", "thread_ts":"1700000000.000001", "ts":"1700000001.000002", "text":"<@B123> /remote pair"}
        }});
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string()).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            delivery
                .remote_pair(&id("B123"))
                .unwrap()
                .unwrap()
                .message_id,
            id("1700000001.000002")
        );
        let notice = super::remote_pair_notice(&binding(), "Use your temporary code");
        assert_eq!(notice["user"], "U123");
        assert_eq!(notice["channel"], "C123");
        assert_eq!(notice["thread_ts"], "1700000000.000001");
        assert_eq!(notice["text"], "Use your temporary code");
        assert_eq!(notice["mrkdwn"], false);
        assert_eq!(notice.as_object().unwrap().len(), 5);
        for (text, new_device) in [
            ("<@B123> /remote pair", false),
            ("<@B123> /remote pair new", true),
        ] {
            let mut request = frame.clone();
            request["payload"]["event"]["text"] = text.into();
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&request.to_string()).unwrap()
            else {
                panic!()
            };
            assert_eq!(
                delivery
                    .remote_pair(&id("B123"))
                    .unwrap()
                    .unwrap()
                    .new_device,
                new_device
            );
        }
        for text in [
            "please /remote pair",
            "<@OTHER> /remote pair",
            "<@B123> /remote pair now",
            "<@B123> //remote pair",
        ] {
            let mut other = frame.clone();
            other["payload"]["event"]["text"] = text.into();
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&other.to_string()).unwrap()
            else {
                panic!()
            };
            assert!(delivery.remote_pair(&id("B123")).unwrap().is_none());
        }
        for path in ["retry_attempt", "files", "edited"] {
            let mut rejected = frame.clone();
            if path == "retry_attempt" {
                rejected[path] = json!(1);
            } else {
                rejected["payload"]["event"][path] = json!([{}]);
            }
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&rejected.to_string()).unwrap()
            else {
                panic!()
            };
            assert!(delivery.remote_pair(&id("B123")).is_err());
        }
    }

    #[test]
    fn remote_pair_command_is_excluded_from_reconciled_history() {
        let binding = binding();
        let result = normalize_history_messages(vec![
            json!({"type":"message","user":"U123","ts":"1700000000.000001","text":"<@B123> /remote pair"}),
            json!({"type":"message","user":"U123","ts":"1700000000.000002","text":"<@B123> /remote pair new"}),
        ], &binding, &id("B123"), &binding.provider_thread_id, true,
            RadioTimestamp::new("2026-09-04T00:00:00Z").unwrap()).unwrap();
        let ProviderReconciliation::Complete { items, watermark } = result else {
            panic!()
        };
        assert!(items.is_empty());
        assert!(watermark.is_some());
    }

    #[test]
    fn remote_pair_private_receipt_requires_confirmation_and_hides_error_content() {
        super::remote_pair_receipt(json!({"ok": true, "message_ts": "1700000001.000002"})).unwrap();
        for response in [
            json!({"ok": true}),
            json!({"ok": true, "message_ts": null}),
            json!({"ok": true, "message_ts": "not-a-timestamp"}),
            json!({"ok": false, "error": "user_not_in_channel", "text": "temporary secret"}),
            json!({"ok": false, "error": "temporary secret"}),
            json!({"ok": false, "error": "ratelimited"}),
        ] {
            let error = super::remote_pair_receipt(response).unwrap_err();
            assert!(!error.to_string().contains("temporary secret"));
        }
    }

    #[test]
    fn socket_open_and_hello_yield_to_shutdown_and_write_waits_are_bounded() {
        use std::{net::TcpStream, time::Duration};
        let stopped = std::sync::atomic::AtomicBool::new(true);
        let (hold, rx) = std::sync::mpsc::channel::<()>();
        assert!(
            super::wait_for_socket(rx, &stopped, Instant::now() + Duration::from_secs(30)).is_err()
        );
        assert!(hold.send(()).is_err());
        let (_hold, rx) = std::sync::mpsc::channel::<()>();
        assert!(super::wait_for_socket(rx, &false.into(), Instant::now()).is_err());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (_peer, _) = listener.accept().unwrap();
        let mut socket = super::SlackSocket {
            socket: tungstenite::WebSocket::from_raw_socket(
                tungstenite::stream::MaybeTlsStream::Plain(client),
                tungstenite::protocol::Role::Client,
                None,
            ),
        };
        super::set_socket_timeout(&mut socket.socket).unwrap();
        // Inspect the configured handle. A pre-existing Windows duplicate can
        // still report the timeout it had when it was cloned.
        let tungstenite::stream::MaybeTlsStream::Plain(check) = socket.socket.get_ref() else {
            panic!("expected the plain loopback connection");
        };
        assert_eq!(
            check.write_timeout().unwrap(),
            Some(super::SOCKET_WRITE_TIMEOUT)
        );
        assert_eq!(
            check.read_timeout().unwrap(),
            Some(super::SOCKET_READ_TIMEOUT)
        );
        assert!(super::authenticate_socket_application(&mut socket, &stopped).is_err());
    }

    #[test]
    fn socket_event_normalizes_only_the_exact_bound_owner_thread() {
        let text = json!({
            "type": "events_api",
            "envelope_id": "delivery-1",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000001.000002",
                    "text": "inspect the failure"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        let envelope = delivery
            .normalize_message(
                &binding(),
                &id("B123"),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(envelope.message_id, id("1700000001.000002"));

        let crossed = text.replace("\"U123\"", "\"U999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a delivery");
        };
        assert_eq!(
            delivery
                .normalize_message(
                    &binding(),
                    &id("B123"),
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );
    }

    #[test]
    fn authenticated_route_candidates_distinguish_new_roots_and_replies() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let root = json!({
            "type": "events_api",
            "envelope_id": "delivery-root",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "user": "U123",
                    "channel": "C123",
                    "ts": "1700000000.000001",
                    "text": "start a new task"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(root) = parse_socket_frame(&root).unwrap() else {
            panic!("expected a root delivery");
        };
        let root_candidate = root
            .route_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert!(root_candidate.is_new_root);
        assert_eq!(root_candidate.provider_thread_id, id("1700000000.000001"));
        assert!(root_candidate.matches(&binding()));
        root.normalize_message(
            &binding(),
            &identity.bot_user_id,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap();

        let reply = json!({
            "type": "events_api",
            "envelope_id": "delivery-reply",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000001.000002",
                    "text": "continue the task"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(reply) = parse_socket_frame(&reply).unwrap() else {
            panic!("expected a reply delivery");
        };
        let reply_candidate = reply
            .route_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert!(!reply_candidate.is_new_root);
        assert_eq!(reply_candidate.provider_thread_id, id("1700000000.000001"));
        assert!(reply_candidate.matches(&binding()));
    }

    #[test]
    fn lifecycle_control_is_classified_from_the_authorized_route_before_thread_ingress() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = json!({
            "type": "events_api",
            "envelope_id": "delivery-lifecycle",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "app_mention",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000002.000003",
                    "text": "<@B123> restart"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected a delivery");
        };
        let candidate = delivery
            .route_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        let lifecycle = delivery
            .normalize_hub_lifecycle(&candidate, &identity.bot_user_id)
            .unwrap()
            .unwrap();
        assert_eq!(lifecycle.action, HubLifecycleAction::Restart);
        assert_eq!(lifecycle.provider_thread_id, id("1700000000.000001"));
        assert_eq!(lifecycle.principal_id, id("U123"));
        assert!(!lifecycle.is_new_root);
    }

    #[test]
    fn app_home_open_is_route_neutral_and_bound_to_the_authenticated_owner_installation() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = json!({
            "type": "events_api",
            "envelope_id": "delivery-home",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "app_home_opened",
                    "user": "U123",
                    "tab": "home",
                    "event_ts": "1700000000.000001"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected an App Home delivery");
        };
        let opened = delivery
            .app_home_opened_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(opened.owner_user_id, id("U123"));
        assert_eq!(opened.delivery_id, id("delivery-home"));

        let crossed_team = frame.replace("\"T123\"", "\"T999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed_team).unwrap()
        else {
            panic!("expected a crossed-team App Home delivery");
        };
        assert_eq!(
            delivery
                .app_home_opened_candidate(&identity, &id("A123"))
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected an App Home delivery");
        };
        assert_eq!(
            delivery
                .app_home_opened_candidate(&identity, &id("A999"))
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );
    }

    #[test]
    fn mission_control_agent_action_carries_an_opaque_route_until_hub_authorization() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = json!({
            "type": "interactive",
            "envelope_id": "delivery-mission-status",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {"type": "view", "view_id": "V123"},
                "view": {"type": "home", "id": "V123"},
                "actions": [{
                    "action_id": MISSION_CONTROL_STATUS_ACTION_ID,
                    "action_ts": "1700000004.000005",
                    "value": "synthetic-hub-correlation"
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected a Mission Control delivery");
        };
        let request = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(
            request.route_correlation,
            Some(id("synthetic-hub-correlation"))
        );
        assert!(matches!(
            request.action,
            SlackMissionControlAgentAction::Dispatch(InboundAction::Status)
        ));

        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected a Mission Control delivery");
        };
        let request = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        let envelope = request
            .normalize(
                &binding(),
                RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap(),
            )
            .unwrap();
        assert_eq!(envelope.action_source, ActionSource::HubAuthoredInteraction);
        assert!(matches!(envelope.action, InboundAction::Status));
        assert_eq!(envelope.conversation.thread_id, id("1700000000.000001"));

        let crossed = frame.replace("synthetic-hub-correlation", "synthetic-other-correlation");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a crossed Mission Control delivery");
        };
        let request = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(
            request.route_correlation,
            Some(id("synthetic-other-correlation"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn mission_control_active_turn_controls_preserve_only_the_opaque_correlation() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let interrupt_correlation =
            OpaqueRef::new("radio-interaction-v1.interrupt-control").unwrap();
        let interrupt = json!({
            "type": "interactive",
            "envelope_id": "delivery-mission-interrupt",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {"type": "view", "view_id": "V123"},
                "view": {"type": "home", "id": "V123"},
                "actions": [{
                    "action_id": MISSION_CONTROL_INTERRUPT_ACTION_ID,
                    "action_ts": "1700000004.000006",
                    "value": interrupt_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&interrupt).unwrap() else {
            panic!("expected a Mission Control interrupt delivery");
        };
        let request = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert!(request.route_correlation.is_none());
        assert!(matches!(
            &request.action,
            SlackMissionControlAgentAction::Dispatch(InboundAction::Interrupt {
                interaction_correlation_ref: Some(correlation)
            }) if correlation == &interrupt_correlation
        ));
        let normalized = request
            .normalize(
                &binding(),
                RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap(),
            )
            .unwrap();
        assert!(matches!(
            normalized.action,
            InboundAction::Interrupt {
                interaction_correlation_ref: Some(correlation)
            } if correlation == interrupt_correlation
        ));

        let steer_correlation = OpaqueRef::new("radio-interaction-v1.steer-control").unwrap();
        let launcher = json!({
            "type": "interactive",
            "envelope_id": "delivery-mission-steer",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "trigger_id": "12345.67890.mission-steer",
                "container": {"type": "view", "view_id": "V123"},
                "view": {"type": "home", "id": "V123"},
                "actions": [{
                    "action_id": MISSION_CONTROL_STEER_ACTION_ID,
                    "action_ts": "1700000004.000007",
                    "value": steer_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&launcher).unwrap() else {
            panic!("expected a Mission Control steer delivery");
        };
        let launcher = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert!(launcher.route_correlation.is_none());
        let SlackMissionControlAgentAction::OpenSteer {
            trigger_id,
            interaction_correlation_ref,
        } = &launcher.action
        else {
            panic!("expected a Mission Control steer launcher");
        };
        assert_eq!(interaction_correlation_ref, &steer_correlation);
        let modal = render_mission_control_steer_modal_request(
            trigger_id.as_str(),
            interaction_correlation_ref,
        )
        .unwrap();
        assert_eq!(modal["view"]["title"]["text"], "Steer agent");
        let private_metadata = modal["view"]["private_metadata"]
            .as_str()
            .unwrap()
            .to_owned();
        let metadata: super::SlackMissionControlSteerMetadata =
            serde_json::from_str(&private_metadata).unwrap();
        assert_eq!(metadata.interaction_correlation_ref, steer_correlation);
        assert!(!private_metadata.contains("binding-1"));

        let submission = json!({
            "type": "interactive",
            "envelope_id": "delivery-mission-steer-submission",
            "payload": {
                "type": "view_submission",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "view": {
                    "id": "VMISSIONSTEER",
                    "callback_id": MISSION_CONTROL_STEER_MODAL_CALLBACK_ID,
                    "private_metadata": private_metadata,
                    "state": {"values": {
                        "spacesuit_radio_steer_input": {
                            "spacesuit_radio_steer_text": {
                                "type": "plain_text_input",
                                "value": "Take the narrower path."
                            }
                        }
                    }}
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&submission).unwrap() else {
            panic!("expected a Mission Control steer submission");
        };
        let request = delivery
            .mission_control_agent_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert!(request.route_correlation.is_none());
        let normalized = request
            .normalize(
                &binding(),
                RadioTimestamp::new("2026-08-30T01:02:03Z").unwrap(),
            )
            .unwrap();
        assert!(matches!(
            normalized.action,
            InboundAction::Steer {
                text,
                interaction_correlation_ref: Some(correlation)
            } if text.as_str() == "Take the narrower path." && correlation == steer_correlation
        ));
    }

    #[test]
    fn new_task_environment_choice_only_opens_the_exact_reuse_modal() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = json!({
            "type": "interactive",
            "envelope_id": "delivery-environment-choice",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "trigger_id": "native-trigger",
                "container": {"type": "view", "view_id": "V123"},
                "view": {"type": "home", "id": "V123"},
                "actions": [{
                    "type": "static_select",
                    "action_id": MISSION_CONTROL_ENVIRONMENT_ACTION_ID,
                    "action_ts": "1700000004.000006",
                    "selected_option": {
                        "value": format!("mcc.{}", "a".repeat(79))
                    }
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame).unwrap() else {
            panic!("expected an environment chooser delivery");
        };
        let request = delivery
            .new_task_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(
            request.launcher_correlation,
            id(&format!("mcc.{}", "a".repeat(79)))
        );
        assert!(matches!(
            request.action,
            super::SlackNewTaskAction::Open {
                context: super::ProviderCreationContext::Environment,
                ..
            }
        ));
        assert_eq!(request.owner_user_id, id("U123"));
        assert_eq!(request.provider.tenant_id, id("T123"));

        let crossed = frame.replace("\"T123\"", "\"T999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a crossed environment chooser delivery");
        };
        assert_eq!(
            delivery
                .new_task_candidate(&identity, &id("A123"))
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );
    }

    fn new_task_token(index: usize) -> RadioId {
        id(&format!("mcc.{index:079}"))
    }

    fn new_task_submission_frame() -> Value {
        json!({
            "type": "interactive", "envelope_id": "creation-delivery-1",
            "payload": {
                "type": "view_submission", "api_app_id": "A123",
                "team": {"id": "T123"}, "user": {"id": "U123"},
                "view": {
                    "type": "modal", "id": "VCREATE", "hash": "native-hash-1",
                    "callback_id": super::NEW_TASK_MODAL_CALLBACK_ID,
                    "private_metadata": super::new_task_metadata_json(&new_task_token(1)).unwrap(),
                    "state": {"values": {
                        format!("new_task_project_{}", new_task_token(2)): {
                            "spacesuit_radio_new_task_project": {"type": "static_select", "selected_option": {"value": new_task_token(2)}}
                        },
                        "new_task_mode": {
                            "spacesuit_radio_new_task_mode": {"type": "radio_buttons", "selected_option": {"value": "fresh"}}
                        },
                        format!("new_task_target_{}", new_task_token(3)): {
                            "spacesuit_radio_new_task_target": {"type": "static_select", "selected_option": {"value": new_task_token(3)}}
                        },
                        "new_task_source": {
                            "spacesuit_radio_new_task_source": {"type": "static_select", "selected_option": {"value": "configured"}}
                        }
                    }}
                }
            }
        })
    }

    fn parse_new_task_frame(
        frame: &Value,
    ) -> Result<super::SlackNewTaskRequest, crate::RadioError> {
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string())? else {
            panic!("expected a native New task delivery");
        };
        delivery
            .new_task_candidate(
                &super::SlackAuthIdentity {
                    team_id: id("T123"),
                    bot_user_id: id("B123"),
                    bot_id: id("BOT123"),
                },
                &id("A123"),
            )?
            .ok_or_else(|| super::interaction_error("expected New task"))
    }

    fn new_task_render_fixture(
        selection: &crate::mission_control::ProviderCreationSelection,
        choices: &[crate::mission_control::MissionControlCreationChoice],
        can_submit: bool,
    ) -> Result<Value, crate::RadioError> {
        let shared_tasks = (selection.mode == super::ProviderCreationMode::Reuse
            && selection.target.is_some())
        .then_some(super::MissionControlCreationTaskPage {
            tasks: &[],
            previous: None,
            next: None,
            label: "",
        });
        new_task_render_fixture_with_shared(selection, choices, can_submit, shared_tasks)
    }

    fn new_task_render_fixture_with_shared(
        selection: &crate::mission_control::ProviderCreationSelection,
        choices: &[crate::mission_control::MissionControlCreationChoice],
        can_submit: bool,
        shared_tasks: Option<super::MissionControlCreationTaskPage<'_>>,
    ) -> Result<Value, crate::RadioError> {
        use crate::mission_control::{MissionControlCreationPage, MissionControlCreationView};
        super::render_slack_new_task_view(
            &new_task_token(1),
            &MissionControlCreationView {
                selection,
                projects: MissionControlCreationPage {
                    choices,
                    previous: None,
                    next: None,
                    label: "Projects",
                },
                targets: MissionControlCreationPage {
                    choices,
                    previous: Some(&new_task_token(4)),
                    next: Some(&new_task_token(5)),
                    label: "Choices 101–200 of 256",
                },
                shared_tasks,
                configured_source: None,
                notice: None,
                can_submit,
            },
        )
    }

    #[test]
    fn new_task_reuse_shared_task_page_is_bounded_plain_text_and_preserves_page_tokens() {
        use crate::mission_control::{
            MissionControlCreationExistingTask, MissionControlCreationTaskPage,
            ProviderCreationMode, ProviderCreationSelection,
        };
        let selection = ProviderCreationSelection {
            project: Some(new_task_token(2)),
            target: Some(new_task_token(3)),
            mode: ProviderCreationMode::Reuse,
            ..Default::default()
        };
        let tasks = (0..8)
            .map(|index| MissionControlCreationExistingTask {
                title: format!("Task {index} <source> & details"),
                detail: "Working · inspect the shared files".to_owned(),
            })
            .collect::<Vec<_>>();
        let previous = new_task_token(6);
        let next = new_task_token(7);
        let rendered = new_task_render_fixture_with_shared(
            &selection,
            &[],
            true,
            Some(MissionControlCreationTaskPage {
                tasks: &tasks,
                previous: Some(&previous),
                next: Some(&next),
                label: "Tasks 9–16 of 4096",
            }),
        )
        .unwrap();
        let blocks = rendered["blocks"].as_array().unwrap();
        let rows = blocks
            .iter()
            .filter(|block| {
                block["text"]["text"]
                    .as_str()
                    .is_some_and(|text| text.starts_with("Task "))
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 8);
        for (index, row) in rows.iter().enumerate() {
            assert_eq!(row["text"]["type"], "plain_text");
            assert_eq!(
                row["text"]["text"],
                format!("{}\n{}", tasks[index].title, tasks[index].detail)
            );
            assert!(row.get("accessory").is_none());
        }
        assert!(rendered.to_string().contains("Tasks 9–16 of 4096"));
        let page_actions = blocks
            .iter()
            .filter_map(|block| block["elements"].as_array())
            .flatten()
            .filter(|action| {
                matches!(
                    action["action_id"].as_str(),
                    Some(
                        super::NEW_TASK_SHARED_PREVIOUS_ACTION_ID
                            | super::NEW_TASK_SHARED_NEXT_ACTION_ID
                    )
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(page_actions.len(), 2);
        assert_eq!(page_actions[0]["value"], previous.as_str());
        assert_eq!(page_actions[1]["value"], next.as_str());
        assert!(
            page_actions
                .iter()
                .all(|action| action.get("url").is_none())
        );
        for action in page_actions {
            let mut frame = new_task_submission_frame();
            frame["payload"]["type"] = json!("block_actions");
            frame["payload"]["container"] = json!({"type": "view", "view_id": "VCREATE"});
            frame["payload"]["actions"] = json!([action]);
            frame["payload"]["view"]["state"]["values"]["new_task_mode"]["spacesuit_radio_new_task_mode"]
                ["selected_option"]["value"] = json!("reuse");
            frame["payload"]["view"]["state"]["values"]
                .as_object_mut()
                .unwrap()
                .remove("new_task_source");
            let super::SlackNewTaskAction::Page {
                selection: selected,
                page_correlation,
                ..
            } = parse_new_task_frame(&frame).unwrap().action
            else {
                panic!("expected read-only page")
            };
            assert_eq!(selected, selection);
            assert_eq!(page_correlation.as_str(), action["value"].as_str().unwrap());
        }
        let empty = new_task_render_fixture(&selection, &[], true).unwrap();
        assert!(
            empty
                .to_string()
                .contains("No existing tasks in this environment.")
        );
    }

    #[test]
    fn new_task_shared_task_page_rejects_crossed_mode_and_oversized_rows_before_display() {
        use crate::mission_control::{
            MissionControlCreationExistingTask, MissionControlCreationTaskPage,
            ProviderCreationMode, ProviderCreationSelection,
        };
        let selection = ProviderCreationSelection {
            project: Some(new_task_token(2)),
            target: Some(new_task_token(3)),
            mode: ProviderCreationMode::Reuse,
            ..Default::default()
        };
        let render = |selection: &ProviderCreationSelection,
                      tasks: &[MissionControlCreationExistingTask],
                      label: &str| {
            new_task_render_fixture_with_shared(
                selection,
                &[],
                true,
                Some(MissionControlCreationTaskPage {
                    tasks,
                    previous: None,
                    next: None,
                    label,
                }),
            )
        };
        let valid = MissionControlCreationExistingTask {
            title: "🚀".repeat(180),
            detail: "é".repeat(240),
        };
        assert!(render(&selection, std::slice::from_ref(&valid), &"a".repeat(150)).is_ok());
        assert!(render(&selection, &vec![valid.clone(); 9], "").is_err());
        for row in [
            MissionControlCreationExistingTask {
                title: "a".repeat(181),
                detail: String::new(),
            },
            MissionControlCreationExistingTask {
                title: String::new(),
                detail: "Ready".to_owned(),
            },
            MissionControlCreationExistingTask {
                title: "Task".to_owned(),
                detail: "a".repeat(241),
            },
        ] {
            assert!(render(&selection, &[row], "").is_err());
        }
        assert!(render(&selection, &[], &"a".repeat(151)).is_err());
        let mut crossed = selection.clone();
        crossed.mode = ProviderCreationMode::Fresh;
        assert!(render(&crossed, &[], "").is_err());
        crossed.mode = ProviderCreationMode::Reuse;
        crossed.target = None;
        assert!(render(&crossed, &[], "").is_err());
        assert!(new_task_render_fixture_with_shared(&selection, &[], true, None).is_err());
        assert!(
            new_task_render_fixture_with_shared(
                &selection,
                &[],
                true,
                Some(MissionControlCreationTaskPage {
                    tasks: &[],
                    previous: None,
                    next: Some(&id("invalid-page-token")),
                    label: ""
                })
            )
            .is_err()
        );
    }

    #[test]
    fn new_task_native_modal_defaults_to_blank_fresh_and_preserves_typed_source_choices() {
        use crate::mission_control::{
            MissionControlCreationChoice, ProviderCreationMode, ProviderCreationSelection,
            ProviderCreationSource,
        };
        let mut selection = ProviderCreationSelection {
            project: Some(new_task_token(2)),
            target: Some(new_task_token(3)),
            ..Default::default()
        };
        let choices = [MissionControlCreationChoice {
            label: "Project workspace".to_owned(),
            value: new_task_token(2),
            description: Some("Ready".to_owned()),
            selected: true,
        }];
        let rendered = new_task_render_fixture(&selection, &choices, true).unwrap();
        assert_eq!(rendered["submit"]["text"], "Create task");
        assert_eq!(rendered["callback_id"], super::NEW_TASK_MODAL_CALLBACK_ID);
        assert_eq!(rendered["notify_on_close"], true);
        assert!(
            rendered["private_metadata"].as_str().unwrap().len()
                <= super::MAX_NEW_TASK_METADATA_BYTES
        );
        let blocks = rendered["blocks"].as_array().unwrap();
        let mode = blocks
            .iter()
            .find(|block| block["block_id"] == "new_task_mode")
            .unwrap();
        assert_eq!(mode["element"]["initial_option"]["value"], "fresh");
        let session = blocks
            .iter()
            .find(|block| block["block_id"] == "new_task_session")
            .unwrap();
        assert_eq!(session["optional"], true);
        assert_eq!(session["element"]["type"], "plain_text_input");
        assert_eq!(session["element"]["max_length"], 64);
        assert_eq!(session["element"]["placeholder"]["text"], "default");
        assert!(session["element"].get("initial_value").is_none());
        assert!(rendered.to_string().contains(
            "Last registered source: Repository default. Launch reads the current spacesuit.yaml."
        ));
        assert!(
            rendered
                .to_string()
                .contains("Creates an empty task conversation")
        );
        assert!(
            blocks
                .iter()
                .filter_map(|block| block["block_id"].as_str())
                .any(|block| block == format!("new_task_target_{}", new_task_token(2)))
        );
        selection.session_name = "review".to_owned();
        let named = new_task_render_fixture(&selection, &choices, true).unwrap();
        let session = named["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|block| block["block_id"] == "new_task_session")
            .unwrap();
        assert_eq!(session["element"]["initial_value"], "review");
        for (source, block_id, bound) in [
            (
                ProviderCreationSource::Branch("feature/source".to_owned()),
                "new_task_branch",
                256,
            ),
            (
                ProviderCreationSource::PullRequest("42".to_owned()),
                "new_task_pr",
                20,
            ),
        ] {
            selection.source = source;
            let rendered = new_task_render_fixture(&selection, &choices, true).unwrap();
            let input = rendered["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|block| block["block_id"] == block_id)
                .unwrap();
            assert_eq!(input["element"]["type"], "plain_text_input");
            assert_eq!(input["element"]["max_length"], bound);
            assert!(input["element"]["multiline"].is_null());
        }
        selection.mode = ProviderCreationMode::Reuse;
        selection.source = ProviderCreationSource::Configured;
        assert!(new_task_render_fixture(&selection, &choices, true).is_err());
        selection.session_name.clear();
        let rendered = new_task_render_fixture(&selection, &choices, true).unwrap();
        assert!(
            rendered
                .to_string()
                .contains("Shares files with existing tasks")
        );
        assert!(
            !rendered["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|block| matches!(
                    block["block_id"].as_str(),
                    Some("new_task_source" | "new_task_session")
                ))
        );
        selection.target = None;
        let rendered = new_task_render_fixture(&selection, &[], false).unwrap();
        assert_eq!(rendered["submit"]["text"], "Create task");
        assert!(rendered.to_string().contains("Refresh choices"));
    }

    #[test]
    // TC-ACC-HOST-CONTROL-002: Slack requires submit for every form with inputs.
    fn new_task_unselected_project_form_has_required_submit_control() {
        use crate::mission_control::{MissionControlCreationChoice, ProviderCreationSelection};
        let choices = (0..3)
            .map(|index| MissionControlCreationChoice {
                label: format!("Project {index}"),
                value: new_task_token(index),
                description: None,
                selected: false,
            })
            .collect::<Vec<_>>();
        let rendered =
            new_task_render_fixture(&ProviderCreationSelection::default(), &choices, false)
                .unwrap();
        assert!(
            rendered["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .any(|block| block["type"] == "input")
        );
        assert_eq!(rendered["submit"]["text"], "Create task");
    }

    #[test]
    fn new_task_native_pages_enforce_option_bounds_and_change_input_identity() {
        use crate::mission_control::{MissionControlCreationChoice, ProviderCreationSelection};
        let selection = ProviderCreationSelection::default();
        let mut choices = (0..100)
            .map(|index| MissionControlCreationChoice {
                label: format!("Environment {index}"),
                value: new_task_token(index),
                description: None,
                selected: false,
            })
            .collect::<Vec<_>>();
        let rendered = new_task_render_fixture(&selection, &choices, false).unwrap();
        assert_eq!(
            rendered["blocks"][0]["element"]["options"]
                .as_array()
                .unwrap()
                .len(),
            100
        );
        let block_id = rendered["blocks"][0]["block_id"].clone();
        choices.rotate_left(1);
        assert_ne!(
            new_task_render_fixture(&selection, &choices, false).unwrap()["blocks"][0]["block_id"],
            block_id
        );
        choices.push(choices[0].clone());
        assert!(new_task_render_fixture(&selection, &choices, false).is_err());
        choices.pop();
        choices[1] = choices[0].clone();
        assert!(new_task_render_fixture(&selection, &choices, false).is_err());
        choices[1].value = new_task_token(101);
        choices[0].selected = true;
        choices[1].selected = true;
        assert!(new_task_render_fixture(&selection, &choices, false).is_err());
        choices[1].selected = false;
        choices[0].label = "a".repeat(76);
        assert!(new_task_render_fixture(&selection, &choices, false).is_err());
    }

    #[test]
    fn new_task_submission_keeps_native_view_identity_across_delivery_and_selection_changes() {
        use crate::mission_control::{ProviderCreationMode, ProviderCreationSource};
        let mut frame = new_task_submission_frame();
        let first = parse_new_task_frame(&frame).unwrap();
        frame["envelope_id"] = json!("creation-redelivery-2");
        let second = parse_new_task_frame(&frame).unwrap();
        assert_eq!(first.provider, second.provider);
        assert_eq!(first.owner_user_id, second.owner_user_id);
        assert!(first.action == second.action);
        assert_ne!(first.delivery_id, second.delivery_id);
        frame["payload"]["view"]["state"]["values"]["new_task_source"]["spacesuit_radio_new_task_source"]
            ["selected_option"]["value"] = json!("branch");
        frame["payload"]["view"]["state"]["values"]["new_task_branch"] = json!({"spacesuit_radio_new_task_branch": {"type": "plain_text_input", "value": "feature/source"}});
        let changed = parse_new_task_frame(&frame).unwrap();
        assert!(format!("{changed:?}").contains("Submit"));
        let super::SlackNewTaskAction::Submit { view, selection } = changed.action else {
            panic!("expected submission")
        };
        assert_eq!(view.view_id, id("VCREATE"));
        assert_eq!(view.input_blocks.len(), 5);
        assert_eq!(selection.mode, ProviderCreationMode::Fresh);
        assert_eq!(
            selection.source,
            ProviderCreationSource::Branch("feature/source".to_owned())
        );
        assert!(!format!("{first:?}").contains("mcc."));
    }

    #[test]
    fn new_task_session_input_is_optional_bounded_and_only_valid_for_creation() {
        for value in [
            Value::Null,
            json!(""),
            json!("review"),
            json!("a".repeat(64)),
        ] {
            let mut frame = new_task_submission_frame();
            frame["payload"]["view"]["state"]["values"]["new_task_session"] = json!({
                "spacesuit_radio_new_task_session": {"type": "plain_text_input", "value": value}
            });
            let parsed = parse_new_task_frame(&frame).unwrap();
            let super::SlackNewTaskAction::Submit { selection, .. } = parsed.action else {
                unreachable!()
            };
            assert_eq!(selection.session_name, value.as_str().unwrap_or(""));
        }
        for value in ["a".repeat(65), "line\nbreak".to_owned()] {
            let mut frame = new_task_submission_frame();
            frame["payload"]["view"]["state"]["values"]["new_task_session"] = json!({
                "spacesuit_radio_new_task_session": {"type": "plain_text_input", "value": value}
            });
            assert!(parse_new_task_frame(&frame).is_err());
        }
        let mut frame = new_task_submission_frame();
        let fields = frame["payload"]["view"]["state"]["values"]
            .as_object_mut()
            .unwrap();
        fields.remove("new_task_source");
        fields["new_task_mode"]["spacesuit_radio_new_task_mode"]["selected_option"]["value"] =
            json!("reuse");
        fields.insert(
            "new_task_session".to_owned(),
            json!({
                "spacesuit_radio_new_task_session": {"type": "plain_text_input", "value": "review"}
            }),
        );
        assert!(parse_new_task_frame(&frame).is_err());
    }

    #[test]
    fn new_task_rejects_crossed_origin_unknown_authority_and_out_of_mode_source_fields() {
        let base = new_task_submission_frame();
        for (path, value) in [
            ("/payload/team/id", json!("T999")),
            ("/payload/api_app_id", json!("A999")),
            ("/payload/view/type", json!("home")),
            ("/payload/view/hash", json!("a".repeat(257))),
            (
                "/payload/view/private_metadata",
                json!("{\"launcherCorrelation\":\"bad\",\"projectId\":\"crossed\"}"),
            ),
            (
                "/payload/view/state/values/new_task_mode/spacesuit_radio_new_task_mode/type",
                json!("plain_text_input"),
            ),
            (
                "/payload/view/state/values/new_task_mode/spacesuit_radio_new_task_mode/selected_option/value",
                json!("reuse"),
            ),
        ] {
            let mut frame = base.clone();
            *frame.pointer_mut(path).unwrap() = value;
            assert!(
                parse_new_task_frame(&frame).is_err(),
                "accepted crossed field {path}"
            );
        }
        for key in ["prompt", "projectId", "environmentId", "codexThreadId"] {
            let mut frame = base.clone();
            frame["payload"]["view"]["state"]["values"][key] = json!({"value": "untrusted"});
            assert!(parse_new_task_frame(&frame).is_err());
        }
        let mut repeated = base.clone();
        repeated["payload"]["view"]["state"]["values"]
            [format!("new_task_project_{}", new_task_token(9))] = base["payload"]["view"]["state"]
            ["values"][format!("new_task_project_{}", new_task_token(2))]
        .clone();
        assert!(parse_new_task_frame(&repeated).is_err());
        for value in ["a".repeat(257), "branch\nother".to_owned()] {
            let mut frame = base.clone();
            frame["payload"]["view"]["state"]["values"]["new_task_source"]["spacesuit_radio_new_task_source"]
                ["selected_option"]["value"] = json!("branch");
            frame["payload"]["view"]["state"]["values"]["new_task_branch"] = json!({"spacesuit_radio_new_task_branch": {"type": "plain_text_input", "value": value}});
            assert!(parse_new_task_frame(&frame).is_err());
        }
    }

    #[test]
    fn new_task_change_page_refresh_and_close_preserve_exact_native_view_context() {
        let mut frame = new_task_submission_frame();
        frame["payload"]["type"] = json!("block_actions");
        frame["payload"]["container"] = json!({"type": "view", "view_id": "VCREATE"});
        frame["payload"]["actions"] = json!([{"type": "radio_buttons", "action_id": "spacesuit_radio_new_task_mode", "block_id": "new_task_mode", "selected_option": {"value": "fresh"}}]);
        assert!(matches!(
            parse_new_task_frame(&frame).unwrap().action,
            super::SlackNewTaskAction::Change { .. }
        ));
        frame["payload"]["actions"][0]["selected_option"]["value"] = json!("reuse");
        assert!(parse_new_task_frame(&frame).is_err());
        frame["payload"]["actions"] = json!([{"type": "button", "action_id": "spacesuit_radio_new_task_targets_next", "value": new_task_token(5)}]);
        assert!(
            matches!(parse_new_task_frame(&frame).unwrap().action, super::SlackNewTaskAction::Page { page_correlation, .. } if page_correlation == new_task_token(5))
        );
        frame["payload"]["container"]["view_id"] = json!("VCROSSED");
        assert!(parse_new_task_frame(&frame).is_err());
        frame["payload"]["container"]["view_id"] = json!("VCREATE");
        frame["payload"]["actions"] =
            json!([{"type": "button", "action_id": "spacesuit_radio_new_task_refresh"}]);
        assert!(matches!(
            parse_new_task_frame(&frame).unwrap().action,
            super::SlackNewTaskAction::Refresh { .. }
        ));
        frame["payload"]["type"] = json!("view_closed");
        frame["payload"].as_object_mut().unwrap().remove("actions");
        frame["payload"]["view"]
            .as_object_mut()
            .unwrap()
            .remove("state");
        assert!(
            matches!(parse_new_task_frame(&frame).unwrap().action, super::SlackNewTaskAction::Close { view_id } if view_id == id("VCREATE"))
        );
    }

    #[test]
    fn new_task_errors_address_the_submitted_scoped_input_or_visible_mode() {
        use crate::mission_control::MissionControlCreationField;
        let request = parse_new_task_frame(&new_task_submission_frame()).unwrap();
        let super::SlackNewTaskAction::Submit { mut view, .. } = request.action else {
            panic!("expected submission")
        };
        let target = format!("new_task_target_{}", new_task_token(3));
        let errors = super::new_task_error_payload(
            &view,
            MissionControlCreationField::Target,
            "Choose a Ready environment.",
        )
        .unwrap();
        assert_eq!(errors["errors"][&target], "Choose a Ready environment.");
        view.input_blocks.retain(|block| block != &target);
        let errors = super::new_task_error_payload(
            &view,
            MissionControlCreationField::Target,
            "Refresh choices and choose an environment.",
        )
        .unwrap();
        assert_eq!(
            errors["errors"]["new_task_mode"],
            "Refresh choices and choose an environment."
        );
        assert!(
            super::new_task_error_payload(
                &view,
                MissionControlCreationField::Source,
                &"a".repeat(1_001)
            )
            .is_err()
        );
    }

    #[test]
    fn creation_progress_renders_status_within_slack_text_limit() {
        let text = "Starting the environment.";
        let rendered = super::render_slack_creation_progress(text).unwrap();
        assert_eq!(rendered["text"], text);
        assert!(super::render_slack_creation_progress(&"a".repeat(1_501)).is_err());
    }

    #[test]
    fn closing_a_question_rejects_a_malformed_message_id_before_updating_slack() {
        let credentials = SlackCredentials::new(
            ["xapp", "test-placeholder"].join("-"),
            ["xoxb", "test-placeholder"].join("-"),
        )
        .unwrap();
        let mut transport = super::SlackTransport::new(credentials);
        transport.test_api_root = Some("http://127.0.0.1:0".into());
        let envelope = notification_context_envelope(
            OutboundPresentation::QuestionClosed {
                provider_message_id: id("1700000000.000001:other"),
            },
            NotificationHint::None,
        );
        let error = transport.post_presentation(&envelope, &[]).unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Malformed);
        assert!(!error.retryable);
    }

    #[test]
    fn thread_permalink_is_pinned_to_the_exact_retained_root() {
        let channel = id("C123");
        let thread = id("1700000000.000001");
        let root = "https://workspace.slack.com/archives/C123/p1700000000000001";
        for permalink in [
            root.to_owned(),
            format!("{root}?thread_ts=1700000000.000001&cid=C123"),
            format!("{root}?cid=C123&thread_ts=1700000000.000001"),
        ] {
            let response = json!({"ok": true, "channel": "C123", "permalink": permalink});
            assert_eq!(
                super::thread_permalink_response(&response, &channel, &thread).unwrap(),
                permalink
            );
        }
        for permalink in [
            root.replace("https://", "http://"),
            root.replace("workspace.slack.com", "workspace.slack.com.example.org"),
            root.replace("workspace.slack.com", "notslack.com"),
            root.replace("workspace.slack.com", "slack-files.com"),
            root.replace("workspace.slack.com", "owner@workspace.slack.com"),
            root.replace("workspace.slack.com", "workspace.slack.com:8443"),
            root.replace("C123", "C999"),
            root.replace("p1700000000000001", "p1700000000000002"),
            format!("{root}#other-thread"),
            format!("{root}?thread_ts=1700000000.000002&cid=C123"),
            format!("{root}?thread_ts=1700000000.000001&cid=C999"),
            format!("{root}?thread_ts=1700000000.000001&cid=C123&cid=C999"),
            format!("{root}?redirect=https://example.org"),
            format!("{root}{}", "a".repeat(3_000)),
        ] {
            let response = json!({"ok": true, "channel": "C123", "permalink": permalink});
            let error = super::thread_permalink_response(&response, &channel, &thread).unwrap_err();
            assert!(!error.retryable);
            assert!(!error.to_string().contains(&permalink));
        }
        for response in [
            json!({"ok": true, "channel": "C999", "permalink": root}),
            json!({"ok": true, "channel": "C123"}),
            json!({"ok": true, "channel": "C123", "permalink": 42}),
        ] {
            assert!(super::thread_permalink_response(&response, &channel, &thread).is_err());
        }
        for invalid in ["1700000000", "1700000000.1.2", "1700000000.-000001"] {
            assert!(super::validate_permalink_coordinates(&channel, &id(invalid)).is_err());
        }
        assert!(super::validate_permalink_coordinates(&id("C123:other"), &thread).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn thread_permalink_timeout_bounds_a_stalled_proxy_with_a_long_agent_default() {
        use std::io::Read;
        use std::net::{TcpListener, TcpStream};
        use std::sync::mpsc;
        use std::thread;
        use std::time::Duration;

        let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy_address = proxy.local_addr().unwrap();
        let (release_sender, release_receiver) = mpsc::channel();
        let proxy_worker = thread::spawn(move || {
            let (mut stream, _) = proxy.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut prefix = [0_u8; 8];
            let received_connect = stream.read_exact(&mut prefix).is_ok() && &prefix == b"CONNECT ";
            // Never forward traffic or answer CONNECT. The client must time
            // out while this connection is still open. Bound cleanup if it
            // accidentally inherits the much longer agent timeout.
            let client_finished_first = release_receiver
                .recv_timeout(Duration::from_secs(2))
                .is_ok();
            (received_connect, client_finished_first)
        });
        let socket_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(socket_listener.local_addr().unwrap()).unwrap();
        let (_socket_peer, _) = socket_listener.accept().unwrap();
        let mut connection = super::SlackConnection::local_test_connection(
            socket,
            proxy_address,
            super::SlackAuthIdentity {
                team_id: id("T123"),
                bot_user_id: id("B123"),
                bot_id: id("BOT123"),
            },
            id("A123"),
        );
        connection.transport.agent = ureq::Agent::config_builder()
            .proxy(Some(
                ureq::Proxy::new(&format!("http://{proxy_address}")).unwrap(),
            ))
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();

        let started = Instant::now();
        let result = connection.thread_permalink(
            &id("C123"),
            &id("1700000000.000001"),
            Duration::from_millis(150),
        );
        let elapsed = started.elapsed();
        let _ = release_sender.send(());
        // Also release accept if a regression rejects before HTTP begins.
        drop(TcpStream::connect(proxy_address));
        let (received_connect, client_finished_first) = proxy_worker.join().unwrap();

        assert!(received_connect, "the request must reach the local proxy");
        assert!(
            client_finished_first,
            "the request outlived the stalled proxy"
        );
        assert!(
            elapsed < Duration::from_secs(1),
            "the supplied timeout was not enforced"
        );
        let error = result.unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderUnavailable);
        assert!(error.retryable);
    }

    #[test]
    fn thread_permalink_failures_are_sanitized_and_keep_retry_after() {
        let missing = validate_api_response(
            "chat.getPermalink",
            json!({"ok": false, "error": "message_not_found", "detail": "private thread"}),
            None,
        )
        .unwrap_err();
        assert_eq!(missing.code, RadioErrorCode::ProviderUnavailable);
        assert!(!missing.retryable);
        assert!(!missing.to_string().contains("private thread"));
        let limited = validate_api_response(
            "chat.getPermalink",
            json!({"ok": false, "error": "ratelimited"}),
            Some(23),
        )
        .unwrap_err();
        assert_eq!(limited.code, RadioErrorCode::ProviderRateLimit);
        assert!(limited.retryable);
        assert_eq!(limited.retry_after_seconds(), Some(23));
    }

    #[test]
    fn mission_control_navigation_preserves_only_one_authenticated_opaque_value() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = |team: &str, action: serde_json::Value| {
            json!({
                "type": "interactive",
                "envelope_id": "delivery-mission-navigation",
                "payload": {
                    "type": "block_actions",
                    "api_app_id": "A123",
                    "team": {"id": team},
                    "user": {"id": "U123"},
                    "container": {"type": "view", "view_id": "V123"},
                    "view": {"type": "home", "id": "V123"},
                    "actions": [action]
                }
            })
            .to_string()
        };
        for action in [
            json!({
                "action_id": format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_all_work"),
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque"
            }),
            json!({
                "action_id": format!("{MISSION_CONTROL_NAVIGATION_ACTION_ID}_projects"),
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque"
            }),
            json!({
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque"
            }),
            json!({
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "action_ts": "1700000004.000009",
                "selected_option": {"value": "mission-navigation-opaque"}
            }),
            // A URL button still produces a navigation action to acknowledge.
            // Its URL is presentation data and cannot supply route authority.
            json!({
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque",
                "url": "https://workspace.slack.com/archives/C999/p1700000000000002"
            }),
        ] {
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&frame("T123", action)).unwrap()
            else {
                panic!("expected a Mission Control navigation delivery");
            };
            let request = delivery
                .mission_control_navigation_candidate(&identity, &id("A123"))
                .unwrap()
                .unwrap();
            assert_eq!(request.route_correlation, id("mission-navigation-opaque"));
            assert_eq!(request.owner_user_id, id("U123"));
            assert_eq!(request.provider.tenant_id, id("T123"));
        }

        let crossed = frame(
            "T999",
            json!({
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque"
            }),
        );
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a crossed Mission Control navigation delivery");
        };
        assert_eq!(
            delivery
                .mission_control_navigation_candidate(&identity, &id("A123"))
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );

        let ambiguous = frame(
            "T123",
            json!({
                "action_id": MISSION_CONTROL_NAVIGATION_ACTION_ID,
                "action_ts": "1700000004.000009",
                "value": "mission-navigation-opaque",
                "selected_option": {"value": "mission-navigation-opaque"}
            }),
        );
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&ambiguous).unwrap() else {
            panic!("expected an ambiguous Mission Control navigation delivery");
        };
        assert_eq!(
            delivery
                .mission_control_navigation_candidate(&identity, &id("A123"))
                .unwrap_err()
                .code,
            RadioErrorCode::Malformed
        );
    }

    fn notification_policy_frame(selection: &str) -> serde_json::Value {
        json!({
            "type": "interactive",
            "envelope_id": "delivery-notification-policy",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {"type": "view", "view_id": "V123"},
                "view": {"type": "home", "id": "V123"},
                "actions": [{
                    "type": "static_select",
                    "action_id": MISSION_CONTROL_NOTIFICATION_POLICY_ACTION_ID,
                    "action_ts": "1700000004.000010",
                    "selected_option": {
                        "text": {"type": "plain_text", "text": "Needs attention"},
                        "value": selection
                    }
                }]
            }
        })
    }

    fn notification_policy_candidate(
        frame: &serde_json::Value,
    ) -> Result<Option<super::ProviderNotificationRequest>, crate::RadioError> {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string()).unwrap()
        else {
            panic!("expected a notification preference delivery");
        };
        delivery.mission_control_notification_policy_candidate(&identity, &id("A123"))
    }

    // TC-ACC-RADIO-003, TC-SEC-RADIO-004: transport preserves native identity
    // and bounded opaque authority; current owner and policy checks belong to Hub.
    #[test]
    fn mission_control_notification_policy_preserves_native_identity_and_opaque_selection() {
        for selection in ["mcc.notification-policy".to_owned(), "x".repeat(150)] {
            for actor in ["U123", "U999"] {
                let mut frame = notification_policy_frame(&selection);
                frame["payload"]["user"]["id"] = actor.into();
                let request = notification_policy_candidate(&frame).unwrap().unwrap();
                assert_eq!(request.delivery_id, id("delivery-notification-policy"));
                assert_eq!(request.provider, binding().provider);
                assert_eq!(request.owner_user_id, id(actor));
                assert_eq!(request.route_correlation.as_str(), selection);
            }
        }
    }

    // TC-SEC-RADIO-004: the native control carries one canonical option value.
    #[test]
    fn mission_control_notification_policy_rejects_malformed_or_ambiguous_selection() {
        let original = notification_policy_frame("mcc.notification-policy");
        for (pointer, value) in [
            ("/payload/actions/0/type", json!("button")),
            ("/payload/actions/0/type", serde_json::Value::Null),
            (
                "/payload/actions/0/selected_option",
                serde_json::Value::Null,
            ),
            ("/payload/actions/0/selected_option", json!([])),
            ("/payload/actions/0/selected_option/value", json!(42)),
            ("/payload/actions/0/selected_option/value", json!("")),
            (
                "/payload/actions/0/selected_option/value",
                json!("mcc.invalid value"),
            ),
            (
                "/payload/actions/0/selected_option/value",
                json!("x".repeat(151)),
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(pointer).unwrap() = value;
            let error = notification_policy_candidate(&changed).unwrap_err();
            assert_eq!(error.code, RadioErrorCode::Malformed, "{pointer}");
            assert!(!error.retryable);
        }
        for field in ["type", "selected_option"] {
            let mut changed = original.clone();
            changed["payload"]["actions"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
            assert_eq!(
                notification_policy_candidate(&changed).unwrap_err().code,
                RadioErrorCode::Malformed,
            );
        }
        for (field, value) in [
            ("value", json!("mcc.other-selection")),
            ("value", serde_json::Value::Null),
            (
                "selected_options",
                json!([{"value": "mcc.other-selection"}]),
            ),
        ] {
            let mut changed = original.clone();
            changed["payload"]["actions"][0][field] = value;
            assert_eq!(
                notification_policy_candidate(&changed).unwrap_err().code,
                RadioErrorCode::Malformed,
            );
        }
        let mut multiple = original.clone();
        multiple["payload"]["actions"]
            .as_array_mut()
            .unwrap()
            .push(original["payload"]["actions"][0].clone());
        assert_eq!(
            notification_policy_candidate(&multiple).unwrap_err().code,
            RadioErrorCode::Malformed,
        );
    }

    // TC-SEC-RADIO-004: a matching action must originate in the authenticated Home.
    #[test]
    fn mission_control_notification_policy_checks_installation_and_native_home_origin() {
        let original = notification_policy_frame("mcc.notification-policy");
        for (pointer, value, expected) in [
            (
                "/payload/api_app_id",
                json!("A999"),
                RadioErrorCode::Identity,
            ),
            ("/payload/team/id", json!("T999"), RadioErrorCode::Identity),
            (
                "/payload/container/type",
                json!("message"),
                RadioErrorCode::Malformed,
            ),
            (
                "/payload/view/type",
                json!("modal"),
                RadioErrorCode::Malformed,
            ),
            (
                "/payload/user/id",
                serde_json::Value::Null,
                RadioErrorCode::Malformed,
            ),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(pointer).unwrap() = value;
            let error = notification_policy_candidate(&changed).unwrap_err();
            assert_eq!(error.code, expected, "{pointer}");
            assert!(!error.retryable);
        }
    }

    #[test]
    fn mission_control_notification_policy_ignores_unrelated_provider_actions() {
        let mut other_action = notification_policy_frame("mcc.notification-policy");
        other_action["payload"]["actions"][0]["action_id"] =
            MISSION_CONTROL_NAVIGATION_ACTION_ID.into();
        assert!(
            notification_policy_candidate(&other_action)
                .unwrap()
                .is_none()
        );

        let mut other_payload = notification_policy_frame("mcc.notification-policy");
        other_payload["payload"]["type"] = "view_submission".into();
        assert!(
            notification_policy_candidate(&other_payload)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn mission_control_lifecycle_selection_is_typed_opaque_and_installation_bound() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let frame = |team: &str, selection: &str| {
            json!({
                "type": "interactive",
                "envelope_id": "delivery-lifecycle-selection",
                "payload": {
                    "type": "block_actions",
                    "api_app_id": "A123",
                    "team": {"id": team},
                    "user": {"id": "U123"},
                    "container": {"type": "view", "view_id": "V123"},
                    "view": {"type": "home", "id": "V123"},
                    "actions": [{
                        "action_id": MISSION_CONTROL_LIFECYCLE_ACTION_ID,
                        "action_ts": "1700000004.000008",
                        "selected_option": {"value": selection}
                    }]
                }
            })
            .to_string()
        };

        let mut job_ids = Vec::new();
        for (selection, expected) in [
            ("stop|mcc.stop-correlation", HubLifecycleAction::Stop),
            (
                "restart|mcc.restart-correlation",
                HubLifecycleAction::Restart,
            ),
        ] {
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&frame("T123", selection)).unwrap()
            else {
                panic!("expected a lifecycle selection delivery");
            };
            let request = delivery
                .mission_control_lifecycle_control_candidate(&identity, &id("A123"))
                .unwrap()
                .unwrap();
            assert_eq!(request.action, expected);
            assert_eq!(
                request.route_correlation,
                id(selection.split_once('|').unwrap().1)
            );
            assert_eq!(request.owner_user_id, id("U123"));
            assert_eq!(request.provider.tenant_id, id("T123"));
            job_ids.push(request.job_id);
        }
        assert_ne!(job_ids[0], job_ids[1]);

        // Slack sends the button action only after its native confirmation.
        // A dropdown cannot acquire Delete authority by changing its value.
        let mut confirmed: Value =
            serde_json::from_str(&frame("T123", "delete|mcc.delete-correlation")).unwrap();
        confirmed["payload"]["actions"][0] = json!({
            "type": "button",
            "action_id": MISSION_CONTROL_LIFECYCLE_ACTION_ID,
            "action_ts": "1700000004.000008",
            "value": "delete|mcc.delete-correlation",
        });
        let SlackSocketFrame::Delivery(delivery) =
            parse_socket_frame(&confirmed.to_string()).unwrap()
        else {
            panic!("expected a confirmed Delete delivery");
        };
        let request = delivery
            .mission_control_lifecycle_control_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(request.action, HubLifecycleAction::Delete);
        assert_eq!(request.route_correlation, id("mcc.delete-correlation"));
        assert!(!job_ids.contains(&request.job_id));
        confirmed["payload"]["actions"] = json!([]);
        let SlackSocketFrame::Delivery(delivery) =
            parse_socket_frame(&confirmed.to_string()).unwrap()
        else {
            panic!("expected a non-action delivery");
        };
        assert!(
            delivery
                .mission_control_lifecycle_control_candidate(&identity, &id("A123"))
                .unwrap()
                .is_none()
        );

        let SlackSocketFrame::Delivery(crossed) =
            parse_socket_frame(&frame("T999", "stop|mcc.stop-correlation")).unwrap()
        else {
            panic!("expected a crossed lifecycle selection delivery");
        };
        assert_eq!(
            crossed
                .mission_control_lifecycle_control_candidate(&identity, &id("A123"))
                .unwrap_err()
                .code,
            RadioErrorCode::Identity
        );

        for malformed in [
            "stop",
            "purge|mcc.correlation",
            "delete|mcc.delete-correlation",
            "stop|",
            "stop|mcc.one|two",
        ] {
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&frame("T123", malformed)).unwrap()
            else {
                panic!("expected a malformed lifecycle selection delivery");
            };
            assert_eq!(
                delivery
                    .mission_control_lifecycle_control_candidate(&identity, &id("A123"))
                    .unwrap_err()
                    .code,
                RadioErrorCode::Malformed
            );
        }
    }

    #[test]
    fn interactive_route_candidate_contains_no_socket_mode_wire_identity() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let action = json!({
            "type": "interactive",
            "envelope_id": "delivery-action",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_interrupt",
                    "action_ts": "1700000003.000004",
                    "value": "signed-interrupt-correlation-1234"
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(action) = parse_socket_frame(&action).unwrap() else {
            panic!("expected an interaction delivery");
        };
        let candidate = action
            .route_candidate(&identity, &id("A123"))
            .unwrap()
            .unwrap();
        assert_eq!(candidate.owner_user_id, id("U123"));
        assert_eq!(candidate.conversation_id, id("C123"));
        assert_eq!(candidate.provider_thread_id, id("1700000000.000001"));
        assert!(!candidate.is_new_root);
        assert!(candidate.matches(&binding()));
    }

    #[test]
    fn route_extraction_rejects_an_unauthenticated_installation() {
        let text = json!({
            "type": "events_api",
            "envelope_id": "delivery-crossed",
            "payload": {
                "api_app_id": "A999",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000001.000002",
                    "text": "crossed app"
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a crossed delivery");
        };
        let error = delivery
            .route_candidate(
                &super::SlackAuthIdentity {
                    team_id: id("T123"),
                    bot_user_id: id("B123"),
                    bot_id: id("BOT123"),
                },
                &id("A123"),
            )
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::Identity);
    }

    #[test]
    fn attachment_event_becomes_a_durable_intent_without_downloading() {
        let mut event = json!({
            "type": "events_api",
            "envelope_id": "delivery-file-1",
            "payload": {
                "api_app_id": "A123",
                "team_id": "T123",
                "event": {
                    "type": "message",
                    "subtype": "file_share",
                    "user": "U123",
                    "channel": "C123",
                    "thread_ts": "1700000000.000001",
                    "ts": "1700000002.000003",
                    "text": "inspect this",
                    "files": [{
                        "id": "F123",
                        "size": 12,
                        "mimetype": "text/plain",
                        "mode": "hosted",
                        "is_external": false,
                        "url_private_download": "https://files.slack.com/files-pri/T123-F123/content"
                    }]
                }
            }
        });
        for mode in ["hosted", "snippet"] {
            event["payload"]["event"]["files"][0]["mode"] = json!(mode);
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&event.to_string()).unwrap()
            else {
                panic!("expected a delivery");
            };
            assert!(delivery.has_attachments());
            let intent = delivery
                .normalize_attachment_intent(
                    &binding(),
                    &id("B123"),
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                )
                .unwrap();
            assert_eq!(intent.attachments.len(), 1);
            assert_eq!(intent.attachments[0].display_label, "attachment-1");
            assert_eq!(intent.attachments[0].declared_byte_length, 12);
            assert!(
                std::str::from_utf8(intent.provider_payload())
                    .unwrap()
                    .contains("url_private_download")
            );
        }

        for (field, value) in [
            ("mode", json!("external")),
            ("mode", json!("post")),
            ("mode", json!("unknown")),
            ("mode", Value::Null),
            ("is_external", json!(true)),
            ("mimetype", json!("application/x-executable")),
            (
                "url_private_download",
                json!("https://example.com/private-file"),
            ),
        ] {
            let mut invalid_event = event.clone();
            invalid_event["payload"]["event"]["files"][0][field] = value;
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&invalid_event.to_string()).unwrap()
            else {
                panic!("expected a delivery");
            };
            assert!(
                delivery
                    .normalize_attachment_intent(
                        &binding(),
                        &id("B123"),
                        RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                    )
                    .is_err(),
                "invalid attachment field {field} was accepted"
            );
        }

        let control = event
            .to_string()
            .replace("\"type\":\"message\"", "\"type\":\"app_mention\"")
            .replace("inspect this", "<@B123> status");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&control).unwrap() else {
            panic!("expected a delivery");
        };
        let error = match delivery.normalize_attachment_intent(
            &binding(),
            &id("B123"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        ) {
            Ok(_) => panic!("attachment-bearing control was accepted"),
            Err(error) => error,
        };
        assert_eq!(error.code, RadioErrorCode::Malformed);
    }

    #[test]
    fn outbound_text_is_inert_bounded_and_thread_bound() {
        let binding = binding();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-1"),
            id("job-1"),
            Some(id("command-1")),
            id("correlation-1"),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            OutboundPresentation::Status {
                text: BoundedText::new(format!("<@U999> @here {}", "x".repeat(40_000))).unwrap(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0]["channel"], "C123");
        assert_eq!(requests[0]["thread_ts"], "1700000000.000001");
        assert!(
            requests[0]["text"]
                .as_str()
                .unwrap()
                .contains("&lt;@U999&gt;")
        );
        assert!(
            requests[0]["text"]
                .as_str()
                .unwrap()
                .contains("@\u{200b}here")
        );
        assert_eq!(requests[0]["unfurl_links"], false);
        assert_eq!(
            requests[0]["client_msg_id"],
            render_message_requests(&envelope).unwrap()[0]["client_msg_id"]
        );
        assert_ne!(requests[0]["client_msg_id"], requests[1]["client_msg_id"]);
    }

    #[test]
    fn owner_notification_adds_one_provider_authored_mention_only() {
        let binding = binding();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-notification"),
            id("job-notification"),
            Some(id("command-notification")),
            id("correlation-notification"),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            OutboundPresentation::Failure {
                text: BoundedText::new("Failed near <@UOWNER> and @here.").unwrap(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let owner = id("UOWNER");
        let requests =
            render_message_requests_with_owner_notification(&envelope, Some(&owner), None).unwrap();
        assert_eq!(requests.len(), 1);
        let text = requests[0]["text"].as_str().unwrap();
        assert_eq!(text.matches("<@UOWNER>").count(), 1);
        assert!(text.starts_with("<@UOWNER> "));
        assert!(text.contains("&lt;@UOWNER&gt;"));
        assert!(text.contains("@\u{200b}here"));
        assert_eq!(requests[0]["mrkdwn"], true);

        let ordinary = render_message_requests(&envelope).unwrap();
        assert!(!ordinary[0]["text"].as_str().unwrap().contains("<@UOWNER>"));
        assert_eq!(ordinary[0]["mrkdwn"], false);
    }

    fn question_preview_envelope(
        questions: Vec<ProviderInteractiveQuestion>,
    ) -> ProviderOutboundEnvelope {
        let binding = binding();
        ProviderOutboundEnvelope::new(
            id("presentation-question-preview"),
            id("job-question-preview"),
            Some(id("command-question-preview")),
            id("correlation-question-preview"),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: OpaqueRef::new(
                    "signed-question-correlation-1234567890",
                )
                .unwrap(),
                questions,
            },
            NotificationHint::Attention,
        )
        .unwrap()
    }

    fn notification_context_envelope(
        presentation: OutboundPresentation,
        hint: NotificationHint,
    ) -> ProviderOutboundEnvelope {
        let binding = binding();
        let command_id = presentation
            .requires_command_id()
            .then(|| id("command-context"));
        ProviderOutboundEnvelope::new(
            id("presentation-context"),
            id("job-context"),
            command_id,
            id("correlation-context"),
            ProviderConversation::private(
                binding.provider,
                binding.conversation_id,
                binding.provider_thread_id,
            ),
            presentation,
            hint,
        )
        .unwrap()
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: current labels cannot reclassify source.
    fn notification_context_preserves_original_reason_controls_and_recovered_envelope() {
        let text = BoundedText::new("Original <@UOWNER> @here & *body*.").unwrap();
        let correlation = OpaqueRef::new("signed-original-control-1234567890").unwrap();
        let question = ProviderInteractiveQuestion::new(
            id("original-question"),
            text.clone(),
            ProviderQuestionResponseMode::FreeText,
            None,
        )
        .unwrap();
        let presentations = [
            (
                OutboundPresentation::Final {
                    text: text.clone(),
                    attachments: None,
                },
                NotificationHint::Normal,
                Some("Reply ready"),
            ),
            (
                OutboundPresentation::Failure { text: text.clone() },
                NotificationHint::Attention,
                Some("Task failed"),
            ),
            (
                OutboundPresentation::Rejection { text: text.clone() },
                NotificationHint::Attention,
                Some("Request rejected"),
            ),
            (
                OutboundPresentation::Status { text: text.clone() },
                NotificationHint::Attention,
                Some("Needs attention"),
            ),
            (
                OutboundPresentation::InnerApproval {
                    text: text.clone(),
                    interaction_correlation_ref: correlation.clone(),
                },
                NotificationHint::Attention,
                Some("Review needed"),
            ),
            (
                OutboundPresentation::RequestUserInput {
                    interaction_correlation_ref: correlation.clone(),
                    questions: vec![question],
                },
                NotificationHint::Attention,
                Some("Answer needed"),
            ),
            (
                OutboundPresentation::Status { text: text.clone() },
                NotificationHint::Normal,
                None,
            ),
            (
                OutboundPresentation::Receipt { text: text.clone() },
                NotificationHint::None,
                None,
            ),
            (
                OutboundPresentation::Progress { text: text.clone() },
                NotificationHint::Normal,
                None,
            ),
            (
                OutboundPresentation::ActiveTurn {
                    text: text.clone(),
                    steer_interaction_correlation_ref: correlation.clone(),
                    interrupt_interaction_correlation_ref: correlation,
                },
                NotificationHint::None,
                None,
            ),
            (
                OutboundPresentation::ModelCatalog {
                    text,
                    models: vec![ProviderModelOption {
                        model_id: id("context-model"),
                        display_name: BoundedText::new("Context model").unwrap(),
                        efforts: vec![id("medium")],
                        default_effort: None,
                        service_tiers: Vec::new(),
                        default_service_tier: None,
                        is_default: true,
                    }],
                    selected_model_id: None,
                },
                NotificationHint::None,
                None,
            ),
        ];
        let owner = id("UOWNER");
        for (presentation, hint, reason) in presentations {
            let envelope = notification_context_envelope(presentation, hint);
            let durable_bytes = serde_json::to_vec(&envelope).unwrap();
            let recovered = ProviderOutboundEnvelope::from_json(
                &serde_json::from_slice(&durable_bytes).unwrap(),
            )
            .unwrap();
            for notification_owner in [None, Some(&owner)] {
                let original = render_message_requests_with_owner_notification(
                    &envelope,
                    notification_owner,
                    None,
                )
                .unwrap();
                if matches!(
                    envelope.presentation,
                    OutboundPresentation::InnerApproval { .. }
                        | OutboundPresentation::RequestUserInput { .. }
                ) {
                    let visible_mentions = original
                        .iter()
                        .filter_map(|request| request["blocks"].as_array())
                        .flatten()
                        .filter_map(|block| block["elements"].as_array())
                        .flatten()
                        .filter(|element| {
                            element["type"] == "mrkdwn" && element["text"] == "<@UOWNER> "
                        })
                        .count();
                    assert_eq!(visible_mentions, usize::from(notification_owner.is_some()));
                }
                for labels in [
                    ("Current project", "Current objective"),
                    ("Renamed project", "Renamed task"),
                ] {
                    let mut requests = render_message_requests_with_owner_notification(
                        &envelope,
                        notification_owner,
                        Some(labels),
                    )
                    .unwrap();
                    assert_eq!(
                        requests,
                        render_message_requests_with_owner_notification(
                            &recovered,
                            notification_owner,
                            Some(labels),
                        )
                        .unwrap()
                    );
                    if let Some(reason) = reason {
                        let prefix = notification_owner.map_or("", |_| "<@UOWNER> ");
                        let context =
                            format!("Project: {} · Task: {} · {reason}", labels.0, labels.1);
                        let wire = requests[0]["text"].as_str().unwrap();
                        let body = original[0]["text"]
                            .as_str()
                            .unwrap()
                            .strip_prefix(prefix)
                            .unwrap();
                        assert_eq!(wire, format!("{prefix}{context}\n{body}"));
                        assert_eq!(
                            wire.matches("<@UOWNER>").count(),
                            usize::from(notification_owner.is_some())
                        );
                        if let Some(blocks) = requests[0]
                            .get_mut("blocks")
                            .and_then(serde_json::Value::as_array_mut)
                        {
                            let context_block = blocks.remove(0);
                            assert_eq!(context_block["type"], "context");
                            assert_eq!(context_block["elements"][0]["type"], "plain_text");
                            assert_eq!(context_block["elements"][0]["text"], context);
                            assert_eq!(context_block["elements"][0]["emoji"], false);
                        }
                        requests[0]["text"] = original[0]["text"].clone();
                    }
                    // This exact comparison includes every action value, chunk ID,
                    // route, metadata field and pre-existing block, not just text.
                    assert_eq!(requests, original);
                }
            }
            assert_eq!(recovered.content_digest, envelope.content_digest);
            assert_eq!(serde_json::to_vec(&envelope).unwrap(), durable_bytes);
            assert_eq!(serde_json::to_vec(&recovered).unwrap(), durable_bytes);
        }
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: decorate after partitioning source.
    fn notification_context_keeps_source_chunks_and_last_chunk_controls_exact() {
        let envelope = notification_context_envelope(
            OutboundPresentation::InnerApproval {
                text: BoundedText::new("界".repeat(40_000)).unwrap(),
                interaction_correlation_ref: OpaqueRef::new("signed-long-approval-1234567890")
                    .unwrap(),
            },
            NotificationHint::Attention,
        );
        let owner = id("UOWNER");
        let original =
            render_message_requests_with_owner_notification(&envelope, Some(&owner), None).unwrap();
        let mut requests = render_message_requests_with_owner_notification(
            &envelope,
            Some(&owner),
            Some(("Project", "Task")),
        )
        .unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].get("blocks").is_none());
        assert!(requests[1].get("blocks").is_some());
        assert_eq!(requests[1], original[1]);
        let body = original[0]["text"]
            .as_str()
            .unwrap()
            .strip_prefix("<@UOWNER> ")
            .unwrap();
        assert_eq!(
            requests[0]["text"],
            format!("<@UOWNER> Project: Project · Task: Task · Review needed\n{body}")
        );
        requests[0]["text"] = original[0]["text"].clone();
        assert_eq!(requests, original);
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: labels remain bounded inert description.
    fn notification_context_bounds_unicode_and_escapes_labels_once() {
        let envelope = question_preview_envelope(vec![
            ProviderInteractiveQuestion::new(
                id("context-question"),
                BoundedText::new("Original <@UOWNER> & question?").unwrap(),
                ProviderQuestionResponseMode::FreeText,
                None,
            )
            .unwrap(),
        ]);
        let owner = id("UOWNER");
        for (project, task) in [
            (
                format!("{}…", "界".repeat(79)),
                format!("{}…", "🦀".repeat(95)),
            ),
            ("&".repeat(80), "&".repeat(96)),
            (
                "<@UOWNER> @here & < > *project*".to_owned(),
                "<!channel> @everyone `task`".to_owned(),
            ),
        ] {
            let original =
                render_message_requests_with_owner_notification(&envelope, Some(&owner), None)
                    .unwrap();
            let requests = render_message_requests_with_owner_notification(
                &envelope,
                Some(&owner),
                Some((&project, &task)),
            )
            .unwrap();
            let raw = requests[0]["blocks"][0]["elements"][0]["text"]
                .as_str()
                .unwrap();
            assert_eq!(
                raw,
                format!("Project: {project} · Task: {task} · Answer needed")
            );
            assert!(raw.chars().count() < 240);
            let escaped = crate::escape_slack_text(raw);
            assert!(escaped.chars().count() < 1_000);
            let wire = requests[0]["text"].as_str().unwrap();
            let body = original[0]["text"]
                .as_str()
                .unwrap()
                .strip_prefix("<@UOWNER> ")
                .unwrap();
            assert_eq!(wire, format!("<@UOWNER> {escaped}\n{body}"));
            assert_eq!(wire.matches("<@UOWNER>").count(), 1);
            assert!(!wire.contains("<!channel>"));
            assert!(!wire.contains("@here"));
            assert!(!wire.contains("@everyone"));
            assert!(!wire.contains("&amp;lt;"));
            assert_eq!(requests[0]["blocks"][1], original[0]["blocks"][0]);
            assert_eq!(requests[0]["blocks"][2], original[0]["blocks"][1]);
        }
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: overflow leaves context qualification unmet.
    fn notification_context_overflow_preserves_the_existing_delivery() {
        let owner = id("UOWNER");
        let context = "Project: Project · Task: Task · Task failed\n";
        for baseline_count in [
            40_000 - context.chars().count(),
            40_001 - context.chars().count(),
            40_000,
            40_001,
        ] {
            // Escaping, rather than raw source size, brings this single chunk
            // to the exact native boundary (and one scalar beyond it).
            let body = format!(
                "{}{}",
                "&".repeat(300),
                "x".repeat(baseline_count - "<@UOWNER> ".len() - 1_500)
            );
            let envelope = notification_context_envelope(
                OutboundPresentation::Failure {
                    text: BoundedText::new(body).unwrap(),
                },
                NotificationHint::Attention,
            );
            let original =
                render_message_requests_with_owner_notification(&envelope, Some(&owner), None)
                    .unwrap();
            let mut requests = render_message_requests_with_owner_notification(
                &envelope,
                Some(&owner),
                Some(("Project", "Task")),
            )
            .unwrap();
            assert_eq!(original.len(), 1);
            assert_eq!(
                original[0]["text"].as_str().unwrap().chars().count(),
                baseline_count
            );
            if baseline_count + context.chars().count() <= 40_000 {
                assert_eq!(
                    requests[0]["text"].as_str().unwrap().chars().count(),
                    40_000
                );
                assert!(
                    requests[0]["text"]
                        .as_str()
                        .unwrap()
                        .starts_with(&format!("<@UOWNER> {context}"))
                );
                requests[0]["text"] = original[0]["text"].clone();
            }
            assert_eq!(requests, original);
        }
        let envelope = notification_context_envelope(
            OutboundPresentation::InnerApproval {
                text: BoundedText::new("Original approval").unwrap(),
                interaction_correlation_ref: OpaqueRef::new("signed-bounded-approval-1234567890")
                    .unwrap(),
            },
            NotificationHint::Attention,
        );
        let original =
            render_message_requests_with_owner_notification(&envelope, Some(&owner), None).unwrap();
        for (project, task) in [
            ("界".repeat(81), "Task".to_owned()),
            ("Project".to_owned(), "🦀".repeat(97)),
        ] {
            assert_eq!(
                render_message_requests_with_owner_notification(
                    &envelope,
                    Some(&owner),
                    Some((&project, &task)),
                )
                .unwrap(),
                original
            );
        }
        for block_count in [49, 50] {
            let mut request = original[0].clone();
            let blocks = request["blocks"].as_array_mut().unwrap();
            blocks.resize(block_count, json!({
                "type": "context",
                "elements": [{"type": "plain_text", "text": "Existing native context", "emoji": false}]
            }));
            let bounded_request = request.clone();
            super::add_notification_context(
                &mut request,
                &envelope,
                Some("<@UOWNER> "),
                ("Project", "Task"),
            );
            if block_count == 49 {
                let blocks = request["blocks"].as_array_mut().unwrap();
                assert_eq!(blocks.len(), 50);
                blocks.remove(0);
                request["text"] = bounded_request["text"].clone();
            }
            assert_eq!(request, bounded_request);
        }
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: context preserves the body and descriptor.
    fn artifact_notification_context_preserves_body_and_descriptor() {
        let descriptor = crate::OutboundAttachment::new(
            id("context-result"),
            OpaqueRef::new("opaque-context-result-1234567890").unwrap(),
            Digest::of_text("synthetic result"),
            16,
            "result.txt",
        )
        .unwrap();
        let envelope = notification_context_envelope(
            OutboundPresentation::Final {
                text: BoundedText::new("Result available & complete.").unwrap(),
                attachments: Some(vec![descriptor]),
            },
            NotificationHint::Normal,
        );
        let durable_bytes = serde_json::to_vec(&envelope).unwrap();
        let owner = id("UOWNER");
        let original =
            render_message_requests_with_owner_notification(&envelope, Some(&owner), None).unwrap();
        let mut requests = render_message_requests_with_owner_notification(
            &envelope,
            Some(&owner),
            Some(("Project", "Task")),
        )
        .unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0]["blocks"][2],
            json!({
                "type": "markdown", "text": "Result available & complete."
            })
        );
        assert_eq!(
            requests[0]["text"],
            "<@UOWNER> Project: Project · Task: Task · Reply ready\nResult available &amp; complete."
        );
        requests[0]["blocks"].as_array_mut().unwrap().remove(0);
        requests[0]["text"] = original[0]["text"].clone();
        assert_eq!(requests, original);
        assert_eq!(serde_json::to_vec(&envelope).unwrap(), durable_bytes);
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: preserve question reasons and identity.
    fn question_preview_shows_the_reason_and_preserves_one_durable_message() {
        let questions = [
            ProviderInteractiveQuestion::new(
                id("implementation"),
                BoundedText::new("Which implementation should I use?").unwrap(),
                ProviderQuestionResponseMode::SingleChoice,
                Some(vec![
                    BoundedText::new("Minimal").unwrap(),
                    BoundedText::new("Robust").unwrap(),
                ]),
            )
            .unwrap(),
            ProviderInteractiveQuestion::new(
                id("checks"),
                BoundedText::new("Which checks should I run?").unwrap(),
                ProviderQuestionResponseMode::FreeText,
                None,
            )
            .unwrap(),
        ];
        let owner = id("UOWNER");
        for (count, expected_preview) in [
            (1, "Your answer needed: Which implementation should I use?"),
            (
                2,
                "Your answers needed (2 questions). First question: Which implementation should I use?",
            ),
        ] {
            let envelope = question_preview_envelope(questions[..count].to_vec());
            let durable_bytes = serde_json::to_vec(&envelope).unwrap();
            let recovered = ProviderOutboundEnvelope::from_json(
                &serde_json::from_slice(&durable_bytes).unwrap(),
            )
            .unwrap();
            for notification_owner in [None, Some(&owner)] {
                let requests = render_message_requests_with_owner_notification(
                    &envelope,
                    notification_owner,
                    None,
                )
                .unwrap();
                assert_eq!(requests.len(), 1);
                assert_eq!(
                    requests,
                    render_message_requests_with_owner_notification(
                        &recovered,
                        notification_owner,
                        None,
                    )
                    .unwrap(),
                );
                let request = &requests[0];
                let expected_text = if notification_owner.is_some() {
                    format!("<@UOWNER> {expected_preview}")
                } else {
                    expected_preview.to_owned()
                };
                assert_eq!(request["text"], expected_text);
                assert_eq!(request["mrkdwn"], notification_owner.is_some());
                assert_eq!(request["channel"], "C123");
                assert_eq!(request["thread_ts"], "1700000000.000001");
                assert_eq!(request["unfurl_links"], false);
                assert_eq!(request["unfurl_media"], false);
                assert_eq!(request["link_names"], false);
                assert_eq!(request["metadata"]["event_payload"]["attention"], true);
                assert_eq!(
                    request["client_msg_id"],
                    super::deterministic_client_message_id(&envelope.presentation_id, 0),
                );
                assert_eq!(
                    request["client_msg_id"],
                    render_message_requests(&envelope).unwrap()[0]["client_msg_id"],
                );
                assert_eq!(
                    request["blocks"].as_array().unwrap().len(),
                    2 + usize::from(notification_owner.is_some())
                );
                if notification_owner.is_some() {
                    assert_eq!(
                        request["blocks"][2],
                        json!({"type":"context","elements":[{"type":"mrkdwn","text":"<@UOWNER> "}]})
                    );
                }
                assert_eq!(request["blocks"][0]["text"]["type"], "plain_text");
                assert_eq!(request["blocks"][0]["text"]["text"], expected_preview);
                let controls = request["blocks"][1]["elements"].as_array().unwrap();
                assert_eq!(controls.len(), 1);
                assert_eq!(controls[0]["action_id"], "spacesuit_radio_questions");
                let payload: super::SlackQuestionLauncherPayload =
                    serde_json::from_str(controls[0]["value"].as_str().unwrap()).unwrap();
                assert_eq!(
                    payload.correlation,
                    "signed-question-correlation-1234567890"
                );
                assert!(payload.questions.is_empty());
            }
            assert_eq!(recovered.content_digest, envelope.content_digest);
            assert_eq!(serde_json::to_vec(&envelope).unwrap(), durable_bytes);
            assert_eq!(serde_json::to_vec(&recovered).unwrap(), durable_bytes);
        }
    }

    #[test]
    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: bounded text preserves answer authority.
    fn question_preview_bounds_unicode_and_escapes_once_without_shortening_controls() {
        let owner = id("UOWNER");
        for question_text in [
            "界".repeat(1_480),
            "界".repeat(1_481),
            format!("<@UOWNER> @here & < > {} tail", "界&".repeat(790)),
        ] {
            let question = ProviderInteractiveQuestion::new(
                id("question-unicode"),
                BoundedText::new(question_text.clone()).unwrap(),
                ProviderQuestionResponseMode::FreeText,
                None,
            )
            .unwrap();
            let envelope = question_preview_envelope(vec![question.clone()]);
            let full_preview = format!("Your answer needed: {question_text}");
            for notification_owner in [None, Some(&owner)] {
                let requests = render_message_requests_with_owner_notification(
                    &envelope,
                    notification_owner,
                    None,
                )
                .unwrap();
                assert_eq!(requests.len(), 1);
                let request = &requests[0];
                let preview = request["blocks"][0]["text"]["text"].as_str().unwrap();
                assert_eq!(preview.chars().count(), 1_500);
                if full_preview.chars().count() == 1_500 {
                    assert_eq!(preview, full_preview);
                } else {
                    let retained = preview.strip_suffix("… [truncated]").unwrap();
                    assert!(full_preview.starts_with(retained));
                    assert!(retained.chars().count() < full_preview.chars().count());
                }
                let wire_text = request["text"].as_str().unwrap();
                let descriptive_wire_text = if notification_owner.is_some() {
                    assert_eq!(wire_text.matches("<@UOWNER>").count(), 1);
                    wire_text.strip_prefix("<@UOWNER> ").unwrap()
                } else {
                    assert!(!wire_text.contains("<@UOWNER>"));
                    wire_text
                };
                assert_eq!(descriptive_wire_text, crate::escape_slack_text(preview));
                if question_text.starts_with("<@UOWNER>") {
                    assert!(descriptive_wire_text.starts_with(
                        "Your answer needed: &lt;@UOWNER&gt; @\u{200b}here &amp; &lt; &gt; ",
                    ));
                    assert!(!descriptive_wire_text.contains("&amp;lt;"));
                    // Escaping expands wire text; the 1,500-scalar bound is descriptive.
                    assert!(descriptive_wire_text.chars().count() > 1_500);
                }
                assert!(wire_text.chars().count() < super::MAX_SLACK_MESSAGE_CHARACTERS);
                assert_eq!(request["blocks"][0]["text"]["type"], "plain_text");
                let payload: super::SlackQuestionLauncherPayload = serde_json::from_str(
                    request["blocks"][1]["elements"][0]["value"]
                        .as_str()
                        .unwrap(),
                )
                .unwrap();
                assert!(payload.questions.is_empty());
                let modal = render_question_modal_request(
                    "12345.67890.questions",
                    &OpaqueRef::new(payload.correlation).unwrap(),
                    std::slice::from_ref(&question),
                    &id("C123"),
                    &id("1700000000.000001"),
                )
                .unwrap();
                assert_eq!(modal["view"]["blocks"][0]["label"]["text"], question_text);
                assert_eq!(
                    modal["view"]["blocks"][0]["element"]["type"],
                    "plain_text_input"
                );
            }
        }
    }

    fn settings_metadata() -> super::SlackSettingsMetadata {
        super::SlackSettingsMetadata {
            route_correlation: id(&format!("mcc.{}", "a".repeat(79))),
            page: 0,
        }
    }

    fn native_settings_frame(action_id: &str) -> Value {
        let mut frame = notification_policy_frame(&format!("mcc.{}", "b".repeat(79)));
        frame["payload"]["view"] = json!({"id": "V123", "hash": "1700000000.abcd", "type": "modal",
            "callback_id": super::SETTINGS_MODAL_CALLBACK_ID,
            "private_metadata": super::settings_metadata_json(&settings_metadata()).unwrap(),
        });
        frame["payload"]["actions"][0]["action_id"] = action_id.into();
        frame
    }

    fn native_settings_candidate(
        frame: &Value,
    ) -> Result<super::SlackSettingsRequest, crate::RadioError> {
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string()).unwrap()
        else {
            panic!()
        };
        delivery
            .settings_candidate(
                &super::SlackAuthIdentity {
                    team_id: id("T123"),
                    bot_user_id: id("B123"),
                    bot_id: id("BOT123"),
                },
                &id("A123"),
            )?
            .ok_or_else(|| super::interaction_error("Settings request was not recognized"))
    }

    #[test]
    // FR-RADIO-010-CATALOG-CONTROLS / TC-ACC-RADIO-003 / TC-SEC-RADIO-004.
    fn native_settings_authenticates_origin_and_keeps_open_close_read_only() {
        let mut open = notification_policy_frame(&format!(
            "{}|{}",
            super::MISSION_CONTROL_MORE_MODELS,
            settings_metadata().route_correlation
        ));
        open["payload"]["actions"][0]["action_id"] = super::MISSION_CONTROL_MORE_ACTION_ID.into();
        open["payload"]["trigger_id"] = "private-trigger-123".into();
        let request = native_settings_candidate(&open).unwrap();
        assert_eq!(request.metadata.page, 0);
        assert!(
            matches!(&request.action, super::SlackSettingsAction::Open { trigger_id } if trigger_id.as_str() == "private-trigger-123")
        );
        assert!(!format!("{request:?}").contains("private-trigger"));
        for (action_id, expected) in [
            (super::SETTINGS_MODEL_ACTION_ID, crate::ActionKind::SetModel),
            (
                super::SETTINGS_EFFORT_ACTION_ID,
                crate::ActionKind::SetEffort,
            ),
        ] {
            let frame = native_settings_frame(action_id);
            let request = native_settings_candidate(&frame).unwrap();
            assert_eq!(request.provider, binding().provider);
            assert_eq!(request.owner_user_id, id("U123"));
            assert!(
                matches!(request.action, super::SlackSettingsAction::Select { action_kind, .. } if action_kind == expected)
            );
        }
        for (path, value) in [
            ("/payload/team/id", json!("TOTHER")),
            ("/payload/api_app_id", json!("AOTHER")),
            ("/payload/view/type", json!("home")),
            ("/payload/container/type", json!("message")),
            ("/payload/container/view_id", json!("VOTHER")),
            ("/payload/type", json!("view_submission")),
            ("/payload/view/hash", json!("bad\nhash")),
            ("/payload/view/hash", json!("界".repeat(86))),
        ] {
            let mut frame = native_settings_frame(super::SETTINGS_MODEL_ACTION_ID);
            *frame.pointer_mut(path).unwrap() = value;
            assert!(native_settings_candidate(&frame).is_err(), "{path}");
        }
        let mut crossed = native_settings_frame(super::SETTINGS_MODEL_ACTION_ID);
        crossed["payload"]["user"]["id"] = "UOTHER".into();
        assert!(
            native_settings_candidate(&crossed)
                .unwrap()
                .selection_envelope(
                    &binding(),
                    InboundAction::SetModel {
                        model_id: id("model-a")
                    },
                    RadioTimestamp::new("2026-08-24T00:00:00Z").unwrap()
                )
                .is_err()
        );
        let mut close = native_settings_frame(super::SETTINGS_MODEL_ACTION_ID);
        close["payload"]["type"] = "view_closed".into();
        close["payload"].as_object_mut().unwrap().remove("actions");
        close["payload"]
            .as_object_mut()
            .unwrap()
            .remove("container");
        close["payload"]["view"]
            .as_object_mut()
            .unwrap()
            .remove("hash");
        let request = native_settings_candidate(&close).unwrap();
        assert!(
            matches!(&request.action, super::SlackSettingsAction::Close { view_id } if view_id == &id("V123"))
        );
        assert!(
            request
                .selection_envelope(
                    &binding(),
                    InboundAction::SetModel {
                        model_id: id("model-a")
                    },
                    RadioTimestamp::new("2026-08-24T00:00:00Z").unwrap()
                )
                .is_err()
        );
    }

    #[test]
    // TC-SEC-RADIO-004: duplicate identity precedes current view/catalog authority.
    fn native_settings_retries_keep_original_identity_without_retained_view_state() {
        let original = native_settings_frame(super::SETTINGS_MODEL_ACTION_ID);
        let mut retry = original.clone();
        retry["envelope_id"] = "another-delivery".into();
        retry["payload"]["view"]["hash"] = "newer-view-hash".into();
        let mut metadata = settings_metadata();
        metadata.page = 9;
        retry["payload"]["view"]["private_metadata"] =
            super::settings_metadata_json(&metadata).unwrap().into();
        let first = native_settings_candidate(&original).unwrap();
        let second = native_settings_candidate(&retry).unwrap();
        let observed = RadioTimestamp::new("2026-08-24T00:00:00Z").unwrap();
        let resolved = InboundAction::SetModel {
            model_id: id("model-a"),
        };
        let first_envelope = first
            .selection_envelope(&binding(), resolved.clone(), observed.clone())
            .unwrap();
        let second_envelope = second
            .selection_envelope(&binding(), resolved, observed.clone())
            .unwrap();
        assert_ne!(first_envelope.delivery_id, second_envelope.delivery_id);
        assert_eq!(first_envelope.job_id, second_envelope.job_id);
        assert_eq!(first_envelope.message_id, second_envelope.message_id);
        assert_eq!(
            first_envelope.content_digest,
            second_envelope.content_digest
        );
        assert_eq!(
            first_envelope.provider_timestamp,
            second_envelope.provider_timestamp
        );
        assert_eq!(
            first_envelope.action_source,
            ActionSource::HubAuthoredInteraction
        );
        let mut changed = original;
        changed["payload"]["actions"][0]["selected_option"]["value"] =
            format!("mcc.{}", "c".repeat(79)).into();
        let changed = native_settings_candidate(&changed)
            .unwrap()
            .selection_envelope(
                &binding(),
                InboundAction::SetModel {
                    model_id: id("model-b"),
                },
                observed.clone(),
            )
            .unwrap();
        assert_ne!(first_envelope.job_id, changed.job_id);
        assert_ne!(first_envelope.content_digest, changed.content_digest);
        assert!(
            first
                .selection_envelope(
                    &binding(),
                    InboundAction::SetEffort { effort: id("high") },
                    observed
                )
                .is_err()
        );
        assert!(!format!("{first:?}").contains("mcc."));
    }

    #[test]
    // TC-ACC-RADIO-003: actual effort, server order, immediate changes and native bounds.
    fn native_settings_view_uses_actual_effort_and_bounded_ordered_choices() {
        let metadata = settings_metadata();
        let mut models = vec![
            super::SettingsChoice {
                label: "Model B".into(),
                value: id("opaque-model-b"),
                selected: false,
            },
            super::SettingsChoice {
                label: "界".repeat(76),
                value: id("opaque-model-a"),
                selected: true,
            },
        ];
        let efforts = vec![
            super::SettingsChoice {
                label: "Low".into(),
                value: id("opaque-effort-low"),
                selected: false,
            },
            super::SettingsChoice {
                label: "High".into(),
                value: id("opaque-effort-high"),
                selected: true,
            },
        ];
        let render =
            |models: &[super::SettingsChoice], efforts: &[super::SettingsChoice], state| {
                super::render_settings_view(
                    &metadata,
                    &super::SettingsView {
                        current_model: Some("model-a"),
                        current_effort: Some("high"),
                        model_choices: models,
                        effort_choices: efforts,
                        page_count: 10,
                        state,
                        notice: None,
                    },
                )
            };
        let view = render(&models, &efforts, super::SettingsViewState::Ready).unwrap();
        assert_eq!(view["notify_on_close"], true);
        assert_eq!(view["close"]["text"], "Close");
        assert!(view.get("submit").is_none());
        assert!(view["private_metadata"].as_str().unwrap().len() <= 115);
        assert!(
            view["blocks"][0]["text"]["text"]
                .as_str()
                .unwrap()
                .contains("Current reasoning effort: high")
        );
        let selects = view["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|block| block.get("accessory"))
            .collect::<Vec<_>>();
        assert_eq!(selects.len(), 2);
        assert_eq!(selects[0]["options"][0]["value"], "opaque-model-b");
        assert_eq!(selects[0]["options"][1]["value"], "opaque-model-a");
        assert_eq!(
            selects[0]["options"][1]["text"]["text"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            75
        );
        assert_eq!(selects[1]["initial_option"]["value"], "opaque-effort-high");
        assert!(selects.iter().all(|select| select.get("confirm").is_none()));
        assert!(
            view["blocks"].as_array().unwrap().last().unwrap()["elements"]
                .as_array()
                .unwrap()
                .iter()
                .any(
                    |element| element["action_id"] == super::SETTINGS_NEXT_PAGE_ACTION_ID
                        && element["value"] == "1"
                )
        );
        for state in [
            super::SettingsViewState::Loading,
            super::SettingsViewState::Pending,
            super::SettingsViewState::Unavailable,
        ] {
            let view = render(&models, &efforts, state).unwrap();
            assert!(
                view["blocks"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|block| block.get("accessory").is_none())
            );
        }
        let no_efforts = render(&models, &[], super::SettingsViewState::Ready).unwrap();
        assert!(
            no_efforts
                .to_string()
                .contains("Reasoning effort selection is unavailable")
        );
        models = (0..100)
            .map(|index| super::SettingsChoice {
                label: format!("Model {index}"),
                value: id(&format!("opaque-{index}")),
                selected: false,
            })
            .collect();
        assert!(render(&models, &efforts, super::SettingsViewState::Ready).is_ok());
        models.push(super::SettingsChoice {
            label: "Overflow".into(),
            value: id("opaque-overflow"),
            selected: false,
        });
        assert!(render(&models, &efforts, super::SettingsViewState::Ready).is_err());
    }

    #[test]
    // TC-SEC-RADIO-004: closed metadata and native handles have byte bounds.
    fn native_settings_metadata_and_view_responses_reject_crossed_or_unbounded_values() {
        for metadata in [
            json!({"routeCorrelation": settings_metadata().route_correlation, "page": 10}),
            json!({"routeCorrelation": settings_metadata().route_correlation, "page": 0, "extra": 1}),
            json!({"routeCorrelation": "x".repeat(256), "page": 0}),
        ] {
            let mut frame = native_settings_frame(super::SETTINGS_MODEL_ACTION_ID);
            frame["payload"]["view"]["private_metadata"] = metadata.to_string().into();
            assert!(native_settings_candidate(&frame).is_err());
        }
        let response = json!({"view": {"id": "V123", "hash": "界".repeat(85)}});
        let target = super::slack_modal_ref(&response).unwrap();
        assert_eq!(target.hash.len(), 255);
        assert_eq!(
            super::updated_modal_hash(&target, &response).unwrap(),
            target.hash
        );
        for value in [
            json!({"view": {"id": "VOTHER", "hash": "fresh"}}),
            json!({"view": {"id": "V123", "hash": "界".repeat(86)}}),
            json!({"view": {"id": "V".repeat(257), "hash": "fresh"}}),
            json!({"view": {"id": "V123", "hash": ""}}),
            json!({"view": {"id": "V123"}}),
        ] {
            assert!(super::updated_modal_hash(&target, &value).is_err());
        }
    }

    #[test]
    // FR-RADIO-010-CATALOG-CONTROLS / TC-ACC-RADIO-003: complete inert catalog text.
    fn model_catalog_preserves_every_text_chunk_and_points_to_task_settings() {
        let binding = binding();
        let catalog = format!(
            "Current model: model-a.\nModel B\nModel A\n{}",
            "Catalog detail\n".repeat(3_000)
        );
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-models"),
            id("job-models"),
            Some(id("command-models")),
            id("correlation-models"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::ModelCatalog {
                text: BoundedText::new(catalog.clone()).unwrap(),
                models: vec![ProviderModelOption {
                    model_id: id("model-a"),
                    display_name: BoundedText::new("Model A").unwrap(),
                    efforts: vec![id("low"), id("high")],
                    default_effort: Some(id("low")),
                    service_tiers: Vec::new(),
                    default_service_tier: None,
                    is_default: true,
                }],
                selected_model_id: Some(id("model-a")),
            },
            NotificationHint::None,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        let chunks = super::split_chars(&catalog, super::MAX_SLACK_MESSAGE_CHARACTERS);
        assert_eq!(requests.len(), 2);
        assert_eq!(requests.len(), chunks.len());
        for (request, chunk) in requests.iter().zip(&chunks) {
            assert_eq!(request["text"], crate::escape_slack_text(chunk));
            assert_eq!(request["mrkdwn"], false);
        }
        let blocks = requests.last().unwrap()["blocks"].as_array().unwrap();
        let displayed = blocks
            .iter()
            .filter_map(|block| block.pointer("/text/text").and_then(Value::as_str))
            .collect::<String>();
        assert_eq!(displayed, *chunks.last().unwrap());
        assert!(
            blocks
                .iter()
                .all(|block| matches!(block["type"].as_str(), Some("section" | "context")))
        );
        assert!(
            blocks
                .iter()
                .filter_map(|block| block.pointer("/text/text").and_then(Value::as_str))
                .all(|text| text.chars().count() <= super::MAX_SLACK_BLOCK_TEXT_CHARACTERS)
        );
        assert!(
            blocks.last().unwrap()["elements"][0]["text"]
                .as_str()
                .unwrap()
                .contains("Open task Settings from Home")
        );
    }

    #[test]
    fn approval_blocks_are_fixed_and_only_the_bound_owner_response_normalizes() {
        let binding = binding();
        let correlation = OpaqueRef::new("signed-correlation-1234567890").unwrap();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-approval"),
            id("job-approval"),
            Some(id("command-approval")),
            id("correlation-approval"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::InnerApproval {
                interaction_correlation_ref: correlation.clone(),
                text: BoundedText::new("Codex requests a bounded action.").unwrap(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 1);
        assert!(
            requests[0]["metadata"]["event_payload"]
                .get("job_id")
                .is_none()
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["action_id"],
            "spacesuit_radio_approve"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["value"],
            correlation.as_str()
        );

        let text = json!({
            "type": "interactive",
            "envelope_id": "delivery-approval",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_approve",
                    "action_ts": "1700000003.000004",
                    "value": correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&text).unwrap() else {
            panic!("expected a delivery");
        };
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(normalized.message_id.as_str(), "1700000003.000004");
        assert!(matches!(
            normalized.action,
            InboundAction::InnerApprovalResponse {
                decision: ApprovalDecision::ApproveWithinFrozenPlan,
                ..
            }
        ));

        let crossed = text.replace("\"U123\"", "\"U999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed).unwrap() else {
            panic!("expected a delivery");
        };
        assert_eq!(
            delivery
                .normalize_interaction(
                    &binding,
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::ProviderInteraction
        );
    }

    #[test]
    fn question_button_opens_a_bound_modal_and_submission_preserves_exact_answers() {
        let binding = binding();
        let correlation = OpaqueRef::new("signed-question-correlation-1234567890").unwrap();
        let questions = vec![
            ProviderInteractiveQuestion::new(
                id("free-text"),
                BoundedText::new("What should Codex change?").unwrap(),
                ProviderQuestionResponseMode::FreeText,
                None,
            )
            .unwrap(),
            ProviderInteractiveQuestion::new(
                id("single-choice"),
                BoundedText::new("Which implementation?").unwrap(),
                ProviderQuestionResponseMode::SingleChoice,
                Some(vec![
                    BoundedText::new("Minimal").unwrap(),
                    BoundedText::new("Robust").unwrap(),
                ]),
            )
            .unwrap(),
            ProviderInteractiveQuestion::new(
                id("multiple-choice"),
                BoundedText::new("Which checks?").unwrap(),
                ProviderQuestionResponseMode::MultipleChoice,
                Some(vec![
                    BoundedText::new("Format").unwrap(),
                    BoundedText::new("Test").unwrap(),
                    BoundedText::new("Clippy").unwrap(),
                ]),
            )
            .unwrap(),
        ];
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-questions"),
            id("job-questions"),
            Some(id("command-questions")),
            id("correlation-questions"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: correlation.clone(),
                questions: questions.clone(),
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        let action = &requests[0]["blocks"][1]["elements"][0];
        assert_eq!(action["action_id"], "spacesuit_radio_questions");
        let action_value = action["value"].as_str().unwrap();

        let launcher = json!({
            "type": "interactive",
            "envelope_id": "delivery-question-launcher",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "trigger_id": "12345.67890.questions",
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_questions",
                    "action_ts": "1700000003.000004",
                    "value": action_value
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&launcher).unwrap() else {
            panic!("expected a question launcher delivery");
        };
        let (trigger, launched_correlation, launched_questions) =
            delivery.question_modal_request(&binding).unwrap();
        assert_eq!(trigger.as_str(), "12345.67890.questions");
        assert_eq!(launched_correlation, correlation);
        assert!(launched_questions.is_empty());

        // Existing posted controls remain readable after the update. Their
        // embedded text is never used as authority for the retained request.
        let mut saved_launcher: Value = serde_json::from_str(&launcher).unwrap();
        saved_launcher["payload"]["actions"][0]["value"] = json!(
            serde_json::to_string(&super::SlackQuestionLauncherPayload {
                correlation: correlation.as_str().to_owned(),
                questions: questions.clone(),
            })
            .unwrap()
        );
        let SlackSocketFrame::Delivery(saved) =
            parse_socket_frame(&saved_launcher.to_string()).unwrap()
        else {
            panic!("expected a saved question launcher");
        };
        assert_eq!(saved.question_modal_request(&binding).unwrap().2, questions);

        let submission_token = OpaqueRef::new("fresh-question-submission-1234567890").unwrap();
        #[cfg(unix)]
        let modal = {
            let (mut slack, server) = super::project_setup_test_connection(vec![
                (
                    "views.open",
                    json!({"ok":true,"view":{"id":"VQUESTIONS","hash":"first"}}),
                ),
                (
                    "views.update",
                    json!({"ok":true,"view":{"id":"VQUESTIONS","hash":"second"}}),
                ),
            ]);
            let view = slack
                .start_question_view(&id("delivery-launcher"), trigger.as_str())
                .unwrap();
            let form = Some((submission_token.clone(), questions.clone()));
            slack
                .finish_question_view(&view, &binding, Ok(&form))
                .unwrap();
            let mut calls = server.join().unwrap();
            assert_eq!(calls[0]["trigger_id"], trigger.as_str());
            assert!(calls[0]["view"].get("submit").is_none());
            assert_eq!(calls[1]["view_id"], "VQUESTIONS");
            assert_eq!(calls[1]["hash"], "first");
            calls.pop().unwrap()
        };
        #[cfg(not(unix))]
        let modal = render_question_modal_request(
            trigger.as_str(),
            &submission_token,
            &questions,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        assert_eq!(
            modal["view"]["callback_id"],
            "spacesuit_radio_question_modal"
        );
        assert_eq!(modal["view"]["title"]["text"], "Answer questions");
        assert_eq!(
            modal["view"]["blocks"][0]["element"]["type"],
            "plain_text_input"
        );
        assert_eq!(
            modal["view"]["blocks"][1]["element"]["type"],
            "static_select"
        );
        assert_eq!(
            modal["view"]["blocks"][2]["element"]["type"],
            "multi_static_select"
        );
        let private_metadata = modal["view"]["private_metadata"]
            .as_str()
            .unwrap()
            .to_owned();
        let submission = json!({
            "type": "interactive",
            "envelope_id": "delivery-question-submission",
            "payload": {
                "type": "view_submission",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "view": {
                    "id": "VQUESTIONS",
                    "callback_id": "spacesuit_radio_question_modal",
                    "private_metadata": private_metadata,
                    "state": {"values": {
                        "spacesuit_radio_question_0": {
                            "spacesuit_radio_question_answer": {
                                "type": "plain_text_input",
                                "value": "Keep the implementation small."
                            }
                        },
                        "spacesuit_radio_question_1": {
                            "spacesuit_radio_question_answer": {
                                "type": "static_select",
                                "selected_option": {"value": "1"}
                            }
                        },
                        "spacesuit_radio_question_2": {
                            "spacesuit_radio_question_answer": {
                                "type": "multi_static_select",
                                "selected_options": [
                                    {"value": "0"},
                                    {"value": "2"}
                                ]
                            }
                        }
                    }}
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&submission).unwrap() else {
            panic!("expected a question submission delivery");
        };
        let route = delivery
            .route_candidate(
                &super::SlackAuthIdentity {
                    team_id: id("T123"),
                    bot_user_id: id("B123"),
                    bot_id: id("BOT123"),
                },
                &id("A123"),
            )
            .unwrap()
            .unwrap();
        assert!(route.matches(&binding));
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        let InboundAction::RequestUserInputResponse {
            interaction_correlation_ref,
            answers,
        } = normalized.action
        else {
            panic!("expected normalized question answers");
        };
        assert_eq!(interaction_correlation_ref, submission_token);
        assert_eq!(answers.len(), 3);
        assert_eq!(answers[0].question_id, id("free-text"));
        assert_eq!(
            answers[0].values[0].as_str(),
            "Keep the implementation small."
        );
        assert_eq!(answers[1].question_id, id("single-choice"));
        assert_eq!(answers[1].values[0].as_str(), "Robust");
        assert_eq!(answers[2].question_id, id("multiple-choice"));
        assert_eq!(
            answers[2]
                .values
                .iter()
                .map(BoundedText::as_str)
                .collect::<Vec<_>>(),
            vec!["Format", "Clippy"]
        );

        let crossed_owner = launcher.replace("\"U123\"", "\"U999\"");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed_owner).unwrap()
        else {
            panic!("expected a crossed-owner question launcher");
        };
        assert_eq!(
            delivery.question_modal_request(&binding).unwrap_err().code,
            RadioErrorCode::ProviderInteraction
        );

        let crossed_thread = submission.replace("1700000000.000001", "1700000099.000099");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&crossed_thread).unwrap()
        else {
            panic!("expected a crossed-thread question submission");
        };
        assert_eq!(
            delivery
                .normalize_interaction(
                    &binding,
                    RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
                )
                .unwrap_err()
                .code,
            RadioErrorCode::ProviderInteraction
        );
    }

    #[test]
    fn long_question_options_preserve_full_choices_and_disambiguate_menu_labels() {
        let common = "x".repeat(90);
        let originals = [format!("{common} first"), format!("{common} second")];
        let question = ProviderInteractiveQuestion::new(
            id("question-1"),
            BoundedText::new("Pick one").unwrap(),
            ProviderQuestionResponseMode::SingleChoice,
            Some(
                originals
                    .iter()
                    .map(|s| BoundedText::new(s).unwrap())
                    .collect(),
            ),
        )
        .unwrap();
        let view = render_question_modal_request(
            "12345.67890.questions",
            &OpaqueRef::new("signed-question-correlation-1234567890").unwrap(),
            &[question],
            &id("C123"),
            &id("1700000000.000001"),
        )
        .unwrap();
        let blocks = view["view"]["blocks"].as_array().unwrap();
        let choices = blocks.last().unwrap()["element"]["options"]
            .as_array()
            .unwrap();
        for (index, original) in originals.iter().enumerate() {
            assert!(
                blocks[index]["text"]["text"]
                    .as_str()
                    .unwrap()
                    .contains(original)
            );
            let label = choices[index]["text"]["text"].as_str().unwrap();
            assert!(label.starts_with(&format!("Option {}.", index + 1)));
            assert!(label.chars().count() <= super::MAX_SLACK_OPTION_TEXT_CHARACTERS);
        }
        let metadata: super::SlackQuestionModalMetadata =
            serde_json::from_str(view["view"]["private_metadata"].as_str().unwrap()).unwrap();
        assert_eq!(
            super::selected_question_option(&choices[1], &metadata.questions[0])
                .unwrap()
                .as_str(),
            originals[1]
        );
    }

    fn native_choice_question() -> ProviderInteractiveQuestion {
        ProviderInteractiveQuestion::new(
            id("color"),
            BoundedText::new("Which color should the report use?").unwrap(),
            ProviderQuestionResponseMode::SingleChoice,
            Some(vec![
                BoundedText::new("Cobalt").unwrap(),
                BoundedText::new("Amber").unwrap(),
            ]),
        )
        .unwrap()
        .with_choice_details(Some(crate::QuestionChoiceDetails::new(
            true,
            vec![
                Some(
                    BoundedText::new(
                        "A cool blue, suitable for the chart background and headings.",
                    )
                    .unwrap(),
                ),
                Some(
                    BoundedText::new("A warm orange, suitable for highlighting important values.")
                        .unwrap(),
                ),
            ],
        )))
        .unwrap()
    }

    #[test]
    fn native_question_launcher_fits_with_full_descriptions_and_preserves_owner_attention() {
        let mut questions = Vec::new();
        for index in 0..3 {
            let mut question = native_choice_question();
            question.question_id = id(&format!("question-{index}"));
            question
                .choice_details
                .as_mut()
                .unwrap()
                .option_descriptions[0] =
                Some(BoundedText::new("Detailed choice context. ".repeat(100)).unwrap());
            questions.push(question);
        }
        let envelope = notification_context_envelope(
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: OpaqueRef::new("signed-native-question-correlation")
                    .unwrap(),
                questions: questions.clone(),
            },
            NotificationHint::Attention,
        );
        let owner = id("UOWNER");
        for recipient in [None, Some(&owner)] {
            let requests =
                render_message_requests_with_owner_notification(&envelope, recipient, None)
                    .unwrap();
            assert_eq!(requests.len(), 1);
            let request = &requests[0];
            assert_eq!(
                request["text"].as_str().unwrap().starts_with("<@UOWNER>"),
                recipient.is_some()
            );
            let button = &request["blocks"][1]["elements"][0];
            assert_eq!(button["action_id"], super::QUESTION_ACTION_ID);
            let payload = button["value"].as_str().unwrap();
            assert!(payload.chars().count() < super::MAX_SLACK_ACTION_VALUE_CHARACTERS);
            assert_eq!(
                serde_json::from_str::<Value>(payload).unwrap(),
                json!({
                    "correlation":"signed-native-question-correlation"
                })
            );
        }
        let modal = render_question_modal_request(
            "trigger-questions",
            &OpaqueRef::new("signed-native-question-correlation").unwrap(),
            &questions,
            &id("C123"),
            &id("1700000000.000001"),
        )
        .unwrap();
        assert_eq!(modal["view"]["blocks"].as_array().unwrap().len(), 15);
        assert_eq!(
            modal["view"]["blocks"][1]["text"]["text"],
            format!("Cobalt: {}", "Detailed choice context. ".repeat(100))
        );
    }

    #[test]
    fn native_question_modal_preserves_descriptions_and_requires_one_explicit_answer() {
        let question = native_choice_question();
        let binding = binding();
        let correlation = OpaqueRef::new("signed-native-question-correlation-1234").unwrap();
        let modal = render_question_modal_request(
            "trigger-questions",
            &correlation,
            std::slice::from_ref(&question),
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let blocks = modal["view"]["blocks"].as_array().unwrap();
        assert_eq!(blocks[0]["text"]["text"], question.text.as_str());
        assert_eq!(
            blocks[1]["text"]["text"],
            "Cobalt: A cool blue, suitable for the chart background and headings."
        );
        assert_eq!(
            blocks[2]["text"]["text"],
            "Amber: A warm orange, suitable for highlighting important values."
        );
        assert_eq!(blocks[3]["element"]["type"], "static_select");
        assert!(blocks[3]["element"].get("initial_option").is_none());
        assert_eq!(blocks[4]["element"]["type"], "plain_text_input");
        let encoded = modal["view"]["private_metadata"].as_str().unwrap();
        assert!(!encoded.contains("suitable"));
        let metadata: super::SlackQuestionModalMetadata = serde_json::from_str(encoded).unwrap();
        assert!(metadata.questions[0].allow_other);
        for (selected, custom, expected) in [
            (json!({"value":"0"}), Value::Null, Some("Cobalt")),
            (Value::Null, json!("Moonstone"), Some("Moonstone")),
            (Value::Null, Value::Null, None),
            (json!({"value":"0"}), json!("Moonstone"), None),
            (Value::Null, json!("   "), None),
            (json!({"value":"2"}), Value::Null, None),
        ] {
            let payload = json!({"view":{"state":{"values":{
                "spacesuit_radio_question_0":{"spacesuit_radio_question_answer":{"type":"static_select","selected_option":selected}},
                "spacesuit_radio_question_0_other":{"spacesuit_radio_question_answer":{"type":"plain_text_input","value":custom}}
            }}}});
            let answer = super::parse_question_answers(&payload, &metadata.questions);
            if let Some(expected) = expected {
                assert_eq!(answer.unwrap()[0].values[0].as_str(), expected);
            } else {
                assert!(answer.is_err());
            }
        }
    }

    #[test]
    fn native_question_descriptions_obey_modal_and_retained_record_bounds() {
        let mut question = native_choice_question();
        question
            .choice_details
            .as_mut()
            .unwrap()
            .option_descriptions[0] = Some(BoundedText::new("界".repeat(3001)).unwrap());
        let binding = binding();
        let correlation = OpaqueRef::new("signed-native-question-correlation-1234").unwrap();
        super::validate_home_question_modal(
            &correlation,
            &[question.clone()],
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let modal = render_question_modal_request(
            "trigger-questions",
            &correlation,
            &[question.clone()],
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let descriptions = modal["view"]["blocks"].as_array().unwrap()[1..3]
            .iter()
            .map(|block| block["text"]["text"].as_str().unwrap())
            .collect::<String>();
        assert_eq!(descriptions, format!("Cobalt: {}", "界".repeat(3001)));
        assert!(
            modal["view"]["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|block| block.pointer("/text/text").and_then(Value::as_str))
                .all(|text| text.chars().count() <= 3000)
        );
        question
            .choice_details
            .as_mut()
            .unwrap()
            .option_descriptions[0] = Some(BoundedText::new("x".repeat(65536)).unwrap());
        let questions = (0..5)
            .map(|index| {
                let mut value = question.clone();
                value.question_id = id(&format!("question-{index}"));
                value
            })
            .collect::<Vec<_>>();
        assert!(
            super::validate_home_question_modal(
                &correlation,
                &questions,
                &binding.conversation_id,
                &binding.provider_thread_id
            )
            .is_err()
        );
    }

    #[test]
    fn native_question_invalid_submission_keeps_form_open_only_for_its_owner_and_route() {
        let binding = binding();
        let modal = render_question_modal_request(
            "trigger-questions",
            &OpaqueRef::new("signed-native-question-correlation-1234").unwrap(),
            &[native_choice_question()],
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let mut frame = json!({"type":"interactive","envelope_id":"invalid-question-answer","payload":{
            "type":"view_submission","api_app_id":"A123","team":{"id":"T123"},"user":{"id":"U123"},
            "view":{"id":"VQUESTIONS","callback_id":"spacesuit_radio_question_modal","private_metadata":modal["view"]["private_metadata"],"state":{"values":{}}}
        }});
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string()).unwrap()
        else {
            panic!("expected submission")
        };
        assert!(
            delivery
                .normalize_interaction(
                    &binding,
                    RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap()
                )
                .is_err()
        );
        let errors = delivery.question_submission_errors(&binding).unwrap();
        assert_eq!(errors["response_action"], "errors");
        assert!(errors["errors"]["spacesuit_radio_question_0"].is_string());
        frame["payload"]["user"]["id"] = json!("U999");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&frame.to_string()).unwrap()
        else {
            panic!("expected submission")
        };
        assert!(delivery.question_submission_errors(&binding).is_none());
    }

    fn home_pending_launcher(action_id: &str, correlation: &OpaqueRef) -> serde_json::Value {
        json!({"type": "interactive", "envelope_id": "delivery-home-pending", "payload": {
            "type": "block_actions", "api_app_id": "A123", "team": {"id": "T123"},
            "user": {"id": "U123"}, "trigger_id": "12345.67890.pending",
            "container": {"type": "view", "view_id": "VHOME"},
            "view": {"type": "home", "id": "VHOME"},
            "actions": [{"action_id": action_id, "action_ts": "1700000004.000007", "value": correlation.as_str()}],
        }})
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: opening a selected
    // pending request carries its exact authority but cannot dispatch a reply.
    #[test]
    fn mission_control_pending_launchers_require_home_and_exact_identity() {
        let identity = super::SlackAuthIdentity {
            team_id: id("T123"),
            bot_user_id: id("B123"),
            bot_id: id("BOT123"),
        };
        let correlation = OpaqueRef::new("c".repeat(1024)).unwrap();
        for (action_id, kind) in [
            (
                super::MISSION_CONTROL_ANSWER_ACTION_ID,
                crate::state::PendingOwnerRequestKind::Question,
            ),
            (
                super::MISSION_CONTROL_REVIEW_ACTION_ID,
                crate::state::PendingOwnerRequestKind::Approval,
            ),
        ] {
            let frame = home_pending_launcher(action_id, &correlation);
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&frame.to_string()).unwrap()
            else {
                panic!()
            };
            let request = delivery
                .mission_control_agent_control_candidate(&identity, &id("A123"))
                .unwrap()
                .unwrap();
            assert!(request.route_correlation.is_none());
            assert_eq!(
                request.action.pending_owner_interaction(),
                Some((&correlation, kind))
            );
            request.validate_binding(&binding()).unwrap();
            let mut wrong_owner = binding();
            wrong_owner.owner_user_id = id("U999");
            assert!(request.validate_binding(&wrong_owner).is_err());
            assert!(
                request
                    .normalize(
                        &binding(),
                        RadioTimestamp::new("2026-09-06T00:00:00Z").unwrap()
                    )
                    .is_err()
            );

            for (pointer, value) in [
                ("/payload/api_app_id", json!("A999")),
                ("/payload/team/id", json!("T999")),
                ("/payload/container/type", json!("message")),
                ("/payload/view/type", json!("modal")),
                ("/payload/trigger_id", json!("")),
                ("/payload/trigger_id", json!("x".repeat(513))),
                ("/payload/trigger_id", json!("bad\ntrigger")),
                ("/payload/actions/0/value", json!("x".repeat(2001))),
            ] {
                let mut rejected = frame.clone();
                *rejected.pointer_mut(pointer).unwrap() = value;
                let SlackSocketFrame::Delivery(delivery) =
                    parse_socket_frame(&rejected.to_string()).unwrap()
                else {
                    panic!()
                };
                assert!(
                    delivery
                        .mission_control_agent_control_candidate(&identity, &id("A123"))
                        .is_err(),
                    "{pointer}"
                );
            }
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: Home exposes Answer
    // only when the existing modal can preserve the complete pending display.
    #[test]
    fn home_question_modal_preflight_matches_rendering_bounds() {
        let binding = binding();
        let correlation = OpaqueRef::new("signed-question-correlation-1234567890").unwrap();
        let mut question = ProviderInteractiveQuestion::new(
            id("question-1"),
            BoundedText::new("界".repeat(2000)).unwrap(),
            ProviderQuestionResponseMode::SingleChoice,
            Some(vec![BoundedText::new("界".repeat(75)).unwrap()]),
        )
        .unwrap();
        super::validate_home_question_modal(
            &correlation,
            std::slice::from_ref(&question),
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let modal = render_question_modal_request(
            "trigger-123",
            &correlation,
            std::slice::from_ref(&question),
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        assert_eq!(
            modal["view"]["blocks"][0]["label"]["text"],
            question.text.as_str()
        );
        assert_eq!(
            modal["view"]["blocks"][0]["element"]["options"][0]["text"]["text"],
            "界".repeat(75)
        );
        let metadata: super::SlackQuestionModalMetadata =
            serde_json::from_str(modal["view"]["private_metadata"].as_str().unwrap()).unwrap();
        assert_eq!(metadata.correlation, correlation.as_str());
        assert_eq!(metadata.questions[0].question_id, question.question_id);

        for (text_len, option_len) in [(2001, 75), (2000, 76)] {
            question.text = BoundedText::new("界".repeat(text_len)).unwrap();
            question.options = Some(vec![BoundedText::new("界".repeat(option_len)).unwrap()]);
            assert!(
                super::validate_home_question_modal(
                    &correlation,
                    std::slice::from_ref(&question),
                    &binding.conversation_id,
                    &binding.provider_thread_id
                )
                .is_ok()
            );
            assert!(
                render_question_modal_request(
                    "trigger-123",
                    &correlation,
                    std::slice::from_ref(&question),
                    &binding.conversation_id,
                    &binding.provider_thread_id
                )
                .is_ok()
            );
        }
        let questions = (0..3)
            .map(|index| {
                ProviderInteractiveQuestion::new(
                    id(&format!("question-{index}")),
                    BoundedText::new("Choose one").unwrap(),
                    ProviderQuestionResponseMode::SingleChoice,
                    Some(vec![BoundedText::new("x".repeat(75)).unwrap(); 20]),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        assert!(
            super::validate_home_question_modal(
                &correlation,
                &questions,
                &binding.conversation_id,
                &binding.provider_thread_id
            )
            .is_ok()
        );
        assert!(
            render_question_modal_request(
                "trigger-123",
                &correlation,
                &questions,
                &binding.conversation_id,
                &binding.provider_thread_id
            )
            .is_ok()
        );
        let modal = render_question_modal_request(
            "trigger",
            &correlation,
            &questions,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let mut schema: super::SlackQuestionModalMetadata =
            serde_json::from_str(modal["view"]["private_metadata"].as_str().unwrap()).unwrap();
        assert!(schema.choices_digest.is_some());
        let mut altered: super::SlackQuestionModalMetadata =
            serde_json::from_str(modal["view"]["private_metadata"].as_str().unwrap()).unwrap();
        schema.restore_view_choices(&modal["view"]).unwrap();
        assert_eq!(schema.questions[2].options, questions[2].options);
        let mut view = modal["view"].clone();
        view["blocks"][0]["element"]["options"][0]["text"]["text"] = json!("changed");
        assert!(altered.restore_view_choices(&view).is_err());
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: review is inert,
    // preserves the actual normalized text, and submits only an explicit choice.
    #[test]
    fn home_approval_modal_preserves_text_and_requires_bound_explicit_decision() {
        let binding = binding();
        let correlation = OpaqueRef::new("signed-approval-correlation-1234567890").unwrap();
        let prefix = "<@U999> *literal*\n";
        let text = BoundedText::new(format!(
            "{prefix}{}",
            "界".repeat(65_536 - prefix.chars().count())
        ))
        .unwrap();
        super::validate_home_approval_modal(
            &correlation,
            &text,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        let modal = super::render_approval_modal_request(
            "trigger-123",
            &correlation,
            &text,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        assert_eq!(modal["view"]["title"]["text"], "Review request");
        let blocks = modal["view"]["blocks"].as_array().unwrap();
        assert!(blocks.len() <= 100);
        let guidance = blocks
            .iter()
            .find(|block| block["type"] == "context")
            .unwrap();
        assert!(
            guidance["elements"][0]["text"]
                .as_str()
                .unwrap()
                .starts_with("Request text supplied by the agent.")
        );
        let body = blocks
            .iter()
            .filter(|block| block["type"] == "section")
            .map(|block| {
                assert_eq!(block["text"]["type"], "plain_text");
                let value = block["text"]["text"].as_str().unwrap();
                assert!(value.chars().count() <= 3000);
                value
            })
            .collect::<String>();
        assert_eq!(body, text.as_str());
        assert!(
            blocks.last().unwrap()["element"]
                .get("initial_option")
                .is_none()
        );
        let metadata = modal["view"]["private_metadata"].as_str().unwrap();
        let frame = json!({"type": "interactive", "envelope_id": "delivery-home-approval", "payload": {
            "type": "view_submission", "api_app_id": "A123", "team": {"id": "T123"}, "user": {"id": "U123"},
            "view": {"id": "VAPPROVAL", "callback_id": super::APPROVAL_MODAL_CALLBACK_ID, "private_metadata": metadata,
                "state": {"values": {"spacesuit_radio_approval_decision": {"spacesuit_radio_approval_choice": {
                    "type": "radio_buttons", "selected_option": {"value": "approve"},
                }}}},
            },
        }});
        for (value, expected) in [
            ("approve", ApprovalDecision::ApproveWithinFrozenPlan),
            ("deny", ApprovalDecision::Deny),
        ] {
            let mut submission = frame.clone();
            submission["payload"]["view"]["state"]["values"][super::APPROVAL_INPUT_BLOCK_ID]
                [super::APPROVAL_INPUT_ACTION_ID]["selected_option"]["value"] = value.into();
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&submission.to_string()).unwrap()
            else {
                panic!()
            };
            let identity = super::SlackAuthIdentity {
                team_id: id("T123"),
                bot_user_id: id("B123"),
                bot_id: id("BOT123"),
            };
            assert!(
                delivery
                    .route_candidate(&identity, &id("A123"))
                    .unwrap()
                    .unwrap()
                    .matches(&binding)
            );
            let normalized = delivery
                .normalize_interaction(
                    &binding,
                    RadioTimestamp::new("2026-09-06T00:00:00Z").unwrap(),
                )
                .unwrap();
            assert_eq!(
                normalized.action_source,
                ActionSource::HubAuthoredInteraction
            );
            assert!(
                matches!(normalized.action, InboundAction::InnerApprovalResponse { interaction_correlation_ref, decision } if interaction_correlation_ref == correlation && decision == expected)
            );
        }
        for (pointer, value) in [
            ("/payload/api_app_id", json!("A999")),
            ("/payload/team/id", json!("T999")),
            ("/payload/user/id", json!("U999")),
            ("/payload/type", json!("view_closed")),
            (
                "/payload/view/state/values/spacesuit_radio_approval_decision/spacesuit_radio_approval_choice/selected_option",
                serde_json::Value::Null,
            ),
            (
                "/payload/view/state/values/spacesuit_radio_approval_decision/spacesuit_radio_approval_choice/selected_option/value",
                json!("allow-always"),
            ),
        ] {
            let mut submission = frame.clone();
            *submission.pointer_mut(pointer).unwrap() = value;
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&submission.to_string()).unwrap()
            else {
                panic!()
            };
            assert!(
                delivery
                    .normalize_interaction(
                        &binding,
                        RadioTimestamp::new("2026-09-06T00:00:00Z").unwrap()
                    )
                    .is_err(),
                "{pointer}"
            );
        }
        for field in ["conversationId", "providerThreadId"] {
            let mut changed: serde_json::Value = serde_json::from_str(metadata).unwrap();
            changed[field] = "other-route".into();
            let mut submission = frame.clone();
            submission["payload"]["view"]["private_metadata"] = changed.to_string().into();
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&submission.to_string()).unwrap()
            else {
                panic!()
            };
            assert!(
                delivery
                    .normalize_interaction(
                        &binding,
                        RadioTimestamp::new("2026-09-06T00:00:00Z").unwrap()
                    )
                    .is_err()
            );
        }
        let oversized_metadata = OpaqueRef::new("\u{1}".repeat(1024)).unwrap();
        assert!(
            super::validate_home_approval_modal(
                &oversized_metadata,
                &text,
                &binding.conversation_id,
                &binding.provider_thread_id
            )
            .is_err()
        );
        assert!(
            super::render_approval_modal_request(
                "trigger-123",
                &oversized_metadata,
                &text,
                &binding.conversation_id,
                &binding.provider_thread_id
            )
            .is_err()
        );
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: acknowledge each
    // authenticated launcher before the Web API can block or fail.
    #[cfg(unix)]
    #[test]
    fn home_pending_modals_acknowledge_before_http() {
        use std::{
            io::Read,
            net::{TcpListener, TcpStream},
            time::Duration,
        };

        for (action_id, unavailable) in [
            (super::MISSION_CONTROL_ANSWER_ACTION_ID, false),
            (super::MISSION_CONTROL_REVIEW_ACTION_ID, false),
            (super::MISSION_CONTROL_REVIEW_ACTION_ID, true),
            (super::MISSION_CONTROL_MORE_ACTION_ID, false),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (peer, _) = listener.accept().unwrap();
            peer.set_read_timeout(Some(Duration::from_millis(50)))
                .unwrap();
            let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
            proxy.set_nonblocking(true).unwrap();
            let proxy_address = proxy.local_addr().unwrap();
            let observed = std::thread::spawn(move || {
                let deadline = std::time::Instant::now() + Duration::from_secs(2);
                let (mut request, _) = loop {
                    match proxy.accept() {
                        Ok(connection) => break connection,
                        Err(error)
                            if error.kind() == std::io::ErrorKind::WouldBlock
                                && std::time::Instant::now() < deadline =>
                        {
                            std::thread::sleep(Duration::from_millis(5))
                        }
                        Err(error) => {
                            panic!("HTTP request did not reach the loopback proxy: {error}")
                        }
                    }
                };
                // Accepted sockets can inherit the listener's nonblocking mode.
                request.set_nonblocking(false).unwrap();
                request
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                let mut byte = [0];
                request.read_exact(&mut byte).unwrap();
                // The HTTP request is now waiting on this non-forwarding proxy.
                let mut peer = tungstenite::WebSocket::from_raw_socket(
                    peer,
                    tungstenite::protocol::Role::Server,
                    None,
                );
                let acknowledgement = peer.read().unwrap().into_text().unwrap();
                let acknowledgement: serde_json::Value =
                    serde_json::from_str(&acknowledgement).unwrap();
                assert_eq!(
                    acknowledgement,
                    json!({"envelope_id": "delivery-home-pending"})
                );
            });
            let identity = super::SlackAuthIdentity {
                team_id: id("T123"),
                bot_user_id: id("B123"),
                bot_id: id("BOT123"),
            };
            let mut connection = super::SlackConnection::local_test_connection(
                socket,
                proxy_address,
                identity.clone(),
                id("A123"),
            );
            if action_id == super::MISSION_CONTROL_MORE_ACTION_ID {
                let mut frame = notification_policy_frame(&format!(
                    "{}|{}",
                    super::MISSION_CONTROL_MORE_MODELS,
                    settings_metadata().route_correlation
                ));
                frame["envelope_id"] = "delivery-home-pending".into();
                frame["payload"]["actions"][0]["action_id"] = action_id.into();
                frame["payload"]["trigger_id"] = "trigger-settings".into();
                let request = native_settings_candidate(&frame).unwrap();
                assert!(connection.open_settings_loading(&request).is_err());
                observed.join().unwrap();
                continue;
            }
            let correlation = OpaqueRef::new("signed-pending-correlation-1234567890").unwrap();
            let frame = home_pending_launcher(action_id, &correlation);
            let SlackSocketFrame::Delivery(delivery) =
                parse_socket_frame(&frame.to_string()).unwrap()
            else {
                panic!()
            };
            let request = delivery
                .mission_control_agent_control_candidate(&identity, &id("A123"))
                .unwrap()
                .unwrap();
            let result = if unavailable {
                connection.open_mission_control_pending_unavailable(&request, &binding())
            } else if action_id == super::MISSION_CONTROL_ANSWER_ACTION_ID {
                let super::SlackMissionControlAgentAction::OpenQuestion { trigger_id, .. } =
                    &request.action
                else {
                    panic!("expected Home question")
                };
                connection
                    .start_question_view(&request.delivery_id, trigger_id.as_str())
                    .map(|_| ())
            } else {
                connection.open_mission_control_approval(
                    &request,
                    &binding(),
                    &BoundedText::new("Run the requested command?").unwrap(),
                )
            };
            assert!(result.is_err());
            observed.join().unwrap();
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: a display that expires
    // after Home rendering produces visible guidance without an owner response.
    #[test]
    fn home_unavailable_modal_cannot_submit_an_owner_response() {
        let modal = super::render_pending_unavailable_modal_request("trigger-123").unwrap();
        let view = &modal["view"];
        assert!(view.get("submit").is_none());
        assert!(view.get("private_metadata").is_none());
        assert!(view.get("callback_id").is_none());
        assert_eq!(view["blocks"][0]["text"]["type"], "plain_text");
        assert!(
            view["blocks"][0]["text"]["text"]
                .as_str()
                .unwrap()
                .contains("Open the task conversation")
        );
        assert!(super::render_pending_unavailable_modal_request("bad\ntrigger").is_err());
    }

    #[test]
    fn active_turn_controls_are_fixed_and_normalize_only_their_signed_correlations() {
        let binding = binding();
        let steer_correlation = OpaqueRef::new("signed-steer-correlation-1234567890").unwrap();
        let interrupt_correlation =
            OpaqueRef::new("signed-interrupt-correlation-1234567890").unwrap();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-active"),
            id("job-active"),
            Some(id("command-active")),
            id("correlation-active"),
            ProviderConversation::private(
                binding.provider.clone(),
                binding.conversation_id.clone(),
                binding.provider_thread_id.clone(),
            ),
            OutboundPresentation::ActiveTurn {
                text: BoundedText::new("Working...").unwrap(),
                steer_interaction_correlation_ref: steer_correlation.clone(),
                interrupt_interaction_correlation_ref: interrupt_correlation.clone(),
            },
            NotificationHint::None,
        )
        .unwrap();
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["action_id"],
            "spacesuit_radio_steer"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][0]["value"],
            steer_correlation.as_str()
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][1]["action_id"],
            "spacesuit_radio_interrupt"
        );
        assert_eq!(
            requests[0]["blocks"][1]["elements"][1]["value"],
            interrupt_correlation.as_str()
        );

        let interrupt = json!({
            "type": "interactive",
            "envelope_id": "delivery-interrupt",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_interrupt",
                    "action_ts": "1700000003.000004",
                    "value": interrupt_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&interrupt).unwrap() else {
            panic!("expected an interrupt delivery");
        };
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            )
            .unwrap();
        assert_eq!(normalized.message_id.as_str(), "1700000003.000004");
        let replay = interrupt
            .replace("delivery-interrupt", "delivery-interrupt-replay")
            .replace("1700000003.000004", "1700000004.000005");
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&replay).unwrap() else {
            panic!("expected an interrupt replay delivery");
        };
        let replay_normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
            )
            .unwrap();
        assert_eq!(replay_normalized.message_id.as_str(), "1700000004.000005");
        assert_ne!(replay_normalized.message_id, normalized.message_id);
        assert_ne!(replay_normalized.job_id, normalized.job_id);
        assert!(matches!(
            normalized.action,
            InboundAction::Interrupt {
                interaction_correlation_ref: Some(correlation)
            } if correlation == interrupt_correlation
        ));

        let launcher = json!({
            "type": "interactive",
            "envelope_id": "delivery-steer-launcher",
            "payload": {
                "type": "block_actions",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "trigger_id": "12345.67890.steer",
                "container": {
                    "channel_id": "C123",
                    "message_ts": "1700000002.000003"
                },
                "message": {"thread_ts": "1700000000.000001"},
                "actions": [{
                    "action_id": "spacesuit_radio_steer",
                    "action_ts": "1700000003.000005",
                    "value": steer_correlation.as_str()
                }]
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&launcher).unwrap() else {
            panic!("expected a steer launcher delivery");
        };
        let (trigger, correlation) = delivery.steer_modal_request(&binding).unwrap();
        assert_eq!(trigger.as_str(), "12345.67890.steer");
        assert_eq!(correlation, steer_correlation);
        let modal = render_steer_modal_request(
            trigger.as_str(),
            &correlation,
            &binding.conversation_id,
            &binding.provider_thread_id,
        )
        .unwrap();
        assert_eq!(modal["view"]["callback_id"], "spacesuit_radio_steer_modal");
        assert_eq!(modal["view"]["title"]["text"], "Steer agent");
        let private_metadata = modal["view"]["private_metadata"]
            .as_str()
            .unwrap()
            .to_owned();
        let route_metadata: super::SlackSteerModalMetadata =
            serde_json::from_str(&private_metadata).unwrap();
        assert_eq!(route_metadata.correlation, correlation.as_str());
        assert_eq!(route_metadata.conversation_id, binding.conversation_id);
        assert_eq!(
            route_metadata.provider_thread_id,
            binding.provider_thread_id
        );
        assert_eq!(
            modal["view"]["blocks"][0]["element"]["action_id"],
            "spacesuit_radio_steer_text"
        );

        let submission = json!({
            "type": "interactive",
            "envelope_id": "delivery-steer-submission",
            "payload": {
                "type": "view_submission",
                "api_app_id": "A123",
                "team": {"id": "T123"},
                "user": {"id": "U123"},
                "view": {
                    "id": "V123",
                    "callback_id": "spacesuit_radio_steer_modal",
                    "private_metadata": private_metadata,
                    "state": {"values": {
                        "spacesuit_radio_steer_input": {
                            "spacesuit_radio_steer_text": {
                                "type": "plain_text_input",
                                "value": "Focus on the failing test."
                            }
                        }
                    }}
                }
            }
        })
        .to_string();
        let SlackSocketFrame::Delivery(delivery) = parse_socket_frame(&submission).unwrap() else {
            panic!("expected a steer submission delivery");
        };
        let submission_route = delivery
            .route_candidate(
                &super::SlackAuthIdentity {
                    team_id: id("T123"),
                    bot_user_id: id("B123"),
                    bot_id: id("BOT123"),
                },
                &id("A123"),
            )
            .unwrap()
            .unwrap();
        assert!(submission_route.matches(&binding));
        let normalized = delivery
            .normalize_interaction(
                &binding,
                RadioTimestamp::new("2026-08-23T18:00:01Z").unwrap(),
            )
            .unwrap();
        assert!(matches!(
            normalized.action,
            InboundAction::Steer {
                text,
                interaction_correlation_ref: Some(correlation)
            } if text.as_str() == "Focus on the failing test." && correlation == steer_correlation
        ));
    }

    #[test]
    fn credentials_never_render_their_secret_values() {
        let credentials = SlackCredentials::new(
            ["xapp", "test-placeholder"].join("-"),
            ["xoxb", "test-placeholder"].join("-"),
        )
        .unwrap();
        let rendered = format!("{credentials:?}");
        assert!(rendered.contains("[REDACTED]"));
        assert!(!rendered.contains("1234567890123456"));
    }

    #[test]
    fn provider_scope_metadata_requires_exact_well_formed_set_equality() {
        let scopes = parse_scope_header(
            "groups:history,groups:read,groups:write,app_mentions:read,chat:write,files:read,files:write",
        )
        .unwrap();
        ensure_scope_equality(&scopes, &crate::BOT_TOKEN_SCOPES).unwrap();
        assert!(parse_scope_header("").is_err());
        assert!(parse_scope_header("chat:write,chat:write").is_err());
        assert!(parse_scope_header("chat:write,admin").is_ok());
        assert!(ensure_scope_equality(&scopes, &["chat:write"]).is_err());
    }

    #[test]
    fn bounded_history_normalization_requires_anchor_and_preserves_provider_order() {
        let messages = vec![
            json!({
                "type": "message",
                "user": "B123",
                "bot_id": "BOT123",
                "text": "binding root",
                "ts": "1700000000.000001"
            }),
            json!({
                "type": "message",
                "user": "U123",
                "text": "first owner prompt",
                "thread_ts": "1700000000.000001",
                "ts": "1700000001.000002"
            }),
            json!({
                "type": "message",
                "user": "U999",
                "text": "not the owner",
                "thread_ts": "1700000000.000001",
                "ts": "1700000002.000003"
            }),
            json!({
                "type": "message",
                "user": "U123",
                "text": "second owner prompt",
                "thread_ts": "1700000000.000001",
                "ts": "1700000003.000004"
            }),
            json!({
                "type": "message",
                "subtype": "file_share",
                "user": "U123",
                "text": "owner attachment",
                "thread_ts": "1700000000.000001",
                "ts": "1700000004.000005",
                "files": [{
                    "id": "F123",
                    "size": 12,
                    "mimetype": "text/plain",
                    "mode": "snippet",
                    "is_external": false,
                    "url_private_download": "https://files.slack.com/files-pri/T123-F123/content"
                }]
            }),
        ];
        let ProviderReconciliation::Complete { items, watermark } = normalize_history_messages(
            messages,
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            false,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap() else {
            panic!("contiguous history was reported as a gap");
        };
        assert_eq!(items.len(), 3);
        let ProviderHistoryItem::Delivery(first) = &items[0] else {
            panic!("first history item was not a message");
        };
        let ProviderHistoryItem::Delivery(second) = &items[1] else {
            panic!("second history item was not a message");
        };
        let ProviderHistoryItem::AttachmentIntent(attachment) = &items[2] else {
            panic!("third history item was not an attachment");
        };
        assert_eq!(first.message_id, id("1700000001.000002"));
        assert_eq!(second.message_id, id("1700000003.000004"));
        assert_eq!(attachment.message_id, id("1700000004.000005"));
        assert_eq!(watermark.unwrap().message_id, id("1700000004.000005"));
    }

    #[cfg(unix)]
    #[test]
    fn history_recovery_accepts_a_repeated_parent_in_addition_to_each_full_page() {
        let route = binding();
        let root = route.provider_thread_id.as_str();
        let ts = |index: usize| format!("1700000000.{index:06}");
        let limit = super::SLACK_HISTORY_PAGE_LIMIT;
        let mut responses = Vec::new();
        for page in 0..2 {
            let mut messages = vec![json!({"type":"message", "ts":root, "user":"U123",
                "text":"parent", "reply_count":limit * (page + 1)})];
            for i in 0..limit {
                let index = 2 + page * (limit - 1) + i;
                let user = if i + 1 == limit { "U123" } else { "UOTHER" };
                messages.push(json!({"type":"message", "ts":ts(index), "thread_ts":root,
                    "user":user, "text":"first line\nsecond line"}));
            }
            let next = if page == 0 { "next" } else { "" };
            responses.push((
                "conversations.replies",
                json!({"ok":true, "messages":messages,
                "response_metadata":{"next_cursor":next}, "has_more":page == 0}),
            ));
        }
        let (mut connection, server) = super::project_setup_test_connection(responses);
        let anchor = id(&ts(2));
        let watermark =
            crate::ProviderWatermark::new(anchor.clone(), super::slack_timestamp(&anchor).unwrap());
        let mut walk = super::SlackHistoryWalk::default();
        let page = connection
            .reconcile_history_page(
                &route,
                Some(&watermark),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                &RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                None,
                &mut walk,
            )
            .unwrap();
        let ProviderReconciliation::More {
            mut items,
            watermark: first,
        } = page
        else {
            panic!("expected a durable continuation")
        };
        let result = connection
            .reconcile_history_page(
                &route,
                first.as_ref(),
                RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                &RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                None,
                &mut walk,
            )
            .unwrap();
        let ProviderReconciliation::Complete {
            items: rest,
            watermark,
        } = result
        else {
            panic!("expected contiguous history")
        };
        items.extend(rest);
        let ids: Vec<_> = items
            .iter()
            .map(|item| match item {
                ProviderHistoryItem::Delivery(envelope) => envelope.message_id.as_str(),
                _ => panic!("expected ordinary thread text"),
            })
            .collect();
        assert_eq!(ids, [ts(limit + 1), ts(2 * limit)]);
        assert_eq!(watermark.unwrap().message_id, id(&ts(2 * limit)));
        let requests = server.join().unwrap();
        assert_eq!(requests[0]["oldest"], ts(2));
        assert_eq!(requests[1]["oldest"], ts(limit + 1));
    }

    #[cfg(unix)]
    #[test]
    fn bounded_history_recovers_the_earliest_prefix_when_slack_returns_newer_replies_first() {
        let route = binding();
        let root = route.provider_thread_id.as_str();
        let stamp = |n: u32| format!("1700000000.{n:06}");
        let parent =
            json!({"type":"message","ts":root,"user":"UBOT","bot_id":"B123","text":"root"});
        let page = |indices: &[u32], more| {
            let mut rows = vec![parent.clone()];
            rows.extend(indices.iter().map(|n| {
                json!({"type":"message", "thread_ts":root,
                "user":"U123","ts":stamp(*n),"text":format!("reply {n}")})
            }));
            (
                "conversations.replies",
                json!({"ok":true, "messages":rows, "has_more":more}),
            )
        };
        let (mut connection, wire) = super::project_setup_test_connection(vec![
            page(&[3, 4, 5], true),
            page(&[2, 3], false),
            page(&[3, 4, 5], false),
        ]);
        let at = |n| super::slack_timestamp(&id(&stamp(n))).unwrap();
        let mut checkpoint = Some(crate::ProviderWatermark::new(id(&stamp(2)), at(2)));
        let mut walk = Default::default();
        let mut seen = vec![];
        for _ in 0..3 {
            let result = connection
                .reconcile_history_page(&route, checkpoint.as_ref(), at(9), &at(9), None, &mut walk)
                .unwrap();
            let (items, watermark) = match result {
                ProviderReconciliation::More { items, watermark }
                | ProviderReconciliation::Complete { items, watermark } => (items, watermark),
                ProviderReconciliation::Gap => panic!("retained anchor must be recovered"),
            };
            checkpoint = watermark.or(checkpoint);
            for item in items {
                let ProviderHistoryItem::Delivery(input) = item else {
                    panic!("expected text")
                };
                seen.push(input.message_id);
            }
        }
        assert_eq!(seen, [id(&stamp(3)), id(&stamp(4)), id(&stamp(5))]);
        let calls = wire.join().unwrap();
        for (call, (lower, upper)) in calls.iter().zip([(2, 9), (2, 3), (3, 9)]) {
            assert_eq!(call["oldest"], stamp(lower));
            assert_eq!(call["latest"], stamp(upper));
        }
    }

    #[cfg(unix)]
    #[test]
    fn history_page_allowance_is_only_for_the_exact_parent_once() {
        let route = binding();
        let reply = json!({"type":"message","ts":"1700000001.000001",
            "thread_ts":route.provider_thread_id,"user":"U123","text":"reply"});
        let parent = json!({"type":"message","ts":route.provider_thread_id,"text":"parent"});
        let full = vec![reply.clone(); super::SLACK_HISTORY_PAGE_LIMIT];
        for messages in [
            [full.as_slice(), std::slice::from_ref(&reply)].concat(),
            [&[parent.clone(), parent.clone()][..], &full].concat(),
            [&[parent][..], &full, &[reply]].concat(),
        ] {
            let (mut connection, server) = super::project_setup_test_connection(vec![(
                "conversations.replies",
                json!({"ok":true, "messages":messages}),
            )]);
            assert!(
                connection
                    .reconcile_history_page(
                        &route,
                        None,
                        RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                        &RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
                        None,
                        &mut Default::default()
                    )
                    .is_err()
            );
            server.join().unwrap();
        }
    }

    #[test]
    fn history_replays_an_owner_root_only_without_a_prior_watermark() {
        let messages = vec![
            json!({
                "type": "message",
                "user": "U123",
                "text": "owner root",
                "ts": "1700000000.000001"
            }),
            json!({
                "type": "message",
                "user": "U123",
                "text": "owner reply",
                "thread_ts": "1700000000.000001",
                "ts": "1700000001.000002"
            }),
        ];
        let received_at = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap();

        let ProviderReconciliation::Complete { items, .. } = normalize_history_messages(
            messages.clone(),
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            true,
            received_at.clone(),
        )
        .unwrap() else {
            panic!("initial history was reported as a gap");
        };
        assert_eq!(items.len(), 2);
        let ProviderHistoryItem::Delivery(root) = &items[0] else {
            panic!("owner root was not replayed");
        };
        assert_eq!(root.message_id, id("1700000000.000001"));

        let ProviderReconciliation::Complete { items, .. } = normalize_history_messages(
            messages,
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            false,
            received_at,
        )
        .unwrap() else {
            panic!("watermarked history was reported as a gap");
        };
        assert_eq!(items.len(), 1);
        let ProviderHistoryItem::Delivery(reply) = &items[0] else {
            panic!("owner reply was not replayed");
        };
        assert_eq!(reply.message_id, id("1700000001.000002"));
    }

    #[test]
    fn missing_or_conflicting_history_anchor_is_a_closed_gap() {
        let missing = normalize_history_messages(
            vec![json!({
                "type": "message",
                "user": "U123",
                "text": "later",
                "thread_ts": "1700000000.000001",
                "ts": "1700000001.000002"
            })],
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            false,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(missing, ProviderReconciliation::Gap));

        let conflicting = normalize_history_messages(
            vec![
                json!({"type":"message","user":"B123","bot_id":"BOT123","text":"a","ts":"1700000000.000001"}),
                json!({"type":"message","user":"B123","bot_id":"BOT123","text":"b","ts":"1700000000.000001"}),
            ],
            &binding(),
            &id("B123"),
            &id("1700000000.000001"),
            false,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap();
        assert!(matches!(conflicting, ProviderReconciliation::Gap));
    }

    #[test]
    // FR-RADIO-002-SLACK-SOCKET / TC-ACC-RADIO-001: Slack receives exact source under the native/literal policy.
    fn final_text_uses_native_markdown_or_labeled_literal_source_parts() {
        let ordinary = "# Heading\n\n- First\n- Second\n\n```rust\n  let value = `code`;\n```\n\n| Name | Value |\n| --- | --- |\n| A | 1 |\n\n[Link](https://example.com/a?x=1&y=2) @here 🚀";
        for (source, native_parts) in [
            (ordinary.to_owned(), vec![true]),
            (
                "Encoded &lt;!here&gt; &#60;!here&gt; &lt;@U123&gt; :smile:".to_owned(),
                vec![true],
            ),
            ("Prose <@U123> & :smile:".to_owned(), vec![false]),
            ("Inline `<!here>` code.".to_owned(), vec![false]),
            (
                "```rust\n  let value = \"<!here>\";\n```".to_owned(),
                vec![false],
            ),
            (r"Escaped \<!here> and \<@U123>.".to_owned(), vec![false]),
            (
                format!("{}<!here>{}", "x".repeat(6_000), "y".repeat(5_993)),
                vec![false],
            ),
            (
                format!("{}<!here>tail", "x".repeat(11_998)),
                vec![false, true],
            ),
            (
                format!("{}<!here>tail", "x".repeat(11_999)),
                vec![true, true],
            ),
            (
                format!("{}<@U123>tail", "x".repeat(11_999)),
                vec![true, true],
            ),
            (
                format!("{}<!here>tail", "x".repeat(12_000)),
                vec![true, false],
            ),
        ] {
            let envelope = notification_context_envelope(
                OutboundPresentation::Final {
                    text: BoundedText::new(source.clone()).unwrap(),
                    attachments: None,
                },
                NotificationHint::Normal,
            );
            let requests = render_message_requests(&envelope).unwrap();
            assert_eq!(requests.len(), native_parts.len());
            let mut reconstructed = String::new();
            for (request, native) in requests.iter().zip(native_parts) {
                let blocks = request["blocks"].as_array().unwrap();
                let mut part = String::new();
                if native {
                    assert_eq!(blocks.len(), 1);
                    assert_eq!(blocks[0]["type"], "markdown");
                    part.push_str(blocks[0]["text"].as_str().unwrap());
                } else {
                    assert_eq!(
                        blocks[0],
                        json!({
                            "type": "context", "elements": [{"type": "plain_text",
                            "text": "Original text (shown literally)", "emoji": false}]
                        })
                    );
                    assert!((2..=5).contains(&blocks.len()));
                    for block in &blocks[1..] {
                        assert_eq!(block["type"], "section");
                        assert_eq!(block["text"]["type"], "plain_text");
                        assert_eq!(block["text"]["emoji"], false);
                        let text = block["text"]["text"].as_str().unwrap();
                        assert!(text.chars().count() <= 3_000);
                        part.push_str(text);
                    }
                }
                assert_eq!(request["text"], super::escape_slack_text(&part));
                assert_eq!(request["parse"], "none");
                reconstructed.push_str(&part);
            }
            assert_eq!(reconstructed, source);
        }
    }

    #[test]
    // TC-ACC-RADIO-001: delimiter preferences preserve whitespace and never reconstruct syntax.
    fn final_text_splits_at_nearby_source_boundaries_without_trimming() {
        for (source, first_characters) in [
            (
                format!(
                    "{}\n\n{}\n{} {}",
                    "x".repeat(9_000),
                    "y".repeat(500),
                    "z".repeat(500),
                    "w".repeat(3_000)
                ),
                9_002,
            ),
            (
                format!("{}\r\n\r\n{}", "x".repeat(9_000), "y".repeat(4_000)),
                9_004,
            ),
            (
                format!("{}\r\n{}", "x".repeat(9_000), "y".repeat(4_000)),
                9_002,
            ),
            (format!("{} \t{}", "x".repeat(11_997), "tail"), 11_999),
            (format!("\n\n{}", "x".repeat(12_001)), 12_000),
            (
                format!("{}\n\n{}", "🚀".repeat(5_000), "x".repeat(8_000)),
                12_000,
            ),
            ("🚀".repeat(12_001), 12_000),
            (
                format!("{} {}", "&".repeat(7_747), "&".repeat(1_000)),
                7_748,
            ),
        ] {
            let parts = super::split_final_text(&source);
            assert!(parts.len() > 1);
            assert_eq!(parts[0].chars().count(), first_characters);
            assert_eq!(parts.concat(), source);
            assert!(parts.iter().all(|part| !part.is_empty()
                && part.chars().count() <= 12_000
                && super::escape_slack_text(part).chars().count() <= 38_740));
        }
    }

    #[test]
    // FR-RADIO-002-SLACK-SOCKET / TC-ACC-RADIO-001: bound the actual escaped wire text.
    fn final_text_parts_preserve_source_and_fit_with_maximum_notification_context() {
        let owner = id(&"U".repeat(256));
        let project = "&".repeat(80);
        let task = "&".repeat(96);
        let context = super::escape_slack_text(&format!(
            "Project: {project} · Task: {task} · Reply ready\n"
        ));
        for unit in [
            "&",
            "🚀",
            "&<> @channel @here @everyone 🚀\n",
            "🚀 <!here> <@U123> & :smile:\n",
        ] {
            let source = unit.chars().cycle().take(65_536).collect::<String>();
            let parts = super::split_final_text(&source);
            assert_eq!(parts.concat(), source);
            let envelope = notification_context_envelope(
                OutboundPresentation::Final {
                    text: BoundedText::new(source.clone()).unwrap(),
                    attachments: None,
                },
                NotificationHint::Normal,
            );
            let requests = render_message_requests_with_owner_notification(
                &envelope,
                Some(&owner),
                Some((&project, &task)),
            )
            .unwrap();
            assert_eq!(requests.len(), parts.len());
            for (index, (request, source_part)) in requests.iter().zip(&parts).enumerate() {
                let wire = request["text"].as_str().unwrap();
                let escaped_source = super::escape_slack_text(source_part);
                assert!(source_part.chars().count() <= 12_000);
                assert!(escaped_source.chars().count() <= 38_740);
                assert!(wire.chars().count() <= 40_000);
                let prefix = if index == 0 {
                    format!("<@{owner}> {context}")
                } else {
                    String::new()
                };
                assert_eq!(wire, format!("{prefix}{escaped_source}"));
                assert_eq!(request["channel"], "C123");
                assert_eq!(request["thread_ts"], "1700000000.000001");
                assert_eq!(request["unfurl_links"], false);
                assert_eq!(request["unfurl_media"], false);
                assert_eq!(request["link_names"], false);
                assert_eq!(request["parse"], "none");
                let blocks = request["blocks"].as_array().unwrap();
                assert!(blocks.len() <= 7);
                if source_part.contains("<@") || source_part.contains("<!") {
                    let literal = blocks
                        .iter()
                        .filter(|block| block["type"] == "section")
                        .map(|block| {
                            let text = block["text"]["text"].as_str().unwrap();
                            assert!(text.chars().count() <= 3_000);
                            text
                        })
                        .collect::<String>();
                    assert_eq!(literal, *source_part);
                } else {
                    assert_eq!(
                        blocks.last().unwrap(),
                        &json!({"type": "markdown", "text": source_part})
                    );
                }
            }
        }
        // Exercise a cut at every position within each escaped broadcast spelling.
        for mention in ["@channel", "@here", "@everyone"] {
            for remaining in 0..=mention.len() + 1 {
                let source = format!("{}{mention}tail", "x".repeat(12_000 - remaining));
                let parts = super::split_final_text(&source);
                assert_eq!(parts.concat(), source);
                assert!(
                    parts
                        .iter()
                        .all(|part| { super::escape_slack_text(part).chars().count() <= 38_740 })
                );
            }
        }
    }

    #[test]
    // TC-ACC-RADIO-001 / TC-ACC-RADIO-003: current notification facts cannot repartition a retry.
    fn final_text_retry_parts_survive_notification_changes_and_envelope_recovery() {
        let envelope = notification_context_envelope(
            OutboundPresentation::Final {
                text: BoundedText::new("&<>🚀 @channel @here @everyone ".repeat(1_800)).unwrap(),
                attachments: None,
            },
            NotificationHint::Normal,
        );
        let durable = serde_json::to_vec(&envelope).unwrap();
        let recovered =
            ProviderOutboundEnvelope::from_json(&serde_json::from_slice(&durable).unwrap())
                .unwrap();
        let baseline = render_message_requests(&envelope).unwrap();
        assert!(baseline.len() > 1);
        let owner = id("UOWNER");
        let maximum_owner = id(&"U".repeat(256));
        let maximum_project = "&".repeat(80);
        let maximum_task = "<".repeat(96);
        for notification_owner in [None, Some(&owner), Some(&maximum_owner)] {
            for context in [
                None,
                Some(("Current project", "Current task")),
                Some((maximum_project.as_str(), maximum_task.as_str())),
            ] {
                let mut requests = render_message_requests_with_owner_notification(
                    &envelope,
                    notification_owner,
                    context,
                )
                .unwrap();
                assert_eq!(
                    requests,
                    render_message_requests_with_owner_notification(
                        &recovered,
                        notification_owner,
                        context,
                    )
                    .unwrap()
                );
                let owner_prefix =
                    notification_owner.map_or_else(String::new, |owner| format!("<@{owner}> "));
                let context_prefix = context.map_or_else(String::new, |(project, task)| {
                    super::escape_slack_text(&format!(
                        "Project: {project} · Task: {task} · Reply ready\n"
                    ))
                });
                assert_eq!(
                    requests[0]["text"],
                    format!(
                        "{owner_prefix}{context_prefix}{}",
                        baseline[0]["text"].as_str().unwrap()
                    )
                );
                requests[0]["text"] = baseline[0]["text"].clone();
                requests[0]["mrkdwn"] = baseline[0]["mrkdwn"].clone();
                let blocks = requests[0]["blocks"].as_array_mut().unwrap();
                if let Some((project, task)) = context {
                    assert_eq!(
                        blocks.remove(0),
                        json!({
                            "type": "context",
                            "elements": [{"type": "plain_text", "text": format!("Project: {project} · Task: {task} · Reply ready"), "emoji": false}]
                        })
                    );
                }
                if notification_owner.is_some() {
                    assert_eq!(
                        blocks.remove(0),
                        json!({
                            "type": "context", "elements": [{"type": "mrkdwn", "text": owner_prefix}]
                        })
                    );
                }
                assert_eq!(requests, baseline);
            }
        }
        assert_eq!(serde_json::to_vec(&envelope).unwrap(), durable);
    }

    #[test]
    // TC-ACC-RADIO-001: Final part IDs bind source bytes and the complete ordered partition.
    fn final_text_part_ids_bind_source_and_partition_with_a_separate_domain() {
        let presentation = id("final-identity");
        let source = "a🚀éz";
        let parts = [&source[..1], &source[1..5], &source[5..]];
        let partition = super::final_text_partition_digest(source, &parts);
        let first = super::final_text_client_message_id(&presentation, &partition, 0, 1);
        let later_boundary_changed = [&source[..1], &source[1..7], &source[7..]];
        let changed_partition = super::final_text_partition_digest(source, &later_boundary_changed);
        assert_ne!(
            first,
            super::final_text_client_message_id(&presentation, &changed_partition, 0, 1)
        );
        let changed_source = "a🚀éq";
        let changed_parts = [
            &changed_source[..1],
            &changed_source[1..5],
            &changed_source[5..],
        ];
        let changed_digest = super::final_text_partition_digest(changed_source, &changed_parts);
        assert_ne!(
            first,
            super::final_text_client_message_id(&presentation, &changed_digest, 0, 1)
        );
        assert_ne!(
            first,
            super::final_text_client_message_id(&presentation, &partition, 1, 5)
        );
        let envelope = notification_context_envelope(
            OutboundPresentation::Progress {
                text: BoundedText::new(source).unwrap(),
            },
            NotificationHint::Normal,
        );
        assert_eq!(
            render_message_requests(&envelope).unwrap()[0]["client_msg_id"],
            super::deterministic_client_message_id(&envelope.presentation_id, 0)
        );
        assert_ne!(
            first,
            super::deterministic_client_message_id(&presentation, 0)
        );
        let golden_partition = super::final_text_partition_digest("abcdef", &["ab", "cdef"]);
        assert_eq!(
            super::final_text_client_message_id(&presentation, &golden_partition, 0, 2),
            "7b0b5fad-5de8-5e70-a8dc-4c7d2f29dfa2"
        );
    }

    #[test]
    // FR-RADIO-006-DELIVERY / TC-ACC-RADIO-001: files follow every reply part.
    fn final_reply_delivery_waits_for_all_bodies_and_files() {
        let (conversation, requests, artifacts) = reply_delivery_fixture();
        let calls = std::cell::RefCell::new(Vec::new());
        let message = super::post_reply_parts(
            &conversation,
            requests.clone(),
            &artifacts,
            |method, body| {
                calls.borrow_mut().push((method, body.clone()));
                Ok(json!({"ok": true, "ts": if body["client_msg_id"] == requests[0]["client_msg_id"] {
                    "1700000000.000002"
                } else { "1700000000.000003" }}))
            },
            |artifact| {
                calls.borrow_mut().push(("upload", json!(artifact.descriptor.display_name)));
                Ok(id(&format!("uploaded-{}", artifact.descriptor.attachment_id)))
            },
        )
        .unwrap();
        assert_eq!(message, id("1700000000.000002"));
        let calls = calls.into_inner();
        assert_eq!(calls[0], ("chat.postMessage", requests[0].clone()));
        assert_eq!(calls[1], ("chat.postMessage", requests[1].clone()));
        assert_eq!(calls[2], ("upload", json!("first.txt")));
        assert_eq!(calls[3], ("upload", json!("second.txt")));
        assert_eq!(
            calls[4],
            (
                "files.completeUploadExternal",
                json!({
                    "channel_id": "C123", "thread_ts": "1700000000.000001",
                    "files": [{"id": "uploaded-file-1", "title": "first.txt"},
                              {"id": "uploaded-file-2", "title": "second.txt"}]
                })
            )
        );
        assert_eq!(calls.len(), 5);
    }

    #[test]
    // TC-ACC-RADIO-001: a partial attempt cannot confirm completion or change retry bodies.
    fn final_reply_delivery_retries_after_partial_body_and_file_failures() {
        let (conversation, requests, artifacts) = reply_delivery_fixture();
        for failed_call in 0..5 {
            for attempt in 0..2 {
                let calls = std::cell::RefCell::new(Vec::new());
                let record = |method, body| {
                    let mut calls = calls.borrow_mut();
                    calls.push((method, body));
                    if attempt == 0 && calls.len() == failed_call + 1 {
                        Err(super::provider_error(
                            RadioErrorCode::ProviderUnavailable,
                            true,
                            "Synthetic delivery failure",
                        ))
                    } else {
                        Ok(())
                    }
                };
                let result = super::post_reply_parts(
                    &conversation,
                    requests.clone(),
                    &artifacts,
                    |method, body| {
                        record(method, body.clone())?;
                        Ok(
                            json!({"ok": true, "ts": if body["client_msg_id"] == requests[0]["client_msg_id"] {
                            "1700000000.000002"
                        } else { "1700000000.000003" }}),
                        )
                    },
                    |artifact| {
                        let file_id = id(&format!(
                            "attempt-{attempt}-{}",
                            artifact.descriptor.attachment_id
                        ));
                        record(
                            "upload",
                            json!({"id": file_id, "title": artifact.descriptor.display_name}),
                        )?;
                        Ok(file_id)
                    },
                );
                let calls = calls.into_inner();
                let order = [
                    "chat.postMessage",
                    "chat.postMessage",
                    "upload",
                    "upload",
                    "files.completeUploadExternal",
                ];
                assert_eq!(
                    calls.iter().map(|(method, _)| *method).collect::<Vec<_>>(),
                    order[..calls.len()]
                );
                for index in 0..calls.len().min(2) {
                    assert_eq!(calls[index].1, requests[index]);
                }
                if let Some((_, completion)) = calls.get(4) {
                    assert_eq!(
                        *completion,
                        json!({
                            "channel_id": "C123", "thread_ts": "1700000000.000001",
                            "files": [{"id": format!("attempt-{attempt}-file-1"), "title": "first.txt"},
                                      {"id": format!("attempt-{attempt}-file-2"), "title": "second.txt"}]
                        })
                    );
                    assert!(completion.get("initial_comment").is_none());
                }
                if attempt == 0 {
                    let error = result.unwrap_err();
                    assert_eq!(error.code, RadioErrorCode::ProviderUnavailable);
                    assert_eq!(calls.len(), failed_call + 1);
                } else {
                    assert_eq!(result.unwrap(), id("1700000000.000002"));
                    assert_eq!(calls.len(), 5);
                }
            }
        }
    }

    fn reply_delivery_fixture() -> (
        ProviderConversation,
        Vec<serde_json::Value>,
        Vec<super::ResultArtifactSource>,
    ) {
        let artifacts: Vec<_> = [("file-1", "first.txt"), ("file-2", "second.txt")]
            .into_iter()
            .map(|(attachment_id, name)| super::ResultArtifactSource {
                descriptor: crate::OutboundAttachment::new(
                    id(attachment_id),
                    OpaqueRef::new("opaque-test-result-1234567890").unwrap(),
                    Digest::of_text("result"),
                    6,
                    name,
                )
                .unwrap(),
                host_path: std::path::PathBuf::from(name),
            })
            .collect();
        let envelope = notification_context_envelope(
            OutboundPresentation::Final {
                text: BoundedText::new("x".repeat(super::MAX_SLACK_MARKDOWN_BLOCK_CHARACTERS + 1))
                    .unwrap(),
                attachments: Some(
                    artifacts
                        .iter()
                        .map(|artifact| artifact.descriptor.clone())
                        .collect(),
                ),
            },
            NotificationHint::Normal,
        );
        let requests = render_message_requests(&envelope).unwrap();
        assert_eq!(requests.len(), 2);
        (envelope.conversation, requests, artifacts)
    }

    #[test]
    // TC-ACC-RADIO-001: a posted but truncated reply is not complete delivery.
    fn final_reply_delivery_rejects_truncation_warnings_without_leaking_response_text() {
        for warning in [
            json!({"warning": "message_truncated"}),
            json!({"response_metadata": {"warnings": ["other_warning", "message_truncated"]}}),
        ] {
            let mut response = json!({"ok": true, "ts": "1700000000.000002",
                "message": {"text": "private response text"}});
            response
                .as_object_mut()
                .unwrap()
                .extend(warning.as_object().unwrap().clone());
            let error = validate_api_response("chat.postMessage", response, None).unwrap_err();
            assert_eq!(error.code, RadioErrorCode::ProviderDelivery);
            assert!(!error.retryable);
            assert!(!error.to_string().contains("private response text"));
        }
        let response = json!({"ok": true, "ts": "1700000000.000002",
            "warning": "other_warning", "response_metadata": {"warnings": ["other_warning"]}});
        assert_eq!(
            validate_api_response("chat.postMessage", response.clone(), None).unwrap(),
            response
        );
        let error = validate_api_response(
            "chat.postMessage",
            json!({"ok": false, "error": "invalid_auth", "warning": "message_truncated"}),
            None,
        )
        .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderUnauthorized);
    }

    #[test]
    fn history_access_loss_is_distinct_from_missing_history() {
        for (code, expected) in [
            ("missing_scope", RadioErrorCode::ProviderUnauthorized),
            ("not_in_channel", RadioErrorCode::ProviderUnauthorized),
            ("thread_not_found", RadioErrorCode::ProviderGap),
        ] {
            let error = validate_history_api_response(json!({"ok": false, "error": code}), None)
                .unwrap_err();
            assert_eq!(error.code, expected);
            assert!(!error.retryable);
        }
    }

    #[test]
    fn retry_after_is_bounded_and_preserved_on_rate_limits() {
        assert_eq!(parse_retry_after_seconds(None).unwrap(), None);
        assert_eq!(parse_retry_after_seconds(Some("1")).unwrap(), Some(1));
        assert_eq!(parse_retry_after_seconds(Some("3600")).unwrap(), Some(3600));
        assert_eq!(
            super::parse_retry_after_with_limit(Some("7200"), 86_400).unwrap(),
            Some(7200)
        );
        assert!(super::parse_retry_after_with_limit(Some("86401"), 86_400).is_err());
        for invalid in ["0", "3601", "later", " 5"] {
            let error = parse_retry_after_seconds(Some(invalid)).unwrap_err();
            assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
            assert!(!error.retryable);
        }

        let error = validate_http_status_code(429, Some(17)).unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
        assert!(error.retryable);
        assert_eq!(error.retry_after_seconds(), Some(17));

        let error = validate_api_response(
            "chat.postMessage",
            json!({"ok": false, "error": "ratelimited"}),
            Some(23),
        )
        .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::ProviderRateLimit);
        assert_eq!(error.retry_after_seconds(), Some(23));
    }

    #[test]
    fn http_statuses_keep_retryability_typed() {
        validate_http_status_code(200, None).unwrap();
        let unauthorized = validate_http_status_code(401, None).unwrap_err();
        assert_eq!(unauthorized.code, RadioErrorCode::ProviderUnauthorized);
        assert!(!unauthorized.retryable);
        let unavailable = validate_http_status_code(503, None).unwrap_err();
        assert_eq!(unavailable.code, RadioErrorCode::ProviderUnavailable);
        assert!(unavailable.retryable);
    }
    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003: original content survives native splitting.
    #[test]
    fn conversation_message_rendering_preserves_text_speaker_and_stable_parts() {
        for (role, label) in [
            (crate::ConversationRole::User, "You"),
            (crate::ConversationRole::Assistant, "Codex"),
        ] {
            for source in [
                "## Original\n\n```rust\nlet x = 1;\n```\nΩ".to_owned(),
                "<@U123> <!here> literal".to_owned(),
                "Ω".repeat(32_000),
            ] {
                let envelope = notification_context_envelope(
                    OutboundPresentation::ConversationMessage {
                        message_id: RadioId::new("native-message-source").unwrap(),
                        sequence: 1,
                        role,
                        final_response: role == crate::ConversationRole::Assistant,
                        text: BoundedText::new(source.clone()).unwrap(),
                    },
                    NotificationHint::None,
                );
                let requests = render_message_requests(&envelope).unwrap();
                assert_eq!(requests, render_message_requests(&envelope).unwrap());
                let mut text = String::new();
                for request in requests {
                    assert_eq!(request["blocks"][0]["elements"][0]["text"], label);
                    assert_eq!(request["link_names"], false);
                    for block in request["blocks"].as_array().unwrap() {
                        match block["type"].as_str() {
                            Some("markdown") => text.push_str(block["text"].as_str().unwrap()),
                            Some("section") => {
                                text.push_str(block["text"]["text"].as_str().unwrap())
                            }
                            _ => {}
                        }
                    }
                }
                assert_eq!(text, source);
                assert!(
                    ProviderOutboundEnvelope::from_json(&serde_json::to_value(envelope).unwrap())
                        .is_ok()
                );
            }
        }
    }
}
