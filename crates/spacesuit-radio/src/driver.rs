use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io::{Read, Write},
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use jiff::Timestamp;
use serde_json::{Value, json};
use spacesuit_agent_session::AgentSessionIdentity;
use spacesuit_core::codex::{RemoteSetup, RemoteSetupRequest, RemoteSetupStep, RemoteSetupUpdate};
use spacesuit_core::configuration::{Digest, StatuslineConfiguration};

use crate::{
    AcceptedDriverCompatibility, ApprovalDecision, BoundedText, CollectedResultFile,
    DriverAttachmentInput, DriverBinding, DriverCommand, DriverCommandEnvelope, DriverControlState,
    DriverEvent, DriverEventEnvelope, DriverModelOption, DriverModelServiceTier,
    DriverOperationState, DriverPreflightErrorCode, DriverPreflightRejection, DriverQuestionAnswer,
    DriverRouteBinding, DriverSelectionKind, DriverServerRequestState, DriverTerminalErrorCode,
    DriverTerminalOutcome, DriverThreadOperation, DriverThreadRecord, DriverThreadState,
    EnvironmentAppServerPoll, EnvironmentSession, InteractiveQuestion, MediaClass, OpaqueRef,
    OutboundAttachment, QuestionChoiceDetails, QuestionResponseMode, RadioError, RadioErrorCode,
    RadioId, RadioTimestamp, RequestUserInputCapability, ResultArtifactSource, TurnTarget,
    result::ResultStaging,
};

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_BACKGROUND_FRAMES_PER_POLL: usize = 64;
const BACKGROUND_FRAME_TIME_SLICE: Duration = Duration::from_millis(20);
const ENVIRONMENT_ATTACHMENT_ROOT: &str = "/run/spacesuit/radio/inbox/";
const MAX_STATUSLINE_ITEMS: usize = 32;
const MAX_STATUS_VALUE_CHARACTERS: usize = 128;
const MAX_MISSION_CONTROL_PLAN_STEPS: usize = 64;
const MAX_MISSION_CONTROL_SUMMARY_CHARACTERS: usize = 320;
const MAX_PENDING_DISPLAYS: usize = 8;
const MAX_PENDING_DISPLAY_BYTES: usize = 262_144;
const MAX_HUB_PENDING_DISPLAY_BYTES: usize = 16_777_216;
const PENDING_DISPLAY_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[path = "driver_async_questions.rs"]
pub(crate) mod async_questions;
#[path = "driver_collaboration.rs"]
pub(crate) mod collaboration;
#[path = "driver_conversation.rs"]
mod conversation;
#[path = "driver_history.rs"]
mod history;

pub(crate) struct PendingDisplayBudget {
    bytes: AtomicUsize,
}

impl PendingDisplayBudget {
    #[cfg(any(unix, test))]
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            bytes: AtomicUsize::new(0),
        })
    }
}

#[derive(Default)]
struct PendingDisplayUsage {
    entries: usize,
    bytes: usize,
}

struct PendingDisplayLease {
    hub: Arc<PendingDisplayBudget>,
    driver: Arc<Mutex<PendingDisplayUsage>>,
    bytes: usize,
}

impl Drop for PendingDisplayLease {
    fn drop(&mut self) {
        let mut usage = self
            .driver
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        usage.entries -= 1;
        usage.bytes -= self.bytes;
        self.hub.bytes.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

pub(crate) struct RetainedPendingRequestDisplay {
    pub(crate) text: BoundedText,
    expires_at: Instant,
    _lease: PendingDisplayLease,
}

#[cfg(any(unix, test))]
fn question_preview(text: &BoundedText) -> String {
    let mut chars = text.as_str().chars();
    let mut preview: String = chars.by_ref().take(240).collect();
    if chars.next().is_some() {
        preview.pop();
        preview.push('…');
    }
    preview
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DriverMissionControlState {
    Working,
    Idle,
    Waiting,
    Failed,
    ReplyReady,
    Completed,
}

#[cfg(unix)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DriverMissionControlSnapshot {
    pub title: Option<String>,
    pub objective: Option<String>,
    pub state: DriverMissionControlState,
    pub awaiting_input: bool,
    pub awaiting_approval: bool,
    pub current_step: Option<String>,
    pub blocker: Option<String>,
    pub latest: Option<String>,
    pub next_step: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub updated_at: Option<RadioTimestamp>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ObservedGoalStatus {
    Active,
    Paused,
    Blocked,
    UsageLimited,
    BudgetLimited,
    Complete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ObservedPlanStepStatus {
    Pending,
    InProgress,
    Completed,
}

#[cfg_attr(not(unix), allow(dead_code))]
#[derive(Clone, Debug)]
struct ObservedPlanStep {
    step: String,
    status: ObservedPlanStepStatus,
}

/// Bounded, non-secret status information read from the running app-server.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DriverStatusHandshake {
    statusline_items: Option<Vec<String>>,
    model: Option<String>,
    reasoning_effort: Option<String>,
    approval_policy: Option<String>,
    sandbox_mode: Option<String>,
    codex_release: String,
}

impl DriverStatusHandshake {
    fn from_config_read(result: &Value, codex_release: String) -> Result<Self, RadioError> {
        let config = result
            .get("config")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverIncompatible,
                    false,
                    "app-server config handshake is malformed",
                )
            })?;
        let statusline_items = match config.get("tui") {
            None | Some(Value::Null) => None,
            Some(Value::Object(tui)) => match tui.get("status_line") {
                None | Some(Value::Null) => None,
                Some(Value::Array(items)) => Some(parse_statusline_items(items)?),
                Some(_) => {
                    return Err(driver_error(
                        RadioErrorCode::DriverIncompatible,
                        false,
                        "app-server statusline handshake is malformed",
                    ));
                }
            },
            Some(_) => {
                return Err(driver_error(
                    RadioErrorCode::DriverIncompatible,
                    false,
                    "app-server TUI configuration is malformed",
                ));
            }
        };
        Ok(Self {
            statusline_items,
            model: optional_status_text(config.get("model"))?,
            reasoning_effort: optional_status_text(config.get("model_reasoning_effort"))?,
            approval_policy: approval_policy_text(config.get("approval_policy"))?,
            sandbox_mode: optional_status_text(config.get("sandbox_mode"))?,
            codex_release,
        })
    }

    /// Render the effective Slack statusline. An explicit Slack selection wins;
    /// otherwise the container's effective Codex selection is used.
    pub fn render_statusline(
        &self,
        slack_override: Option<&StatuslineConfiguration>,
    ) -> Result<Option<BoundedText>, RadioError> {
        if slack_override.is_some_and(|selection| !selection.enabled) {
            return Ok(None);
        }
        let items = slack_override
            .and_then(|selection| selection.items.as_deref())
            .or(self.statusline_items.as_deref());
        let Some(items) = items else {
            return Ok(None);
        };
        validate_statusline_item_text(items)?;
        let mut values = Vec::new();
        for item in items {
            let value = match item.as_str() {
                "model" | "model-name" => self.model.clone(),
                "model-with-reasoning" => match (&self.model, &self.reasoning_effort) {
                    (Some(model), Some(effort)) => Some(format!("{model} {effort}")),
                    (Some(model), None) => Some(model.clone()),
                    (None, Some(effort)) => Some(effort.clone()),
                    (None, None) => None,
                },
                "reasoning" => self.reasoning_effort.clone(),
                "current-dir" | "project" | "project-root" => Some("/workspace".to_owned()),
                "permissions" => self
                    .sandbox_mode
                    .as_ref()
                    .map(|mode| format!("sandbox:{mode}")),
                "approval-mode" => self
                    .approval_policy
                    .as_ref()
                    .map(|policy| format!("approval:{policy}")),
                "codex-version" => Some(format!("Codex {}", self.codex_release)),
                _ => None,
            };
            if let Some(value) = value
                && !values.contains(&value)
            {
                values.push(value);
            }
        }
        if values.is_empty() {
            Ok(None)
        } else {
            BoundedText::new(values.join(" · ")).map(Some)
        }
    }
}

fn optional_status_text(value: Option<&Value>) -> Result<Option<String>, RadioError> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let value = value.as_str().ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server status handshake value is malformed",
        )
    })?;
    if value.is_empty()
        || value.chars().count() > MAX_STATUS_VALUE_CHARACTERS
        || value.chars().any(char::is_control)
    {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server status handshake value is outside its bound",
        ));
    }
    Ok(Some(value.to_owned()))
}

fn approval_policy_text(value: Option<&Value>) -> Result<Option<String>, RadioError> {
    match value {
        Some(Value::Object(_)) => bounded_status_json(value, "approval policy").map(Some),
        _ => optional_status_text(value),
    }
}

fn configured_permission_profile(config: &Value) -> Result<Option<String>, RadioError> {
    if let Some(profile) = optional_status_text(config.pointer("/config/default_permissions"))? {
        return Ok(Some(profile));
    }
    Ok(
        match config
            .pointer("/config/sandbox_mode")
            .and_then(Value::as_str)
        {
            Some("danger-full-access") => Some(":danger-full-access".to_owned()),
            Some("read-only") => Some(":read-only".to_owned()),
            Some("workspace-write") => Some(":workspace".to_owned()),
            _ => None,
        },
    )
}

fn bounded_status_string(value: Option<&Value>, field: &'static str) -> Result<String, RadioError> {
    let value = value.and_then(Value::as_str).ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            match field {
                "thread cwd" => "thread response omitted its working directory",
                _ => "thread response omitted its approval policy",
            },
        )
    })?;
    if value.is_empty() || value.chars().count() > 4096 || value.chars().any(char::is_control) {
        return Err(driver_error(
            RadioErrorCode::DriverSession,
            false,
            "thread status value is outside its bound",
        ));
    }
    Ok(value.to_owned())
}

fn bounded_status_json(value: Option<&Value>, _field: &'static str) -> Result<String, RadioError> {
    let value = value.ok_or_else(|| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "thread response omitted its sandbox policy",
        )
    })?;
    let encoded = serde_json::to_string(value).map_err(|_| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "thread sandbox policy could not be represented",
        )
    })?;
    if encoded.len() > 4096 {
        return Err(driver_error(
            RadioErrorCode::DriverSession,
            false,
            "thread sandbox policy exceeds its bound",
        ));
    }
    Ok(encoded)
}

fn format_token_usage(value: &Value) -> Result<String, RadioError> {
    let total = value
        .get("total")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "token-usage notification omitted its total breakdown",
            )
        })?;
    let number = |field: &'static str| -> Result<u64, RadioError> {
        total.get(field).and_then(Value::as_u64).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "token-usage notification contains a malformed count",
            )
        })
    };
    let context = match value.get("modelContextWindow") {
        None | Some(Value::Null) => "unknown".to_owned(),
        Some(value) => value
            .as_u64()
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "token-usage notification contains a malformed context window",
                )
            })?
            .to_string(),
    };
    Ok(format!(
        "{} total ({} input, {} cached, {} output, {} reasoning); context {}",
        number("totalTokens")?,
        number("inputTokens")?,
        number("cachedInputTokens")?,
        number("outputTokens")?,
        number("reasoningOutputTokens")?,
        context,
    ))
}

fn format_rate_limits(value: &Value) -> Result<String, RadioError> {
    let limits = value
        .get("rateLimits")
        .and_then(Value::as_object)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "rate-limit response omitted its snapshot",
            )
        })?;
    let mut rendered = Vec::new();
    for (name, label) in [("primary", "primary"), ("secondary", "secondary")] {
        let Some(window) = limits.get(name).filter(|value| !value.is_null()) else {
            continue;
        };
        let window = window.as_object().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "rate-limit window is malformed",
            )
        })?;
        let used = window
            .get("usedPercent")
            .and_then(Value::as_number)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "rate-limit window omitted its usage",
                )
            })?;
        let duration = window
            .get("windowDurationMins")
            .filter(|value| !value.is_null())
            .and_then(Value::as_u64)
            .map_or_else(|| "unknown".to_owned(), |value| format!("{value}m"));
        let reset = window
            .get("resetsAt")
            .filter(|value| !value.is_null())
            .and_then(Value::as_u64)
            .map_or_else(|| "unknown".to_owned(), |value| value.to_string());
        rendered.push(format!("{label} {}% used/{duration}, resets {reset}", used));
    }
    if rendered.is_empty() {
        Ok("unavailable".to_owned())
    } else {
        Ok(rendered.join("; "))
    }
}

fn canonical_selection_id(value: &str) -> Result<RadioId, RadioError> {
    RadioId::new(value.to_owned()).map_err(|_| {
        driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server selection identity is outside the Radio grammar",
        )
    })
}

fn parse_statusline_items(items: &[Value]) -> Result<Vec<String>, RadioError> {
    if items.len() > MAX_STATUSLINE_ITEMS {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server statusline handshake exceeds its item bound",
        ));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let item = optional_status_text(Some(item))?.ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server statusline handshake contains an empty item",
            )
        })?;
        parsed.push(item);
    }
    Ok(parsed)
}

fn validate_statusline_item_text(items: &[String]) -> Result<(), RadioError> {
    if items.len() > MAX_STATUSLINE_ITEMS
        || items.iter().any(|item| {
            item.is_empty()
                || item.chars().count() > MAX_STATUS_VALUE_CHARACTERS
                || item.chars().any(char::is_control)
        })
    {
        return Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "Slack statusline selection is outside its bound",
        ));
    }
    Ok(())
}

fn driver_error(code: RadioErrorCode, retryable: bool, message: &'static str) -> RadioError {
    RadioError::new(code, retryable, message)
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ResolvedAttachment {
    descriptor: DriverAttachmentInput,
    environment_path: String,
}

/// Controller-owned lookup from opaque staged descriptors to fixed paths in
/// the managed environment. Provider input never selects either path.
pub trait StagedAttachmentResolver: Send {
    fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: String,
    ) -> Result<(), RadioError>;

    fn resolve(
        &self,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(String, MediaClass), RadioError>;

    fn remove(&mut self, owned_ref: &OpaqueRef);
}

#[derive(Default)]
pub struct MappedAttachmentResolver {
    values: BTreeMap<OpaqueRef, ResolvedAttachment>,
}

impl MappedAttachmentResolver {
    pub fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: impl Into<String>,
    ) -> Result<(), RadioError> {
        let environment_path = environment_path.into();
        validate_environment_attachment_path(&environment_path)?;
        let reference = descriptor.owned_ref.clone();
        let value = ResolvedAttachment {
            descriptor,
            environment_path,
        };
        if let Some(existing) = self.values.get(&reference) {
            return if existing == &value {
                Ok(())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "staged attachment reference was rebound",
                ))
            };
        }
        self.values.insert(reference, value);
        Ok(())
    }
}

impl StagedAttachmentResolver for MappedAttachmentResolver {
    fn bind(
        &mut self,
        descriptor: DriverAttachmentInput,
        environment_path: String,
    ) -> Result<(), RadioError> {
        Self::bind(self, descriptor, environment_path)
    }

    fn resolve(
        &self,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(String, MediaClass), RadioError> {
        let resolved = self.values.get(&descriptor.owned_ref).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "staged attachment reference is not controller-owned",
            )
        })?;
        if resolved.descriptor != *descriptor {
            return Err(driver_error(
                RadioErrorCode::DriverAuthority,
                false,
                "staged attachment descriptor changed after binding",
            ));
        }
        validate_environment_attachment_path(&resolved.environment_path)?;
        Ok((
            resolved.environment_path.clone(),
            resolved.descriptor.media_class,
        ))
    }

    fn remove(&mut self, owned_ref: &OpaqueRef) {
        self.values.remove(owned_ref);
    }
}

fn validate_environment_attachment_path(path: &str) -> Result<(), RadioError> {
    let valid = path.starts_with(ENVIRONMENT_ATTACHMENT_ROOT)
        && path.len() <= 4096
        && !path.contains(['\0', '\\'])
        && path
            .split('/')
            .all(|component| component != "." && component != "..");
    if valid {
        Ok(())
    } else {
        Err(driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "staged attachment path is outside the controlled environment root",
        ))
    }
}

fn result_drop_owned_id(
    job_id: &RadioId,
    binding_id: &RadioId,
    plan_fingerprint: &Digest,
) -> Result<String, RadioError> {
    let digest = Digest::of_json(&json!({
        "jobId": job_id,
        "bindingId": binding_id,
        "planFingerprint": plan_fingerprint,
    }))
    .map_err(|_| {
        driver_error(
            RadioErrorCode::DriverAuthority,
            false,
            "result-drop identity could not be canonicalized",
        )
    })?;
    Ok(digest.to_string())
}

enum WirePoll {
    Message(Value),
    Idle,
    Closed,
}

trait AppServerWire: Send {
    fn send(&mut self, value: &Value) -> Result<(), RadioError>;
    fn poll(&mut self) -> Result<WirePoll, RadioError>;

    fn stage_attachment(
        &mut self,
        _source_path: &Path,
        _owned_id: &str,
        _expected_digest: &Digest,
        _expected_byte_length: u64,
    ) -> Result<String, RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot stage attachments",
        ))
    }

    fn remove_attachment(&mut self, _owned_id: &str) -> Result<(), RadioError> {
        Ok(())
    }

    fn prepare_result_drop(&mut self, _owned_id: &str) -> Result<String, RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot prepare a result drop",
        ))
    }

    fn collect_result_files(
        &mut self,
        _owned_id: &str,
    ) -> Result<Vec<CollectedResultFile>, RadioError> {
        Err(driver_error(
            RadioErrorCode::DriverIncompatible,
            false,
            "app-server transport cannot collect result files",
        ))
    }

    fn remove_result_drop(&mut self, _owned_id: &str) -> Result<(), RadioError> {
        Ok(())
    }
}

struct SessionAppServerWire<R, W> {
    session: EnvironmentSession<R, W>,
}

impl<R: Read, W: Write> SessionAppServerWire<R, W> {
    fn connect(
        input: R,
        output: W,
        expected_identity: AgentSessionIdentity,
    ) -> Result<Self, RadioError> {
        EnvironmentSession::connect(input, output, expected_identity)
            .map(|session| Self { session })
    }
}

impl<R: Read + Send, W: Write + Send> AppServerWire for SessionAppServerWire<R, W> {
    fn send(&mut self, value: &Value) -> Result<(), RadioError> {
        self.session.send_app_server(value)
    }

    fn poll(&mut self) -> Result<WirePoll, RadioError> {
        match self.session.poll_app_server()? {
            EnvironmentAppServerPoll::Message(value) => Ok(WirePoll::Message(value)),
            EnvironmentAppServerPoll::Idle => Ok(WirePoll::Idle),
            EnvironmentAppServerPoll::Closed => Ok(WirePoll::Closed),
        }
    }

    fn stage_attachment(
        &mut self,
        source_path: &Path,
        owned_id: &str,
        expected_digest: &Digest,
        expected_byte_length: u64,
    ) -> Result<String, RadioError> {
        self.session
            .stage_attachment(owned_id, source_path, expected_digest, expected_byte_length)
    }

    fn remove_attachment(&mut self, owned_id: &str) -> Result<(), RadioError> {
        self.session.remove_attachment(owned_id)
    }

    fn prepare_result_drop(&mut self, owned_id: &str) -> Result<String, RadioError> {
        self.session.prepare_result_drop(owned_id)
    }

    fn collect_result_files(
        &mut self,
        owned_id: &str,
    ) -> Result<Vec<CollectedResultFile>, RadioError> {
        self.session.collect_result_files(owned_id)
    }

    fn remove_result_drop(&mut self, owned_id: &str) -> Result<(), RadioError> {
        self.session.remove_result_drop(owned_id)
    }
}

#[derive(Clone)]
struct ActiveDriverTurn {
    command_id: RadioId,
    radio_owned: bool,
    thread_ref: OpaqueRef,
    thread_generation: u64,
    target: TurnTarget,
    next_event_sequence: u64,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum AsyncQuestionState {
    Open,
    Submitted,
    Answered,
}

#[derive(Clone)]
enum PendingRequestKind {
    AsyncQuestion(AsyncQuestionState),
    CommandApproval,
    FileApproval,
    RequestUserInput {
        questions: BTreeMap<RadioId, PendingQuestionAnswer>,
    },
}

/// Content-free answer constraints remain valid even after the display expires.
#[derive(Clone)]
struct PendingQuestionAnswer {
    mode: QuestionResponseMode,
    options: BTreeSet<Digest>,
    allow_other: bool,
}

impl PendingQuestionAnswer {
    fn accepts(&self, values: &[BoundedText]) -> bool {
        let count_valid = match self.mode {
            QuestionResponseMode::FreeText | QuestionResponseMode::SingleChoice => {
                values.len() == 1
            }
            QuestionResponseMode::MultipleChoice => (1..=10).contains(&values.len()),
        };
        let supplied: BTreeSet<_> = values
            .iter()
            .map(|text| Digest::of_text(text.as_str()))
            .collect();
        count_valid
            && supplied.len() == values.len()
            && values.iter().all(|text| !text.as_str().trim().is_empty())
            && (self.mode == QuestionResponseMode::FreeText
                || self.allow_other
                || supplied.is_subset(&self.options))
    }
}

#[derive(Clone)]
struct PendingRequest {
    #[cfg(any(unix, test))]
    question_preview: Option<String>,
    upstream_id: Value,
    kind: PendingRequestKind,
    target: TurnTarget,
    content_digest: Digest,
    display: Option<Arc<RetainedPendingRequestDisplay>>,
}

#[derive(Clone)]
struct SeenCommand {
    content_digest: Digest,
    immediate_events: Vec<DriverEventEnvelope>,
}

#[derive(Clone)]
struct PreparedResultDrop {
    owned_id: String,
    environment_path: String,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct ThreadSelection {
    model: Option<RadioId>,
    effort: Option<RadioId>,
}

#[derive(Clone, Debug)]
struct PendingSelectionUpdate {
    command_id: RadioId,
    thread_ref: OpaqueRef,
    thread_generation: u64,
    selection: DriverSelectionKind,
    selected_value: RadioId,
    expected: ThreadSelection,
    acknowledged: bool,
    observed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum ObservedThreadStatus {
    NotLoaded,
    Idle,
    SystemError,
    Active(Vec<String>),
}

impl ObservedThreadStatus {
    fn parse(value: &Value) -> Result<Self, RadioError> {
        let status_type = value.get("type").and_then(Value::as_str).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server thread status omitted its type",
            )
        })?;
        match status_type {
            "notLoaded" => Ok(Self::NotLoaded),
            "idle" => Ok(Self::Idle),
            "systemError" => Ok(Self::SystemError),
            "active" => {
                let flags = value
                    .get("activeFlags")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "active app-server thread status omitted its flags",
                        )
                    })?;
                if flags.len() > 2 {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "app-server thread status has too many active flags",
                    ));
                }
                let mut parsed = Vec::with_capacity(flags.len());
                for flag in flags {
                    let flag = flag.as_str().ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "app-server thread active flag is malformed",
                        )
                    })?;
                    if !matches!(flag, "waitingOnApproval" | "waitingOnUserInput")
                        || parsed.iter().any(|existing| existing == flag)
                    {
                        return Err(driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "app-server thread active flag is unsupported or repeated",
                        ));
                    }
                    parsed.push(flag.to_owned());
                }
                Ok(Self::Active(parsed))
            }
            _ => Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server thread status is unsupported",
            )),
        }
    }

    const fn is_active(&self) -> bool {
        matches!(self, Self::Active(_))
    }

    fn display(&self) -> String {
        match self {
            Self::NotLoaded => "not loaded".to_owned(),
            Self::Idle => "idle".to_owned(),
            Self::SystemError => "system error".to_owned(),
            Self::Active(flags) if flags.is_empty() => "active".to_owned(),
            Self::Active(flags) => format!("active ({})", flags.join(", ")),
        }
    }
}

#[derive(Clone, Debug)]
struct ThreadRuntimeSnapshot {
    selection: ThreadSelection,
    status: ObservedThreadStatus,
    cwd: String,
    approval_policy: String,
    sandbox_policy: String,
    token_usage: Option<String>,
    title: Option<String>,
    objective: Option<String>,
    goal_status: Option<ObservedGoalStatus>,
    plan: Vec<ObservedPlanStep>,
    latest: Option<String>,
    terminal_failed: bool,
    terminal_completed: bool,
    updated_at: Option<RadioTimestamp>,
}

/// The native trusted-host client for the pinned official app-server. Raw
/// frames remain transient and private to this type.
pub struct NativeCodexDriver {
    wire: Box<dyn AppServerWire>,
    compatibility: AcceptedDriverCompatibility,
    route: DriverRouteBinding,
    attachments: Box<dyn StagedAttachmentResolver>,
    result_staging: ResultStaging,
    result_drops: BTreeMap<RadioId, PreparedResultDrop>,
    next_request_id: u64,
    paged_history: bool,
    remote_pairing: Option<PendingRemotePairing>,
    remote_pairing_result: Option<Result<RemoteSetupUpdate, RadioError>>,
    active: Option<ActiveDriverTurn>,
    pending: BTreeMap<OpaqueRef, PendingRequest>,
    question_replay: Option<(OpaqueRef, Option<Vec<InteractiveQuestion>>)>,
    pending_display_budget: Option<Arc<PendingDisplayBudget>>,
    pending_display_usage: Arc<Mutex<PendingDisplayUsage>>,
    buffered_events: VecDeque<DriverEventEnvelope>,
    conversation_messages: VecDeque<crate::DriverConversationMessage>,
    pending_conversation_messages: VecDeque<conversation::PendingConversationMessage>,
    closed_conversation_turns: BTreeMap<OpaqueRef, Option<Vec<(RadioId, Digest)>>>,
    seen_commands: BTreeMap<RadioId, SeenCommand>,
    status_handshake: Option<DriverStatusHandshake>,
    new_thread_permissions: Option<String>,
    default_selection: ThreadSelection,
    thread_runtime: BTreeMap<OpaqueRef, ThreadRuntimeSnapshot>,
    pending_selection_update: Option<PendingSelectionUpdate>,
    attached_thread: Option<(OpaqueRef, u64)>,
    model_catalog: BTreeMap<RadioId, DriverModelOption>,
    thread_generations: BTreeMap<OpaqueRef, u64>,
    peer_inputs: Option<collaboration::PeerTurnInputs>,
    peer_terminals: BTreeSet<(OpaqueRef, OpaqueRef)>,
    #[cfg(test)]
    test_result_root: Option<PathBuf>,
}

struct PendingRemotePairing {
    request_id: Option<String>,
    setup: RemoteSetup,
}

impl NativeCodexDriver {
    #[cfg(any(unix, test))]
    pub(crate) fn set_pending_display_budget(
        &mut self,
        budget: Arc<PendingDisplayBudget>,
    ) -> Result<(), RadioError> {
        if self.active.is_some()
            || !self.pending.is_empty()
            || self
                .pending_display_usage
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .entries
                != 0
        {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "pending display budget must be attached before driver recovery",
            ));
        }
        self.pending_display_budget = Some(budget);
        Ok(())
    }

    #[cfg(any(unix, test))]
    pub(crate) fn pending_request_display(
        &self,
        request_ref: &OpaqueRef,
        target: &TurnTarget,
    ) -> Option<Arc<RetainedPendingRequestDisplay>> {
        let active = self.active.as_ref()?;
        if &active.target != target
            || self
                .attached_thread
                .as_ref()
                .is_none_or(|(thread, generation)| {
                    thread != &active.thread_ref || *generation != active.thread_generation
                })
        {
            return None;
        }
        let pending = self.pending.get(request_ref)?;
        let display = pending.display.as_ref()?;
        (pending.target == *target && Instant::now() < display.expires_at)
            .then(|| Arc::clone(display))
    }

    #[cfg(any(unix, test))]
    pub(crate) fn pending_question_preview(
        &self,
        request: &OpaqueRef,
        target: &TurnTarget,
    ) -> Option<&str> {
        let pending = self.pending.get(request)?;
        (self.target_is_active(target)
            && pending.target == *target
            && !matches!(
                pending.kind,
                PendingRequestKind::AsyncQuestion(
                    AsyncQuestionState::Answered | AsyncQuestionState::Submitted
                )
            ))
        .then_some(pending.question_preview.as_deref())
        .flatten()
    }

    fn expire_pending_request_displays(&mut self, now: Instant) {
        for pending in self.pending.values_mut() {
            if pending.display.as_ref().is_some_and(|display| {
                now >= display.expires_at
                    || self
                        .active
                        .as_ref()
                        .is_none_or(|active| active.target != pending.target)
            }) {
                pending.display = None;
            }
        }
    }

    #[allow(
        deprecated,
        reason = "Atomic try_update is unstable on the Rust 1.94 minimum"
    )]
    fn retain_approval_display(
        &self,
        text: &BoundedText,
    ) -> Option<Arc<RetainedPendingRequestDisplay>> {
        let bytes = text.as_str().len();
        let hub = self.pending_display_budget.as_ref()?;
        let mut usage = self.pending_display_usage.lock().ok()?;
        let driver_bytes = usage.bytes.checked_add(bytes)?;
        if usage.entries >= MAX_PENDING_DISPLAYS || driver_bytes > MAX_PENDING_DISPLAY_BYTES {
            return None;
        }
        hub.bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                current
                    .checked_add(bytes)
                    .filter(|sum| *sum <= MAX_HUB_PENDING_DISPLAY_BYTES)
            })
            .ok()?;
        usage.entries += 1;
        usage.bytes = driver_bytes;
        drop(usage);
        let lease = PendingDisplayLease {
            hub: Arc::clone(hub),
            driver: Arc::clone(&self.pending_display_usage),
            bytes,
        };
        let retained = RetainedPendingRequestDisplay {
            text: text.clone(),
            expires_at: Instant::now() + PENDING_DISPLAY_TTL,
            _lease: lease,
        };
        debug_assert_eq!(retained.text.as_str().len(), bytes);
        Some(Arc::new(retained))
    }

    #[cfg(any(unix, test))]
    pub(crate) fn start_remote_pairing(&mut self, new_device: bool) -> Result<(), RadioError> {
        if self.remote_pairing.is_some() || self.remote_pairing_result.is_some() {
            return Err(driver_error(
                RadioErrorCode::Conflict,
                false,
                "Remote pairing is already pending",
            ));
        }
        let (setup, request) = RemoteSetup::start(new_device, Instant::now());
        let request_id = self.send_remote_setup_request(request)?;
        self.remote_pairing = Some(PendingRemotePairing {
            request_id: Some(request_id),
            setup,
        });
        Ok(())
    }

    #[cfg(any(unix, test))]
    pub(crate) fn remote_pairing_pending(&self) -> bool {
        self.remote_pairing.is_some() || self.remote_pairing_result.is_some()
    }

    #[cfg(any(unix, test))]
    pub(crate) fn abandon_remote_pairing(&mut self) -> Option<&'static str> {
        let pending = self.remote_pairing_pending();
        self.remote_pairing = None;
        self.remote_pairing_result = None;
        pending.then_some(
            "Remote pairing was interrupted before private delivery could be confirmed. Request @Spacesuit /remote pair again for a fresh code.",
        )
    }

    #[cfg(any(unix, test))]
    pub(crate) fn take_remote_pairing(&mut self) -> Option<Result<RemoteSetupUpdate, RadioError>> {
        if let Some(error) = self
            .remote_pairing
            .as_ref()
            .and_then(|pending| pending.setup.check_deadline(Instant::now()).err())
        {
            self.cancel_remote_pairing();
            self.remote_pairing_result = Some(Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                error.message(),
            )));
        }
        self.remote_pairing_result.take()
    }

    /// Stop setup after a revoked route or uncertain private delivery. This
    /// never signs out, disables Remote, or affects ordinary agent work.
    #[cfg(any(unix, test))]
    pub(crate) fn cancel_remote_pairing(&mut self) {
        if let Some(mut pending) = self.remote_pairing.take()
            && let Some(request) = pending.setup.cancel()
        {
            let _ = self.send_remote_setup_request(request);
        }
        self.remote_pairing_result = None;
    }

    fn send_remote_setup_request(
        &mut self,
        request: RemoteSetupRequest,
    ) -> Result<String, RadioError> {
        let request_id = self.next_wire_request_id()?;
        self.wire
            .send(&json!({"id":request_id,"method":request.method,"params":request.params}))?;
        Ok(request_id)
    }

    fn process_remote_pairing_response(&mut self, value: &Value) -> bool {
        let Some(pending) = self.remote_pairing.as_ref() else {
            return false;
        };
        let response = value.get("method").is_none()
            && pending
                .request_id
                .as_ref()
                .is_some_and(|id| value.get("id").and_then(Value::as_str) == Some(id.as_str()));
        let login_notification = pending.setup.waiting_for_login()
            && value.get("id").is_none()
            && value.get("method").and_then(Value::as_str) == Some("account/login/completed");
        if !response && !login_notification {
            return false;
        }
        let mut pending = self
            .remote_pairing
            .take()
            .expect("pending setup was checked");
        let result = (|| {
            let step = if response {
                pending.request_id = None;
                pending.setup.response(value, Instant::now())
            } else {
                pending.setup.notification(value, Instant::now())
            }
            .map_err(|error| driver_error(RadioErrorCode::DriverSession, false, error.message()))?;
            match step {
                RemoteSetupStep::Request(request) => {
                    pending.request_id = Some(self.send_remote_setup_request(request)?);
                    Ok(None)
                }
                RemoteSetupStep::Update(update) => Ok(Some(update)),
                RemoteSetupStep::Waiting => Ok(None),
            }
        })();
        match result {
            Ok(update) => {
                if let Some(update) = update {
                    self.remote_pairing_result = Some(Ok(update));
                }
                if pending.setup.pending() {
                    self.remote_pairing = Some(pending);
                }
            }
            Err(error) => {
                if let Some(request) = pending.setup.cancel() {
                    let _ = self.send_remote_setup_request(request);
                }
                self.remote_pairing_result = Some(Err(error));
            }
        }
        true
    }

    #[must_use]
    pub const fn request_user_input_qualified(&self) -> bool {
        matches!(
            self.compatibility.request_user_input_capability(),
            RequestUserInputCapability::G1rAccepted
        )
    }

    #[must_use]
    pub const fn status_handshake(&self) -> Option<&DriverStatusHandshake> {
        self.status_handshake.as_ref()
    }

    #[must_use]
    pub const fn route_binding(&self) -> &DriverRouteBinding {
        &self.route
    }

    #[cfg(unix)]
    pub(crate) fn mission_control_snapshot_for(
        &self,
        thread_ref: &OpaqueRef,
        thread_generation: u64,
    ) -> Option<DriverMissionControlSnapshot> {
        let (attached, generation) = self.attached_thread.as_ref()?;
        if thread_generation == 0 || attached != thread_ref || *generation != thread_generation {
            return None;
        }
        self.mission_control_snapshot()
    }

    #[cfg(unix)]
    pub(crate) fn mission_control_snapshot(&self) -> Option<DriverMissionControlSnapshot> {
        let (thread_ref, _) = self.attached_thread.as_ref()?;
        let runtime = self.thread_runtime.get(thread_ref)?;
        let current_step = runtime
            .plan
            .iter()
            .find(|step| step.status == ObservedPlanStepStatus::InProgress)
            .map(|step| step.step.clone());
        let next_step = runtime
            .plan
            .iter()
            .find(|step| step.status == ObservedPlanStepStatus::Pending)
            .map(|step| step.step.clone());
        let waiting = matches!(
            runtime.goal_status,
            Some(
                ObservedGoalStatus::Paused
                    | ObservedGoalStatus::Blocked
                    | ObservedGoalStatus::UsageLimited
                    | ObservedGoalStatus::BudgetLimited
            )
        );
        let awaiting_input = matches!(&runtime.status, ObservedThreadStatus::Active(flags)
            if flags.iter().any(|flag| flag == "waitingOnUserInput"));
        let awaiting_approval = matches!(&runtime.status, ObservedThreadStatus::Active(flags)
            if flags.iter().any(|flag| flag == "waitingOnApproval"));
        let state = if awaiting_input || awaiting_approval {
            DriverMissionControlState::Waiting
        } else if runtime.status.is_active() {
            DriverMissionControlState::Working
        } else if runtime.terminal_failed
            || matches!(runtime.status, ObservedThreadStatus::SystemError)
        {
            DriverMissionControlState::Failed
        } else if runtime.goal_status == Some(ObservedGoalStatus::Complete) {
            DriverMissionControlState::Completed
        } else if waiting {
            DriverMissionControlState::Waiting
        } else if runtime.terminal_completed {
            DriverMissionControlState::ReplyReady
        } else {
            DriverMissionControlState::Idle
        };
        let blocker = match runtime.goal_status {
            Some(ObservedGoalStatus::Blocked) => Some("Goal is blocked".to_owned()),
            Some(ObservedGoalStatus::UsageLimited) => Some("Usage limit reached".to_owned()),
            Some(ObservedGoalStatus::BudgetLimited) => Some("Goal budget reached".to_owned()),
            Some(ObservedGoalStatus::Paused) => Some("Goal is paused".to_owned()),
            _ => None,
        };
        Some(DriverMissionControlSnapshot {
            title: runtime.title.clone(),
            objective: runtime.objective.clone(),
            state,
            awaiting_input,
            awaiting_approval,
            current_step,
            blocker,
            latest: runtime.latest.clone(),
            next_step,
            model: runtime
                .selection
                .model
                .as_ref()
                .map(|value| value.as_str().to_owned()),
            effort: runtime
                .selection
                .effort
                .as_ref()
                .map(|value| value.as_str().to_owned()),
            updated_at: runtime.updated_at.clone(),
        })
    }

    /// Reattach a newly connected driver to the exact retained Codex thread
    /// after the Hub or app-server restarts. Recovery reads and resumes the
    /// thread; it never starts a turn. Radio-owned work is retained only when
    /// the app-server proves the exact expected target. An active turn started
    /// by another client is observed without being replayed or interrupted.
    pub fn restore_after_app_server_restart(
        &mut self,
        thread_ref: Option<&OpaqueRef>,
        thread_generation: u64,
        recovery_command_id: Option<&RadioId>,
        retained_active: Option<&TurnTarget>,
    ) -> Result<bool, RadioError> {
        self.active = None;
        self.pending.clear();
        self.buffered_events.clear();
        self.conversation_messages.clear();
        self.pending_conversation_messages.clear();
        self.attached_thread = None;
        self.peer_inputs = None;
        self.peer_terminals.clear();

        let Some(thread_ref) = thread_ref else {
            if thread_generation != 0 || retained_active.is_some() {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "unattached restart recovery carried Codex thread state",
                ));
            }
            // A first command can be durable before thread/start or turn/start
            // returns. Without a saved thread identity there is nothing to
            // reconcile; the controller must settle it as uncertain.
            return Ok(false);
        };
        if thread_generation == 0 {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "restart recovery omitted the retained thread generation",
            ));
        }
        if let Some(target) = retained_active {
            if target.turn_generation != thread_generation {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "restart recovery carried a crossed active-turn generation",
                ));
            }
            let (command_id, radio_owned) = if let Some(command_id) = recovery_command_id {
                (command_id.clone(), true)
            } else {
                (
                    observed_event_stream_id(&self.route, thread_ref, target)?,
                    false,
                )
            };
            self.active = Some(ActiveDriverTurn {
                command_id,
                radio_owned,
                thread_ref: thread_ref.clone(),
                thread_generation,
                target: target.clone(),
                next_event_sequence: 0,
            });
        }
        self.thread_generations
            .insert(thread_ref.clone(), thread_generation);
        self.attached_thread = Some((thread_ref.clone(), thread_generation));
        let mut retained_turn = self.active.clone();

        let read = self.request(
            "thread/read",
            json!({"threadId": thread_ref.as_str(), "includeTurns": true}),
        )?;
        self.validate_thread_identity(&read, thread_ref, "thread/read")?;
        if retained_turn.is_none()
            && let Some(command_id) = recovery_command_id
        {
            self.recover_unacknowledged_turn(&read, thread_ref, thread_generation, command_id)?;
            retained_turn = self.active.clone();
        }
        let retained_event_stream = retained_turn
            .as_ref()
            .map(|active| (active.command_id.clone(), active.target.clone()));
        let mut proven_recovery = recovery_command_id.is_none()
            || retained_turn
                .as_ref()
                .is_some_and(|active| active.radio_owned);
        let recovery_generation = retained_turn
            .as_ref()
            .map_or(thread_generation, |active| active.thread_generation);
        self.recover_terminal_turn(&read, retained_turn.as_ref())?;
        let mut observed = self.observed_active_turn(&read, recovery_generation)?;
        let terminal_buffered =
            retained_event_stream
                .as_ref()
                .is_some_and(|(command_id, target)| {
                    self.has_buffered_recovery_terminal(command_id, target)
                });
        if !terminal_buffered {
            if observed.as_ref().is_some_and(|target| {
                retained_turn
                    .as_ref()
                    .is_some_and(|retained| &retained.target != target)
            }) {
                self.buffered_events.clear();
                if retained_turn.as_ref().is_some_and(|turn| turn.radio_owned) {
                    return Err(driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "active Codex turn changed before restart recovery",
                    ));
                }
                // The external client may have advanced while disconnected.
                // Forget its old observation and controls, never transfer a job.
                self.active = None;
                self.pending.clear();
                proven_recovery = false;
            }
            if observed.is_some() && self.active.is_none() {
                let observed_generation = thread_generation.checked_add(1).ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "thread generation overflowed during restart recovery",
                    )
                })?;
                self.recover_active_turn(&read, thread_ref, observed_generation)?;
                observed = self.active.as_ref().map(|active| active.target.clone());
            }
            if observed.is_none() {
                if !self.buffered_events.is_empty() {
                    self.buffered_events.clear();
                    return Err(driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "restart recovery observed events for a thread reported idle",
                    ));
                }
                self.active = None;
                self.pending.clear();
            }
        }
        let attached_generation = self
            .active
            .as_ref()
            .map_or(recovery_generation, |active| active.thread_generation);
        self.thread_generations
            .insert(thread_ref.clone(), attached_generation);
        self.attached_thread = Some((thread_ref.clone(), attached_generation));

        let recovered_turn = self.active.clone().or(retained_turn);
        let active_before_resume = recovered_turn
            .as_ref()
            .map(|active| (active.command_id.clone(), active.target.clone()));
        let resumed = self.resume_thread(thread_ref)?;
        self.validate_thread_identity(&resumed, thread_ref, "thread/resume")?;
        self.recover_terminal_turn(&resumed, recovered_turn.as_ref())?;
        self.update_runtime_from_thread_response(thread_ref, resumed)?;
        let resumed_active = self
            .thread_runtime
            .get(thread_ref)
            .is_some_and(|runtime| runtime.status.is_active());
        let terminal_buffered =
            active_before_resume
                .as_ref()
                .is_some_and(|(command_id, target)| {
                    self.has_buffered_recovery_terminal(command_id, target)
                });
        if terminal_buffered {
            return Ok(proven_recovery);
        }
        if observed.is_none() && resumed_active {
            self.buffered_events.clear();
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread became active during restart recovery without a proven turn identity",
            ));
        }
        if observed.is_some() && !resumed_active {
            self.active = None;
        }
        if !resumed_active {
            self.pending.clear();
            self.buffered_events.clear();
            return Ok(false);
        }
        let confirm = self.request(
            "thread/read",
            json!({"threadId": thread_ref.as_str(), "includeTurns": true}),
        )?;
        self.validate_thread_identity(&confirm, thread_ref, "thread/read")?;
        self.recover_terminal_turn(&confirm, recovered_turn.as_ref())?;
        let confirmed = self.observed_active_turn(&confirm, attached_generation)?;
        let terminal_buffered =
            active_before_resume
                .as_ref()
                .is_some_and(|(command_id, target)| {
                    self.has_buffered_recovery_terminal(command_id, target)
                });
        if terminal_buffered {
            return Ok(proven_recovery);
        }
        if confirmed != observed {
            self.pending.clear();
            self.active = None;
            self.buffered_events.clear();
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "active Codex turn changed during restart recovery",
            ));
        }
        Ok(proven_recovery)
    }

    fn recover_unacknowledged_turn(
        &mut self,
        response: &Value,
        thread_ref: &OpaqueRef,
        thread_generation: u64,
        command_id: &RadioId,
    ) -> Result<(), RadioError> {
        let Some(turns) = response.pointer("/thread/turns").and_then(Value::as_array) else {
            return Ok(());
        };
        let mut matching = turns.iter().filter(|turn| {
            turn.get("items")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items.iter().any(|item| {
                        item.get("type").and_then(Value::as_str) == Some("userMessage")
                            && item.get("clientId").and_then(Value::as_str)
                                == Some(command_id.as_str())
                    })
                })
        });
        let Some(turn) = matching.next() else {
            return Ok(());
        };
        if matching.next().is_some() {
            return Ok(());
        }
        if !matches!(
            turn.get("status").and_then(Value::as_str),
            Some("inProgress" | "completed" | "failed" | "interrupted")
        ) {
            return Ok(());
        }
        let turn_ref = opaque_at(turn, "/id", "proven command turn omitted its identity")?;
        if turns
            .iter()
            .filter(|candidate| {
                candidate.get("id").and_then(Value::as_str) == Some(turn_ref.as_str())
            })
            .count()
            != 1
        {
            return Ok(());
        }
        let generation = thread_generation.checked_add(1).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread generation overflowed during recovery",
            )
        })?;
        let target = TurnTarget::new(turn_ref, generation)?;
        self.active = Some(ActiveDriverTurn {
            command_id: command_id.clone(),
            radio_owned: true,
            thread_ref: thread_ref.clone(),
            thread_generation: generation,
            target: target.clone(),
            next_event_sequence: 0,
        });
        let accepted = self.event_for_active(DriverEvent::Accepted { turn: target })?;
        self.buffered_events.push_back(accepted);
        Ok(())
    }

    fn recover_terminal_turn(
        &mut self,
        response: &Value,
        retained: Option<&ActiveDriverTurn>,
    ) -> Result<(), RadioError> {
        let Some(retained) = retained else {
            return Ok(());
        };
        if self.has_buffered_recovery_terminal(&retained.command_id, &retained.target)
            || self
                .active
                .as_ref()
                .is_some_and(|active| active.target != retained.target)
        {
            return Ok(());
        }
        let terminal = response
            .pointer("/thread/turns")
            .and_then(Value::as_array)
            .and_then(|turns| {
                turns.iter().find(|turn| {
                    turn.get("id").and_then(Value::as_str)
                        == Some(retained.target.turn_ref.as_str())
                        && matches!(
                            turn.get("status").and_then(Value::as_str),
                            Some("completed" | "failed" | "interrupted")
                        )
                })
            });
        if let Some(turn) = terminal {
            self.active.get_or_insert_with(|| retained.clone());
            let event = self.terminal_event(&json!({
                "threadId": retained.thread_ref.as_str(), "turn": turn,
            }))?;
            self.buffered_events.push_back(event);
        }
        Ok(())
    }

    fn has_buffered_recovery_terminal(&self, command_id: &RadioId, target: &TurnTarget) -> bool {
        self.buffered_events.iter().any(|event| {
            &event.command_id == command_id
                && matches!(
                    &event.event,
                    DriverEvent::Terminal {
                        target: observed,
                        ..
                    } if observed == target
                )
        })
    }

    pub fn stage_attachment(
        &mut self,
        source: &Path,
        descriptor: &DriverAttachmentInput,
    ) -> Result<(), RadioError> {
        let environment_path = self.wire.stage_attachment(
            source,
            descriptor.owned_ref.as_str(),
            &descriptor.content_digest,
            descriptor.byte_length,
        )?;
        validate_environment_attachment_path(&environment_path)?;
        self.attachments.bind(descriptor.clone(), environment_path)
    }

    pub fn remove_staged_attachment(&mut self, owned_ref: &OpaqueRef) -> Result<(), RadioError> {
        self.wire.remove_attachment(owned_ref.as_str())?;
        self.attachments.remove(owned_ref);
        Ok(())
    }

    pub fn prepare_result_drop(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
        binding_id: &RadioId,
        plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        let owned_id = result_drop_owned_id(job_id, binding_id, plan_fingerprint)?;
        if let Some(existing) = self.result_drops.get(command_id) {
            return if existing.owned_id == owned_id {
                Ok(())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver command result drop was rebound",
                ))
            };
        }
        let environment_path = self.wire.prepare_result_drop(&owned_id)?;
        self.result_drops.insert(
            command_id.clone(),
            PreparedResultDrop {
                owned_id,
                environment_path,
            },
        );
        Ok(())
    }

    pub fn restore_result_drop(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
        binding_id: &RadioId,
        plan_fingerprint: &Digest,
    ) -> Result<(), RadioError> {
        let owned_id = result_drop_owned_id(job_id, binding_id, plan_fingerprint)?;
        let environment_path = crate::environment_session::result_drop_path(&owned_id)?;
        self.result_drops.insert(
            command_id.clone(),
            PreparedResultDrop {
                owned_id,
                environment_path,
            },
        );
        Ok(())
    }

    pub fn collect_result_artifacts(
        &mut self,
        command_id: &RadioId,
        job_id: &RadioId,
    ) -> Result<Vec<OutboundAttachment>, RadioError> {
        let Some(drop) = self.result_drops.get(command_id).cloned() else {
            return Ok(Vec::new());
        };
        let result = self
            .wire
            .collect_result_files(&drop.owned_id)
            .and_then(|files| self.result_staging.store(job_id, files));
        let cleanup = self.wire.remove_result_drop(&drop.owned_id);
        self.result_drops.remove(command_id);
        match (result, cleanup) {
            (Ok(files), Ok(())) => Ok(files),
            (Err(error), _) => Err(error),
            (Ok(files), Err(error)) => {
                let _ = self.result_staging.cleanup(&files);
                Err(error)
            }
        }
    }

    pub fn discard_result_drop(&mut self, command_id: &RadioId) -> Result<(), RadioError> {
        let Some(drop) = self.result_drops.remove(command_id) else {
            return Ok(());
        };
        self.wire.remove_result_drop(&drop.owned_id)
    }

    pub fn result_artifact_sources(
        &self,
        descriptors: &[OutboundAttachment],
    ) -> Result<Vec<ResultArtifactSource>, RadioError> {
        descriptors
            .iter()
            .map(|descriptor| self.result_staging.resolve(descriptor))
            .collect()
    }

    pub fn cleanup_result_artifacts(
        &mut self,
        descriptors: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        self.result_staging.cleanup(descriptors)
    }

    pub fn reconcile_result_artifacts(
        &mut self,
        retained: &[OutboundAttachment],
    ) -> Result<(), RadioError> {
        self.result_staging.reconcile(retained)
    }

    pub fn connect_environment_session<R, W>(
        input: R,
        output: W,
        expected_identity: AgentSessionIdentity,
        mut route: crate::PendingDriverRouteBinding,
        compatibility: AcceptedDriverCompatibility,
        attachments: Box<dyn StagedAttachmentResolver>,
        result_staging_root: PathBuf,
    ) -> Result<Self, RadioError>
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let wire = SessionAppServerWire::connect(input, output, expected_identity)?;
        // The authenticated connection selects the endpoint. Refresh diagnostic
        // observations without asking callers to synchronize their cached copy.
        route.environment_generation = wire.session.identity().environment_generation;
        route.driver_compatibility_digest = compatibility.digest()?;
        let route = route.bind_connection(wire.session.connection_generation())?;
        let mut value = Self {
            wire: Box::new(wire),
            compatibility,
            route,
            attachments,
            result_staging: ResultStaging::open(result_staging_root)?,
            result_drops: BTreeMap::new(),
            next_request_id: 1,
            paged_history: false,
            remote_pairing: None,
            remote_pairing_result: None,
            active: None,
            pending: BTreeMap::new(),
            question_replay: None,
            pending_display_budget: None,
            pending_display_usage: Arc::new(Mutex::new(PendingDisplayUsage::default())),
            buffered_events: VecDeque::new(),
            conversation_messages: VecDeque::new(),
            pending_conversation_messages: VecDeque::new(),
            closed_conversation_turns: Default::default(),
            seen_commands: BTreeMap::new(),
            status_handshake: None,
            new_thread_permissions: None,
            default_selection: ThreadSelection::default(),
            thread_runtime: BTreeMap::new(),
            pending_selection_update: None,
            attached_thread: None,
            model_catalog: BTreeMap::new(),
            thread_generations: BTreeMap::new(),
            peer_inputs: None,
            peer_terminals: BTreeSet::new(),
            #[cfg(test)]
            test_result_root: None,
        };
        value.initialize()?;
        Ok(value)
    }

    fn initialize(&mut self) -> Result<(), RadioError> {
        let result = self.request(
            "initialize",
            json!({
                "clientInfo": {
                    "name": "spacesuit-radio",
                    "title": "Spacesuit Radio",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "capabilities": {
                    // Model and effort selection uses the experimental thread/settings/update API.
                    "experimentalApi": true,
                    "requestAttestation": false,
                    "mcpServerOpenaiFormElicitation": false,
                    "optOutNotificationMethods": [],
                    "extensions": null
                }
            }),
        )?;
        if result.get("platformFamily").and_then(Value::as_str) != Some("unix")
            || result.get("platformOs").and_then(Value::as_str) != Some("linux")
        {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "app-server initialized with an incompatible platform identity",
            ));
        }
        self.paged_history = history::supports_paging(&result);
        self.wire.send(&json!({ "method": "initialized" }))?;
        let config = self.request(
            "config/read",
            json!({"includeLayers": false, "cwd": "/workspace"}),
        )?;
        let handshake = DriverStatusHandshake::from_config_read(
            &config,
            self.compatibility.runtime_version.clone(),
        )?;
        self.default_selection.model = handshake
            .model
            .as_deref()
            .map(canonical_selection_id)
            .transpose()?;
        self.default_selection.effort = handshake
            .reasoning_effort
            .as_deref()
            .map(canonical_selection_id)
            .transpose()?;
        self.new_thread_permissions = configured_permission_profile(&config)?;
        if self.compatibility.request_user_input_capability()
            == RequestUserInputCapability::G1rAccepted
            && !self.native_questions_available()?
        {
            self.compatibility.capabilities.request_user_input =
                RequestUserInputCapability::UnsupportedFailVisible;
        }
        self.status_handshake = Some(handshake);
        Ok(())
    }

    fn native_questions_available(&mut self) -> Result<bool, RadioError> {
        let mut cursor: Option<String> = None;
        let mut seen = BTreeSet::new();
        for _ in 0..8 {
            let response = match self.request(
                "experimentalFeature/list",
                json!({"limit":100,"cursor":cursor}),
            ) {
                Ok(response) => response,
                Err(error) if error.code == RadioErrorCode::Unsupported => return Ok(false),
                Err(error) => return Err(error),
            };
            let Some(features) = response
                .get("data")
                .and_then(Value::as_array)
                .filter(|items| items.len() <= 100)
            else {
                return Ok(false);
            };
            if let Some(feature) = features.iter().find(|feature| {
                feature.get("name").and_then(Value::as_str)
                    == Some("default_mode_request_user_input")
            }) {
                return Ok(
                    feature.get("enabled").and_then(Value::as_bool) == Some(true)
                        && matches!(
                            feature.get("stage").and_then(Value::as_str),
                            Some("underDevelopment" | "beta" | "stable")
                        ),
                );
            }
            let Some(next) = response
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|value| {
                    !value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_control)
                })
            else {
                return Ok(false);
            };
            if !seen.insert(next.to_owned()) {
                return Ok(false);
            }
            cursor = Some(next.to_owned());
        }
        Ok(false)
    }

    pub fn dispatch(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, DriverPreflightRejection> {
        let command_id = envelope.command_id.clone();
        match self.dispatch_inner(envelope) {
            Ok(events) => Ok(events),
            Err(error) => Err(preflight_rejection(command_id, &error)),
        }
    }

    fn dispatch_inner(
        &mut self,
        envelope: DriverCommandEnvelope,
    ) -> Result<Vec<DriverEventEnvelope>, RadioError> {
        if let Some(seen) = self.seen_commands.get(&envelope.idempotency_key) {
            return if seen.content_digest == envelope.content_digest {
                Ok(seen.immediate_events.clone())
            } else {
                Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver idempotency key was reused with different content",
                ))
            };
        }
        self.validate_binding(&envelope.binding)?;
        if matches!(envelope.binding, DriverBinding::Existing(_))
            && !matches!(envelope.command, DriverCommand::ResumeTurn { .. })
        {
            self.ensure_attached(&envelope)?;
        }
        let idempotency_key = envelope.idempotency_key.clone();
        let content_digest = envelope.content_digest.clone();
        let resumes_existing_thread = matches!(&envelope.command, DriverCommand::ResumeTurn { .. });
        let events = match &envelope.command {
            DriverCommand::StartTurn { .. } => self.start_or_resume(&envelope, true)?,
            DriverCommand::ResumeTurn { .. } => self.start_or_resume(&envelope, false)?,
            DriverCommand::ForkThread => vec![self.fork_thread(&envelope)?],
            DriverCommand::ListThreads => vec![self.list_threads(&envelope)?],
            DriverCommand::ReadThread => vec![self.thread_operation(
                &envelope,
                DriverThreadOperation::Read,
                "thread/read",
            )?],
            DriverCommand::ReconcileThread => vec![self.thread_operation(
                &envelope,
                DriverThreadOperation::Reconcile,
                "thread/read",
            )?],
            DriverCommand::ArchiveThread => vec![self.thread_operation(
                &envelope,
                DriverThreadOperation::Archive,
                "thread/archive",
            )?],
            DriverCommand::DeleteThread => vec![self.thread_operation(
                &envelope,
                DriverThreadOperation::Delete,
                "thread/delete",
            )?],
            DriverCommand::Status => vec![self.status(&envelope)?],
            DriverCommand::ListModels => vec![self.list_models(&envelope)?],
            DriverCommand::SetModel { model_id } => vec![self.set_model(&envelope, model_id)?],
            DriverCommand::SetEffort { effort } => vec![self.set_effort(&envelope, effort)?],
            DriverCommand::QueueMessage { text } => vec![self.queue_message(&envelope, text)?],
            DriverCommand::SteerTurn { target, text } => {
                vec![self.steer(&envelope.command_id, target, text)?]
            }
            DriverCommand::InterruptTurn { target } => {
                vec![self.interrupt(&envelope.command_id, target)?]
            }
            DriverCommand::ResolveInnerApproval {
                target,
                request_ref,
                decision,
            } => {
                vec![self.resolve_approval(&envelope.command_id, target, request_ref, *decision)?]
            }
            DriverCommand::ResolveRequestUserInput {
                target,
                request_ref,
                answers,
            } => vec![self.resolve_request_user_input(
                &envelope.command_id,
                target,
                request_ref,
                answers,
            )?],
        };
        self.seen_commands.insert(
            idempotency_key,
            SeenCommand {
                content_digest,
                immediate_events: events.clone(),
            },
        );
        if resumes_existing_thread && !self.buffered_events.is_empty() {
            let mut ordered = self.buffered_events.drain(..).collect::<Vec<_>>();
            ordered.extend(events);
            Ok(ordered)
        } else {
            Ok(events)
        }
    }

    fn validate_binding(&self, binding: &DriverBinding) -> Result<(), RadioError> {
        let route = binding.route();
        if route.driver_route_id != self.route.driver_route_id
            || route.project_id != self.route.project_id
            || route.environment_id != self.route.environment_id
            || route.app_server_instance_id != self.route.app_server_instance_id
        {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "driver binding does not match the connected app-server",
            ));
        }
        Ok(())
    }

    fn ensure_attached(&mut self, envelope: &DriverCommandEnvelope) -> Result<(), RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        if self
            .attached_thread
            .as_ref()
            .is_some_and(|attached| attached == &(thread_ref.clone(), thread_generation))
        {
            return Ok(());
        }
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.thread_ref != thread_ref)
            || self
                .pending
                .values()
                .any(|pending| pending.target.turn_generation != thread_generation)
        {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "the driver is attached to a different active thread",
            ));
        }

        // Read first so an in-flight turn can be reconstructed before
        // thread/resume replays any still-pending server requests.
        let read = self.request(
            "thread/read",
            json!({"threadId": thread_ref.as_str(), "includeTurns": true}),
        )?;
        self.validate_thread_identity(&read, &thread_ref, "thread/read")?;
        let observed_generation = if self.active.is_some() {
            thread_generation
        } else {
            thread_generation.checked_add(1).ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread generation overflowed while attaching",
                )
            })?
        };
        self.recover_active_turn(&read, &thread_ref, observed_generation)?;
        self.observe_async_snapshot(&read)?;
        let observed_generation = self
            .active
            .as_ref()
            .filter(|active| active.thread_ref == thread_ref)
            .map_or(thread_generation, |active| active.thread_generation);
        self.thread_generations
            .insert(thread_ref.clone(), observed_generation);
        self.attached_thread = Some((thread_ref.clone(), observed_generation));

        let resumed = self.resume_thread(&thread_ref)?;
        self.update_runtime_from_thread_response(&thread_ref, resumed)?;
        let attached_generation = self
            .active
            .as_ref()
            .filter(|active| active.thread_ref == thread_ref)
            .map_or(observed_generation, |active| active.thread_generation);
        self.thread_generations
            .insert(thread_ref.clone(), attached_generation);
        self.attached_thread = Some((thread_ref, attached_generation));
        Ok(())
    }

    fn prepare_resume(
        &mut self,
        envelope: &DriverCommandEnvelope,
    ) -> Result<OpaqueRef, RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        if self
            .attached_thread
            .as_ref()
            .is_none_or(|(attached, _)| attached != &thread_ref)
        {
            self.ensure_attached(envelope)?;
            return Ok(thread_ref);
        }
        let read = self.request(
            "thread/read",
            json!({"threadId": thread_ref.as_str(), "includeTurns": true}),
        )?;
        self.validate_thread_identity(&read, &thread_ref, "thread/read")?;
        let observed_generation = if self.active.is_some() {
            thread_generation
        } else {
            thread_generation.checked_add(1).ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread generation overflowed while resuming",
                )
            })?
        };
        self.recover_active_turn(&read, &thread_ref, observed_generation)?;
        self.observe_async_snapshot(&read)?;
        let observed_generation = self
            .active
            .as_ref()
            .filter(|active| active.thread_ref == thread_ref)
            .map_or(thread_generation, |active| active.thread_generation);
        self.thread_generations
            .insert(thread_ref.clone(), observed_generation);
        self.attached_thread = Some((thread_ref.clone(), observed_generation));
        let resumed = self.resume_thread(&thread_ref)?;
        self.update_runtime_from_thread_response(&thread_ref, resumed)?;
        let attached_generation = self
            .active
            .as_ref()
            .filter(|active| active.thread_ref == thread_ref)
            .map_or(observed_generation, |active| active.thread_generation);
        self.thread_generations
            .insert(thread_ref.clone(), attached_generation);
        self.attached_thread = Some((thread_ref.clone(), attached_generation));
        Ok(thread_ref)
    }

    fn resume_thread(&mut self, thread_ref: &OpaqueRef) -> Result<Value, RadioError> {
        self.request(
            "thread/resume",
            json!({
                "threadId": thread_ref.as_str()
            }),
        )
    }

    fn validate_thread_identity(
        &self,
        response: &Value,
        expected: &OpaqueRef,
        operation: &'static str,
    ) -> Result<(), RadioError> {
        let observed = opaque_at(
            response,
            "/thread/id",
            "app-server thread response omitted its thread identity",
        )?;
        if observed == *expected {
            Ok(())
        } else {
            Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                match operation {
                    "thread/read" => "thread/read returned a different thread identity",
                    _ => "thread/resume returned a different thread identity",
                },
            ))
        }
    }

    fn recover_active_turn(
        &mut self,
        response: &Value,
        thread_ref: &OpaqueRef,
        thread_generation: u64,
    ) -> Result<(), RadioError> {
        let Some(target) = self.observed_active_turn(response, thread_generation)? else {
            if let Some(command_id) = self
                .active
                .as_ref()
                .filter(|active| active.thread_ref == *thread_ref && !active.radio_owned)
                .map(|active| active.command_id.clone())
            {
                self.active = None;
                self.pending.clear();
                self.buffered_events
                    .retain(|event| event.command_id != command_id);
            }
            return Ok(());
        };
        if let Some(turn) = response
            .pointer("/thread/turns")
            .and_then(Value::as_array)
            .and_then(|turns| {
                turns.iter().find(|turn| {
                    turn.get("id").and_then(Value::as_str) == Some(target.turn_ref.as_str())
                })
            })
        {
            self.observe_peer_turn(thread_ref, turn);
        }
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.target == target)
        {
            return Ok(());
        }
        let command_id = observed_event_stream_id(&self.route, thread_ref, &target)?;
        self.active = Some(ActiveDriverTurn {
            command_id: command_id.clone(),
            radio_owned: false,
            thread_ref: thread_ref.clone(),
            thread_generation,
            target: target.clone(),
            next_event_sequence: 0,
        });
        self.buffered_events
            .push_back(DriverEventEnvelope::new_thread(
                command_id,
                0,
                &self.route,
                thread_ref.clone(),
                thread_generation,
                DriverEvent::ActiveTurnObserved { turn: target },
                now(),
            )?);
        if let Some(active) = self.active.as_mut() {
            active.next_event_sequence = 1;
        }
        Ok(())
    }

    fn observed_active_turn(
        &self,
        response: &Value,
        thread_generation: u64,
    ) -> Result<Option<TurnTarget>, RadioError> {
        let status =
            ObservedThreadStatus::parse(response.pointer("/thread/status").ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread response omitted its runtime status",
                )
            })?)?;
        let turns = response
            .pointer("/thread/turns")
            .and_then(Value::as_array)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread response omitted its turn list",
                )
            })?;
        // Full native history puts the current turn last. Earlier persisted
        // entries can retain inProgress after a disconnect; they are history,
        // not evidence of another live turn. Runtime status remains authoritative.
        let active_turn = turns
            .last()
            .filter(|turn| turn.get("status").and_then(Value::as_str) == Some("inProgress"));
        match (status.is_active(), active_turn) {
            (false, _) => Ok(None),
            (true, Some(turn)) => {
                let turn_ref = opaque_at(
                    turn,
                    "/id",
                    "active thread omitted its in-progress turn identity",
                )?;
                Ok(Some(TurnTarget::new(turn_ref, thread_generation)?))
            }
            _ => Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread runtime status and in-progress turn disagree",
            )),
        }
    }

    fn update_runtime_from_thread_response(
        &mut self,
        thread_ref: &OpaqueRef,
        response: Value,
    ) -> Result<(), RadioError> {
        self.validate_thread_identity(&response, thread_ref, "thread/resume")?;
        let model =
            canonical_selection_id(response.get("model").and_then(Value::as_str).ok_or_else(
                || {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "thread/resume omitted its effective model",
                    )
                },
            )?)?;
        let effort = response
            .get("reasoningEffort")
            .filter(|value| !value.is_null())
            .map(|value| {
                value.as_str().ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "thread/resume reasoning effort is malformed",
                    )
                })
            })
            .transpose()?
            .map(canonical_selection_id)
            .transpose()?;
        let selection = ThreadSelection {
            model: Some(model),
            effort,
        };
        let mut status =
            ObservedThreadStatus::parse(response.pointer("/thread/status").ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread/resume omitted its runtime status",
                )
            })?)?;
        let cwd = bounded_status_string(response.get("cwd"), "thread cwd")?;
        let approval_policy =
            approval_policy_text(response.get("approvalPolicy"))?.ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread response omitted its approval policy",
                )
            })?;
        let sandbox_policy = bounded_status_json(response.get("sandbox"), "thread sandbox")?;
        let previous = self.thread_runtime.get(thread_ref).cloned();
        // The native preview concatenates input parts, including controller
        // context. Prefer the first user text part when full history is present.
        let first_user_text = response
            .pointer("/thread/turns/0/items")
            .and_then(Value::as_array)
            .and_then(|items| {
                items
                    .iter()
                    .find(|item| item.get("type").and_then(Value::as_str) == Some("userMessage"))
            })
            .and_then(|item| item.pointer("/content/0"))
            .filter(|input| input.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|input| input.get("text").and_then(Value::as_str));
        let title = response
            .pointer("/thread/name")
            .and_then(Value::as_str)
            .and_then(concise_mission_control_text)
            .or_else(|| first_user_text.and_then(concise_mission_control_text))
            .or_else(|| {
                response
                    .pointer("/thread/preview")
                    .and_then(Value::as_str)
                    .and_then(concise_mission_control_text)
            })
            .or_else(|| previous.as_ref().and_then(|runtime| runtime.title.clone()));
        let returned_turns = response.pointer("/thread/turns").and_then(Value::as_array);
        let latest_turn = returned_turns.and_then(|turns| turns.last());
        let latest_peer_only = latest_turn.is_some_and(|turn| {
            collaboration::peer_only_snapshot(turn) || conversation::internal_only_snapshot(turn)
        });
        let latest_turn_status = latest_turn
            .and_then(|turn| turn.get("status"))
            .and_then(Value::as_str);
        let mut terminal_failed = !latest_peer_only
            && !status.is_active()
            && latest_turn_status.map_or_else(
                || {
                    returned_turns.is_none()
                        && previous
                            .as_ref()
                            .is_some_and(|runtime| runtime.terminal_failed)
                },
                |status| status == "failed",
            );
        let mut terminal_completed = !latest_peer_only
            && !status.is_active()
            && latest_turn_status.map_or_else(
                || {
                    returned_turns.is_none()
                        && previous
                            .as_ref()
                            .is_some_and(|runtime| runtime.terminal_completed)
                },
                |status| status == "completed",
            );
        let mut updated_at = response
            .pointer("/thread/updatedAt")
            .and_then(Value::as_i64)
            .and_then(|seconds| Timestamp::from_second(seconds).ok())
            .and_then(|timestamp| RadioTimestamp::new(timestamp.to_string()).ok())
            .or_else(|| {
                previous
                    .as_ref()
                    .and_then(|runtime| runtime.updated_at.clone())
            });
        let mut latest = previous.as_ref().and_then(|runtime| runtime.latest.clone());
        // A terminal accepted while awaiting this response can be newer than its
        // history snapshot. Keep it queued for delivery and project only the exact
        // attached turn, never a different or subsequently observed active turn.
        if self.active.is_none()
            && let Some(event) = self.buffered_events.iter().rev().find(|event| {
                event.thread_ref.as_ref() == Some(thread_ref)
                    && self
                        .attached_thread
                        .as_ref()
                        .is_some_and(|(attached, generation)| {
                            attached == thread_ref && event.thread_generation == Some(*generation)
                        })
                    && matches!(&event.event, DriverEvent::Terminal { target, .. }
                    if latest_turn.is_some_and(|turn| {
                        turn.get("id").and_then(Value::as_str) == Some(target.turn_ref.as_str())
                    }))
            })
            && let DriverEvent::Terminal {
                outcome,
                text,
                target,
                ..
            } = &event.event
            && !self.peer_only_turn(thread_ref, target)
        {
            status = ObservedThreadStatus::Idle;
            terminal_failed = *outcome == DriverTerminalOutcome::Failed;
            terminal_completed = *outcome == DriverTerminalOutcome::Succeeded;
            latest = concise_mission_control_text(text.as_str());
            updated_at = Some(event.observed_at.clone());
        }
        self.thread_runtime.insert(
            thread_ref.clone(),
            ThreadRuntimeSnapshot {
                selection: selection.clone(),
                status,
                cwd,
                approval_policy,
                sandbox_policy,
                token_usage: previous
                    .as_ref()
                    .and_then(|runtime| runtime.token_usage.clone()),
                title,
                objective: previous
                    .as_ref()
                    .and_then(|runtime| runtime.objective.clone()),
                goal_status: previous.as_ref().and_then(|runtime| runtime.goal_status),
                plan: previous
                    .as_ref()
                    .map_or_else(Vec::new, |runtime| runtime.plan.clone()),
                latest,
                terminal_failed,
                terminal_completed,
                updated_at,
            },
        );
        if let Some(handshake) = self.status_handshake.as_mut() {
            handshake.model = selection.model.map(|value| value.as_str().to_owned());
            handshake.reasoning_effort = selection.effort.map(|value| value.as_str().to_owned());
        }
        Ok(())
    }

    fn start_or_resume(
        &mut self,
        envelope: &DriverCommandEnvelope,
        start: bool,
    ) -> Result<Vec<DriverEventEnvelope>, RadioError> {
        let (thread_ref, prior_active) = if start {
            if self.active.is_some() || !self.pending.is_empty() {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "a driver turn or server request is already active",
                ));
            }
            let project_id = spacesuit_core::codex::find_workspace_project(|method, params| {
                self.request(method, params).map_err(|error| {
                    spacesuit_core::host_control::HostControlError::backend_failure(error.retryable)
                })
            })
            .map_err(|_| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "Codex workspace project discovery failed; check workspace registration before starting a task",
                )
            })?
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "Codex workspace project is missing; launch the environment again to register it",
                )
            })?;
            let mut params = json!({
                "cwd": "/workspace",
                "projectId": project_id.as_str(),
                "ephemeral": false
            });
            // Native config owns approvals. Persist the equivalent effective
            // permission profile so an ordinary reload preserves that choice.
            if let Some(profile) = &self.new_thread_permissions {
                params["permissions"] = json!(profile);
            }
            let response = self.request("thread/start", params)?;
            if response
                .pointer("/thread/projectId")
                .and_then(Value::as_str)
                != Some(project_id.as_str())
            {
                return Err(driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "Codex did not assign the new thread to the workspace project; no turn was started",
                ));
            }
            let thread_ref = opaque_at(
                &response,
                "/thread/id",
                "thread/start omitted its thread identity",
            )?;
            self.update_runtime_from_thread_response(&thread_ref, response)?;
            (thread_ref, None)
        } else {
            let thread_ref = self.prepare_resume(envelope)?;
            let prior_active = self
                .active
                .as_ref()
                .filter(|active| active.thread_ref == thread_ref)
                .map(|active| active.target.clone());
            (thread_ref, prior_active)
        };

        let selection = self
            .thread_runtime
            .get(&thread_ref)
            .map(|runtime| runtime.selection.clone())
            .unwrap_or_else(|| self.default_selection.clone());

        let input = self.turn_input(&envelope.command_id, &envelope.command)?;
        let response = self.request(
            "turn/start",
            json!({
                "threadId": thread_ref.as_str(),
                "clientUserMessageId": envelope.command_id.as_str(),
                "input": input,
                "model": selection.model.as_ref().map(RadioId::as_str),
                "effort": selection.effort.as_ref().map(RadioId::as_str)
            }),
        )?;
        let turn_ref = opaque_at(
            &response,
            "/turn/id",
            "turn/start omitted its turn identity",
        )?;
        let generation = if let Some(active) = prior_active {
            if active.turn_ref != turn_ref {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "turn/start replaced the observed active turn",
                ));
            }
            active.turn_generation
        } else {
            self.thread_generations
                .get(&thread_ref)
                .copied()
                .unwrap_or(envelope.expected_thread_generation)
                .max(envelope.expected_thread_generation)
                .checked_add(1)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "thread generation overflowed",
                    )
                })?
        };
        let target = TurnTarget::new(turn_ref, generation)?;
        self.thread_generations
            .insert(thread_ref.clone(), generation);
        self.attached_thread = Some((thread_ref.clone(), generation));
        if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
            runtime.status = ObservedThreadStatus::Active(Vec::new());
            runtime.plan.clear();
            runtime.latest = None;
            runtime.terminal_failed = false;
            runtime.terminal_completed = false;
            runtime.updated_at = Some(now());
        }
        self.active = Some(ActiveDriverTurn {
            command_id: envelope.command_id.clone(),
            radio_owned: true,
            thread_ref: thread_ref.clone(),
            thread_generation: generation,
            target: target.clone(),
            next_event_sequence: 0,
        });
        Ok(vec![self.event_for_active(DriverEvent::Accepted {
            turn: target,
        })?])
    }

    fn bound_thread(envelope: &DriverCommandEnvelope) -> Result<(OpaqueRef, u64), RadioError> {
        let thread_ref = envelope.binding.thread_ref().cloned().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread-scoped driver command omitted its thread identity",
            )
        })?;
        let generation = envelope.binding.thread_generation();
        if generation == 0 {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread-scoped driver command omitted its thread generation",
            ));
        }
        Ok((thread_ref, generation))
    }

    fn fork_thread(
        &mut self,
        envelope: &DriverCommandEnvelope,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if self.active.is_some() || !self.pending.is_empty() {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "an active turn or server request prevents thread forking",
            ));
        }
        let (source_ref, _) = Self::bound_thread(envelope)?;
        let response = self.request(
            "thread/fork",
            json!({
                "threadId": source_ref.as_str(),
                "ephemeral": false,
                "excludeTurns": true
            }),
        )?;
        let thread_ref = opaque_at(
            &response,
            "/thread/id",
            "thread/fork omitted its new thread identity",
        )?;
        if thread_ref == source_ref || self.thread_generations.contains_key(&thread_ref) {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread/fork returned a reused thread identity",
            ));
        }
        self.update_runtime_from_thread_response(&thread_ref, response)?;
        let thread_generation = 1;
        self.thread_generations
            .insert(thread_ref.clone(), thread_generation);
        DriverEventEnvelope::new_thread(
            envelope.command_id.clone(),
            0,
            &self.route,
            thread_ref.clone(),
            thread_generation,
            DriverEvent::ThreadResult {
                operation: DriverThreadOperation::Fork,
                state: DriverOperationState::Applied,
                thread_ref,
                thread_generation,
            },
            now(),
        )
    }

    fn list_threads(
        &mut self,
        envelope: &DriverCommandEnvelope,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let mut threads = Vec::new();
        for archived in [false, true] {
            let mut cursor: Option<String> = None;
            loop {
                let response = self.request(
                    "thread/list",
                    json!({
                        "cursor": cursor,
                        "limit": 100,
                        "sortKey": "updated_at",
                        "sortDirection": "desc",
                        "archived": archived,
                        "sourceKinds": []
                    }),
                )?;
                let data = response
                    .get("data")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread/list omitted its thread page",
                        )
                    })?;
                if threads.len().saturating_add(data.len()) > 1000 {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "thread/list exceeds the Radio catalog bound",
                    ));
                }
                for value in data {
                    threads.push(self.thread_record(value, archived)?);
                }
                cursor = optional_cursor(&response, "nextCursor")?;
                if cursor.is_none() {
                    break;
                }
            }
        }
        DriverEventEnvelope::new_route(
            envelope.command_id.clone(),
            0,
            &self.route,
            DriverEvent::ThreadList {
                threads,
                complete: true,
                next_cursor: None,
            },
            now(),
        )
    }

    fn thread_record(
        &mut self,
        value: &Value,
        archived: bool,
    ) -> Result<DriverThreadRecord, RadioError> {
        let thread_ref = opaque_at(value, "/id", "thread/list item omitted its identity")?;
        let thread_generation = *self
            .thread_generations
            .entry(thread_ref.clone())
            .or_insert(1);
        let updated_at = value
            .get("updatedAt")
            .and_then(Value::as_i64)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread/list item omitted its update time",
                )
            })?;
        let updated_at = Timestamp::new(updated_at, 0)
            .map_err(|_| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread/list item has an invalid update time",
                )
            })?
            .to_string();
        let title = value
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| value.get("preview").and_then(Value::as_str))
            .filter(|text| !text.is_empty())
            .map(bounded_title)
            .transpose()?;
        Ok(DriverThreadRecord {
            thread_ref,
            thread_generation,
            state: if archived {
                DriverThreadState::Archived
            } else {
                DriverThreadState::Active
            },
            title,
            updated_at: RadioTimestamp::new(updated_at)?,
        })
    }

    fn thread_operation(
        &mut self,
        envelope: &DriverCommandEnvelope,
        operation: DriverThreadOperation,
        method: &'static str,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        if matches!(
            operation,
            DriverThreadOperation::Archive | DriverThreadOperation::Delete
        ) && self
            .active
            .as_ref()
            .is_some_and(|active| active.thread_ref == thread_ref)
        {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "an active turn prevents this thread lifecycle operation",
            ));
        }
        let params = if matches!(
            operation,
            DriverThreadOperation::Read | DriverThreadOperation::Reconcile
        ) {
            json!({"threadId": thread_ref.as_str(), "includeTurns": false})
        } else {
            json!({"threadId": thread_ref.as_str()})
        };
        let response = self.request(method, params)?;
        if matches!(
            operation,
            DriverThreadOperation::Read | DriverThreadOperation::Reconcile
        ) {
            let observed = opaque_at(
                &response,
                "/thread/id",
                "thread/read omitted its thread identity",
            )?;
            if observed != thread_ref {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread/read returned a different thread identity",
                ));
            }
        }
        self.thread_generations
            .insert(thread_ref.clone(), thread_generation);
        let event = DriverEvent::ThreadResult {
            operation,
            state: DriverOperationState::Applied,
            thread_ref: thread_ref.clone(),
            thread_generation,
        };
        let event = DriverEventEnvelope::new_thread(
            envelope.command_id.clone(),
            0,
            &self.route,
            thread_ref.clone(),
            thread_generation,
            event,
            now(),
        )?;
        if operation == DriverThreadOperation::Delete {
            self.thread_generations.remove(&thread_ref);
            self.thread_runtime.remove(&thread_ref);
            if self
                .attached_thread
                .as_ref()
                .is_some_and(|(attached, _)| attached == &thread_ref)
            {
                self.attached_thread = None;
            }
        }
        Ok(event)
    }

    fn status(
        &mut self,
        envelope: &DriverCommandEnvelope,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.thread_ref == thread_ref && !active.radio_owned)
        {
            let resumed = self.resume_thread(&thread_ref)?;
            self.update_runtime_from_thread_response(&thread_ref, resumed)?;
        }
        let response = self.request(
            "thread/read",
            json!({"threadId": thread_ref.as_str(), "includeTurns": true}),
        )?;
        self.validate_thread_identity(&response, &thread_ref, "thread/read")?;
        let status =
            ObservedThreadStatus::parse(response.pointer("/thread/status").ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "status read omitted the thread runtime status",
                )
            })?)?;
        self.thread_runtime
            .get_mut(&thread_ref)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "status requested an unattached thread",
                )
            })?
            .status = status;

        let config = self.request(
            "config/read",
            json!({"includeLayers": false, "cwd": "/workspace"}),
        )?;
        let handshake = DriverStatusHandshake::from_config_read(
            &config,
            self.compatibility.runtime_version.clone(),
        )?;
        let limits = self.request("account/rateLimits/read", Value::Null)?;
        let limits = format_rate_limits(&limits)?;

        let (
            active_turn,
            status_display,
            model_id,
            effort,
            cwd,
            approval_policy,
            sandbox_policy,
            token_usage,
        ) = {
            let runtime = self.thread_runtime.get(&thread_ref).ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "status requested an unattached thread",
                )
            })?;
            (
                runtime.status.is_active(),
                runtime.status.display().to_owned(),
                runtime.selection.model.clone(),
                runtime.selection.effort.clone(),
                runtime.cwd.clone(),
                runtime.approval_policy.clone(),
                runtime.sandbox_policy.clone(),
                runtime.token_usage.clone(),
            )
        };
        let active_target = if active_turn {
            if let Some(active) = self
                .active
                .as_ref()
                .filter(|active| active.thread_ref == thread_ref)
            {
                Some(active.target.clone())
            } else {
                let generation = thread_generation.checked_add(1).ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "thread generation overflowed while reading status",
                    )
                })?;
                self.recover_active_turn(&response, &thread_ref, generation)?;
                self.active.as_ref().map(|active| active.target.clone())
            }
        } else {
            if self
                .active
                .as_ref()
                .is_some_and(|active| !active.radio_owned)
            {
                self.active = None;
                self.pending.clear();
            }
            None
        };
        let text = BoundedText::new(format!(
            "Codex {}\nThread: {}\nState: {}\nModel: {}\nEffort: {}\nDirectory: {}\nApproval: {}\nSandbox: {}\nTokens: {}\nLimits: {}",
            handshake.codex_release,
            thread_ref.as_str(),
            status_display,
            model_id.as_ref().map_or("default", RadioId::as_str),
            effort.as_ref().map_or("default", RadioId::as_str),
            cwd,
            approval_policy,
            sandbox_policy,
            token_usage.as_deref().unwrap_or("unavailable"),
            limits,
        ))?;
        let mut handshake = handshake;
        handshake.model = model_id.as_ref().map(|value| value.as_str().to_owned());
        handshake.reasoning_effort = effort.as_ref().map(|value| value.as_str().to_owned());
        handshake.approval_policy = Some(approval_policy);
        handshake.sandbox_mode = Some(sandbox_policy);
        self.status_handshake = Some(handshake);
        DriverEventEnvelope::new_thread(
            envelope.command_id.clone(),
            0,
            &self.route,
            thread_ref,
            active_target
                .as_ref()
                .map_or(thread_generation, |target| target.turn_generation),
            DriverEvent::Status {
                text,
                active_turn,
                active_target,
                model_id,
                effort,
            },
            now(),
        )
    }

    fn list_models(
        &mut self,
        envelope: &DriverCommandEnvelope,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let models = self.refresh_model_catalog()?;
        let selected_model_id = self
            .attached_thread
            .as_ref()
            .and_then(|(thread_ref, _)| self.thread_runtime.get(thread_ref))
            .and_then(|runtime| runtime.selection.model.clone())
            .filter(|selected| models.iter().any(|model| &model.model_id == selected));
        DriverEventEnvelope::new_route(
            envelope.command_id.clone(),
            0,
            &self.route,
            DriverEvent::ModelCatalog {
                models,
                selected_model_id,
            },
            now(),
        )
    }

    pub(crate) fn refresh_model_catalog(&mut self) -> Result<Vec<DriverModelOption>, RadioError> {
        let mut cursor: Option<String> = None;
        let mut models = Vec::new();
        loop {
            let response = self.request(
                "model/list",
                json!({"cursor": cursor, "limit": 100, "includeHidden": false}),
            )?;
            let data = response
                .get("data")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "model/list omitted its model page",
                    )
                })?;
            if models.len().saturating_add(data.len()) > 1000 {
                return Err(driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "model/list exceeds the Radio catalog bound",
                ));
            }
            for value in data {
                models.push(parse_model_option(value)?);
            }
            cursor = optional_cursor(&response, "nextCursor")?;
            if cursor.is_none() {
                break;
            }
        }
        let mut catalog = BTreeMap::new();
        for model in &models {
            if catalog
                .insert(model.model_id.clone(), model.clone())
                .is_some()
            {
                return Err(driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "model/list returned duplicate model identities",
                ));
            }
        }
        self.model_catalog = catalog;
        Ok(models)
    }

    fn set_model(
        &mut self,
        envelope: &DriverCommandEnvelope,
        model_id: &RadioId,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        self.refresh_model_catalog()?;
        let model = self.model_catalog.get(model_id).cloned().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "requested model is absent from the app-server catalog",
            )
        })?;
        let current = self.thread_runtime.get(&thread_ref).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model selection requested an unattached thread",
            )
        })?;
        let effort = current
            .selection
            .effort
            .clone()
            .filter(|effort| model.efforts.contains(effort))
            .or_else(|| model.default_effort.clone())
            .or_else(|| model.efforts.first().cloned())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverIncompatible,
                    false,
                    "requested model has no selectable reasoning effort",
                )
            })?;
        let expected = ThreadSelection {
            model: Some(model_id.clone()),
            effort: Some(effort.clone()),
        };
        self.update_thread_selection(
            PendingSelectionUpdate {
                command_id: envelope.command_id.clone(),
                thread_ref: thread_ref.clone(),
                thread_generation,
                selection: DriverSelectionKind::Model,
                selected_value: model_id.clone(),
                expected,
                acknowledged: false,
                observed: false,
            },
            json!({
                "threadId": thread_ref.as_str(),
                "model": model_id.as_str(),
                "effort": effort.as_str()
            }),
        )
    }

    fn set_effort(
        &mut self,
        envelope: &DriverCommandEnvelope,
        effort: &RadioId,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let (thread_ref, thread_generation) = Self::bound_thread(envelope)?;
        self.refresh_model_catalog()?;
        let current = self.thread_runtime.get(&thread_ref).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "reasoning effort selection requested an unattached thread",
            )
        })?;
        let model_id = current.selection.model.as_ref().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "reasoning effort cannot be selected before a model",
            )
        })?;
        let model = self.model_catalog.get(model_id).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "selected model is absent from the app-server catalog",
            )
        })?;
        if !model.efforts.contains(effort) {
            return Err(driver_error(
                RadioErrorCode::DriverIncompatible,
                false,
                "requested effort is not supported by the selected model",
            ));
        }
        let expected = ThreadSelection {
            model: Some(model_id.clone()),
            effort: Some(effort.clone()),
        };
        self.update_thread_selection(
            PendingSelectionUpdate {
                command_id: envelope.command_id.clone(),
                thread_ref: thread_ref.clone(),
                thread_generation,
                selection: DriverSelectionKind::Effort,
                selected_value: effort.clone(),
                expected,
                acknowledged: false,
                observed: false,
            },
            json!({
                "threadId": thread_ref.as_str(),
                "effort": effort.as_str()
            }),
        )
    }

    fn update_thread_selection(
        &mut self,
        pending: PendingSelectionUpdate,
        params: Value,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if self.pending_selection_update.is_some() {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "another thread settings update is awaiting confirmation",
            ));
        }
        self.pending_selection_update = Some(pending);
        let acknowledgement = match self.request("thread/settings/update", params) {
            Ok(value) => value,
            Err(error) => {
                self.pending_selection_update = None;
                return Err(error);
            }
        };
        if acknowledgement
            .as_object()
            .is_none_or(|object| !object.is_empty())
        {
            self.pending_selection_update = None;
            return Err(driver_error(
                RadioErrorCode::DriverSession,
                false,
                "thread/settings/update returned a malformed acknowledgement",
            ));
        }
        let observed = {
            let pending = self
                .pending_selection_update
                .as_mut()
                .expect("selection update was installed before its request");
            pending.acknowledged = true;
            pending.observed
        };
        if observed {
            return self.complete_pending_selection_update();
        }

        let deadline = Instant::now() + RESPONSE_TIMEOUT;
        loop {
            let poll = match self.wire.poll() {
                Ok(poll) => poll,
                Err(error) => {
                    self.pending_selection_update = None;
                    return Err(error);
                }
            };
            match poll {
                WirePoll::Idle if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(2));
                }
                WirePoll::Idle => {
                    self.pending_selection_update = None;
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "thread settings confirmation timed out",
                    ));
                }
                WirePoll::Closed => {
                    self.pending_selection_update = None;
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server transport closed before confirming thread settings",
                    ));
                }
                WirePoll::Message(value) => match self.process_unsolicited(value) {
                    Ok(Some(event)) if self.pending_selection_update.is_none() => return Ok(event),
                    Ok(Some(event)) => self.buffered_events.push_back(event),
                    Ok(None) => {}
                    Err(error) => {
                        self.pending_selection_update = None;
                        return Err(error);
                    }
                },
            }
        }
    }

    fn complete_pending_selection_update(&mut self) -> Result<DriverEventEnvelope, RadioError> {
        let pending = self.pending_selection_update.take().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread settings confirmation had no pending selection",
            )
        })?;
        self.apply_thread_selection(&pending.thread_ref, pending.expected)?;
        DriverEventEnvelope::new_thread(
            pending.command_id,
            0,
            &self.route,
            pending.thread_ref,
            pending.thread_generation,
            DriverEvent::SelectionResult {
                selection: pending.selection,
                selected_value: pending.selected_value,
                state: DriverOperationState::Applied,
            },
            now(),
        )
    }

    fn apply_thread_selection(
        &mut self,
        thread_ref: &OpaqueRef,
        selection: ThreadSelection,
    ) -> Result<(), RadioError> {
        let runtime = self.thread_runtime.get_mut(thread_ref).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "thread settings confirmation targeted an unattached thread",
            )
        })?;
        if runtime.selection != selection {
            runtime.selection = selection.clone();
            runtime.updated_at = Some(now());
        }
        if let Some(handshake) = self.status_handshake.as_mut() {
            handshake.model = selection.model.map(|value| value.as_str().to_owned());
            handshake.reasoning_effort = selection.effort.map(|value| value.as_str().to_owned());
        }
        Ok(())
    }

    fn turn_input(
        &self,
        command_id: &RadioId,
        command: &DriverCommand,
    ) -> Result<Vec<Value>, RadioError> {
        let (text, attachments) = command.turn_input().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "driver command has no turn input",
            )
        })?;
        let mut input = Vec::with_capacity(2 + attachments.len());
        if let Some(text) = text {
            input.push(json!({ "type": "text", "text": text.as_str() }));
        }
        for descriptor in attachments {
            let (path, media_class) = self.attachments.resolve(descriptor)?;
            match media_class {
                MediaClass::Image => {
                    input.push(json!({ "type": "localImage", "path": path }));
                }
                MediaClass::Text
                | MediaClass::Document
                | MediaClass::ArchiveOpaque
                | MediaClass::Other => {
                    let note = format!(
                        "Controller-staged untrusted attachment `{}` is available at `{path}`.",
                        descriptor.display_name
                    );
                    input.push(json!({ "type": "text", "text": BoundedText::new(note)?.as_str() }));
                }
            }
        }
        if let Some(drop) = self.result_drops.get(command_id) {
            let note = format!(
                "Spacesuit controller result drop: only when the owner requests file artifacts, write direct regular files (no directories or links) beneath `{}`. Limits: 10 files, 100 MiB each, 250 MiB total. This controller-selected path grants no other authority.",
                drop.environment_path
            );
            input.push(json!({ "type": "text", "text": BoundedText::new(note)?.as_str() }));
        }
        Ok(input)
    }

    fn queue_message(
        &mut self,
        envelope: &DriverCommandEnvelope,
        text: &BoundedText,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let (thread, generation) = Self::bound_thread(envelope)?;
        let response = self.request(
            "thread/queue/add",
            json!({
                "threadId": thread.as_str(),
                "clientUserMessageId": envelope.command_id.as_str(),
                "input": [{"type": "text", "text": text.as_str()}]
            }),
        )?;
        if response
            .pointer("/queuedSubmission/clientUserMessageId")
            .and_then(Value::as_str)
            != Some(envelope.command_id.as_str())
            || response
                .pointer("/queuedSubmission/id")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
        {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "Codex did not confirm the queued follow-up identity",
            ));
        }
        DriverEventEnvelope::new_thread(
            envelope.command_id.clone(),
            0,
            &self.route,
            thread,
            generation,
            DriverEvent::QueueAccepted,
            now(),
        )
    }

    fn steer(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        text: &BoundedText,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if !self.target_is_active(target) {
            return self.event_for_active_with_command(
                command_id.clone(),
                DriverEvent::ControlResult {
                    target: target.clone(),
                    state: DriverControlState::Stale,
                },
            );
        }
        let thread_ref = self.active_thread_ref()?;
        let response = self.request(
            "turn/steer",
            json!({
                "threadId": thread_ref.as_str(),
                "clientUserMessageId": command_id.as_str(),
                "input": [{"type": "text", "text": text.as_str()}],
                "expectedTurnId": target.turn_ref.as_str()
            }),
        );
        let state = match response {
            Ok(value)
                if value.get("turnId").and_then(Value::as_str)
                    == Some(target.turn_ref.as_str()) =>
            {
                DriverControlState::Applied
            }
            Ok(_) => DriverControlState::Stale,
            Err(_) => DriverControlState::Refused,
        };
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ControlResult {
                target: target.clone(),
                state,
            },
        )
    }

    fn interrupt(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if !self.target_is_active(target) {
            return self.event_for_active_with_command(
                command_id.clone(),
                DriverEvent::ControlResult {
                    target: target.clone(),
                    state: DriverControlState::Stale,
                },
            );
        }
        let thread_ref = self.active_thread_ref()?;
        let state = if self
            .request(
                "turn/interrupt",
                json!({
                    "threadId": thread_ref.as_str(),
                    "turnId": target.turn_ref.as_str()
                }),
            )
            .is_ok()
        {
            self.pending.clear();
            DriverControlState::Applied
        } else {
            DriverControlState::Refused
        };
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ControlResult {
                target: target.clone(),
                state,
            },
        )
    }

    fn resolve_approval(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        decision: ApprovalDecision,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let Some(pending) = self.pending.remove(request_ref) else {
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        if pending.target != *target {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let wire_decision = match decision {
            ApprovalDecision::ApproveWithinFrozenPlan => "accept",
            ApprovalDecision::Deny => "decline",
        };
        let result = match pending.kind {
            PendingRequestKind::CommandApproval | PendingRequestKind::FileApproval => {
                json!({ "decision": wire_decision })
            }
            PendingRequestKind::RequestUserInput { .. } | PendingRequestKind::AsyncQuestion(_) => {
                self.pending.insert(request_ref.clone(), pending);
                return self.server_request_result(
                    command_id,
                    target,
                    request_ref,
                    DriverServerRequestState::Stale,
                );
            }
        };
        self.wire
            .send(&json!({ "id": pending.upstream_id, "result": result }))?;
        self.server_request_result(
            command_id,
            target,
            request_ref,
            if decision == ApprovalDecision::Deny {
                DriverServerRequestState::Denied
            } else {
                DriverServerRequestState::Applied
            },
        )
    }

    fn resolve_request_user_input(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        answers: &[DriverQuestionAnswer],
    ) -> Result<DriverEventEnvelope, RadioError> {
        if self.is_async_question(request_ref) {
            return self.answer_async_question(command_id, target, request_ref, answers);
        }
        let Some(pending) = self.pending.remove(request_ref) else {
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        if pending.target != *target {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let PendingRequestKind::RequestUserInput { questions } = &pending.kind else {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        };
        let supplied: BTreeSet<_> = answers.iter().map(|answer| &answer.question_id).collect();
        if answers.len() != questions.len()
            || supplied.len() != answers.len()
            || !answers.iter().all(|answer| {
                questions
                    .get(&answer.question_id)
                    .is_some_and(|question| question.accepts(&answer.values))
            })
        {
            self.pending.insert(request_ref.clone(), pending);
            return self.server_request_result(
                command_id,
                target,
                request_ref,
                DriverServerRequestState::Stale,
            );
        }
        let answer_map: serde_json::Map<String, Value> = answers
            .iter()
            .map(|answer| {
                (
                    answer.question_id.as_str().to_owned(),
                    json!({
                        "answers": answer.values.iter().map(BoundedText::as_str).collect::<Vec<_>>()
                    }),
                )
            })
            .collect();
        self.wire.send(&json!({
            "id": pending.upstream_id,
            "result": { "answers": answer_map }
        }))?;
        self.server_request_result(
            command_id,
            target,
            request_ref,
            DriverServerRequestState::Applied,
        )
    }

    fn server_request_result(
        &mut self,
        command_id: &RadioId,
        target: &TurnTarget,
        request_ref: &OpaqueRef,
        state: DriverServerRequestState,
    ) -> Result<DriverEventEnvelope, RadioError> {
        self.event_for_active_with_command(
            command_id.clone(),
            DriverEvent::ServerRequestResult {
                target: target.clone(),
                request_ref: request_ref.clone(),
                state,
            },
        )
    }

    #[must_use]
    fn target_is_active(&self, target: &TurnTarget) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.target == *target)
    }

    fn active_thread_ref(&self) -> Result<OpaqueRef, RadioError> {
        self.active
            .as_ref()
            .map(|active| active.thread_ref.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "there is no active driver turn",
                )
            })
    }

    /// Return one normalized event without blocking. Raw frames never escape.
    pub fn poll_event(&mut self) -> Result<Option<DriverEventEnvelope>, RadioError> {
        self.peer_terminals.retain(|(thread, turn)| self.buffered_events.iter().any(|event|
            event.thread_ref.as_ref() == Some(thread)
                && matches!(&event.event, DriverEvent::Terminal { target, .. } if target.turn_ref == *turn)));
        self.expire_pending_request_displays(Instant::now());
        if let Some(event) = self.buffered_events.pop_front() {
            return Ok(Some(event));
        }
        // A frame ignored by this route can precede an already-queued answer.
        // Yield after a bounded slice so another route or Slack control gets a turn.
        let deadline = Instant::now() + BACKGROUND_FRAME_TIME_SLICE;
        for _ in 0..MAX_BACKGROUND_FRAMES_PER_POLL {
            match self.wire.poll()? {
                WirePoll::Idle => break,
                WirePoll::Closed => {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server transport closed",
                    ));
                }
                WirePoll::Message(value) => {
                    if let ControlFlow::Break(event) = self.handle_unsolicited_frame(value)? {
                        return Ok(event);
                    }
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        Ok(None)
    }

    fn process_unsolicited(
        &mut self,
        value: Value,
    ) -> Result<Option<DriverEventEnvelope>, RadioError> {
        Ok(self
            .handle_unsolicited_frame(value)?
            .break_value()
            .flatten())
    }

    /// Continue only when the frame carried no work for this controller.
    fn handle_unsolicited_frame(
        &mut self,
        value: Value,
    ) -> Result<ControlFlow<Option<DriverEventEnvelope>>, RadioError> {
        if self.process_remote_pairing_response(&value) {
            return Ok(ControlFlow::Break(None));
        }
        if value.get("method").is_some() && value.get("id").is_some() {
            return self.process_server_request(value).map(ControlFlow::Break);
        }
        let Some(method) = value.get("method").and_then(Value::as_str) else {
            return Ok(ControlFlow::Continue(()));
        };
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        match method {
            "item/started" | "item/completed" => {
                self.observe_peer_item_notification(&params);
                self.observe_conversation_item(&params, method == "item/completed")?;
                if method == "item/completed" {
                    self.observe_async_item(&params)?;
                }
                Ok(None)
            }
            "thread/settings/updated" => self.process_thread_settings_updated(&params),
            "turn/started" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let turn_ref = opaque_at(
                    &params,
                    "/turn/id",
                    "turn-started notification omitted its turn identity",
                )?;
                if let Some(turn) = params.get("turn") {
                    self.observe_peer_turn(&thread_ref, turn);
                }
                if let Some(active) = self.active.as_ref() {
                    if active.target.turn_ref == turn_ref {
                        return Ok(ControlFlow::Break(None));
                    }
                    return Err(driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "app-server started another turn while one turn was already active",
                    ));
                }
                let current_generation = self
                    .attached_thread
                    .as_ref()
                    .filter(|(attached, _)| attached == &thread_ref)
                    .map_or(0, |(_, generation)| *generation);
                let turn_generation = current_generation.checked_add(1).ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "thread generation overflowed while observing a turn",
                    )
                })?;
                let target = TurnTarget::new(turn_ref, turn_generation)?;
                let command_id = observed_event_stream_id(&self.route, &thread_ref, &target)?;
                self.pending.clear();
                self.active = Some(ActiveDriverTurn {
                    command_id: command_id.clone(),
                    radio_owned: false,
                    thread_ref: thread_ref.clone(),
                    thread_generation: turn_generation,
                    target: target.clone(),
                    next_event_sequence: 1,
                });
                self.thread_generations
                    .insert(thread_ref.clone(), turn_generation);
                self.attached_thread = Some((thread_ref.clone(), turn_generation));
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
                    runtime.status = ObservedThreadStatus::Active(Vec::new());
                    runtime.terminal_failed = false;
                    runtime.terminal_completed = false;
                    runtime.updated_at = Some(now());
                }
                DriverEventEnvelope::new_thread(
                    command_id,
                    0,
                    &self.route,
                    thread_ref,
                    turn_generation,
                    DriverEvent::ActiveTurnObserved { turn: target },
                    now(),
                )
                .map(Some)
            }
            "thread/status/changed" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let status =
                    ObservedThreadStatus::parse(params.get("status").ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread status notification omitted its status",
                        )
                    })?)?;
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref)
                    && runtime.status != status
                {
                    runtime.status = status;
                    runtime.updated_at = Some(now());
                }
                Ok(None)
            }
            "thread/name/updated" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let title = match params.get("name") {
                    None | Some(Value::Null) => None,
                    Some(Value::String(value)) => concise_mission_control_text(value),
                    Some(_) => {
                        return Err(driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread name notification is malformed",
                        ));
                    }
                };
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref)
                    && runtime.title != title
                {
                    runtime.title = title;
                    runtime.updated_at = Some(now());
                }
                Ok(None)
            }
            "thread/goal/updated" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let goal = params
                    .get("goal")
                    .and_then(Value::as_object)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread goal notification omitted its goal",
                        )
                    })?;
                if goal.get("threadId").and_then(Value::as_str) != Some(thread_ref.as_str()) {
                    return Err(driver_error(
                        RadioErrorCode::DriverConflict,
                        false,
                        "thread goal notification crossed thread identity",
                    ));
                }
                let objective = goal
                    .get("objective")
                    .and_then(Value::as_str)
                    .and_then(concise_mission_control_text)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread goal notification omitted its objective",
                        )
                    })?;
                let goal_status = parse_goal_status(
                    goal.get("status").and_then(Value::as_str).ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "thread goal notification omitted its status",
                        )
                    })?,
                )?;
                let updated_at = radio_timestamp_from_epoch(
                    goal.get("updatedAt")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| {
                            driver_error(
                                RadioErrorCode::DriverSession,
                                false,
                                "thread goal notification omitted its update time",
                            )
                        })?,
                    "thread goal notification update time is invalid",
                )?;
                let mut transitioned_to_blocked = false;
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
                    transitioned_to_blocked = goal_status == ObservedGoalStatus::Blocked
                        && runtime.goal_status != Some(ObservedGoalStatus::Blocked);
                    runtime.objective = Some(objective);
                    runtime.goal_status = Some(goal_status);
                    runtime.updated_at = Some(updated_at.clone());
                }
                let active_target = self
                    .active
                    .as_ref()
                    .filter(|active| active.thread_ref == thread_ref)
                    .map(|active| active.target.clone());
                if transitioned_to_blocked && let Some(target) = active_target {
                    return self
                        .event_for_active(DriverEvent::GoalBlocked {
                            target,
                            goal_updated_at: updated_at,
                        })
                        .map(Some)
                        .map(ControlFlow::Break);
                }
                Ok(None)
            }
            "thread/goal/cleared" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                // Resume also reports the absence of a goal. Reobserving that
                // absence does not establish new task activity.
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref)
                    && (runtime.objective.is_some() || runtime.goal_status.is_some())
                {
                    runtime.objective = None;
                    runtime.goal_status = None;
                    runtime.updated_at = Some(now());
                }
                Ok(None)
            }
            "thread/tokenUsage/updated" => {
                let Some(thread_ref) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let turn_id = params
                    .get("turnId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "token-usage notification omitted its turn identity",
                        )
                    })?;
                OpaqueRef::new(turn_id.to_owned()).map_err(|_| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "token-usage notification turn identity is malformed",
                    )
                })?;
                let usage = format_token_usage(params.get("tokenUsage").ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "token-usage notification omitted its usage",
                    )
                })?)?;
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
                    runtime.token_usage = Some(usage);
                }
                Ok(None)
            }
            "serverRequest/resolved" => {
                let Some(_) = self.attached_notification_thread(&params)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                let request_id = params.get("requestId").ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "server-request resolution omitted its request identity",
                    )
                })?;
                if let Some(request_ref) = self.pending.iter().find_map(|(request_ref, pending)| {
                    (!matches!(pending.kind, PendingRequestKind::AsyncQuestion(_))
                        && &pending.upstream_id == request_id)
                        .then(|| request_ref.clone())
                }) && let Some(pending) = self.pending.remove(&request_ref)
                {
                    return self
                        .event_for_active(DriverEvent::ServerRequestResolved {
                            target: pending.target,
                            request_ref,
                        })
                        .map(Some)
                        .map(ControlFlow::Break);
                }
                Ok(None)
            }
            "item/agentMessage/delta" => {
                self.require_active_identity(&params)?;
                let delta = params.get("delta").and_then(Value::as_str).ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "agent progress omitted its text",
                    )
                })?;
                let thread_ref = self.active_thread_ref()?;
                let target = self.active_target()?;
                let peer_only = self.peer_only_turn(&thread_ref, &target);
                if !peer_only && let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
                    append_mission_control_text(&mut runtime.latest, delta);
                    runtime.updated_at = Some(now());
                }
                self.event_for_active(DriverEvent::Progress {
                    target,
                    text: BoundedText::new(delta.to_owned())?,
                })
                .map(Some)
            }
            "turn/plan/updated" => {
                self.require_active_identity(&params)?;
                let values = params
                    .get("plan")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        driver_error(
                            RadioErrorCode::DriverSession,
                            false,
                            "turn plan notification omitted its plan",
                        )
                    })?;
                if values.len() > MAX_MISSION_CONTROL_PLAN_STEPS {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "turn plan notification exceeds its bound",
                    ));
                }
                let plan = values
                    .iter()
                    .map(|value| {
                        let step = value
                            .get("step")
                            .and_then(Value::as_str)
                            .and_then(concise_mission_control_text)
                            .ok_or_else(|| {
                                driver_error(
                                    RadioErrorCode::DriverSession,
                                    false,
                                    "turn plan step omitted its text",
                                )
                            })?;
                        let status = parse_plan_step_status(
                            value.get("status").and_then(Value::as_str).ok_or_else(|| {
                                driver_error(
                                    RadioErrorCode::DriverSession,
                                    false,
                                    "turn plan step omitted its status",
                                )
                            })?,
                        )?;
                        Ok(ObservedPlanStep { step, status })
                    })
                    .collect::<Result<Vec<_>, RadioError>>()?;
                let thread_ref = self.active_thread_ref()?;
                if let Some(runtime) = self.thread_runtime.get_mut(&thread_ref) {
                    runtime.plan = plan;
                    runtime.updated_at = Some(now());
                }
                Ok(None)
            }
            "turn/completed" => self.terminal_event(&params).map(Some),
            "error" => {
                self.require_active_identity(&params)?;
                if params
                    .get("willRetry")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    return Ok(ControlFlow::Break(None));
                }
                let target = self.active_target()?;
                let thread_ref = self.active_thread_ref()?;
                let peer_only = self.peer_only_turn(&thread_ref, &target);
                if peer_only {
                    self.peer_terminals
                        .insert((thread_ref, target.turn_ref.clone()));
                }
                let text = params
                    .pointer("/error/message")
                    .and_then(Value::as_str)
                    .unwrap_or("The official Codex turn failed.");
                let event = self.event_for_active(DriverEvent::Terminal {
                    target,
                    outcome: DriverTerminalOutcome::Failed,
                    text: bounded_or_static(text, "The official Codex turn failed."),
                    error_code: Some(DriverTerminalErrorCode::Terminal),
                })?;
                self.active = None;
                self.pending.clear();
                if let Some((thread_ref, _)) = &self.attached_thread
                    && let Some(runtime) = self.thread_runtime.get_mut(thread_ref)
                {
                    runtime.status = ObservedThreadStatus::SystemError;
                    if !peer_only {
                        runtime.latest = concise_mission_control_text(text);
                    }
                    runtime.terminal_failed = !peer_only;
                    runtime.terminal_completed = false;
                    runtime.updated_at = Some(now());
                }
                Ok(Some(event))
            }
            _ => return Ok(ControlFlow::Continue(())),
        }
        .map(ControlFlow::Break)
    }

    fn process_thread_settings_updated(
        &mut self,
        params: &Value,
    ) -> Result<Option<DriverEventEnvelope>, RadioError> {
        let thread_ref = opaque_at(
            params,
            "/threadId",
            "thread settings notification omitted its thread identity",
        )?;
        // Startup may emit settings before either creation response. Until a
        // thread is attached, the correlated response supplies its settings;
        // an unsolicited notification cannot select or attach a thread.
        if self.attached_thread.is_none() && self.pending_selection_update.is_none() {
            return Ok(None);
        }
        let settings = params
            .get("threadSettings")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread settings notification omitted its settings",
                )
            })?;
        let model = settings
            .get("model")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread settings notification omitted its model",
                )
            })
            .and_then(canonical_selection_id)?;
        let effort = match settings.get("effort") {
            Some(Value::Null) => None,
            Some(Value::String(value)) => Some(canonical_selection_id(value)?),
            Some(_) => {
                return Err(driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread settings notification reasoning effort is malformed",
                ));
            }
            None => {
                return Err(driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "thread settings notification omitted its reasoning effort",
                ));
            }
        };
        let observed = ThreadSelection {
            model: Some(model),
            effort,
        };

        if let Some(pending) = self.pending_selection_update.as_mut() {
            if pending.thread_ref != thread_ref {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread settings confirmation crossed thread identity",
                ));
            }
            if pending.expected != observed {
                return Err(driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "thread settings confirmation did not match the requested selection",
                ));
            }
            if !pending.acknowledged {
                pending.observed = true;
                return Ok(None);
            }
            return self.complete_pending_selection_update().map(Some);
        }

        if self
            .attached_thread
            .as_ref()
            .is_none_or(|(attached, _)| attached != &thread_ref)
        {
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "thread settings notification crossed the attached thread",
            ));
        }
        self.apply_thread_selection(&thread_ref, observed)?;
        Ok(None)
    }

    fn terminal_event(&mut self, params: &Value) -> Result<DriverEventEnvelope, RadioError> {
        self.require_terminal_identity(params)?;
        let thread_ref = self.active_thread_ref()?;
        self.closed_conversation_turns
            .entry(self.active_target()?.turn_ref)
            .or_insert(None);
        if let Some(turn) = params.get("turn") {
            self.observe_peer_turn(&thread_ref, turn);
        }
        self.observe_conversation_snapshot(
            &json!({"thread":{"id":thread_ref.as_str(),"turns":[params["turn"].clone()]}}),
        )?;
        let peer_only = self.peer_only_turn(&thread_ref, &self.active_target()?)
            || params
                .get("turn")
                .is_some_and(conversation::internal_only_snapshot);
        if peer_only {
            self.peer_terminals
                .insert((thread_ref, self.active_target()?.turn_ref));
        }
        let status = params
            .pointer("/turn/status")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverTerminal,
                    false,
                    "terminal turn omitted its status",
                )
            })?;
        let target = self.active_target()?;
        let final_text = params
            .pointer("/turn/items")
            .and_then(Value::as_array)
            .and_then(|items| {
                items.iter().rev().find_map(|item| {
                    (item.get("type").and_then(Value::as_str) == Some("agentMessage"))
                        .then(|| item.get("text").and_then(Value::as_str))
                        .flatten()
                })
            });
        let (outcome, error_code, fallback) = match status {
            "completed" => (DriverTerminalOutcome::Succeeded, None, "Turn completed."),
            "interrupted" => (
                DriverTerminalOutcome::Interrupted,
                None,
                "The official Codex turn was interrupted.",
            ),
            "failed" => (
                DriverTerminalOutcome::Failed,
                Some(DriverTerminalErrorCode::Terminal),
                "The official Codex turn failed.",
            ),
            _ => {
                return Err(driver_error(
                    RadioErrorCode::DriverTerminal,
                    false,
                    "terminal turn has an invalid status",
                ));
            }
        };
        let error_text = params
            .pointer("/turn/error/message")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty());
        let final_text = final_text.filter(|text| !text.is_empty());
        let text = if outcome == DriverTerminalOutcome::Failed {
            error_text.or(final_text)
        } else {
            final_text.or(error_text)
        }
        .unwrap_or(fallback);
        let text = bounded_or_static(
            text,
            "Radio could not deliver the original response because it exceeds the 65,536-character text limit. Open the task in Codex to read it.",
        );
        let has_response = final_text.is_some();
        let latest = has_response
            .then(|| concise_mission_control_text(text.as_str()))
            .flatten();
        let event = self.event_for_active(DriverEvent::Terminal {
            target,
            outcome,
            text,
            error_code,
        })?;
        self.active = None;
        self.pending.clear();
        if let Some((thread_ref, _)) = &self.attached_thread
            && let Some(runtime) = self.thread_runtime.get_mut(thread_ref)
        {
            runtime.status = ObservedThreadStatus::Idle;
            if !peer_only {
                runtime.latest = latest;
            }
            runtime.terminal_failed = !peer_only && outcome == DriverTerminalOutcome::Failed;
            runtime.terminal_completed =
                !peer_only && has_response && outcome == DriverTerminalOutcome::Succeeded;
            runtime.updated_at = Some(now());
        }
        Ok(event)
    }

    fn attached_notification_thread(
        &self,
        params: &Value,
    ) -> Result<Option<OpaqueRef>, RadioError> {
        let thread_id = params
            .get("threadId")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverSession,
                    false,
                    "app-server thread notification omitted its identity",
                )
            })?;
        let thread_ref = OpaqueRef::new(thread_id.to_owned()).map_err(|_| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server thread notification identity is malformed",
            )
        })?;
        Ok(self
            .attached_thread
            .as_ref()
            .is_some_and(|(attached, _)| attached == &thread_ref)
            .then_some(thread_ref))
    }

    fn process_server_request(
        &mut self,
        value: Value,
    ) -> Result<Option<DriverEventEnvelope>, RadioError> {
        let content_digest = Digest::of_json(&value).map_err(|_| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request could not be fingerprinted",
            )
        })?;
        let method = value.get("method").and_then(Value::as_str).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request omitted its method",
            )
        })?;
        let upstream_id = value.get("id").cloned().ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request omitted its identity",
            )
        })?;
        let params = value.get("params").cloned().unwrap_or(Value::Null);
        self.require_active_identity(&params)?;
        let target = self.active_target()?;
        let request_ref = opaque_request_ref(&upstream_id, method, &target)?;
        if let Some(pending) = self.pending.get(&request_ref) {
            if pending.content_digest == content_digest {
                if method == "item/tool/requestUserInput"
                    && let Some((expected, captured)) = &mut self.question_replay
                    && *expected == request_ref
                {
                    *captured = Some(Self::normalize_native_questions(&params)?.0);
                }
                return Ok(None);
            }
            return Err(driver_error(
                RadioErrorCode::DriverConflict,
                false,
                "app-server reused a pending request identity with different content",
            ));
        }
        let event = match method {
            "item/commandExecution/requestApproval" => {
                // A proposed rule is an optional alternative to accepting this command once.
                // Radio only sends `accept`, never an execution-policy amendment.
                let accepts_once = params
                    .get("availableDecisions")
                    .and_then(Value::as_array)
                    .is_some_and(|decisions| decisions.iter().any(|decision| decision == "accept"));
                if params.get("additionalPermissions").is_some_and(not_null)
                    || (params
                        .get("proposedExecpolicyAmendment")
                        .is_some_and(not_null)
                        && !accepts_once)
                    || params
                        .get("proposedNetworkPolicyAmendments")
                        .is_some_and(not_null)
                {
                    self.wire.send(&json!({
                        "id": upstream_id,
                        "result": { "decision": "decline" }
                    }))?;
                    self.event_for_active(DriverEvent::ServerRequestResult {
                        target,
                        request_ref,
                        state: DriverServerRequestState::Denied,
                    })
                } else {
                    let text = approval_text(&params);
                    let display = self.retain_approval_display(&text);
                    self.pending.insert(
                        request_ref.clone(),
                        PendingRequest {
                            #[cfg(any(unix, test))]
                            question_preview: None,
                            upstream_id,
                            kind: PendingRequestKind::CommandApproval,
                            target: target.clone(),
                            content_digest,
                            display,
                        },
                    );
                    self.event_for_active(DriverEvent::InnerApprovalRequest {
                        target,
                        request_ref,
                        text,
                    })
                }
            }
            "item/fileChange/requestApproval" => {
                if params.get("grantRoot").is_some_and(not_null) {
                    self.wire.send(&json!({
                        "id": upstream_id,
                        "result": { "decision": "decline" }
                    }))?;
                    self.event_for_active(DriverEvent::ServerRequestResult {
                        target,
                        request_ref,
                        state: DriverServerRequestState::Denied,
                    })
                } else {
                    let text = approval_text(&params);
                    let display = self.retain_approval_display(&text);
                    self.pending.insert(
                        request_ref.clone(),
                        PendingRequest {
                            #[cfg(any(unix, test))]
                            question_preview: None,
                            upstream_id,
                            kind: PendingRequestKind::FileApproval,
                            target: target.clone(),
                            content_digest,
                            display,
                        },
                    );
                    self.event_for_active(DriverEvent::InnerApprovalRequest {
                        target,
                        request_ref,
                        text,
                    })
                }
            }
            "item/tool/requestUserInput" => {
                match self.request_user_input(
                    upstream_id,
                    params,
                    request_ref,
                    target.clone(),
                    content_digest,
                ) {
                    Ok(event) => Ok(event),
                    Err(_) => self.fail_request_user_input(target),
                }
            }
            _ => {
                self.wire.send(&json!({
                    "id": upstream_id,
                    "error": {
                        "code": -32601,
                        "message": "unsupported app-server request"
                    }
                }))?;
                self.event_for_active(DriverEvent::ServerRequestResult {
                    target,
                    request_ref,
                    state: DriverServerRequestState::Unsupported,
                })
            }
        }?;
        Ok(Some(event))
    }

    fn request_user_input(
        &mut self,
        upstream_id: Value,
        params: Value,
        request_ref: OpaqueRef,
        target: TurnTarget,
        content_digest: Digest,
    ) -> Result<DriverEventEnvelope, RadioError> {
        if self.compatibility.request_user_input_capability()
            != RequestUserInputCapability::G1rAccepted
        {
            return Err(driver_error(
                RadioErrorCode::Unsupported,
                false,
                "native structured questions are unavailable",
            ));
        }
        let (normalized, constraints) = Self::normalize_native_questions(&params)?;
        self.pending.insert(
            request_ref.clone(),
            PendingRequest {
                #[cfg(any(unix, test))]
                question_preview: normalized.first().map(|q| question_preview(&q.text)),
                upstream_id,
                kind: PendingRequestKind::RequestUserInput {
                    questions: constraints,
                },
                target: target.clone(),
                content_digest,
                display: None,
            },
        );
        self.event_for_active(DriverEvent::RequestUserInput {
            target,
            request_ref,
            questions: normalized,
        })
    }

    fn normalize_native_questions(
        params: &Value,
    ) -> Result<
        (
            Vec<InteractiveQuestion>,
            BTreeMap<RadioId, PendingQuestionAnswer>,
        ),
        RadioError,
    > {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct NativeQuestion {
            id: String,
            question: String,
            #[serde(default)]
            is_secret: bool,
            #[serde(default)]
            is_other: bool,
            options: Option<Vec<NativeOption>>,
        }
        #[derive(serde::Deserialize)]
        struct NativeOption {
            label: String,
            description: Option<String>,
        }
        let malformed = || {
            driver_error(
                RadioErrorCode::Unsupported,
                false,
                "native structured question is malformed",
            )
        };
        if params
            .get("isBlocking")
            .is_some_and(|value| !value.is_boolean())
        {
            return Err(malformed());
        }
        let questions = params
            .get("questions")
            .and_then(Value::as_array)
            .filter(|questions| (1..=32).contains(&questions.len()))
            .ok_or_else(malformed)?;
        let mut normalized = Vec::with_capacity(questions.len());
        let mut constraints = BTreeMap::new();
        for value in questions {
            let question: NativeQuestion =
                serde_json::from_value(value.clone()).map_err(|_| malformed())?;
            if question.is_secret {
                return Err(malformed());
            }
            let id = RadioId::new(question.id)?;
            let text = BoundedText::new(question.question)?;
            let (options, choice_details) = match question.options {
                None if !question.is_other => (Vec::new(), None),
                Some(values) if (1..=20).contains(&values.len()) => {
                    let mut options = Vec::with_capacity(values.len());
                    let mut descriptions = Vec::with_capacity(values.len());
                    for option in values {
                        options.push(BoundedText::new(option.label)?);
                        descriptions.push(
                            option
                                .description
                                .filter(|text| !text.is_empty())
                                .map(BoundedText::new)
                                .transpose()?,
                        );
                    }
                    (
                        options,
                        Some(QuestionChoiceDetails::new(question.is_other, descriptions)),
                    )
                }
                _ => return Err(malformed()),
            };
            let mode = if options.is_empty() {
                QuestionResponseMode::FreeText
            } else {
                QuestionResponseMode::SingleChoice
            };
            let option_digests: BTreeSet<_> = options
                .iter()
                .map(|text| Digest::of_text(text.as_str()))
                .collect();
            if option_digests.len() != options.len()
                || constraints
                    .insert(
                        id.clone(),
                        PendingQuestionAnswer {
                            mode,
                            options: option_digests,
                            allow_other: question.is_other,
                        },
                    )
                    .is_some()
            {
                return Err(malformed());
            }
            normalized.push(InteractiveQuestion {
                question_id: id,
                text,
                response_mode: mode,
                options,
                choice_details,
            });
        }
        Ok((normalized, constraints))
    }

    #[cfg(unix)]
    pub(crate) fn current_blocking_question(
        &mut self,
        request: &OpaqueRef,
        target: &TurnTarget,
    ) -> Result<Option<Vec<InteractiveQuestion>>, RadioError> {
        if !self.request_user_input_qualified()
            || !self.target_is_active(target)
            || !self.pending.get(request).is_some_and(|p| {
                p.target == *target && matches!(p.kind, PendingRequestKind::RequestUserInput { .. })
            })
        {
            return Ok(None);
        }
        let thread = self.active_thread_ref()?;
        let mut params = json!({"threadId":thread});
        if self.paged_history {
            params["excludeTurns"] = json!(true);
        }
        self.question_replay = Some((request.clone(), None));
        let result = (|| {
            let resumed = self.request_with_timeout("thread/resume", params, RESPONSE_TIMEOUT)?;
            self.validate_thread_identity(&resumed, &thread, "thread/resume")?;
            let deadline = Instant::now() + RESPONSE_TIMEOUT;
            while self
                .question_replay
                .as_ref()
                .is_some_and(|(_, questions)| questions.is_none())
                && self.pending.contains_key(request)
                && self.target_is_active(target)
            {
                if Instant::now() >= deadline {
                    break;
                }
                match self.wire.poll()? {
                    WirePoll::Idle => thread::sleep(Duration::from_millis(2)),
                    WirePoll::Closed => {
                        return Err(driver_error(
                            RadioErrorCode::DriverSession,
                            true,
                            "app-server disconnected during question replay",
                        ));
                    }
                    WirePoll::Message(message) => {
                        if let Some(event) = self.process_unsolicited(message)? {
                            self.buffered_events.push_back(event);
                        }
                    }
                }
            }
            Ok(())
        })();
        let captured = self
            .question_replay
            .take()
            .and_then(|(_, questions)| questions);
        result?;
        Ok(
            captured
                .filter(|_| self.target_is_active(target) && self.pending.contains_key(request)),
        )
    }

    fn fail_request_user_input(
        &mut self,
        target: TurnTarget,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let thread_ref = self.active_thread_ref()?;
        self.send_unobserved_request(
            "turn/interrupt",
            json!({
                "threadId": thread_ref.as_str(),
                "turnId": target.turn_ref.as_str()
            }),
        )?;
        let event = self.event_for_active(DriverEvent::Terminal {
            target,
            outcome: DriverTerminalOutcome::Failed,
            text: BoundedText::new(
                "Codex's structured question is unsupported or malformed; this turn was stopped without answering it.",
            )?,
            error_code: Some(DriverTerminalErrorCode::Unsupported),
        })?;
        self.active = None;
        self.pending.clear();
        if let Some((thread_ref, _)) = &self.attached_thread
            && let Some(runtime) = self.thread_runtime.get_mut(thread_ref)
        {
            runtime.status = ObservedThreadStatus::Idle;
        }
        Ok(event)
    }

    fn require_active_identity(&self, params: &Value) -> Result<(), RadioError> {
        let active = self.active.as_ref().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event has no active driver turn",
            )
        })?;
        if params.get("threadId").and_then(Value::as_str) != Some(active.thread_ref.as_str())
            || params.get("turnId").and_then(Value::as_str) != Some(active.target.turn_ref.as_str())
        {
            return Err(driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event targets a stale thread or turn",
            ));
        }
        Ok(())
    }

    fn require_terminal_identity(&self, params: &Value) -> Result<(), RadioError> {
        let active = self.active.as_ref().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server event has no active driver turn",
            )
        })?;
        if params.get("threadId").and_then(Value::as_str) != Some(active.thread_ref.as_str())
            || params.pointer("/turn/id").and_then(Value::as_str)
                != Some(active.target.turn_ref.as_str())
        {
            return Err(driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "app-server terminal targets a stale thread or turn",
            ));
        }
        Ok(())
    }

    fn active_target(&self) -> Result<TurnTarget, RadioError> {
        self.active
            .as_ref()
            .map(|active| active.target.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "there is no active driver turn",
                )
            })
    }

    fn event_for_active(&mut self, event: DriverEvent) -> Result<DriverEventEnvelope, RadioError> {
        let command_id = self
            .active
            .as_ref()
            .map(|active| active.command_id.clone())
            .ok_or_else(|| {
                driver_error(
                    RadioErrorCode::StaleTurn,
                    false,
                    "driver event has no active command",
                )
            })?;
        self.event_for_active_with_command(command_id, event)
    }

    fn event_for_active_with_command(
        &mut self,
        command_id: RadioId,
        event: DriverEvent,
    ) -> Result<DriverEventEnvelope, RadioError> {
        let route = self.route.clone();
        let active = self.active.as_mut().ok_or_else(|| {
            driver_error(
                RadioErrorCode::StaleTurn,
                false,
                "driver event has no active turn",
            )
        })?;
        let sequence = active.next_event_sequence;
        active.next_event_sequence =
            active.next_event_sequence.checked_add(1).ok_or_else(|| {
                driver_error(
                    RadioErrorCode::DriverConflict,
                    false,
                    "driver event sequence overflowed",
                )
            })?;
        DriverEventEnvelope::new_thread(
            command_id,
            sequence,
            &route,
            active.thread_ref.clone(),
            active.thread_generation,
            event,
            now(),
        )
    }

    fn request(&mut self, method: &'static str, params: Value) -> Result<Value, RadioError> {
        let result = if self.paged_history
            && (method == "thread/resume"
                || (method == "thread/read" && params["includeTurns"] == true))
        {
            self.request_paged_thread(method, params)?
        } else {
            self.request_with_timeout(method, params, RESPONSE_TIMEOUT)?
        };
        if matches!(method, "thread/read" | "thread/resume") {
            self.observe_full_conversation_snapshot(&result)?;
            self.observe_async_snapshot(&result)?;
        }
        Ok(result)
    }

    fn request_with_timeout(
        &mut self,
        method: &'static str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, RadioError> {
        let id = self.next_wire_request_id()?;
        self.wire.send(&json!({
            "id": id,
            "method": method,
            "params": params
        }))?;
        let deadline = Instant::now() + timeout;
        loop {
            match self.wire.poll()? {
                WirePoll::Idle if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(2));
                }
                WirePoll::Idle => {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server response timed out",
                    ));
                }
                WirePoll::Closed => {
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        true,
                        "app-server transport closed during a request",
                    ));
                }
                WirePoll::Message(value)
                    if value.get("id").and_then(Value::as_str) == Some(id.as_str()) =>
                {
                    let valid_response_envelope = value.get("method").is_none()
                        && value.get("params").is_none()
                        && value
                            .get("jsonrpc")
                            .is_none_or(|version| version.as_str() == Some("2.0"));
                    if valid_response_envelope
                        && value.get("error").is_none()
                        && let Some(result) = value.get("result")
                    {
                        return Ok(result.clone());
                    }
                    if valid_response_envelope
                        && method == "experimentalFeature/list"
                        && value.pointer("/error/code").and_then(Value::as_i64) == Some(-32601)
                    {
                        return Err(driver_error(
                            RadioErrorCode::Unsupported,
                            false,
                            "native question feature discovery is unavailable",
                        ));
                    }
                    if valid_response_envelope
                        && matches!(
                            method,
                            "thread/read"
                                | "thread/resume"
                                | "thread/turns/list"
                                | "thread/items/list"
                        )
                        && value.get("result").is_none()
                        && value.get("error").is_some_and(|error| {
                            error.get("code").and_then(Value::as_i64).is_some()
                                && error.get("message").and_then(Value::as_str).is_some()
                        })
                    {
                        return Err(RadioError::rejected_thread_request());
                    }
                    return Err(driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "app-server rejected a driver request",
                    ));
                }
                WirePoll::Message(value) => {
                    if let Some(event) = self.process_unsolicited(value)? {
                        self.buffered_events.push_back(event);
                    }
                }
            }
        }
    }

    fn send_unobserved_request(
        &mut self,
        method: &'static str,
        params: Value,
    ) -> Result<(), RadioError> {
        let id = self.next_wire_request_id()?;
        self.wire.send(&json!({
            "id": id,
            "method": method,
            "params": params
        }))
    }

    fn next_wire_request_id(&mut self) -> Result<String, RadioError> {
        let id = format!("spacesuit-radio-{}", self.next_request_id);
        self.next_request_id = self.next_request_id.checked_add(1).ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "app-server request identity overflowed",
            )
        })?;
        Ok(id)
    }

    #[cfg(test)]
    fn with_wire(
        wire: Box<dyn AppServerWire>,
        compatibility: AcceptedDriverCompatibility,
        route: DriverRouteBinding,
        attachments: Box<dyn StagedAttachmentResolver>,
    ) -> Self {
        let mut random = [0_u8; 8];
        getrandom::getrandom(&mut random).expect("test result staging randomness");
        let suffix: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let test_result_root =
            std::env::temp_dir().join(format!("spacesuit-radio-driver-{suffix}"));
        std::fs::create_dir(&test_result_root).expect("test result staging root");
        Self {
            wire,
            compatibility,
            route,
            attachments,
            result_staging: ResultStaging::open(test_result_root.join("results"))
                .expect("test result staging"),
            result_drops: BTreeMap::new(),
            next_request_id: 1,
            paged_history: false,
            remote_pairing: None,
            remote_pairing_result: None,
            active: None,
            pending: BTreeMap::new(),
            question_replay: None,
            pending_display_budget: Some(PendingDisplayBudget::new()),
            pending_display_usage: Arc::new(Mutex::new(PendingDisplayUsage::default())),
            buffered_events: VecDeque::new(),
            conversation_messages: VecDeque::new(),
            pending_conversation_messages: VecDeque::new(),
            closed_conversation_turns: Default::default(),
            seen_commands: BTreeMap::new(),
            status_handshake: None,
            new_thread_permissions: Some(":danger-full-access".to_owned()),
            default_selection: ThreadSelection::default(),
            thread_runtime: BTreeMap::new(),
            pending_selection_update: None,
            attached_thread: None,
            model_catalog: BTreeMap::new(),
            thread_generations: BTreeMap::new(),
            test_result_root: Some(test_result_root),
            peer_inputs: None,
            peer_terminals: BTreeSet::new(),
        }
    }
}

#[cfg(test)]
impl Drop for NativeCodexDriver {
    fn drop(&mut self) {
        if let Some(root) = self.test_result_root.take() {
            let _ = std::fs::remove_dir_all(root);
        }
    }
}

fn opaque_at(value: &Value, pointer: &str, message: &'static str) -> Result<OpaqueRef, RadioError> {
    OpaqueRef::new(
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .ok_or_else(|| driver_error(RadioErrorCode::DriverSession, false, message))?
            .to_owned(),
    )
}

fn optional_cursor(value: &Value, field: &str) -> Result<Option<String>, RadioError> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(cursor))
            if !cursor.is_empty()
                && cursor.chars().count() <= 4096
                && !cursor.chars().any(char::is_control) =>
        {
            Ok(Some(cursor.clone()))
        }
        Some(_) => Err(driver_error(
            RadioErrorCode::DriverSession,
            false,
            "app-server pagination cursor is malformed",
        )),
    }
}

fn bounded_title(value: &str) -> Result<BoundedText, RadioError> {
    let value = value.chars().take(512).collect::<String>();
    BoundedText::new(value)
}

fn concise_mission_control_text(value: &str) -> Option<String> {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }
    let mut characters = collapsed.chars();
    let mut concise = characters
        .by_ref()
        .take(MAX_MISSION_CONTROL_SUMMARY_CHARACTERS)
        .collect::<String>();
    if characters.next().is_some() {
        concise.pop();
        concise.push('…');
    }
    Some(concise)
}

fn append_mission_control_text(current: &mut Option<String>, delta: &str) {
    let value = current.get_or_insert_with(String::new);
    let remaining = MAX_MISSION_CONTROL_SUMMARY_CHARACTERS.saturating_sub(value.chars().count());
    if remaining == 0 {
        return;
    }
    value.extend(delta.chars().take(remaining));
}

fn parse_goal_status(value: &str) -> Result<ObservedGoalStatus, RadioError> {
    match value {
        "active" => Ok(ObservedGoalStatus::Active),
        "paused" => Ok(ObservedGoalStatus::Paused),
        "blocked" => Ok(ObservedGoalStatus::Blocked),
        "usageLimited" => Ok(ObservedGoalStatus::UsageLimited),
        "budgetLimited" => Ok(ObservedGoalStatus::BudgetLimited),
        "complete" => Ok(ObservedGoalStatus::Complete),
        _ => Err(driver_error(
            RadioErrorCode::DriverSession,
            false,
            "thread goal notification has an unsupported status",
        )),
    }
}

fn parse_plan_step_status(value: &str) -> Result<ObservedPlanStepStatus, RadioError> {
    match value {
        "pending" => Ok(ObservedPlanStepStatus::Pending),
        "inProgress" => Ok(ObservedPlanStepStatus::InProgress),
        "completed" => Ok(ObservedPlanStepStatus::Completed),
        _ => Err(driver_error(
            RadioErrorCode::DriverSession,
            false,
            "turn plan step has an unsupported status",
        )),
    }
}

fn radio_timestamp_from_epoch(
    seconds: i64,
    message: &'static str,
) -> Result<RadioTimestamp, RadioError> {
    Timestamp::new(seconds, 0)
        .map(|value| value.to_string())
        .map_err(|_| driver_error(RadioErrorCode::DriverSession, false, message))
        .and_then(RadioTimestamp::new)
}

fn parse_model_option(value: &Value) -> Result<DriverModelOption, RadioError> {
    let model_id = value
        .get("model")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model/list item omitted its selectable model",
            )
        })
        .and_then(canonical_selection_id)?;
    let display_name = value
        .get("displayName")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model/list item omitted its display name",
            )
        })
        .and_then(bounded_title)?;
    let efforts = value
        .get("supportedReasoningEfforts")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model/list item omitted its reasoning efforts",
            )
        })?
        .iter()
        .map(|effort| {
            effort
                .get("reasoningEffort")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "model/list reasoning effort is malformed",
                    )
                })
                .and_then(canonical_selection_id)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let default_effort = value
        .get("defaultReasoningEffort")
        .and_then(Value::as_str)
        .map(canonical_selection_id)
        .transpose()?;
    let service_tiers = value
        .get("serviceTiers")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model/list item omitted its service tiers",
            )
        })?
        .iter()
        .map(|tier| {
            let tier_id = tier
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "model/list service tier omitted its identity",
                    )
                })
                .and_then(canonical_selection_id)?;
            let name = tier
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "model/list service tier omitted its name",
                    )
                })
                .and_then(|value| BoundedText::new(value.to_owned()))?;
            let description = tier
                .get("description")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    driver_error(
                        RadioErrorCode::DriverSession,
                        false,
                        "model/list service tier omitted its description",
                    )
                })
                .and_then(|value| BoundedText::new(value.to_owned()))?;
            Ok(DriverModelServiceTier {
                tier_id,
                name,
                description,
            })
        })
        .collect::<Result<Vec<_>, RadioError>>()?;
    let default_service_tier = value
        .get("defaultServiceTier")
        .and_then(Value::as_str)
        .map(canonical_selection_id)
        .transpose()?;
    let is_default = value
        .get("isDefault")
        .and_then(Value::as_bool)
        .ok_or_else(|| {
            driver_error(
                RadioErrorCode::DriverSession,
                false,
                "model/list item omitted its default selection state",
            )
        })?;
    Ok(DriverModelOption {
        model_id,
        display_name,
        efforts,
        default_effort,
        service_tiers,
        default_service_tier,
        is_default,
    })
}

fn opaque_request_ref(
    upstream_id: &Value,
    method: &str,
    target: &TurnTarget,
) -> Result<OpaqueRef, RadioError> {
    let digest = Digest::of_json(&json!({
        "upstreamId": upstream_id,
        "method": method,
        "target": target,
    }))
    .map_err(|_| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "app-server request identity could not be canonicalized",
        )
    })?;
    OpaqueRef::new(format!("server-request-{}", digest.as_str()))
}

fn observed_event_stream_id(
    route: &DriverRouteBinding,
    thread_ref: &OpaqueRef,
    target: &TurnTarget,
) -> Result<RadioId, RadioError> {
    let digest = Digest::of_json(&json!({
        "driverRouteId": route.driver_route_id,
        "threadRef": thread_ref,
        "turn": target,
    }))
    .map_err(|_| {
        driver_error(
            RadioErrorCode::DriverSession,
            false,
            "observed turn identity could not be canonicalized",
        )
    })?;
    RadioId::new(format!("observation:{}", &digest.as_str()[7..]))
}

fn approval_text(params: &Value) -> BoundedText {
    let text = params
        .get("reason")
        .and_then(Value::as_str)
        .or_else(|| params.get("command").and_then(Value::as_str))
        .unwrap_or("Codex requests approval for an action within the frozen plan.");
    bounded_or_static(
        text,
        "Codex requests approval for an action within the frozen plan.",
    )
}

fn bounded_or_static(value: &str, fallback: &'static str) -> BoundedText {
    BoundedText::new(value.to_owned())
        .unwrap_or_else(|_| BoundedText::new(fallback).expect("static fallback is bounded"))
}

fn not_null(value: &Value) -> bool {
    !value.is_null()
}

fn now() -> RadioTimestamp {
    RadioTimestamp::new(Timestamp::now().to_string())
        .expect("jiff always formats a valid timestamp")
}

fn preflight_rejection(command_id: RadioId, error: &RadioError) -> DriverPreflightRejection {
    let error_code = match error.code {
        RadioErrorCode::DriverIncompatible => DriverPreflightErrorCode::Incompatible,
        RadioErrorCode::DriverSession => DriverPreflightErrorCode::Session,
        RadioErrorCode::Unsupported => DriverPreflightErrorCode::Unsupported,
        RadioErrorCode::DriverAuthority | RadioErrorCode::Authority => {
            DriverPreflightErrorCode::Authority
        }
        RadioErrorCode::DriverConflict | RadioErrorCode::Conflict => {
            DriverPreflightErrorCode::Conflict
        }
        RadioErrorCode::DriverEnforcement | RadioErrorCode::PlanDrift => {
            DriverPreflightErrorCode::Enforcement
        }
        RadioErrorCode::Lease => DriverPreflightErrorCode::Conflict,
        _ => DriverPreflightErrorCode::Session,
    };
    DriverPreflightRejection::new(
        command_id,
        error_code,
        BoundedText::new(error.message()).expect("static driver error is bounded"),
        now(),
    )
    .expect("static driver rejection is canonical")
}

#[cfg(test)]
mod tests {
    use spacesuit_core::codex::{RemoteSetup, RemoteSetupUpdate};
    use std::collections::VecDeque;
    use std::io::Cursor;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use serde_json::{Value, json};
    use spacesuit_agent_session::{
        AgentSessionIdentity, Digest as SessionDigest, FrameWriter, Identifier,
    };
    use spacesuit_core::configuration::Digest;

    use super::{
        ActiveDriverTurn, AppServerWire, MappedAttachmentResolver, NativeCodexDriver,
        ObservedGoalStatus, ObservedPlanStepStatus, PendingRequest, PendingRequestKind,
        StagedAttachmentResolver, StatuslineConfiguration, ThreadSelection, WirePoll,
        parse_model_option, radio_timestamp_from_epoch,
    };
    use crate::{
        AcceptedDriverCompatibility, BoundedText, DriverArchitecture, DriverBinding, DriverCommand,
        DriverCommandEnvelope, DriverEvent, DriverOperationState, DriverPreflightErrorCode,
        DriverRouteBinding, DriverSelectionKind, NewDriverThreadBinding, OpaqueRef,
        PendingDriverRouteBinding, RadioError, RadioErrorCode, RadioFence, RadioId,
        RequestUserInputCapability, TurnTarget,
    };

    #[derive(Default)]
    struct FakeState {
        inbound: VecDeque<Value>,
        outbound: Vec<Value>,
        closed: bool,
    }

    struct FakeWire(Arc<Mutex<FakeState>>);

    impl AppServerWire for FakeWire {
        fn send(&mut self, value: &Value) -> Result<(), RadioError> {
            self.0.lock().unwrap().outbound.push(value.clone());
            Ok(())
        }

        fn poll(&mut self) -> Result<WirePoll, RadioError> {
            let mut state = self.0.lock().unwrap();
            let empty = if state.closed {
                WirePoll::Closed
            } else {
                WirePoll::Idle
            };
            Ok(state.inbound.pop_front().map_or(empty, WirePoll::Message))
        }
    }

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn settings_updated(thread: &str, model: &str, effort: Option<&str>) -> Value {
        json!({
            "method":"thread/settings/updated",
            "params":{
                "threadId":thread,
                "threadSettings":{
                    "model":model,
                    "effort":effort
                }
            }
        })
    }

    #[test]
    fn model_option_preserves_live_defaults_efforts_and_service_tiers() {
        let model = parse_model_option(&json!({
            "id":"picker-sol",
            "model":"gpt-5.6-sol",
            "displayName":"GPT-5.6 Sol",
            "supportedReasoningEfforts":[
                {"reasoningEffort":"medium"},
                {"reasoningEffort":"high"}
            ],
            "defaultReasoningEffort":"medium",
            "serviceTiers":[
                {"id":"priority","name":"Fast","description":"Fastest inference"},
                {"id":"flex","name":"Flex","description":"Flexible scheduling"}
            ],
            "defaultServiceTier":"priority",
            "isDefault":true
        }))
        .unwrap();

        assert!(model.is_default);
        assert_eq!(model.efforts, vec![id("medium"), id("high")]);
        assert_eq!(model.default_effort, Some(id("medium")));
        assert_eq!(
            model
                .service_tiers
                .iter()
                .map(|tier| tier.tier_id.as_str())
                .collect::<Vec<_>>(),
            vec!["priority", "flex"]
        );
        assert_eq!(model.default_service_tier, Some(id("priority")));
    }

    fn digest(value: &str) -> Digest {
        Digest::of_json(&json!(value)).unwrap()
    }

    fn compatibility() -> AcceptedDriverCompatibility {
        AcceptedDriverCompatibility::new(
            "0.150.0",
            digest("runtime"),
            DriverArchitecture::LinuxAmd64,
            RequestUserInputCapability::UnsupportedFailVisible,
        )
        .unwrap()
    }

    fn route(compatibility: &AcceptedDriverCompatibility) -> DriverRouteBinding {
        DriverRouteBinding::new(
            id("driver-route-1"),
            id("project-1"),
            id("environment-1"),
            1,
            id("agent-session-1"),
            1,
            id("app-server-1"),
            1,
            digest("plan"),
            compatibility.digest().unwrap(),
        )
        .unwrap()
    }

    fn pending_route(compatibility: &AcceptedDriverCompatibility) -> PendingDriverRouteBinding {
        PendingDriverRouteBinding::new(
            id("driver-route-1"),
            id("project-1"),
            id("environment-1"),
            1,
            id("agent-session-1"),
            id("app-server-1"),
            1,
            digest("plan"),
            compatibility.digest().unwrap(),
        )
        .unwrap()
    }

    fn binding(compatibility: &AcceptedDriverCompatibility) -> NewDriverThreadBinding {
        NewDriverThreadBinding::new(route(compatibility), RadioFence::new(1).unwrap()).unwrap()
    }

    fn existing_binding(
        compatibility: &AcceptedDriverCompatibility,
    ) -> crate::ExistingDriverThreadBinding {
        crate::ExistingDriverThreadBinding::from_new(
            binding(compatibility),
            OpaqueRef::new("019c1234-1234-7000-8000-123456789abc").unwrap(),
            1,
        )
        .unwrap()
    }

    fn session_identity(generation: u64) -> AgentSessionIdentity {
        AgentSessionIdentity::new(
            Identifier::new("project-1").unwrap(),
            Identifier::new("environment-1").unwrap(),
            Identifier::new("app-server-1").unwrap(),
            generation,
        )
        .unwrap()
    }

    fn session_frame(header: Value, body: &[u8]) -> Vec<u8> {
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

    fn session_reply(request: u64, body: Option<Value>) -> Vec<u8> {
        let body = body.map(|value| serde_json::to_vec(&value).unwrap());
        let bytes = body.as_deref().unwrap_or_default();
        session_frame(
            json!({
                "kind":"session-response",
                "requestId":format!("request-{request}"),
                "outcome":"succeeded",
                "bodyLength":bytes.len(),
                "contentDigest":(!bytes.is_empty()).then(|| SessionDigest::of(bytes))
            }),
            bytes,
        )
    }

    fn driver(
        inbound: Vec<Value>,
    ) -> (
        NativeCodexDriver,
        Arc<Mutex<FakeState>>,
        NewDriverThreadBinding,
    ) {
        driver_with_compatibility(inbound, compatibility())
    }

    fn driver_with_compatibility(
        inbound: Vec<Value>,
        compatibility: AcceptedDriverCompatibility,
    ) -> (
        NativeCodexDriver,
        Arc<Mutex<FakeState>>,
        NewDriverThreadBinding,
    ) {
        let binding = binding(&compatibility);
        let state = Arc::new(Mutex::new(FakeState {
            inbound: inbound.into(),
            outbound: vec![],
            closed: false,
        }));
        let wire = Box::new(FakeWire(Arc::clone(&state)));
        let driver = NativeCodexDriver::with_wire(
            wire,
            compatibility.clone(),
            route(&compatibility),
            Box::<MappedAttachmentResolver>::default() as Box<dyn StagedAttachmentResolver>,
        );
        (driver, state, binding)
    }

    fn question_handshake(feature_response: Value, policy: Value, sandbox: &str) -> Vec<Value> {
        vec![
            json!({"id":"spacesuit-radio-1","result":{"platformFamily":"unix","platformOs":"linux"}}),
            json!({"id":"spacesuit-radio-2","result":{"config":{
                "model":"gpt-test","model_reasoning_effort":"high","approval_policy":policy,"sandbox_mode":sandbox
            }}}),
            feature_response,
        ]
    }

    fn question_compatibility() -> AcceptedDriverCompatibility {
        crate::accepted_driver_compatibility(
            "0.160.0",
            &digest("runtime"),
            DriverArchitecture::LinuxAmd64,
        )
        .unwrap()
    }

    #[test]
    fn ordinary_factory_negotiates_questions_and_preserves_configured_permissions() {
        for (policy, sandbox, profile, native_sandbox, answer) in [
            (
                json!("never"),
                "danger-full-access",
                ":danger-full-access",
                "dangerFullAccess",
                "Cobalt",
            ),
            (
                json!("on-request"),
                "read-only",
                ":read-only",
                "readOnly",
                "Moonstone",
            ),
            (
                json!({"granular":{"sandbox_approval":true,"rules":false}}),
                "workspace-write",
                ":workspace",
                "workspaceWrite",
                "Cobalt",
            ),
        ] {
            let mut inbound = question_handshake(
                json!({"id":"spacesuit-radio-3","result":{
                    "data":[{"name":"default_mode_request_user_input","stage":"underDevelopment","enabled":true}],"nextCursor":null
                }}),
                policy.clone(),
                sandbox,
            );
            inbound.extend([
                json!({"id":"spacesuit-radio-4","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
                json!({"id":"spacesuit-radio-5","result":{
                    "thread":{"projectId":"workspace-project","id":"factory-question-thread-reference","status":{"type":"idle"}},
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace","approvalPolicy":policy,"sandbox":{"type":native_sandbox}
                }}),
                json!({"id":"spacesuit-radio-6","result":{"turn":{"id":"factory-question-turn-reference"}}}),
                json!({"id":77,"method":"item/tool/requestUserInput","params":{
                    "threadId":"factory-question-thread-reference","turnId":"factory-question-turn-reference","isBlocking":false,
                    "questions":[{"id":"color","question":"Which color should the report use?","isSecret":false,"isOther":true,
                        "options":[{"label":"Cobalt","description":"A cool blue."},{"label":"Amber","description":"A warm orange."}]}]
                }}),
                json!({"method":"turn/completed","params":{"threadId":"factory-question-thread-reference","turn":{
                    "id":"factory-question-turn-reference","status":"completed","itemsView":"summary",
                    "items":[{"type":"agentMessage","id":"final-item","phase":"final_answer","text":format!("Report color: {answer}.")}]
                }}}),
            ]);
            let (mut driver, wire, binding) =
                driver_with_compatibility(inbound, question_compatibility());
            driver.initialize().unwrap();
            assert!(driver.request_user_input_qualified());
            driver
                .dispatch(
                    DriverCommandEnvelope::new(
                        id("question-command"),
                        id("question-start"),
                        0,
                        DriverBinding::New(binding.clone()),
                        DriverCommand::start(
                            Some(BoundedText::new("Choose a report color").unwrap()),
                            vec![],
                        )
                        .unwrap(),
                    )
                    .unwrap(),
                )
                .unwrap();
            let DriverEvent::RequestUserInput {
                target,
                request_ref,
                questions,
            } = driver.poll_event().unwrap().unwrap().event
            else {
                panic!("expected native question")
            };
            let provider = crate::controller::provider_questions(&questions).unwrap();
            assert_eq!(provider[0].choice_details, questions[0].choice_details);
            assert!(provider[0].choice_details.as_ref().unwrap().allow_other);
            assert_eq!(
                provider[0]
                    .choice_details
                    .as_ref()
                    .unwrap()
                    .option_descriptions[0]
                    .as_ref()
                    .unwrap()
                    .as_str(),
                "A cool blue."
            );
            let existing = crate::ExistingDriverThreadBinding::from_new(
                binding,
                OpaqueRef::new("factory-question-thread-reference").unwrap(),
                1,
            )
            .unwrap();
            let result = driver
                .dispatch(
                    DriverCommandEnvelope::new(
                        id("answer-command"),
                        id("answer-once"),
                        1,
                        DriverBinding::Existing(existing),
                        DriverCommand::ResolveRequestUserInput {
                            target: target.clone(),
                            request_ref: request_ref.clone(),
                            answers: vec![crate::DriverQuestionAnswer {
                                question_id: id("color"),
                                values: vec![BoundedText::new(answer).unwrap()],
                            }],
                        },
                    )
                    .unwrap(),
                )
                .unwrap();
            assert!(matches!(
                result[0].event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Applied,
                    ..
                }
            ));
            let replay = driver
                .resolve_request_user_input(&id("replayed-answer"), &target, &request_ref, &[])
                .unwrap();
            assert!(matches!(
                replay.event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Stale,
                    ..
                }
            ));
            let DriverEvent::Terminal { text, outcome, .. } =
                driver.poll_event().unwrap().unwrap().event
            else {
                panic!("expected same-task continuation")
            };
            assert_eq!(outcome, crate::DriverTerminalOutcome::Succeeded);
            assert_eq!(text.as_str(), format!("Report color: {answer}."));
            let sent = &wire.lock().unwrap().outbound;
            let start = sent
                .iter()
                .find(|frame| frame["method"] == "thread/start")
                .unwrap();
            assert!(start["params"].get("approvalPolicy").is_none());
            assert_eq!(start["params"]["permissions"], profile);
            assert_eq!(
                sent.iter()
                    .filter(|frame| frame.get("result").is_some())
                    .collect::<Vec<_>>(),
                vec![&json!({"id":77,"result":{"answers":{"color":{"answers":[answer]}}}})]
            );
        }
        assert_eq!(super::configured_permission_profile(&json!({"config":{"default_permissions":"project-custom","sandbox_mode":"danger-full-access"}})).unwrap().as_deref(), Some("project-custom"));
    }

    #[test]
    fn question_negotiation_keeps_unavailable_and_malformed_features_unqualified() {
        for response in [
            json!({"result":{"data":[],"nextCursor":null}}),
            json!({"result":{"data":[{"name":"default_mode_request_user_input","enabled":false,"stage":"underDevelopment"}],"nextCursor":null}}),
            json!({"result":{"data":[{"name":"default_mode_request_user_input","enabled":true,"stage":"removed"}],"nextCursor":null}}),
            json!({"result":{"data":[{"name":"default_mode_request_user_input","enabled":"true","stage":"stable"}],"nextCursor":null}}),
            json!({"error":{"code":-32601,"message":"Method not found"}}),
        ] {
            let mut response = response;
            response["id"] = json!("spacesuit-radio-3");
            let (mut driver, _, _) = driver_with_compatibility(
                question_handshake(response, json!("never"), "danger-full-access"),
                question_compatibility(),
            );
            driver.initialize().unwrap();
            assert!(!driver.request_user_input_qualified());
        }
    }

    // TC-INT-RADIO-001 / FR-RADIO-004-AGENT-DRIVER: only an exact valid
    // thread rejection has conversation scope; never retain upstream text.
    #[test]
    fn thread_rejections_are_correlated_scoped_and_redacted() {
        for method in ["thread/read", "thread/resume"] {
            for explicit_version in [false, true] {
                let mut reply = json!({
                    "id":"spacesuit-radio-1",
                    "error":{"code":-32600,"message":"private upstream text",
                        "data":{"detail":"private upstream data"}}
                });
                if explicit_version {
                    reply["jsonrpc"] = json!("2.0");
                }
                let (mut driver, state, _) = driver(vec![reply]);
                let error = driver
                    .request(method, json!({"threadId":"retained-thread-0001"}))
                    .unwrap_err();
                assert_eq!(error.code, RadioErrorCode::DriverSession);
                assert!(!error.retryable);
                assert!(error.is_thread_request_rejected());
                assert!(!format!("{error} {error:?}").contains("private upstream"));
                assert_eq!(state.lock().unwrap().outbound.len(), 1);
                assert!(driver.active.is_none());
            }
        }
    }

    #[test]
    fn malformed_thread_rejections_keep_session_failure_scope() {
        let valid = json!({
            "id":"spacesuit-radio-1",
            "error":{"code":-32600,"message":"private upstream text"}
        });
        let mut replies = vec![];
        for error in [
            Value::Null,
            json!("invalid error"),
            json!({"message":"missing code"}),
            json!({"code":"-32600","message":"string code"}),
            json!({"code":-32600.5,"message":"fractional code"}),
            json!({"code":-32600}),
            json!({"code":-32600,"message":42}),
        ] {
            let mut reply = valid.clone();
            reply["error"] = error;
            replies.push(reply);
        }
        for (field, value) in [
            ("result", json!({})),
            ("method", json!("thread/read")),
            ("params", json!({})),
            ("jsonrpc", json!("1.0")),
            ("jsonrpc", Value::Null),
        ] {
            let mut reply = valid.clone();
            reply[field] = value;
            replies.push(reply);
        }
        for method in ["thread/read", "thread/resume"] {
            for reply in &replies {
                let (mut driver, _, _) = driver(vec![reply.clone()]);
                let error = driver.request(method, json!({})).unwrap_err();
                assert_eq!(error.code, RadioErrorCode::DriverSession);
                assert!(!error.is_thread_request_rejected());
                assert!(!format!("{error} {error:?}").contains("private upstream"));
            }
        }
    }

    #[test]
    fn uncorrelated_thread_rejections_cannot_fail_a_different_request() {
        for response_id in [json!("unrelated-response"), json!(1), Value::Null] {
            for matching_result in [false, true] {
                let mut replies = vec![json!({
                    "id":response_id,
                    "error":{"code":-32600,"message":"unrelated rejection"}
                })];
                if matching_result {
                    replies.push(json!({"id":"spacesuit-radio-1","result":{"exact":true}}));
                }
                let (mut driver, state, _) = driver(replies);
                state.lock().unwrap().closed = true;
                let result =
                    driver.request("thread/read", json!({"threadId":"retained-thread-0001"}));
                if matching_result {
                    assert_eq!(result.unwrap(), json!({"exact":true}));
                } else {
                    let error = result.unwrap_err();
                    assert_eq!(error.code, RadioErrorCode::DriverSession);
                    assert!(error.retryable);
                    assert!(!error.is_thread_request_rejected());
                }
                assert_eq!(state.lock().unwrap().outbound.len(), 1);
            }
        }
    }

    #[test]
    fn non_thread_rejections_and_closed_transports_keep_session_failure_scope() {
        for method in ["initialize", "config/read", "thread/start", "turn/start"] {
            let (mut driver, _, _) = driver(vec![json!({
                "id":"spacesuit-radio-1",
                "error":{"code":-32600,"message":"private upstream text"}
            })]);
            let error = driver.request(method, json!({})).unwrap_err();
            assert_eq!(error.code, RadioErrorCode::DriverSession);
            assert!(!error.is_thread_request_rejected());
        }
        let (mut driver, state, _) = driver(vec![]);
        state.lock().unwrap().closed = true;
        let error = driver.request("thread/read", json!({})).unwrap_err();
        assert_eq!(error.code, RadioErrorCode::DriverSession);
        assert!(error.retryable);
        assert!(!error.is_thread_request_rejected());
    }

    #[test]
    fn remote_pairing_uses_existing_wire_without_turns_or_blocking() {
        let expiry = jiff::Timestamp::now().as_second() + 60;
        let mut responses = remote_pairing_responses(
            json!({"manualPairingCode":"AB12-CD34","environmentId":"env_remote","expiresAt":expiry}),
        );
        responses.insert(0, json!({"id":"unrelated-response","result":{}}));
        let (mut driver, state, _) = driver(responses);
        driver.start_remote_pairing(false).unwrap();
        assert!(driver.remote_pairing_pending());
        assert!(driver.start_remote_pairing(true).is_err());
        assert!(driver.take_remote_pairing().is_none());
        for _ in 0..6 {
            assert!(driver.poll_event().unwrap().is_none());
        }
        let RemoteSetupUpdate::Pairing(pairing) = driver.take_remote_pairing().unwrap().unwrap()
        else {
            panic!("expected pairing code")
        };
        assert_eq!(pairing.manual_code(), "AB12-CD34");
        assert!(!driver.remote_pairing_pending());
        assert!(driver.take_remote_pairing().is_none());
        assert!(driver.active.is_none());
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![
                json!({"id":"spacesuit-radio-1","method":"account/read","params":{"refreshToken":false}}),
                json!({"id":"spacesuit-radio-2","method":"remoteControl/enable","params":{}}),
                json!({"id":"spacesuit-radio-3","method":"remoteControl/status/read","params":{}}),
                json!({"id":"spacesuit-radio-4","method":"remoteControl/client/list","params":{"environmentId":"env_remote","limit":1}}),
                json!({"id":"spacesuit-radio-5","method":"remoteControl/pairing/start","params":{"manualCode":true}}),
            ]
        );
    }

    #[test]
    fn remote_pairing_errors_and_timeout_never_resend_or_leak_server_text() {
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","error":{"message":"sensitive server data"}}),
        ]);
        driver.start_remote_pairing(false).unwrap();
        driver.poll_event().unwrap();
        let error = driver.take_remote_pairing().unwrap().unwrap_err();
        assert!(!error.to_string().contains("sensitive server data"));
        assert_eq!(state.lock().unwrap().outbound.len(), 1);
        driver.start_remote_pairing(false).unwrap();
        driver.remote_pairing.as_mut().unwrap().setup =
            RemoteSetup::start(false, Instant::now() - Duration::from_secs(31)).0;
        assert!(driver.take_remote_pairing().unwrap().is_err());
        assert!(driver.take_remote_pairing().is_none());
        assert_eq!(state.lock().unwrap().outbound.len(), 2);
    }

    #[test]
    fn remote_pairing_disconnect_retains_one_sanitized_failure_without_replay() {
        // TC-ACC-RADIO-003: interrupted pairing is visible without retaining its code.
        for code_received in [false, true] {
            let (mut driver, state, _) = driver(vec![]);
            driver.start_remote_pairing(false).unwrap();
            if code_received {
                let expiry = jiff::Timestamp::now().as_second() + 60;
                state.lock().unwrap().inbound.extend(remote_pairing_responses(json!({"manualPairingCode":"PRIVATE-CODE","environmentId":"env_remote","expiresAt":expiry})));
                for _ in 0..5 {
                    driver.poll_event().unwrap();
                }
            }
            state.lock().unwrap().closed = true;
            assert_eq!(
                driver.poll_event().unwrap_err().code,
                RadioErrorCode::DriverSession
            );
            let sent = state.lock().unwrap().outbound.len();
            let notice = driver.abandon_remote_pairing().unwrap();
            assert!(notice.contains("Request @Spacesuit /remote pair again"));
            assert!(!notice.contains("PRIVATE-CODE"));
            assert!(!driver.remote_pairing_pending());
            assert!(driver.take_remote_pairing().is_none());
            assert!(driver.abandon_remote_pairing().is_none());
            assert_eq!(state.lock().unwrap().outbound.len(), sent);
        }
    }

    #[test]
    fn remote_pairing_rejects_missing_or_expired_codes() {
        for result in [
            json!({}),
            json!({"manualPairingCode":"EXPIRED","environmentId":"env","expiresAt":1}),
        ] {
            let (mut driver, _, _) = driver(remote_pairing_responses(result));
            driver.start_remote_pairing(false).unwrap();
            for _ in 0..5 {
                driver.poll_event().unwrap();
            }
            assert!(driver.take_remote_pairing().unwrap().is_err());
        }
    }

    fn remote_pairing_responses(pairing: Value) -> Vec<Value> {
        [json!({"account":{"type":"chatgpt"}}), json!({}),
            json!({"status":"connected","environmentId":"env_remote"}), json!({"data":[]}), pairing]
            .into_iter().enumerate().map(|(index, result)| json!({"id":format!("spacesuit-radio-{}", index + 1),"result":result})).collect()
    }

    #[test]
    fn remote_sign_in_is_private_nonblocking_and_cancelled_after_delivery_failure() {
        // TC-CON-RADIO-001: setup notifications never enter ordinary driver events.
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"account":null}}),
            json!({"id":"spacesuit-radio-2","result":{"type":"chatgptDeviceCode","loginId":"private-login","verificationUrl":"https://auth.openai.com/codex/device","userCode":"PRIVATE-CODE"}}),
            json!({"method":"account/login/completed","params":{"loginId":"other-login","success":true}}),
        ]);
        driver.start_remote_pairing(false).unwrap();
        assert!(driver.poll_event().unwrap().is_none());
        assert!(driver.poll_event().unwrap().is_none());
        let update = driver.take_remote_pairing().unwrap().unwrap();
        assert!(matches!(update, RemoteSetupUpdate::SignIn(_)));
        assert!(!format!("{update:?}").contains("PRIVATE-CODE"));
        assert!(driver.remote_pairing_pending());
        assert!(driver.poll_event().unwrap().is_none());
        assert!(driver.take_remote_pairing().is_none());
        driver.cancel_remote_pairing();
        assert!(!driver.remote_pairing_pending());
        assert_eq!(
            state.lock().unwrap().outbound.last().unwrap(),
            &json!({"id":"spacesuit-radio-3","method":"account/login/cancel","params":{"loginId":"private-login"}})
        );
        assert!(driver.active.is_none());
        assert!(driver.buffered_events.is_empty());
    }

    #[test]
    fn remote_mfa_login_completion_resumes_same_wire_and_reuses_existing_pairing() {
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"account":{"type":"chatgpt"}}}),
            json!({"id":"spacesuit-radio-2","error":{"code":-32000,"message":"Multi-factor authentication required"}}),
            json!({"id":"spacesuit-radio-3","result":{"type":"chatgptDeviceCode","loginId":"this-login","verificationUrl":"https://auth.openai.com/codex/device","userCode":"ABCD-1234"}}),
        ]);
        driver.start_remote_pairing(false).unwrap();
        for _ in 0..3 {
            assert!(driver.poll_event().unwrap().is_none());
        }
        assert!(matches!(
            driver.take_remote_pairing().unwrap().unwrap(),
            RemoteSetupUpdate::SignIn(_)
        ));
        assert!(driver.remote_pairing_pending());
        state.lock().unwrap().inbound.extend([
            json!({"method":"account/login/completed","params":{"loginId":"this-login","success":true}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
            json!({"id":"spacesuit-radio-5","result":{"status":"connected","environmentId":"env_remote"}}),
            json!({"id":"spacesuit-radio-6","result":{"data":[{"clientId":"paired-client"}]}}),
        ]);
        for _ in 0..4 {
            assert!(driver.poll_event().unwrap().is_none());
        }
        assert!(matches!(
            driver.take_remote_pairing().unwrap().unwrap(),
            RemoteSetupUpdate::AlreadyPaired
        ));
        assert!(!driver.remote_pairing_pending());
        let methods: Vec<_> = state
            .lock()
            .unwrap()
            .outbound
            .iter()
            .map(|frame| frame["method"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(
            methods,
            [
                "account/read",
                "remoteControl/enable",
                "account/login/start",
                "remoteControl/enable",
                "remoteControl/status/read",
                "remoteControl/client/list"
            ]
        );
        assert!(driver.active.is_none());
    }

    #[test]
    fn initialize_negotiates_the_pinned_linux_surface() {
        let inbound = vec![
            json!({
                "id":"spacesuit-radio-1",
                "result": {
                    "userAgent": "codex_cli_rs/0.150.0",
                    "codexHome": "/workspace/.codex",
                    "platformFamily": "unix",
                    "platformOs": "linux"
                }
            }),
            json!({
                "id":"spacesuit-radio-2",
                "result": {
                    "config": {
                        "model": "gpt-test",
                        "model_reasoning_effort": "high",
                        "approval_policy": "never",
                        "sandbox_mode": "danger-full-access",
                        "tui": {"status_line": ["model-with-reasoning", "current-dir", "codex-version"]}
                    },
                    "origins": {}
                }
            }),
        ];
        let (mut driver, state, _) = driver(inbound);
        driver.initialize().unwrap();
        assert!(!driver.request_user_input_qualified());
        let statusline = driver
            .status_handshake()
            .unwrap()
            .render_statusline(None)
            .unwrap()
            .unwrap();
        assert_eq!(
            statusline.as_str(),
            "gpt-test high · /workspace · Codex 0.150.0"
        );
        let override_statusline = driver
            .status_handshake()
            .unwrap()
            .render_statusline(Some(&StatuslineConfiguration {
                enabled: true,
                items: Some(vec!["codex-version".to_owned()]),
            }))
            .unwrap()
            .unwrap();
        assert_eq!(override_statusline.as_str(), "Codex 0.150.0");
        assert!(
            driver
                .status_handshake()
                .unwrap()
                .render_statusline(Some(&StatuslineConfiguration {
                    enabled: false,
                    items: None,
                }))
                .unwrap()
                .is_none()
        );
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[0]["method"], "initialize");
        assert_eq!(sent[0]["params"]["capabilities"]["experimentalApi"], true);
        assert_eq!(sent[1], json!({"method":"initialized"}));
        assert_eq!(sent[2]["method"], "config/read");
        assert_eq!(sent[2]["params"]["cwd"], "/workspace");
        assert_eq!(sent[2]["params"]["includeLayers"], false);
    }

    #[cfg(unix)]
    #[test]
    fn collaboration_discovers_peers_across_runtime_versions_with_matching_bindings() {
        use super::collaboration::{
            AuxiliaryVersion, CatalogRequestKind, NativeSourceStatus, NativeTaskObserver,
            NativeTaskPageRequest,
        };

        let identity = session_identity(1);
        let mut inbound = session_frame(
            json!({
                "kind":"session-accepted", "contractVersion":spacesuit_agent_session::CONTRACT_VERSION,
                "identity":identity, "connectionGeneration":1
            }),
            &[],
        );
        inbound.extend(session_reply(1, None));
        inbound.extend(session_reply(
            2,
            Some(json!({
                "id":"spacesuit-collaboration-1",
                "result":{"platformFamily":"unix","platformOs":"linux"}
            })),
        ));
        inbound.extend(session_reply(3, None));
        inbound.extend(session_reply(4, None));
        inbound.extend(session_reply(
            5,
            Some(json!({
                "id":"spacesuit-collaboration-2",
                "result":{"data":[{
                    "id":"native-peer-task-id","parentThreadId":null,"canAcceptDirectInput":true
                }],"nextCursor":null}
            })),
        ));
        let connect = |pending, compatibility: &AcceptedDriverCompatibility| {
            NativeTaskObserver::connect_environment_session(
                (Cursor::new(inbound.clone()), Vec::new()),
                identity.clone(),
                pending,
                compatibility,
                format!(
                    "{}/{}/spacesuit-collaborate",
                    spacesuit_collaboration_protocol::AGENT_ROOT,
                    "a".repeat(64)
                ),
                Arc::default(),
                Arc::default(),
            )
        };
        for version in ["0.179.0", "0.150.0", "42.0.0-preview.1", "nightly"] {
            let current = crate::accepted_driver_compatibility(
                version,
                &digest("runtime"),
                DriverArchitecture::LinuxAmd64,
            )
            .unwrap();
            let mut observer = connect(pending_route(&current), &current).unwrap();
            let page = observer.catalog(
                &NativeTaskPageRequest {
                    contract_version: AuxiliaryVersion::Value,
                    kind: CatalogRequestKind::Value,
                    route: route(&current),
                    cursor: None,
                    limit: 8,
                },
                Instant::now() + Duration::from_secs(5),
            );
            assert_eq!(page.source_status, NativeSourceStatus::Observed);
            assert_eq!(page.tasks.len(), 1);
            assert_eq!(page.tasks[0].thread_ref.as_str(), "native-peer-task-id");

            let mut stale = pending_route(&current);
            stale.driver_compatibility_digest = digest("other runtime");
            assert!(connect(stale, &current).is_err());
        }
    }

    #[test]
    fn authenticated_session_dispatches_with_older_and_newer_cached_observations() {
        for cached_generation in [1, 5] {
            let identity = session_identity(3);
            let mut inbound = session_frame(
                json!({
                    "kind":"session-accepted",
                    "contractVersion":spacesuit_agent_session::CONTRACT_VERSION,
                    "identity":identity,
                    "connectionGeneration":9
                }),
                &[],
            );
            inbound.extend(session_reply(1, None));
            inbound.extend(session_reply(
                2,
                Some(json!({
                    "id":"spacesuit-radio-1",
                    "result":{
                        "userAgent":"codex_cli_rs/0.150.0",
                        "codexHome":"/workspace/.codex",
                        "platformFamily":"unix",
                        "platformOs":"linux"
                    }
                })),
            ));
            inbound.extend(session_reply(3, None));
            inbound.extend(session_reply(4, None));
            inbound.extend(session_reply(
                5,
                Some(json!({
                    "id":"spacesuit-radio-2",
                    "result":{
                        "config":{
                            "model":"gpt-test",
                            "model_reasoning_effort":"high",
                            "approval_policy":"never",
                            "sandbox_mode":"danger-full-access"
                        },
                        "origins":{}
                    }
                })),
            ));
            let compatibility = compatibility();
            inbound.extend(session_reply(6, None));
            inbound.extend(session_reply(
                7,
                Some(json!({
                    "id":"spacesuit-radio-3", "result":{"data":[{
                        "id":"gpt-test", "model":"gpt-test", "displayName":"Test model",
                        "supportedReasoningEfforts":[{"reasoningEffort":"high"}],
                        "defaultReasoningEffort":"high", "serviceTiers":[], "defaultServiceTier":null, "isDefault":true
                    }],"nextCursor":null}
                })),
            ));
            let mut route = pending_route(&compatibility);
            route.environment_generation = cached_generation;
            route.app_server_process_generation = cached_generation;
            let saved_binding = NewDriverThreadBinding::new(
                route.clone().bind_connection(1).unwrap(),
                RadioFence::new(1).unwrap(),
            )
            .unwrap();
            let root = std::env::temp_dir().join("spacesuit-radio-session-adoption-test");
            let _ = std::fs::remove_dir_all(&root);
            let mut driver = NativeCodexDriver::connect_environment_session(
                Cursor::new(inbound),
                Vec::new(),
                session_identity(cached_generation),
                route,
                compatibility,
                Box::<MappedAttachmentResolver>::default(),
                root.clone(),
            )
            .unwrap();
            assert_eq!(
                driver.route_binding().agent_session_connection_generation,
                9
            );
            assert_eq!(driver.route_binding().environment_generation, 3);
            let result = driver
                .dispatch(
                    DriverCommandEnvelope::new(
                        id("catalog-command"),
                        id("catalog-idempotency"),
                        0,
                        DriverBinding::Route(saved_binding.route()),
                        DriverCommand::ListModels,
                    )
                    .unwrap(),
                )
                .unwrap();
            assert!(matches!(result[0].event, DriverEvent::ModelCatalog { .. }));
            drop(driver);
            let _ = std::fs::remove_dir_all(root);
        }
    }

    // TC-ACC-CODEX-002 / TC-ACC-RADIO-001 / TC-ACC-RADIO-003: direct final
    // content, Unicode bounds, and an explicit failure when it cannot be relayed.
    #[test]
    fn starts_turn_and_normalizes_progress_and_terminal() {
        for final_answer in [
            "The exact final answer.".to_owned(),
            "🛰".repeat(65_536),
            "🛰".repeat(65_537),
            String::new(),
        ] {
            let inbound = vec![
                settings_updated(
                    "019c1234-1234-7000-8000-123456789abc",
                    "gpt-test",
                    Some("high"),
                ),
                json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
                json!({"id":"spacesuit-radio-2","result":{
                    "thread":{"projectId":"workspace-project","id":"019c1234-1234-7000-8000-123456789abc","status":{"type":"idle"}},
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                }}),
                settings_updated(
                    "019c1234-1234-7000-8000-123456789abc",
                    "gpt-test",
                    Some("high"),
                ),
                json!({"id":"spacesuit-radio-3","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
                json!({"method":"item/agentMessage/delta","params":{"threadId":"019c1234-1234-7000-8000-123456789abc","turnId":"019c1234-1234-7000-8000-abcdefabcdef","itemId":"item-1","delta":"working"}}),
                json!({"method":"turn/completed","params":{"threadId":"019c1234-1234-7000-8000-123456789abc","turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef","status":"completed","itemsView":"summary","items":[{"type":"agentMessage","id":"item-2","phase":"final_answer","text":final_answer}]}}}),
            ];
            let (mut driver, state, binding) = driver(inbound);
            let envelope = DriverCommandEnvelope::new(
                id("command-1"),
                id("idempotency-1"),
                0,
                DriverBinding::New(binding),
                DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
            )
            .unwrap();
            let accepted = driver.dispatch(envelope).unwrap();
            assert!(matches!(accepted[0].event, DriverEvent::Accepted { .. }));
            assert!(matches!(
                driver.poll_event().unwrap().unwrap().event,
                DriverEvent::Progress { .. }
            ));
            let DriverEvent::Terminal {
                outcome,
                text,
                error_code,
                ..
            } = driver.poll_event().unwrap().unwrap().event
            else {
                panic!("expected the independent terminal response");
            };
            assert_eq!(outcome, crate::DriverTerminalOutcome::Succeeded);
            assert!(error_code.is_none());
            if final_answer.is_empty() {
                assert!(driver.take_conversation_messages().is_empty());
            } else if final_answer.chars().count() <= 65_536 {
                assert_eq!(text.as_str(), final_answer);
            } else {
                assert!(
                    text.as_str()
                        .starts_with("Radio could not deliver the original response")
                );
                assert!(text.as_str().contains("65,536-character text limit"));
                let snapshot = driver.thread_runtime.values().next().unwrap();
                assert_eq!(snapshot.latest.as_deref(), Some(text.as_str()));
            }
            let sent = &state.lock().unwrap().outbound;
            assert_eq!(sent[0]["method"], "project/list");
            assert_eq!(sent[1]["method"], "thread/start");
            assert_eq!(sent[1]["params"]["projectId"], "workspace-project");
            assert!(sent[1]["params"].get("approvalPolicy").is_none());
            assert_eq!(sent[1]["params"]["permissions"], ":danger-full-access");
            assert_eq!(sent[2]["method"], "turn/start");
        }
    }

    // TC-CON-RADIO-001: no model turn before a verified project assignment.
    #[test]
    fn new_task_requires_a_unique_project_and_matching_thread_assignment() {
        let workspace = json!({"id":"workspace-project","roots":[{"path":"/workspace"}]});
        for (catalog, assignment, expected_requests) in [
            (json!({"data":[]}), Value::Null, 1),
            (
                json!({"data":[workspace.clone(), {"id":"other","roots":[{"path":"/workspace"}]}]}),
                Value::Null,
                1,
            ),
            (json!({"data":[{}]}), Value::Null, 1),
            (json!({"data":[workspace.clone()]}), Value::Null, 2),
            (json!({"data":[workspace]}), json!("wrong-project"), 2),
        ] {
            let (mut driver, state, binding) = driver(vec![
                json!({"id":"spacesuit-radio-1","result":catalog}),
                json!({"id":"spacesuit-radio-2","result":{"thread":{
                    "id":"019c1234-1234-7000-8000-123456789abc","projectId":assignment
                }}}),
            ]);
            let envelope = DriverCommandEnvelope::new(
                id("command-project"),
                id("idempotency-project"),
                0,
                DriverBinding::New(binding),
                DriverCommand::start(Some(BoundedText::new("work").unwrap()), vec![]).unwrap(),
            )
            .unwrap();
            assert!(driver.dispatch(envelope).is_err());
            let state = state.lock().unwrap();
            assert_eq!(state.outbound.len(), expected_requests);
            assert!(
                state
                    .outbound
                    .iter()
                    .all(|frame| frame["method"] != "turn/start")
            );
        }
    }

    #[test]
    // TC-ACC-RADIO-001: a selected environment owns its catalog independently
    // of the client and working directory that created each task.
    fn task_catalog_includes_other_working_directories_and_paginated_archives() {
        let task = |id: &str, cwd: &str, source: &str| json!({"id":id,"cwd":cwd,"source":source,"updatedAt":1,"name":"retained task"});
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{
                "data":[task("019c1234-1234-7000-8000-123456789abc","/home/developer/task-checkout","vscode")],
                "nextCursor":"next-page"
            }}),
            json!({"id":"spacesuit-radio-2","result":{
                "data":[task("019c1234-1234-7000-8000-223456789abc","/workspace","cli")],"nextCursor":null
            }}),
            json!({"id":"spacesuit-radio-3","result":{
                "data":[task("019c1234-1234-7000-8000-323456789abc","/home/developer/earlier","exec")],"nextCursor":null
            }}),
        ]);
        let envelope = DriverCommandEnvelope::new(
            id("command-catalog"),
            id("idempotency-catalog"),
            0,
            DriverBinding::Route(driver.route.clone()),
            DriverCommand::ListThreads,
        )
        .unwrap();

        let events = driver.dispatch(envelope).unwrap();
        let DriverEvent::ThreadList {
            threads,
            complete,
            next_cursor,
        } = &events[0].event
        else {
            panic!("expected a complete environment catalog");
        };
        assert!(*complete && next_cursor.is_none());
        assert_eq!(
            threads
                .iter()
                .map(|task| task.thread_ref.as_str())
                .collect::<Vec<_>>(),
            [
                "019c1234-1234-7000-8000-123456789abc",
                "019c1234-1234-7000-8000-223456789abc",
                "019c1234-1234-7000-8000-323456789abc"
            ]
        );
        assert_eq!(threads[2].state, crate::DriverThreadState::Archived);
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent.len(), 3);
        for request in sent {
            assert_eq!(request["method"], "thread/list");
            assert!(request["params"].get("cwd").is_none());
            assert_eq!(request["params"]["sourceKinds"], json!([]));
        }
        assert_eq!(sent[1]["params"]["cursor"], "next-page");
        assert_eq!(sent[2]["params"]["archived"], true);
    }

    #[test]
    // TC-ACC-RADIO-001: resuming another client's task must retain its context.
    fn resume_continues_the_selected_tasks_working_directory_and_permissions() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let cwd = "/home/developer/task-checkout";
        let sandbox = json!({"type":"readOnly","networkAccess":false});
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"idle"},"turns":[]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-retained","reasoningEffort":"medium","cwd":cwd,
                "approvalPolicy":"on-request","sandbox":sandbox
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{
                "id":"019c1234-1234-7000-8000-abcdefabcdef"
            }}}),
        ]);
        let events = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-context-resume"),
                    id("idempotency-context-resume"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        assert!(matches!(events[0].event, DriverEvent::Accepted { .. }));
        let snapshot = &driver.thread_runtime[&OpaqueRef::new(thread).unwrap()];
        assert_eq!(snapshot.cwd, cwd);
        assert_eq!(snapshot.approval_policy, "on-request");
        assert_eq!(
            serde_json::from_str::<Value>(&snapshot.sandbox_policy).unwrap(),
            sandbox
        );
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[1]["params"], json!({"threadId":thread}));
        assert_eq!(sent[2]["method"], "turn/start");
        assert_eq!(sent[2]["params"]["threadId"], thread);
        assert_eq!(sent[2]["params"]["model"], "gpt-retained");
        assert_eq!(sent[2]["params"]["effort"], "medium");
        for key in ["cwd", "approvalPolicy", "sandboxPolicy"] {
            assert!(sent[2]["params"].get(key).is_none());
        }
    }

    #[test]
    fn fork_thread_emits_exact_request_and_accepts_distinct_correlated_identity() {
        let source = "019c1234-1234-7000-8000-123456789abc";
        let fork = "019c1234-1234-7000-8000-fedcbafedcba";
        let runtime = |thread: &str| {
            json!({
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/home/developer/task-checkout",
                "approvalPolicy":"on-request","sandbox":{"type":"readOnly","networkAccess":false}
            })
        };
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":source,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":runtime(source)}),
            json!({"id":"spacesuit-radio-3","result":runtime(fork)}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let envelope = DriverCommandEnvelope::new(
            id("command-fork"),
            id("idempotency-fork"),
            0,
            DriverBinding::Existing(existing_binding(&compatibility())),
            DriverCommand::ForkThread,
        )
        .unwrap();

        let events = driver.dispatch(envelope).unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].command_id, id("command-fork"));
        assert_eq!(events[0].thread_ref.as_ref().unwrap().as_str(), fork);
        assert_eq!(events[0].thread_generation, Some(1));
        assert!(matches!(
            &events[0].event,
            DriverEvent::ThreadResult {
                operation: crate::DriverThreadOperation::Fork,
                state: crate::DriverOperationState::Applied,
                thread_ref,
                thread_generation: 1,
            } if thread_ref.as_str() == fork
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent.len(), 3);
        assert_eq!(
            sent[2],
            json!({
                "id":"spacesuit-radio-3",
                "method":"thread/fork",
                "params":{
                    "threadId":source,
                    "ephemeral":false,
                    "excludeTurns":true
                }
            })
        );
    }

    #[test]
    fn archive_thread_emits_exact_request_and_accepts_only_its_correlated_response() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"unrelated-request","result":{}}),
            json!({"id":"spacesuit-radio-1","result":{}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        driver.attached_thread = Some((OpaqueRef::new(thread).unwrap(), 1));
        let envelope = DriverCommandEnvelope::new(
            id("command-archive"),
            id("idempotency-archive"),
            0,
            DriverBinding::Existing(existing_binding(&compatibility())),
            DriverCommand::ArchiveThread,
        )
        .unwrap();

        let events = driver.dispatch(envelope).unwrap();

        assert!(matches!(
            &events[0].event,
            DriverEvent::ThreadResult {
                operation: crate::DriverThreadOperation::Archive,
                state: crate::DriverOperationState::Applied,
                thread_ref,
                thread_generation: 1,
            } if thread_ref.as_str() == thread
        ));
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![json!({
                "id":"spacesuit-radio-1",
                "method":"thread/archive",
                "params":{"threadId":thread}
            })]
        );
    }

    #[test]
    fn delete_thread_emits_exact_request_and_accepts_only_its_correlated_response() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"unrelated-request","result":{}}),
            json!({"id":"spacesuit-radio-1","result":{}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        driver.attached_thread = Some((OpaqueRef::new(thread).unwrap(), 1));
        let envelope = DriverCommandEnvelope::new(
            id("command-delete"),
            id("idempotency-delete"),
            0,
            DriverBinding::Existing(existing_binding(&compatibility())),
            DriverCommand::DeleteThread,
        )
        .unwrap();

        let events = driver.dispatch(envelope).unwrap();

        assert!(matches!(
            &events[0].event,
            DriverEvent::ThreadResult {
                operation: crate::DriverThreadOperation::Delete,
                state: crate::DriverOperationState::Applied,
                thread_ref,
                thread_generation: 1,
            } if thread_ref.as_str() == thread
        ));
        assert!(driver.attached_thread.is_none());
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![json!({
                "id":"spacesuit-radio-1",
                "method":"thread/delete",
                "params":{"threadId":thread}
            })]
        );
    }

    #[test]
    fn native_queue_requires_the_exact_submission_receipt_and_keeps_client_identity() {
        let thread = OpaqueRef::new("native-queue-thread").unwrap();
        for returned_id in ["queue-command", "different-command"] {
            let (mut driver, wire, binding) =
                driver(vec![json!({"id":"spacesuit-radio-1","result":{
                    "queuedSubmission":{"id":"native-entry","clientUserMessageId":returned_id}
                }})]);
            driver.attached_thread = Some((thread.clone(), 1));
            let command = DriverCommandEnvelope::new(
                id("queue-command"),
                id("queue-retry"),
                1,
                DriverBinding::Existing(
                    crate::ExistingDriverThreadBinding::from_new(binding, thread.clone(), 1)
                        .unwrap(),
                ),
                DriverCommand::QueueMessage {
                    text: BoundedText::new("save this text").unwrap(),
                },
            )
            .unwrap();
            let result = driver.dispatch(command.clone());
            if returned_id == "queue-command" {
                assert!(matches!(
                    result.unwrap()[0].event,
                    DriverEvent::QueueAccepted
                ));
                assert!(driver.dispatch(command).is_ok());
            } else {
                assert!(result.is_err());
            }
            assert_eq!(
                wire.lock().unwrap().outbound.as_slice(),
                &[json!({
                    "id":"spacesuit-radio-1","method":"thread/queue/add","params":{
                        "threadId":thread,"clientUserMessageId":"queue-command","input":[{"type":"text","text":"save this text"}]
                    }
                })]
            );
        }
    }

    #[test]
    fn user_steer_emits_exact_owned_turn_request_and_accepts_correlated_result() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
            json!({"id":"spacesuit-radio-4","result":{"turnId":turn}}),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-start-steer"),
            id("idempotency-start-steer"),
            0,
            DriverBinding::New(binding.clone()),
            DriverCommand::start(Some(BoundedText::new("start").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        let accepted = driver.dispatch(start).unwrap();
        let DriverEvent::Accepted { turn: target } = accepted[0].event.clone() else {
            panic!("expected accepted turn");
        };
        let control = DriverCommandEnvelope::new(
            id("command-steer"),
            id("idempotency-steer"),
            1,
            DriverBinding::Existing(
                crate::ExistingDriverThreadBinding::from_new(
                    binding,
                    OpaqueRef::new(thread).unwrap(),
                    1,
                )
                .unwrap(),
            ),
            DriverCommand::SteerTurn {
                target: target.clone(),
                text: BoundedText::new("use the safer path").unwrap(),
            },
        )
        .unwrap();

        let events = driver.dispatch(control).unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].command_id, id("command-steer"));
        assert_eq!(events[0].sequence, 1);
        assert!(matches!(
            &events[0].event,
            DriverEvent::ControlResult {
                target: event_target,
                state: crate::DriverControlState::Applied,
            } if event_target == &target
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent.len(), 4);
        assert_eq!(
            sent[3],
            json!({
                "id":"spacesuit-radio-4",
                "method":"turn/steer",
                "params":{
                    "threadId":thread,
                    "clientUserMessageId":"command-steer",
                    "input":[{"type":"text","text":"use the safer path"}],
                    "expectedTurnId":turn
                }
            })
        );
    }

    #[test]
    fn user_interrupt_emits_exact_owned_turn_request_and_accepts_correlated_result() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-start-interrupt"),
            id("idempotency-start-interrupt"),
            0,
            DriverBinding::New(binding.clone()),
            DriverCommand::start(Some(BoundedText::new("start").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        let accepted = driver.dispatch(start).unwrap();
        let DriverEvent::Accepted { turn: target } = accepted[0].event.clone() else {
            panic!("expected accepted turn");
        };
        let control = DriverCommandEnvelope::new(
            id("command-interrupt"),
            id("idempotency-interrupt"),
            1,
            DriverBinding::Existing(
                crate::ExistingDriverThreadBinding::from_new(
                    binding,
                    OpaqueRef::new(thread).unwrap(),
                    1,
                )
                .unwrap(),
            ),
            DriverCommand::InterruptTurn {
                target: target.clone(),
            },
        )
        .unwrap();

        let events = driver.dispatch(control).unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].command_id, id("command-interrupt"));
        assert_eq!(events[0].sequence, 1);
        assert!(matches!(
            &events[0].event,
            DriverEvent::ControlResult {
                target: event_target,
                state: crate::DriverControlState::Applied,
            } if event_target == &target
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent.len(), 4);
        assert_eq!(
            sent[3],
            json!({
                "id":"spacesuit-radio-4",
                "method":"turn/interrupt",
                "params":{"threadId":thread,"turnId":turn}
            })
        );
    }

    // TC-ACC-RADIO-003: native task labels preserve the owner's first input
    // separately from extra controller context and honor explicit thread names.
    #[test]
    fn mission_control_title_uses_the_first_native_input_part() {
        let thread = OpaqueRef::new("019c1234-1234-7000-8000-123456789abc").unwrap();
        for name in [None, Some("Named task")] {
            for prompt in [
                "Reply with the requested marker.",
                "Explain the Spacesuit controller result drop: behavior.",
            ] {
                let (mut driver, state, _) = driver(vec![]);
                driver
                    .update_runtime_from_thread_response(
                        &thread,
                        json!({
                            "thread":{
                                "id":thread.as_str(),"name":name,"status":{"type":"idle"},
                                "preview":format!("{prompt}Controller context for file artifacts."),
                                "turns":[{"items":[{"type":"userMessage","content":[
                                    {"type":"text","text":prompt},
                                    {"type":"text","text":"Controller context for file artifacts."}
                                ]}]}]
                            },
                            "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                            "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                        }),
                    )
                    .unwrap();
                assert_eq!(
                    driver.thread_runtime[&thread].title.as_deref(),
                    Some(name.unwrap_or(prompt))
                );
                assert!(state.lock().unwrap().outbound.is_empty());
            }
        }
    }

    #[test]
    fn mission_control_facts_follow_bounded_app_server_goal_plan_and_progress_events() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"name":"Control plane","status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
            json!({"method":"thread/goal/updated","params":{
                "threadId":thread,"turnId":turn,"goal":{
                    "threadId":thread,"objective":"Finish the Docker control plane",
                    "status":"active","createdAt":1788000000,"updatedAt":1788000001,
                    "timeUsedSeconds":1,"tokensUsed":10,"tokenBudget":null
                }
            }}),
            json!({"method":"turn/plan/updated","params":{
                "threadId":thread,"turnId":turn,"explanation":null,"plan":[
                    {"step":"Qualify Windows","status":"inProgress"},
                    {"step":"Verify recovery","status":"pending"}
                ]
            }}),
            json!({"method":"item/agentMessage/delta","params":{
                "threadId":thread,"turnId":turn,"itemId":"item-1",
                "delta":"Controller is healthy"
            }}),
        ];
        let (mut driver, _, binding) = driver(inbound);
        let envelope = DriverCommandEnvelope::new(
            id("command-summary"),
            id("idempotency-summary"),
            0,
            DriverBinding::New(binding),
            DriverCommand::start(Some(BoundedText::new("work").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        driver.dispatch(envelope).unwrap();
        assert!(driver.poll_event().unwrap().is_none());
        assert!(driver.poll_event().unwrap().is_none());
        assert!(driver.poll_event().unwrap().is_some());

        let runtime = driver
            .thread_runtime
            .get(&OpaqueRef::new(thread).unwrap())
            .unwrap();
        assert_eq!(runtime.title.as_deref(), Some("Control plane"));
        assert_eq!(
            runtime.objective.as_deref(),
            Some("Finish the Docker control plane")
        );
        assert_eq!(runtime.goal_status, Some(ObservedGoalStatus::Active));
        assert_eq!(runtime.plan.len(), 2);
        assert_eq!(runtime.plan[0].step, "Qualify Windows");
        assert_eq!(runtime.plan[0].status, ObservedPlanStepStatus::InProgress);
        assert_eq!(runtime.latest.as_deref(), Some("Controller is healthy"));
    }

    // FR-RADIO-011-NOTIFICATIONS / TC-ACC-RADIO-003: descriptive labels
    // belong only to the exact attached task and generation, without I/O.
    #[cfg(unix)]
    #[test]
    fn mission_control_snapshot_requires_the_exact_attached_thread_and_generation() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let other = OpaqueRef::new("019c1234-1234-7000-8000-999999999999").unwrap();
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"name":"Current task","status":{"type":"idle"},"turns":[]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"name":"Current task","status":{"type":"idle"},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
        ]);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        driver
            .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
            .unwrap();
        let expected = driver.mission_control_snapshot().unwrap();
        assert_eq!(expected.title.as_deref(), Some("Current task"));
        let sent = state.lock().unwrap().outbound.clone();
        assert_eq!(
            driver.mission_control_snapshot_for(&thread_ref, 1),
            Some(expected.clone()),
        );
        assert!(driver.mission_control_snapshot_for(&other, 1).is_none());
        assert!(
            driver
                .mission_control_snapshot_for(&thread_ref, 2)
                .is_none()
        );
        assert!(
            driver
                .mission_control_snapshot_for(&thread_ref, 0)
                .is_none()
        );

        let runtime = driver.thread_runtime[&thread_ref].clone();
        driver.thread_runtime.insert(other.clone(), runtime);
        for attached in [Some((other, 1)), Some((thread_ref.clone(), 2))] {
            driver.attached_thread = attached;
            assert_eq!(driver.mission_control_snapshot(), Some(expected.clone()));
            assert!(
                driver
                    .mission_control_snapshot_for(&thread_ref, 1)
                    .is_none()
            );
        }
        driver.attached_thread = None;
        assert!(
            driver
                .mission_control_snapshot_for(&thread_ref, 1)
                .is_none()
        );
        assert_eq!(state.lock().unwrap().outbound, sent);
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: pending requests override Working.
    #[cfg(unix)]
    #[test]
    fn mission_control_classifies_observed_input_and_approval_waits() {
        use super::DriverMissionControlState;

        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let (mut driver, state, binding) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
        ]);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-waiting-projection"),
                    id("idempotency-waiting-projection"),
                    0,
                    DriverBinding::New(binding),
                    DriverCommand::start(Some(BoundedText::new("work").unwrap()), vec![]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        for (flags, awaiting_input, awaiting_approval) in [
            (vec!["waitingOnUserInput"], true, false),
            (vec!["waitingOnApproval"], false, true),
            (vec!["waitingOnUserInput", "waitingOnApproval"], true, true),
            (vec![], false, false),
        ] {
            state.lock().unwrap().inbound.push_back(json!({
                "method":"thread/status/changed",
                "params":{"threadId":thread,"status":{"type":"active","activeFlags":flags}}
            }));
            assert!(driver.poll_event().unwrap().is_none());
            let snapshot = driver.mission_control_snapshot().unwrap();
            assert_eq!(snapshot.awaiting_input, awaiting_input);
            assert_eq!(snapshot.awaiting_approval, awaiting_approval);
            assert_eq!(
                snapshot.state,
                if awaiting_input || awaiting_approval {
                    DriverMissionControlState::Waiting
                } else {
                    DriverMissionControlState::Working
                }
            );
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: replies and goal completion differ.
    #[cfg(unix)]
    #[test]
    fn mission_control_uses_terminal_and_goal_events_instead_of_prose() {
        use super::DriverMissionControlState;

        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let later_turn = "019c1234-1234-7000-8000-bbbbbbbbbbbb";
        let prose = "Waiting for your approval. The goal is complete.";
        let (mut driver, _, binding) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
            json!({"method":"item/agentMessage/delta","params":{
                "threadId":thread,"turnId":turn,"itemId":"item-1","delta":prose
            }}),
            json!({"method":"turn/completed","params":{
                "threadId":thread,"turn":{"id":turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"item-1","text":prose}
                ]}
            }}),
            json!({"method":"thread/goal/updated","params":{
                "threadId":thread,"goal":{
                    "threadId":thread,"objective":"Complete the requested work",
                    "status":"complete","createdAt":1788000000,"updatedAt":1788000001,
                    "timeUsedSeconds":1,"tokensUsed":10,"tokenBudget":null
                }
            }}),
            json!({"method":"turn/started","params":{
                "threadId":thread,"turn":{"id":later_turn,"status":"inProgress","items":[]}
            }}),
        ]);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-completion-projection"),
                    id("idempotency-completion-projection"),
                    0,
                    DriverBinding::New(binding),
                    DriverCommand::start(Some(BoundedText::new("work").unwrap()), vec![]).unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(
            driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Progress { .. }
        ));
        let snapshot = driver.mission_control_snapshot().unwrap();
        assert_eq!(snapshot.latest.as_deref(), Some(prose));
        assert_eq!(snapshot.state, DriverMissionControlState::Working);
        assert!(!snapshot.awaiting_input);
        assert!(!snapshot.awaiting_approval);

        assert!(matches!(
            driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Terminal {
                outcome: crate::DriverTerminalOutcome::Succeeded,
                ..
            }
        ));
        let snapshot = driver.mission_control_snapshot().unwrap();
        assert_eq!(snapshot.latest.as_deref(), Some(prose));
        assert_eq!(snapshot.state, DriverMissionControlState::ReplyReady);
        assert!(!snapshot.awaiting_input);
        assert!(!snapshot.awaiting_approval);

        assert!(driver.poll_event().unwrap().is_none());
        assert_eq!(
            driver.mission_control_snapshot().unwrap().state,
            DriverMissionControlState::Completed
        );
        assert!(matches!(
            driver.poll_event().unwrap().unwrap().event,
            DriverEvent::ActiveTurnObserved { turn } if turn.turn_ref.as_str() == later_turn
        ));
        assert_eq!(
            driver.mission_control_snapshot().unwrap().state,
            DriverMissionControlState::Working
        );
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: retained history restores Home state.
    #[cfg(unix)]
    #[test]
    fn mission_control_restores_the_latest_authoritative_turn_without_replay() {
        use super::DriverMissionControlState;

        let thread = "019c1234-1234-7000-8000-123456789abc";
        let older_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let latest_turn = "019c1234-1234-7000-8000-bbbbbbbbbbbb";
        for (latest_status, thread_status, expected_state) in [
            (
                "completed",
                json!({"type":"idle"}),
                DriverMissionControlState::ReplyReady,
            ),
            (
                "failed",
                json!({"type":"idle"}),
                DriverMissionControlState::Failed,
            ),
            (
                "interrupted",
                json!({"type":"idle"}),
                DriverMissionControlState::Idle,
            ),
            (
                "inProgress",
                json!({"type":"active","activeFlags":[]}),
                DriverMissionControlState::Working,
            ),
        ] {
            let observed_thread = json!({
                "id":thread,"status":thread_status,"updatedAt":1788000001,
                "turns":[
                    {"id":older_turn,"status":"completed","items":[]},
                    {"id":latest_turn,"status":latest_status,"items":[]}
                ]
            });
            let mut inbound = vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":observed_thread}}),
                json!({"id":"spacesuit-radio-2","result":{
                    "thread":observed_thread,
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                }}),
            ];
            if latest_status == "inProgress" {
                inbound.push(json!({"id":"spacesuit-radio-3","result":{
                    "thread":observed_thread
                }}));
            }
            let (mut driver, state, _) = driver(inbound);
            let thread_ref = OpaqueRef::new(thread).unwrap();
            assert_eq!(
                driver
                    .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
                    .unwrap(),
                latest_status == "inProgress"
            );
            let snapshot = driver.mission_control_snapshot().unwrap();
            assert_eq!(snapshot.state, expected_state);
            assert!(!snapshot.awaiting_input);
            assert!(!snapshot.awaiting_approval);
            if latest_status == "inProgress" {
                assert!(matches!(
                    driver.poll_event().unwrap().unwrap().event,
                    DriverEvent::ActiveTurnObserved { turn }
                        if turn.turn_ref.as_str() == latest_turn
                ));
            }
            assert!(driver.poll_event().unwrap().is_none());
            let expected_methods = if latest_status == "inProgress" {
                vec!["thread/read", "thread/resume", "thread/read"]
            } else {
                vec!["thread/read", "thread/resume"]
            };
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .map(|value| value["method"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                expected_methods
            );
            if latest_status == "completed" {
                let empty_thread = json!({
                    "id":thread,"status":{"type":"idle"},"turns":[]
                });
                state.lock().unwrap().inbound.extend([
                    json!({"id":"spacesuit-radio-3","result":{"thread":empty_thread}}),
                    json!({"id":"spacesuit-radio-4","result":{
                        "thread":empty_thread,
                        "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                        "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                    }}),
                ]);
                assert!(
                    !driver
                        .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
                        .unwrap()
                );
                assert_eq!(
                    driver.mission_control_snapshot().unwrap().state,
                    DriverMissionControlState::Idle
                );
                assert!(driver.poll_event().unwrap().is_none());
            }
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: exact terminal facts survive resume.
    #[cfg(unix)]
    #[test]
    fn mission_control_preserves_a_terminal_during_resume_without_overwriting_a_successor() {
        use super::DriverMissionControlState;

        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let successor = "019c1234-1234-7000-8000-bbbbbbbbbbbb";
        for (terminal_status, resumed_turn, expected_state) in [
            (
                "completed",
                Some(turn),
                DriverMissionControlState::ReplyReady,
            ),
            ("failed", Some(turn), DriverMissionControlState::Failed),
            (
                "completed",
                Some(successor),
                DriverMissionControlState::Working,
            ),
            ("completed", None, DriverMissionControlState::Idle),
        ] {
            let resumed_thread = resumed_turn.map_or_else(
                || json!({"id":thread,"status":{"type":"idle"},"turns":[]}),
                |resumed_turn| {
                    json!({
                        "id":thread,"status":{"type":"active","activeFlags":[]},
                        "turns":[{"id":resumed_turn,"status":"inProgress"}]
                    })
                },
            );
            let (mut driver, state, _) = driver(vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":{
                    "id":thread,"status":{"type":"active","activeFlags":[]},
                    "turns":[{"id":turn,"status":"inProgress"}]
                }}}),
                json!({"method":"turn/completed","params":{
                    "threadId":thread,
                    "turn":{"id":turn,"status":terminal_status,"items":[
                        {"type":"agentMessage","id":"item-1","text":"Finished response"}
                    ]}
                }}),
                json!({"id":"spacesuit-radio-2","result":{
                    "thread":resumed_thread,
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                }}),
            ]);
            let thread_ref = OpaqueRef::new(thread).unwrap();
            let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
            assert!(
                driver
                    .restore_after_app_server_restart(
                        Some(&thread_ref),
                        1,
                        Some(&id("command-recovery")),
                        Some(&target),
                    )
                    .unwrap()
            );
            let snapshot = driver.mission_control_snapshot().unwrap();
            assert_eq!(snapshot.state, expected_state);
            let recovered = driver.poll_event().unwrap().unwrap();
            if resumed_turn == Some(turn) {
                assert_eq!(snapshot.latest.as_deref(), Some("Finished response"));
                assert_eq!(snapshot.updated_at, Some(recovered.observed_at.clone()));
            } else {
                assert!(snapshot.latest.is_none());
            }
            assert!(matches!(recovered.event,
                DriverEvent::Terminal { target: recovered, .. } if recovered == target));
            assert!(driver.poll_event().unwrap().is_none());
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .map(|value| value["method"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                vec!["thread/read", "thread/resume"]
            );
        }
    }

    // FR-RADIO-008-MISSION-CONTROL / TC-ACC-RADIO-003: reattach preserves activity time.
    #[test]
    fn mission_control_resume_preserves_the_authoritative_activity_timestamp() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        for updated_at in [Some(1788000001_i64), None] {
            let mut resumed = json!({
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            });
            if let Some(updated_at) = updated_at {
                resumed["thread"]["updatedAt"] = json!(updated_at);
            }
            let (mut driver, state, _) = driver(vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":{
                    "id":thread,"status":{"type":"idle"},"turns":[]
                }}}),
                json!({"id":"spacesuit-radio-2","result":resumed}),
            ]);
            let thread_ref = OpaqueRef::new(thread).unwrap();
            assert!(
                !driver
                    .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
                    .unwrap()
            );
            assert_eq!(
                driver.thread_runtime.get(&thread_ref).unwrap().updated_at,
                updated_at
                    .map(|seconds| radio_timestamp_from_epoch(seconds, "test timestamp").unwrap())
            );
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .map(|value| value["method"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                vec!["thread/read", "thread/resume"]
            );
            for (index, newer_updated_at) in [Some(1788000061_i64), None].into_iter().enumerate() {
                let mut resumed = json!({
                    "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                });
                if let Some(newer_updated_at) = newer_updated_at {
                    resumed["thread"]["updatedAt"] = json!(newer_updated_at);
                }
                state.lock().unwrap().inbound.extend([
                    json!({"id":format!("spacesuit-radio-{}", 3 + index * 2),"result":{
                        "thread":{"id":thread,"status":{"type":"idle"},"turns":[]}
                    }}),
                    json!({"id":format!("spacesuit-radio-{}", 4 + index * 2),"result":resumed}),
                ]);
                assert!(
                    !driver
                        .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
                        .unwrap()
                );
                assert_eq!(
                    driver.thread_runtime.get(&thread_ref).unwrap().updated_at,
                    Some(radio_timestamp_from_epoch(1788000061, "test timestamp").unwrap())
                );
            }
            // A resume can repeat current settings/status notifications. They
            // are observations, not fresh task activity.
            for notification in [
                settings_updated(thread, "gpt-test", Some("high")),
                json!({"method":"thread/status/changed","params":{
                    "threadId":thread,"status":{"type":"idle"}
                }}),
                json!({"method":"thread/goal/cleared","params":{"threadId":thread}}),
            ] {
                assert!(driver.process_unsolicited(notification).unwrap().is_none());
                assert_eq!(
                    driver.thread_runtime[&thread_ref].updated_at,
                    Some(radio_timestamp_from_epoch(1788000061, "test timestamp").unwrap())
                );
            }
            assert!(
                driver
                    .process_unsolicited(settings_updated(thread, "gpt-test", Some("medium")))
                    .unwrap()
                    .is_none()
            );
            assert!(
                driver.thread_runtime[&thread_ref]
                    .updated_at
                    .as_ref()
                    .unwrap()
                    .instant()
                    > radio_timestamp_from_epoch(1788000061, "test timestamp")
                        .unwrap()
                        .instant()
            );
        }
    }

    #[test]
    fn blocked_goal_emits_once_per_state_edge_and_later_revision() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let goal = |status: &str, updated_at: i64| {
            json!({"method":"thread/goal/updated","params":{
                "threadId":thread,"turnId":turn,"goal":{
                    "threadId":thread,"objective":"Finish the Docker control plane",
                    "status":status,"createdAt":1788000000,"updatedAt":updated_at,
                    "timeUsedSeconds":1,"tokensUsed":10,"tokenBudget":null
                }
            }})
        };
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":thread,"status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
            goal("active", 1788000001),
            goal("blocked", 1788000002),
            goal("blocked", 1788000002),
            goal("active", 1788000003),
            goal("blocked", 1788000004),
        ];
        let (mut driver, _, binding) = driver(inbound);
        let envelope = DriverCommandEnvelope::new(
            id("command-blocked-goal"),
            id("idempotency-blocked-goal"),
            0,
            DriverBinding::New(binding),
            DriverCommand::start(Some(BoundedText::new("work").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        let accepted = driver.dispatch(envelope).unwrap();
        let DriverEvent::Accepted { turn: target } = accepted[0].event.clone() else {
            panic!("expected an accepted turn");
        };

        assert!(driver.poll_event().unwrap().is_none());
        let first = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            &first.event,
            DriverEvent::GoalBlocked {
                target: event_target,
                goal_updated_at,
            } if event_target == &target
                && goal_updated_at
                    == &radio_timestamp_from_epoch(
                        1788000002,
                        "test goal timestamp is valid",
                    )
                    .unwrap()
        ));
        assert!(driver.poll_event().unwrap().is_none());
        assert!(driver.poll_event().unwrap().is_none());
        let later = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            &later.event,
            DriverEvent::GoalBlocked {
                target: event_target,
                goal_updated_at,
            } if event_target == &target
                && goal_updated_at
                    == &radio_timestamp_from_epoch(
                        1788000004,
                        "test goal timestamp is valid",
                    )
                    .unwrap()
        ));
        assert_eq!(first.sequence, 1);
        assert_eq!(later.sequence, 2);
        assert_eq!(
            driver
                .thread_runtime
                .get(&OpaqueRef::new(thread).unwrap())
                .unwrap()
                .goal_status,
            Some(ObservedGoalStatus::Blocked)
        );
        assert!(
            driver
                .process_unsolicited(json!({
                    "method":"thread/goal/cleared","params":{"threadId":thread}
                }))
                .unwrap()
                .is_none()
        );
        let snapshot = &driver.thread_runtime[&OpaqueRef::new(thread).unwrap()];
        assert!(snapshot.objective.is_none());
        assert!(snapshot.goal_status.is_none());
        assert!(
            snapshot.updated_at.as_ref().unwrap().instant()
                > radio_timestamp_from_epoch(1788000004, "test timestamp")
                    .unwrap()
                    .instant()
        );
    }

    #[test]
    fn status_uses_documented_thread_settings_usage_and_rate_limits() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let resume = json!({
            "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
            "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
            "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
        });
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":resume}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{"id":thread,"status":{"type":"idle"}}}}),
            json!({"method":"thread/tokenUsage/updated","params":{
                "threadId":thread,"turnId":"019c1234-1234-7000-8000-abcdefabcdef",
                "tokenUsage":{
                    "total":{"totalTokens":1200,"inputTokens":900,"cachedInputTokens":400,
                        "cacheWriteInputTokens":0,"outputTokens":300,"reasoningOutputTokens":100},
                    "last":{"totalTokens":100,"inputTokens":80,"cachedInputTokens":20,
                        "cacheWriteInputTokens":0,"outputTokens":20,"reasoningOutputTokens":10},
                    "modelContextWindow":200000
                }
            }}),
            json!({"id":"spacesuit-radio-4","result":{"config":{
                "model":"config-default","model_reasoning_effort":"medium",
                "approval_policy":"on-request","sandbox_mode":"workspace-write"
            },"origins":{}}}),
            json!({"id":"spacesuit-radio-5","result":{"rateLimits":{
                "primary":{"usedPercent":25.5,"windowDurationMins":300,"resetsAt":1800000000},
                "secondary":null,"credits":null
            },"rateLimitsByLimitId":null,"rateLimitResetCredits":null}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let compatibility = compatibility();
        let envelope = DriverCommandEnvelope::new(
            id("command-status"),
            id("idempotency-status"),
            0,
            DriverBinding::Existing(existing_binding(&compatibility)),
            DriverCommand::Status,
        )
        .unwrap();
        let events = driver.dispatch(envelope).unwrap();
        let DriverEvent::Status {
            text,
            active_turn,
            model_id,
            effort,
            ..
        } = &events[0].event
        else {
            panic!("expected status event");
        };
        assert!(!active_turn);
        assert_eq!(model_id.as_ref().unwrap().as_str(), "gpt-test");
        assert_eq!(effort.as_ref().unwrap().as_str(), "high");
        assert!(text.as_str().contains("State: idle"));
        assert!(text.as_str().contains("1200 total"));
        assert!(text.as_str().contains("primary 25.5% used/300m"));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(
            sent.iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec![
                "thread/read",
                "thread/resume",
                "thread/read",
                "config/read",
                "account/rateLimits/read"
            ]
        );
    }

    #[test]
    fn status_preserves_an_external_turns_observation_stream_for_completion() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let idle_runtime = json!({
            "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
            "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
            "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
        });
        let active_runtime = json!({
            "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
            "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
            "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
        });
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":idle_runtime}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{"id":thread,"status":{"type":"idle"}}}}),
            json!({"id":"spacesuit-radio-4","result":active_runtime}),
            json!({"id":"spacesuit-radio-5","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-6","result":{"config":{
                "model":"gpt-test","model_reasoning_effort":"high",
                "approval_policy":"never","sandbox_mode":"danger-full-access"
            },"origins":{}}}),
            json!({"id":"spacesuit-radio-7","result":{"rateLimits":{
                "primary":null,"secondary":null,"credits":null
            },"rateLimitsByLimitId":null,"rateLimitResetCredits":null}}),
            json!({"method":"turn/completed","params":{
                "threadId":thread,
                "turn":{"id":turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"item-1","text":"external status completion"}
                ]}
            }}),
        ];
        let (mut driver, _, _) = driver(inbound);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-read-before-external-status"),
                    id("idempotency-read-before-external-status"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::ReadThread,
                )
                .unwrap(),
            )
            .unwrap();
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 2).unwrap();
        let observation_id = id("observation:status-preserved");
        driver.thread_generations.insert(thread_ref.clone(), 2);
        driver.attached_thread = Some((thread_ref.clone(), 2));
        driver.active = Some(ActiveDriverTurn {
            command_id: observation_id.clone(),
            radio_owned: false,
            thread_ref: thread_ref.clone(),
            thread_generation: 2,
            target: target.clone(),
            next_event_sequence: 1,
        });
        let existing =
            crate::ExistingDriverThreadBinding::from_new(binding(&compatibility()), thread_ref, 2)
                .unwrap();

        let status = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-external-status"),
                    id("idempotency-external-status"),
                    1,
                    DriverBinding::Existing(existing),
                    DriverCommand::Status,
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(status[0].command_id, id("command-external-status"));
        let terminal = driver.poll_event().unwrap().unwrap();
        assert_eq!(terminal.command_id, observation_id);
        assert_eq!(terminal.sequence, 1);
        assert!(matches!(
            terminal.event,
            DriverEvent::Terminal { target: completed, .. } if completed == target
        ));
    }

    #[test]
    fn acknowledged_model_and_effort_updates_apply_only_after_matching_notifications() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let runtime = |model: &str, effort: &str| {
            json!({
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":model,"reasoningEffort":effort,"cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            })
        };
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":runtime("gpt-old","medium")}),
            json!({"id":"spacesuit-radio-3","result":{"data":[{
                "id":"picker-gpt-new","model":"gpt-new","displayName":"GPT New",
                "supportedReasoningEfforts":[
                    {"reasoningEffort":"medium"},{"reasoningEffort":"high"}
                ],"defaultReasoningEffort":"medium",
                "serviceTiers":[{
                    "id":"priority","name":"Fast","description":"Fastest inference"
                }],"defaultServiceTier":"priority","isDefault":true
            }],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
            settings_updated(thread, "gpt-new", Some("medium")),
            json!({"id":"spacesuit-radio-5","result":{"data":[{
                "id":"picker-gpt-new","model":"gpt-new","displayName":"GPT New",
                "supportedReasoningEfforts":[
                    {"reasoningEffort":"medium"},{"reasoningEffort":"high"}
                ],"defaultReasoningEffort":"medium",
                "serviceTiers":[{
                    "id":"priority","name":"Fast","description":"Fastest inference"
                }],"defaultServiceTier":"priority","isDefault":true
            }],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-6","result":{}}),
            settings_updated(thread, "gpt-new", Some("high")),
            json!({"id":"spacesuit-radio-7","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-8","result":runtime("gpt-new","high")}),
            json!({"id":"spacesuit-radio-9","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let compatibility = compatibility();
        let existing = existing_binding(&compatibility);
        for (command_id, idempotency, command) in [
            (
                "command-model",
                "idempotency-model",
                DriverCommand::SetModel {
                    model_id: id("gpt-new"),
                },
            ),
            (
                "command-effort",
                "idempotency-effort",
                DriverCommand::SetEffort { effort: id("high") },
            ),
        ] {
            driver
                .dispatch(
                    DriverCommandEnvelope::new(
                        id(command_id),
                        id(idempotency),
                        0,
                        DriverBinding::Existing(existing.clone()),
                        command,
                    )
                    .unwrap(),
                )
                .unwrap();
        }
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume"),
                    id("idempotency-resume"),
                    0,
                    DriverBinding::Existing(existing),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[3]["method"], "thread/settings/update");
        assert_eq!(sent[3]["params"]["model"], "gpt-new");
        assert_eq!(sent[3]["params"]["effort"], "medium");
        assert_eq!(sent[5]["method"], "thread/settings/update");
        assert!(sent[5]["params"].get("model").is_none());
        assert_eq!(sent[5]["params"]["effort"], "high");
        assert_eq!(sent[6]["method"], "thread/read");
        assert_eq!(sent[7]["method"], "thread/resume");
        assert!(sent[7]["params"].get("model").is_none());
        assert!(sent[7]["params"].get("config").is_none());
        assert_eq!(sent[8]["method"], "turn/start");
        assert_eq!(sent[8]["params"]["model"], "gpt-new");
        assert_eq!(sent[8]["params"]["effort"], "high");
    }

    #[test]
    fn model_update_acknowledgement_waits_for_matching_notification_without_starting_a_turn() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-old","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"data":[{
                "id":"picker-gpt-new","model":"gpt-new","displayName":"GPT New",
                "supportedReasoningEfforts":[
                    {"reasoningEffort":"medium"},{"reasoningEffort":"high"}
                ],"defaultReasoningEffort":"medium","serviceTiers":[],
                "defaultServiceTier":null,"isDefault":true
            }],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
            settings_updated(thread, "gpt-new", Some("high")),
        ];
        let (mut driver, state, _) = driver(inbound);
        let events = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-model"),
                    id("idempotency-model"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::SetModel {
                        model_id: id("gpt-new"),
                    },
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(
            events[0].event,
            DriverEvent::SelectionResult {
                selection: DriverSelectionKind::Model,
                state: DriverOperationState::Applied,
                ..
            }
        ));
        assert_eq!(
            driver
                .thread_runtime
                .get(&OpaqueRef::new(thread).unwrap())
                .unwrap()
                .selection,
            ThreadSelection {
                model: Some(id("gpt-new")),
                effort: Some(id("high"))
            }
        );
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[3]["method"], "thread/settings/update");
        assert_eq!(sent[3]["params"]["model"], "gpt-new");
        assert_eq!(sent[3]["params"]["effort"], "high");
        assert!(sent.iter().all(|request| request["method"] != "turn/start"));
    }

    #[test]
    fn mismatched_settings_notification_fails_without_applying_selection() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-old","reasoningEffort":"medium","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"data":[{
                "id":"picker-gpt-new","model":"gpt-new","displayName":"GPT New",
                "supportedReasoningEfforts":[
                    {"reasoningEffort":"medium"},{"reasoningEffort":"high"}
                ],"defaultReasoningEffort":"medium","serviceTiers":[],
                "defaultServiceTier":null,"isDefault":true
            }],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
            settings_updated(thread, "gpt-new", Some("high")),
        ];
        let (mut driver, _, _) = driver(inbound);
        let rejected = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-model-mismatch"),
                    id("idempotency-model-mismatch"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::SetModel {
                        model_id: id("gpt-new"),
                    },
                )
                .unwrap(),
            )
            .unwrap_err();

        assert_eq!(rejected.error_code, DriverPreflightErrorCode::Conflict);
        assert_eq!(
            driver
                .thread_runtime
                .get(&OpaqueRef::new(thread).unwrap())
                .unwrap()
                .selection,
            ThreadSelection {
                model: Some(id("gpt-old")),
                effort: Some(id("medium"))
            }
        );
    }

    #[test]
    fn official_client_settings_notification_reconciles_the_attached_thread() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-old","reasoningEffort":"medium","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{"id":thread,"status":{"type":"idle"}}}}),
            settings_updated(thread, "gpt-official", Some("high")),
        ];
        let (mut driver, _, _) = driver(inbound);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-read-before-official-update"),
                    id("idempotency-read-before-official-update"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::ReadThread,
                )
                .unwrap(),
            )
            .unwrap();
        assert!(driver.poll_event().unwrap().is_none());

        assert_eq!(
            driver
                .thread_runtime
                .get(&OpaqueRef::new(thread).unwrap())
                .unwrap()
                .selection,
            ThreadSelection {
                model: Some(id("gpt-official")),
                effort: Some(id("high"))
            }
        );
    }

    #[test]
    fn restart_before_next_turn_resumes_without_selection_overrides_and_adopts_response() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-durable","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume-after-restart"),
                    id("idempotency-resume-after-restart"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent[1]["method"], "thread/resume");
        assert!(sent[1]["params"].get("model").is_none());
        assert!(sent[1]["params"].get("config").is_none());
        assert_eq!(sent[2]["method"], "turn/start");
        assert_eq!(sent[2]["params"]["model"], "gpt-durable");
        assert_eq!(sent[2]["params"]["effort"], "high");
    }

    #[test]
    fn resume_adopts_an_active_exact_thread_without_a_disconnect_gate() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let runtime = json!({
            "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
            "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
            "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
        });
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":runtime}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"method":"turn/started","params":{"threadId":thread,"turn":{"id":turn,"status":"inProgress","items":[]}}}),
            json!({"id":"spacesuit-radio-4","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-5","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-6","result":{"turn":{"id":turn}}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let existing = existing_binding(&compatibility());
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-read"),
                    id("idempotency-read"),
                    0,
                    DriverBinding::Existing(existing.clone()),
                    DriverCommand::ReadThread,
                )
                .unwrap(),
            )
            .unwrap();

        let observed = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            observed.event,
            DriverEvent::ActiveTurnObserved { .. }
        ));
        let existing = crate::ExistingDriverThreadBinding::from_new(
            binding(&compatibility()),
            OpaqueRef::new(thread).unwrap(),
            2,
        )
        .unwrap();
        let accepted = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume-active"),
                    id("idempotency-resume-active"),
                    0,
                    DriverBinding::Existing(existing),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(accepted[0].event, DriverEvent::Accepted { .. }));
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec![
                "thread/read",
                "thread/resume",
                "thread/read",
                "thread/read",
                "thread/resume",
                "turn/start"
            ]
        );
    }

    #[test]
    fn resume_accepts_a_thread_that_becomes_active_during_attachment() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"method":"turn/started","params":{"threadId":thread,"turn":{"id":turn,"status":"inProgress","items":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":turn}}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let accepted = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume-race"),
                    id("idempotency-resume-race"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(
            accepted.as_slice(),
            [observed, accepted]
                if matches!(observed.event, DriverEvent::ActiveTurnObserved { .. })
                    && matches!(accepted.event, DriverEvent::Accepted { .. })
        ));
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "turn/start"]
        );
    }

    #[test]
    fn resume_clears_a_stale_observed_turn_when_thread_read_is_idle() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let stale_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let new_turn = "019c1234-1234-7000-8000-fedcbafedcba";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"idle"},"turns":[]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":new_turn}}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(stale_turn).unwrap(), 1).unwrap();
        driver.attached_thread = Some((thread_ref.clone(), 1));
        driver.active = Some(ActiveDriverTurn {
            command_id: id("observation-stream"),
            radio_owned: false,
            thread_ref,
            thread_generation: 1,
            target: target.clone(),
            next_event_sequence: 0,
        });
        driver.pending.insert(
            OpaqueRef::new("pending-request-1").unwrap(),
            PendingRequest {
                question_preview: None,
                upstream_id: json!(77),
                kind: PendingRequestKind::CommandApproval,
                target,
                content_digest: Digest::of_text("pending request"),
                display: None,
            },
        );

        let accepted = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume-pending"),
                    id("idempotency-resume-pending"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(accepted[0].event, DriverEvent::Accepted { .. }));
        assert!(driver.pending.is_empty());
        assert!(matches!(
            driver.active.as_ref(),
            Some(active)
                if active.radio_owned
                    && active.target
                        == TurnTarget::new(OpaqueRef::new(new_turn).unwrap(), 2).unwrap()
        ));
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "turn/start"]
        );
    }

    #[test]
    fn resume_orders_an_observed_completion_before_a_new_turn_acceptance() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let observed_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let new_turn = "019c1234-1234-7000-8000-fedcbafedcba";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":observed_turn,"status":"inProgress"}]
            }}}),
            json!({"method":"turn/completed","params":{
                "threadId":thread,
                "turn":{"id":observed_turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"item-1","text":"upstream complete"}
                ]}
            }}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":new_turn}}}),
        ];
        let (mut driver, state, _) = driver(inbound);

        let events = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resume-after-observed-completion"),
                    id("idempotency-resume-after-observed-completion"),
                    0,
                    DriverBinding::Existing(existing_binding(&compatibility())),
                    DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![])
                        .unwrap(),
                )
                .unwrap(),
            )
            .unwrap();

        assert!(matches!(
            events.as_slice(),
            [observed_event, completed_event, accepted_event]
                if matches!(
                    (&observed_event.event, &completed_event.event, &accepted_event.event),
                    (
                        DriverEvent::ActiveTurnObserved { turn: observed },
                        DriverEvent::Terminal { target: completed, .. },
                        DriverEvent::Accepted { turn: accepted },
                    ) if observed.turn_generation == 2
                        && completed == observed
                        && accepted.turn_ref == OpaqueRef::new(new_turn).unwrap()
                        && accepted.turn_generation == 3
                )
        ));
        assert!(driver.poll_event().unwrap().is_none());
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|request| request["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "turn/start"]
        );
    }

    #[test]
    fn model_selection_refreshes_and_rejects_a_removed_catalog_entry() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{"id":thread,"status":{"type":"idle"},"turns":[]}}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"idle"},"turns":[]},
                "model":"gpt-old","reasoningEffort":"medium","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"data":[{
                "id":"picker-gpt-new","model":"gpt-new","displayName":"GPT New",
                "supportedReasoningEfforts":[{"reasoningEffort":"medium"}],
                "defaultReasoningEffort":"medium","serviceTiers":[],
                "defaultServiceTier":null,"isDefault":true
            }],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-4","result":{}}),
            settings_updated(thread, "gpt-new", Some("medium")),
            json!({"id":"spacesuit-radio-5","result":{"data":[{
                "id":"picker-gpt-other","model":"gpt-other","displayName":"GPT Other",
                "supportedReasoningEfforts":[{"reasoningEffort":"medium"}],
                "defaultReasoningEffort":"medium","serviceTiers":[],
                "defaultServiceTier":null,"isDefault":true
            }],"nextCursor":null}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let existing = existing_binding(&compatibility());
        let command = |command_id: &str, idempotency: &str| {
            DriverCommandEnvelope::new(
                id(command_id),
                id(idempotency),
                0,
                DriverBinding::Existing(existing.clone()),
                DriverCommand::SetModel {
                    model_id: id("gpt-new"),
                },
            )
            .unwrap()
        };

        driver
            .dispatch(command("command-model-first", "idempotency-model-first"))
            .unwrap();
        let rejected = driver
            .dispatch(command(
                "command-model-removed",
                "idempotency-model-removed",
            ))
            .unwrap_err();
        assert_eq!(rejected.error_code, DriverPreflightErrorCode::Incompatible);
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(
            sent.iter()
                .filter(|request| request["method"] == "thread/settings/update")
                .count(),
            1
        );
        assert!(sent.iter().all(|request| request["method"] != "turn/start"));
    }

    #[test]
    fn reconnect_recovers_the_active_turn_and_resolution_invalidates_approval() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":["waitingOnApproval"]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":["waitingOnApproval"]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{"id":thread,"status":{"type":"active","activeFlags":["waitingOnApproval"]}}}}),
            json!({"id":77,"method":"item/commandExecution/requestApproval","params":{
                "threadId":thread,"turnId":turn,"reason":"approve?"
            }}),
            json!({"method":"serverRequest/resolved","params":{"threadId":thread,"requestId":77}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let compatibility = compatibility();
        let existing = existing_binding(&compatibility);
        driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-read"),
                    id("idempotency-read"),
                    0,
                    DriverBinding::Existing(existing.clone()),
                    DriverCommand::ReadThread,
                )
                .unwrap(),
            )
            .unwrap();
        let observed = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            observed.event,
            DriverEvent::ActiveTurnObserved { .. }
        ));
        let request = driver.poll_event().unwrap().unwrap();
        let DriverEvent::InnerApprovalRequest {
            target,
            request_ref,
            ..
        } = request.event
        else {
            panic!("expected replayed approval request");
        };
        let display = driver
            .pending_request_display(&request_ref, &target)
            .unwrap();
        assert_eq!(display.text.as_str(), "approve?");
        let resolved = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            resolved.event,
            DriverEvent::ServerRequestResolved { .. }
        ));
        assert!(
            driver
                .pending_request_display(&request_ref, &target)
                .is_none()
        );
        let existing = crate::ExistingDriverThreadBinding::from_new(
            binding(&compatibility),
            OpaqueRef::new(thread).unwrap(),
            2,
        )
        .unwrap();
        let result = driver
            .dispatch(
                DriverCommandEnvelope::new(
                    id("command-resolve"),
                    id("idempotency-resolve"),
                    1,
                    DriverBinding::Existing(existing),
                    DriverCommand::ResolveInnerApproval {
                        target,
                        request_ref,
                        decision: crate::ApprovalDecision::ApproveWithinFrozenPlan,
                    },
                )
                .unwrap(),
            )
            .unwrap();
        assert!(matches!(
            result[0].event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Stale,
                ..
            }
        ));
        assert_eq!(state.lock().unwrap().outbound.len(), 3);
    }

    fn home_pending_driver() -> (NativeCodexDriver, Arc<Mutex<FakeState>>, TurnTarget) {
        let (mut driver, state, _) = driver(vec![]);
        driver.compatibility = AcceptedDriverCompatibility::new(
            "0.150.0",
            digest("runtime"),
            crate::DriverArchitecture::LinuxAmd64,
            RequestUserInputCapability::G1rAccepted,
        )
        .unwrap();
        let thread_ref = OpaqueRef::new("home-display-thread").unwrap();
        let target = TurnTarget::new(OpaqueRef::new("home-display-turn").unwrap(), 1).unwrap();
        driver.attached_thread = Some((thread_ref.clone(), 1));
        driver.active = Some(ActiveDriverTurn {
            command_id: id("observation:home-display"),
            radio_owned: false,
            thread_ref,
            thread_generation: 1,
            target: target.clone(),
            next_event_sequence: 0,
        });
        (driver, state, target)
    }

    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003
    #[test]
    fn async_questions_reconcile_each_item_index_and_steer_exactly_one_native_answer() {
        let (mut driver, wire, target) = home_pending_driver();
        let q = json!({"type":"agentMessage","delivery":"async","id":"native-call","completedAtMs":1,
            "questions":[{"title":"Choose one","options":["Blue","Green"]},{"title":"Choose one","options":["Blue","Green"]}]});
        let answer_payload = json!([{"questionItemId":json!(["request_user_input_async","native-call",0]).to_string(),
            "question":"Choose one","answer":"Green"}]);
        let input = json!({"type":"userMessage","id":"desktop","content":[{"type":"text","text":
            format!("<send_user_message_question_reply>\n{answer_payload}\n</send_user_message_question_reply>")}]});
        let snapshot = json!({"thread":{"id":"home-display-thread","status":{"type":"active"},"turns":[{
            "id":target.turn_ref,"status":"inProgress","items":[q,input]}]}});
        driver.observe_async_snapshot(&snapshot).unwrap();
        let events: Vec<_> = driver.buffered_events.drain(..).map(|e| e.event).collect();
        assert!(matches!(
            &events[0],
            DriverEvent::ServerRequestResolved { .. }
        ));
        let DriverEvent::AsyncQuestion {
            request_ref,
            questions,
            ..
        } = &events[1]
        else {
            panic!("expected the second question")
        };
        assert_eq!(events.len(), 2);
        assert!(questions[0].choice_details.as_ref().unwrap().allow_other);
        assert_eq!(questions[0].options[0].as_str(), "Blue");
        driver.observe_async_snapshot(&snapshot).unwrap();
        assert!(driver.buffered_events.is_empty());
        let seq = driver.next_request_id;
        wire.lock().unwrap().inbound.extend([
            json!({"id":format!("spacesuit-radio-{seq}"),"result":snapshot}),
            json!({"id":format!("spacesuit-radio-{}",seq+1),"result":{"turnId":target.turn_ref}}),
        ]);
        let answer = crate::DriverQuestionAnswer {
            question_id: id("answer"),
            values: vec![crate::BoundedText::new("My own answer").unwrap()],
        };
        let result = driver
            .resolve_request_user_input(
                &id("answer-command"),
                &target,
                request_ref,
                std::slice::from_ref(&answer),
            )
            .unwrap();
        assert!(matches!(
            result.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Applied,
                ..
            }
        ));
        assert!(
            driver.buffered_events.is_empty(),
            "steer acceptance alone cannot close the card"
        );
        let sent = wire.lock().unwrap().outbound.clone();
        let steer = sent.last().unwrap();
        assert_eq!(steer["method"], "turn/steer");
        assert_eq!(steer["params"]["expectedTurnId"], target.turn_ref.as_str());
        let text = steer["params"]["input"][0]["text"].as_str().unwrap();
        assert_eq!(
            super::async_questions::answer_text(text).as_deref(),
            Some("My own answer")
        );
        let body: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
        assert_eq!(
            body[0]["questionItemId"],
            json!(["request_user_input_async", "native-call", 1]).to_string()
        );
        let duplicate = driver
            .resolve_request_user_input(&id("again"), &target, request_ref, &[answer])
            .unwrap();
        assert!(matches!(
            duplicate.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Stale,
                ..
            }
        ));
        assert_eq!(wire.lock().unwrap().outbound.len(), sent.len());
    }

    #[test]
    fn ninth_question_opens_from_native_source_after_display_cache_is_full() {
        let (mut driver, wire, target) = home_pending_driver();
        for n in 0..super::MAX_PENDING_DISPLAYS {
            home_approval_ref(&mut driver, n, "Approve once?");
        }
        let questions = (1..=12)
            .map(|i| json!({"title": format!("Question {i}"), "options":["A","B"]}))
            .collect::<Vec<_>>();
        let raw = json!({"type":"agentMessage","id":"many-questions","delivery":"async","completedAtMs":1,"questions":questions});
        let snapshot = json!({"thread":{"id":"home-display-thread","status":{"type":"active"},
            "turns":[{"id":target.turn_ref,"status":"inProgress","items":[raw]}]}});
        driver.observe_async_snapshot(&snapshot).unwrap();
        let DriverEvent::AsyncQuestion { request_ref, .. } = &driver.buffered_events[8].event
        else {
            panic!("missing ninth question")
        };
        let request = request_ref.clone();
        assert!(driver.pending_request_display(&request, &target).is_none());
        let seq = driver.next_request_id;
        wire.lock()
            .unwrap()
            .inbound
            .push_back(json!({"id":format!("spacesuit-radio-{seq}"),"result":snapshot}));
        let (_, opened) = driver
            .current_async_question(&target, &request)
            .unwrap()
            .unwrap();
        assert_eq!(opened.text.as_str(), "Question 9");
        assert_eq!(
            opened
                .options
                .iter()
                .map(|o| o.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert!(opened.choice_details.unwrap().allow_other);
        assert_eq!(
            driver
                .pending
                .values()
                .filter(|request| matches!(
                    request.kind,
                    super::PendingRequestKind::AsyncQuestion(super::AsyncQuestionState::Open)
                ))
                .count(),
            12
        );
    }

    #[test]
    fn desktop_answer_behind_unprojected_notifications_yields_and_closes_its_question() {
        let (mut driver, wire, target) = home_pending_driver();
        let thread = "home-display-thread";
        let question = json!({"id":"open-question","type":"agentMessage","delivery":"async",
            "completedAtMs":1,"questions":[{"title":"Which tree?"}]});
        driver
            .observe_async_snapshot(&json!({"thread":{"id":thread,"turns":[{
                "id":target.turn_ref,"status":"inProgress","items":[question]
            }]}}))
            .unwrap();
        let open = driver.buffered_events.pop_front().unwrap();
        let DriverEvent::AsyncQuestion { request_ref, .. } = open.event else {
            panic!("expected an open question");
        };
        let reply = json!([{"questionItemId": serde_json::to_string(
            &("request_user_input_async","open-question",0)).unwrap(),
            "question":"Which tree?","answer":"Cedar"}]);
        {
            let mut wire = wire.lock().unwrap();
            for _ in 0..160 {
                wire.inbound
                    .push_back(json!({"method":"thread/readState/changed",
                    "params":{"threadId":thread,"readState":"read"}}));
                wire.inbound
                    .push_back(json!({"method":"thread/goal/cleared",
                    "params":{"threadId":"019c1234-1234-7000-8000-123456789abc"}}));
            }
            wire.inbound.push_back(json!({"method":"item/completed","params":{
                "threadId":thread,"turnId":target.turn_ref,"item":{"type":"userMessage",
                "id":"desktop-reply","content":[{"type":"text","text":format!(
                    "<send_user_message_question_reply>\n{reply}\n</send_user_message_question_reply>")}]}}}));
        }
        assert!(driver.poll_event().unwrap().is_none());
        let remaining = wire.lock().unwrap().inbound.len();
        assert!(
            remaining > 0 && remaining < 320,
            "yield after processing a batch"
        );
        for _ in 0..32 {
            if let Some(event) = driver.poll_event().unwrap()
                && matches!(event.event, DriverEvent::ServerRequestResolved { request_ref: r, .. } if r == request_ref)
            {
                return;
            }
        }
        panic!("the queued Desktop answer did not close its question");
    }

    #[test]
    fn overlapping_slack_and_desktop_answers_preserve_two_items_and_close_only_one_question() {
        // Two native items may have the same question ID and even the same answer.
        for desktop_answer in ["Desktop choice", "Slack choice"] {
            let (mut driver, wire, target) = home_pending_driver();
            let thread = "home-display-thread";
            let question = json!({"type":"agentMessage","id":"question-item","delivery":"async","completedAtMs":1,
                "questions":[{"title":"Which?","options":["Slack choice","Desktop choice"]},{"title":"Sibling?"}]});
            let snapshot = json!({"thread":{"id":thread,"status":{"type":"active"},"turns":[
                {"id":target.turn_ref,"status":"inProgress","items":[question]}]}});
            driver.observe_async_snapshot(&snapshot).unwrap();
            let opened: Vec<_> = driver
                .buffered_events
                .drain(..)
                .map(|e| {
                    let DriverEvent::AsyncQuestion { request_ref, .. } = e.event else {
                        panic!("expected open question")
                    };
                    request_ref
                })
                .collect();
            assert_eq!(opened.len(), 2);
            let reply = |item: &str, text: &str| {
                let body = json!([{"questionItemId":json!(["request_user_input_async","question-item",0]).to_string(),
                    "question":"Which?","answer":text}]);
                json!({"method":"item/completed","params":{"threadId":thread,"turnId":target.turn_ref,
                    "item":{"type":"userMessage","id":item,"content":[{"type":"text",
                    "text":format!("<send_user_message_question_reply>\n{body}\n</send_user_message_question_reply>")}]}}})
            };
            let seq = driver.next_request_id;
            wire.lock().unwrap().inbound.extend([
                json!({"id":format!("spacesuit-radio-{seq}"),"result":snapshot}),
                reply("first-native-user-item", desktop_answer),
                reply("second-native-user-item", "Slack choice"),
                json!({"id":format!("spacesuit-radio-{}",seq+1),"result":{"turnId":target.turn_ref}}),
            ]);
            let answer = crate::DriverQuestionAnswer {
                question_id: id("answer"),
                values: vec![BoundedText::new("Slack choice").unwrap()],
            };
            let result = driver
                .resolve_request_user_input(
                    &id("slack-answer"),
                    &target,
                    &opened[0],
                    std::slice::from_ref(&answer),
                )
                .unwrap();
            assert!(matches!(
                result.event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Applied,
                    ..
                }
            ));
            let items = driver.take_conversation_messages();
            let replies: Vec<_> = items
                .iter()
                .filter_map(|item| {
                    super::async_questions::answer_text(item.text.as_str())
                        .map(|text| (&item.item_ref, text))
                })
                .collect();
            assert_eq!(replies.len(), 2);
            assert_ne!(replies[0].0, replies[1].0);
            assert_eq!(replies[0].1, desktop_answer);
            assert_eq!(replies[1].1, "Slack choice");
            let resolved: Vec<_> = driver
                .buffered_events
                .drain(..)
                .filter_map(|e| match e.event {
                    DriverEvent::ServerRequestResolved { request_ref, .. } => Some(request_ref),
                    _ => None,
                })
                .collect();
            assert_eq!(resolved, opened[..1]);
            assert!(
                driver
                    .pending_question_preview(&opened[1], &target)
                    .is_some()
            );
            let retry = driver
                .resolve_request_user_input(&id("slack-answer"), &target, &opened[0], &[answer])
                .unwrap();
            assert!(matches!(
                retry.event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Stale,
                    ..
                }
            ));
            assert_eq!(
                wire.lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .filter(|frame| frame["method"] == "turn/steer")
                    .count(),
                1
            );
        }
    }

    #[test]
    fn async_question_preflight_observes_a_desktop_answer_without_steering() {
        let (mut driver, wire, target) = home_pending_driver();
        let raw = json!({"type":"agentMessage","id":"async-form","text":"Enter a note","delivery":"async",
            "questions":[{"title":"Enter a note"}]});
        let mut params = json!({"threadId":"unrelated-thread","turnId":target.turn_ref,"item":raw});
        driver.observe_async_item(&params).unwrap();
        params["threadId"] = json!("home-display-thread");
        params["turnId"] = json!("different-turn");
        driver.observe_async_item(&params).unwrap();
        params["turnId"] = json!(target.turn_ref);
        params["item"] = json!({"type":"agentMessage","id":"plain","text":"Enter a note?"});
        driver.observe_async_item(&params).unwrap();
        let mut snapshot = json!({"thread":{"id":"home-display-thread","status":{"type":"active"},
            "turns":[{"id":target.turn_ref,"status":"inProgress","items":[raw]}]}});
        driver.observe_async_snapshot(&snapshot).unwrap();
        assert!(driver.buffered_events.is_empty());
        params["item"] = raw;
        driver.observe_async_item(&params).unwrap();
        let DriverEvent::AsyncQuestion {
            request_ref,
            questions,
            ..
        } = driver.buffered_events.pop_front().unwrap().event
        else {
            panic!("a completed free-text question must be actionable")
        };
        assert_eq!(
            questions[0].response_mode,
            crate::QuestionResponseMode::FreeText
        );
        let reply = json!([{"questionItemId":json!(["request_user_input_async","async-form",0]).to_string(),
            "question":"Enter a note","answer":"From Desktop"}]);
        let user_item = json!({"id":"desktop-answer","type":"userMessage","content":[{"type":"text",
            "text":format!("<send_user_message_question_reply>\n{reply}\n</send_user_message_question_reply>")}]});
        snapshot["thread"]["turns"][0]["items"]
            .as_array_mut()
            .unwrap()
            .push(user_item);
        wire.lock().unwrap().inbound.push_back(
            json!({"id":format!("spacesuit-radio-{}",driver.next_request_id),"result":snapshot}),
        );
        let result = driver
            .resolve_request_user_input(
                &id("late-slack-command"),
                &target,
                &request_ref,
                &[crate::DriverQuestionAnswer {
                    question_id: id("answer"),
                    values: vec![crate::BoundedText::new("From Slack").unwrap()],
                }],
            )
            .unwrap();
        assert!(matches!(
            result.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Stale,
                ..
            }
        ));
        assert!(
            matches!(driver.buffered_events.pop_front().unwrap().event, DriverEvent::ServerRequestResolved {request_ref: closed, ..} if closed == request_ref)
        );
        assert!(
            wire.lock()
                .unwrap()
                .outbound
                .iter()
                .all(|frame| frame["method"] != "turn/steer")
        );
    }

    // TC-ACC-RADIO-003: recover past the single-frame history limit.
    #[test]
    fn paged_history_preserves_order_and_uses_small_read_and_resume_responses() {
        assert!(super::history::supports_paging(
            &json!({"userAgent":"spacesuit-radio/0.172.0 (Linux)"})
        ));
        assert!(super::history::supports_paging(
            &json!({"userAgent":"Codex Desktop/0.177.1 (Linux) spacesuit-radio/0.1.0"})
        ));
        assert!(!super::history::supports_paging(
            &json!({"userAgent":"codex_cli_rs/0.150.0"})
        ));
        for method in ["thread/read", "thread/resume"] {
            let (mut driver, wire, target) = home_pending_driver();
            driver.paged_history = true;
            let thread = "home-display-thread";
            let turn = &target.turn_ref;
            let page = |data: Value, cursor: Value| json!({"data":data,"nextCursor":cursor});
            let row = |item: Value| json!({"turnId":turn,"item":item});
            let responses = [
                json!({"thread":{"id":thread,"status":{"type":"active"},"turns":[]}}),
                page(
                    json!([{"id":turn,"status":"inProgress","itemsView":"notLoaded","items":[]}]),
                    Value::Null,
                ),
                page(
                    json!([row(
                        json!({"type":"userMessage","id":"u","content":[{"type":"text","text":"from Desktop"}]})
                    )]),
                    json!("more"),
                ),
                page(
                    json!([
                        row(
                            json!({"type":"agentMessage","id":"a","text":"reply","phase":"commentary"})
                        ),
                        row(
                            json!({"type":"commandExecution","id":"c","aggregatedOutput":"private tool output"})
                        )
                    ]),
                    Value::Null,
                ),
            ];
            let first = driver.next_request_id;
            wire.lock()
                .unwrap()
                .inbound
                .extend(responses.into_iter().enumerate().map(
                    |(n, r)| json!({"id":format!("spacesuit-radio-{}",first+n as u64),"result":r}),
                ));
            let result = driver
                .request(method, json!({"threadId":thread,"includeTurns":true}))
                .unwrap();
            assert!(!result.to_string().contains("private tool output"));
            let sent = &wire.lock().unwrap().outbound;
            assert_eq!(
                sent[0]["params"][if method == "thread/read" {
                    "includeTurns"
                } else {
                    "excludeTurns"
                }],
                method == "thread/resume"
            );
            assert_eq!(sent[3]["params"]["cursor"], "more");
            let messages = driver.take_conversation_messages();
            assert_eq!(
                messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(),
                ["from Desktop", "reply"]
            );
        }
    }

    // TC-ACC-RADIO-003: a question lookup cannot walk older native turns.
    #[test]
    fn current_question_snapshot_only_loads_the_exact_latest_turn() {
        let (mut driver, wire, target) = home_pending_driver();
        driver.paged_history = true;
        let active = driver.active.clone().unwrap();
        let responses = [
            json!({"thread":{"id":"home-display-thread","status":{"type":"active"},"turns":[]}}),
            json!({"data":[{"id":target.turn_ref,"status":"inProgress","itemsView":"notLoaded"}],
                   "nextCursor":"earlier-turns"}),
            json!({"data":[{"turnId":target.turn_ref,"item":{"type":"userMessage","id":"u",
                   "content":[{"type":"text","text":"question context"}]}}],"nextCursor":null}),
        ];
        let first = driver.next_request_id;
        wire.lock().unwrap().inbound.extend(responses.into_iter().enumerate().map(|(index, result)|
            json!({"id":format!("spacesuit-radio-{}",first+index as u64),"result":result})));
        let snapshot = driver.current_question_snapshot(&active).unwrap();
        assert_eq!(snapshot["thread"]["turns"][0]["items"][0]["id"], "u");
        assert!(driver.take_conversation_messages().is_empty());
        let wire = wire.lock().unwrap();
        assert_eq!(wire.outbound.len(), 3);
        assert_eq!(wire.outbound[1]["params"]["limit"], 1);
        assert_eq!(wire.outbound[1]["params"]["sortDirection"], "desc");
        assert_eq!(
            wire.outbound[2]["params"]["turnId"],
            target.turn_ref.as_str()
        );
    }

    #[test]
    fn incomplete_or_repeated_history_pages_never_checkpoint_a_partial_read() {
        let thread = "home-display-thread";
        for bad in [json!({"data":[]}), json!({"data":[],"nextCursor":"again"})] {
            let (mut driver, wire, _) = home_pending_driver();
            driver.paged_history = true;
            let first = driver.next_request_id;
            let responses = [
                json!({"thread":{"id":thread,"turns":[]}}),
                json!({"data":[],"nextCursor":"again"}),
                bad,
            ];
            wire.lock()
                .unwrap()
                .inbound
                .extend(responses.into_iter().enumerate().map(
                    |(n, r)| json!({"id":format!("spacesuit-radio-{}",first+n as u64),"result":r}),
                ));
            assert!(
                driver
                    .request(
                        "thread/read",
                        json!({"threadId":thread,"includeTurns":true})
                    )
                    .is_err()
            );
            assert!(driver.take_conversation_messages().is_empty());
        }
    }

    fn home_approval_request(request_id: usize, text: &str) -> Value {
        json!({"id":request_id,"method":"item/commandExecution/requestApproval","params":{
            "threadId":"home-display-thread","turnId":"home-display-turn","reason":text
        }})
    }

    fn home_question_request(allow_other: bool) -> Value {
        json!({"id":77,"method":"item/tool/requestUserInput","params":{
            "threadId":"home-display-thread","turnId":"home-display-turn","isBlocking":false,
            "questions":[{"id":"choice","question":"Choose a color","isSecret":false,"isOther":allow_other,
                "options":[{"label":"Cobalt","description":"Cool blue"},{"label":"Amber","description":"Warm orange"}]}]
        }})
    }

    #[cfg(unix)]
    #[test]
    fn blocking_question_replay_recovers_only_the_selected_form() {
        let (mut driver, wire, target) = home_pending_driver();
        let question = home_question_request(true);
        let observed = driver
            .process_server_request(question.clone())
            .unwrap()
            .unwrap();
        let DriverEvent::RequestUserInput { request_ref, .. } = observed.event else {
            panic!("expected question");
        };
        driver.pending.get_mut(&request_ref).unwrap().display = None;
        let seq = driver.next_request_id;
        wire.lock().unwrap().inbound.extend([json!({"id":format!("spacesuit-radio-{seq}"),"result":{"thread":{"id":"home-display-thread"}}}), question]);
        let fields = driver
            .current_blocking_question(&request_ref, &target)
            .unwrap()
            .unwrap();
        assert_eq!(fields[0].options[1].as_str(), "Amber");
        assert!(fields[0].choice_details.as_ref().unwrap().allow_other);
        assert!(
            driver
                .pending_request_display(&request_ref, &target)
                .is_none()
        );
        assert!(driver.buffered_events.is_empty());
        let sent = &wire.lock().unwrap().outbound;
        assert_eq!(sent.last().unwrap()["method"], "thread/resume");
    }

    #[test]
    fn malformed_native_questions_stop_without_an_answer() {
        for patch in [
            json!({"isSecret":true}),
            json!({"isSecret":"false"}),
            json!({"isOther":"true"}),
            json!({"options":"Cobalt"}),
            json!({"options":[]}),
            json!({"options":null,"isOther":true}),
            json!({"options":[{"label":"Cobalt","description":false}]}),
            json!({"options":[{"label":"Cobalt"},{"label":"Cobalt"}]}),
        ] {
            let (mut driver, wire, _) = home_pending_driver();
            let mut request = home_question_request(false);
            request["params"]["questions"][0]
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            let event = driver.process_server_request(request).unwrap().unwrap();
            assert!(matches!(
                event.event,
                DriverEvent::Terminal {
                    outcome: crate::DriverTerminalOutcome::Failed,
                    error_code: Some(crate::DriverTerminalErrorCode::Unsupported),
                    ..
                }
            ));
            let sent = &wire.lock().unwrap().outbound;
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0]["method"], "turn/interrupt");
            assert!(sent[0].get("result").is_none());
            assert!(driver.pending.is_empty());
        }
    }

    #[test]
    fn question_answers_are_checked_against_native_constraints_after_display_release() {
        let (mut driver, wire, target) = home_pending_driver();
        let event = driver
            .process_server_request(home_question_request(false))
            .unwrap()
            .unwrap();
        let DriverEvent::RequestUserInput { request_ref, .. } = event.event else {
            panic!("expected question")
        };
        driver.pending.get_mut(&request_ref).unwrap().display = None;
        for values in [
            vec!["Moonstone"],
            vec!["Cobalt", "Amber"],
            vec!["Cobalt", "Cobalt"],
            vec![" "],
        ] {
            let event = driver
                .resolve_request_user_input(
                    &id("invalid-answer"),
                    &target,
                    &request_ref,
                    &[crate::DriverQuestionAnswer {
                        question_id: id("choice"),
                        values: values
                            .into_iter()
                            .map(|text| BoundedText::new(text).unwrap())
                            .collect(),
                    }],
                )
                .unwrap();
            assert!(matches!(
                event.event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Stale,
                    ..
                }
            ));
            assert!(wire.lock().unwrap().outbound.is_empty());
            assert_eq!(driver.pending.len(), 1);
        }
        driver
            .resolve_request_user_input(
                &id("valid-answer"),
                &target,
                &request_ref,
                &[crate::DriverQuestionAnswer {
                    question_id: id("choice"),
                    values: vec![BoundedText::new("Cobalt").unwrap()],
                }],
            )
            .unwrap();
        assert_eq!(
            wire.lock().unwrap().outbound,
            vec![json!({"id":77,"result":{"answers":{"choice":{"answers":["Cobalt"]}}}})]
        );
    }

    fn home_approval_ref(
        driver: &mut NativeCodexDriver,
        request_id: usize,
        text: &str,
    ) -> OpaqueRef {
        let event = driver
            .process_server_request(home_approval_request(request_id, text))
            .unwrap()
            .unwrap();
        let DriverEvent::InnerApprovalRequest {
            request_ref,
            text: emitted,
            ..
        } = event.event
        else {
            panic!("expected an approval request");
        };
        assert_eq!(emitted.as_str(), text);
        request_ref
    }

    // FR-RADIO-004-AGENT-DRIVER / TC-CON-RADIO-001: a one-time decision must
    // not adopt the optional execution rule advertised by a native approval request.
    #[test]
    fn command_approval_accepts_once_without_adopting_a_proposed_rule() {
        let (mut driver, state, target) = home_pending_driver();
        let mut request = home_approval_request(1, "Run the verification command once?");
        request["params"]["proposedExecpolicyAmendment"] = json!(["/workspace/verify"]);
        request["params"]["availableDecisions"] = json!([
            "accept",
            {"acceptWithExecpolicyAmendment": {"execpolicy_amendment": ["/workspace/verify"]}},
            "decline"
        ]);
        let event = driver.process_server_request(request).unwrap().unwrap();
        let DriverEvent::InnerApprovalRequest { request_ref, .. } = event.event else {
            panic!("expected an eligible one-time approval");
        };
        assert!(state.lock().unwrap().outbound.is_empty());
        assert!(
            driver
                .pending_request_display(&request_ref, &target)
                .is_some()
        );
        driver
            .resolve_approval(
                &id("approve-command-once"),
                &target,
                &request_ref,
                crate::ApprovalDecision::ApproveWithinFrozenPlan,
            )
            .unwrap();
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![json!({"id":1,"result":{"decision":"accept"}})]
        );
        let replay = driver
            .resolve_approval(
                &id("replay-command-approval"),
                &target,
                &request_ref,
                crate::ApprovalDecision::ApproveWithinFrozenPlan,
            )
            .unwrap();
        assert!(matches!(
            replay.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Stale,
                ..
            }
        ));
        assert_eq!(state.lock().unwrap().outbound.len(), 1);
    }

    // TC-SEC-RADIO-001: an optional rule never authorizes additional grants,
    // and Radio cannot substitute a persistent-rule decision for `accept`.
    #[test]
    fn command_approval_keeps_rule_and_permission_expansions_closed() {
        for fields in [
            json!({}),
            json!({"availableDecisions": null}),
            json!({"availableDecisions": ["acceptForSession", "decline"]}),
            json!({"availableDecisions": [{"acceptWithExecpolicyAmendment": {
                "execpolicy_amendment": ["/workspace/verify"]
            }}, "decline"]}),
            json!({"availableDecisions": ["accept", "decline"],
                "additionalPermissions": {"network": true}}),
            json!({"availableDecisions": ["accept", "decline"],
                "proposedNetworkPolicyAmendments": [{"action": "allow", "host": "example.test"}]}),
        ] {
            let (mut driver, state, _) = home_pending_driver();
            let mut request = home_approval_request(1, "Review this command");
            request["params"]["proposedExecpolicyAmendment"] = json!(["/workspace/verify"]);
            request["params"]
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            let event = driver.process_server_request(request).unwrap().unwrap();
            assert!(matches!(
                event.event,
                DriverEvent::ServerRequestResult {
                    state: crate::DriverServerRequestState::Denied,
                    ..
                }
            ));
            assert!(driver.pending.is_empty());
            assert_eq!(
                state.lock().unwrap().outbound,
                vec![json!({"id":1,"result":{"decision":"decline"}})]
            );
        }
    }

    /// TC-ACC-RADIO-003: real normalized bodies remain inert and exact-target bound.
    #[test]
    fn home_pending_display_preserves_question_options_and_approval_text_without_answering() {
        let (mut driver, state, target) = home_pending_driver();
        let approval = home_approval_ref(
            &mut driver,
            1,
            "Supplied reason: inspect <item> & continue?",
        );
        let event = driver
            .process_server_request(json!({
                "id":2,"method":"item/tool/requestUserInput","params":{
                    "threadId":"home-display-thread","turnId":"home-display-turn",
                    "questions":[{"id":"choice-1","question":"Choose the next step?",
                        "options":[{"label":"Inspect"},{"label":"Pause"}]}]
                }
            }))
            .unwrap()
            .unwrap();
        let DriverEvent::RequestUserInput {
            request_ref,
            questions,
            ..
        } = event.event
        else {
            panic!("expected a question request");
        };
        assert_eq!(questions[0].options[1].as_str(), "Pause");
        assert_eq!(
            driver.pending_question_preview(&request_ref, &target),
            Some("Choose the next step?")
        );
        let approval_display = driver.pending_request_display(&approval, &target).unwrap();
        assert_eq!(
            approval_display.text.as_str(),
            "Supplied reason: inspect <item> & continue?"
        );
        let again = driver.pending_request_display(&approval, &target).unwrap();
        assert!(Arc::ptr_eq(&approval_display, &again));
        let stale = TurnTarget::new(target.turn_ref.clone(), 2).unwrap();
        assert!(driver.pending_request_display(&approval, &stale).is_none());
        driver.attached_thread.as_mut().unwrap().1 = 2;
        assert!(driver.pending_request_display(&approval, &target).is_none());
        assert_eq!(driver.pending.len(), 2);
        assert!(state.lock().unwrap().outbound.is_empty());
    }

    /// TC-ACC-RADIO-003: delivered outbox cleanup cannot become Home's content source.
    #[cfg(unix)]
    #[test]
    fn home_pending_display_survives_controller_delivery_and_outbox_removal() {
        use crate::{
            ActiveTurn, ContentKeyStore, DeliveryState, EncryptedSpool, LocalBindingTarget,
            OutboundPresentation, ProviderDeliveryReceipt, ProviderIdentity, RadioBinding,
            RadioController, RadioCore, RadioStateStore, RadioTimestamp, SpoolScope,
        };
        struct MemoryKeyStore;
        impl ContentKeyStore for MemoryKeyStore {
            fn load(&self) -> Result<Option<Vec<u8>>, RadioError> {
                Ok(Some(vec![7_u8; 32]))
            }
            fn store(&self, _key: &[u8]) -> Result<(), RadioError> {
                panic!("this fixture already supplies its in-memory content key")
            }
            fn delete(&self) -> Result<(), RadioError> {
                panic!("delivery does not delete the content key")
            }
        }
        const TEXT: &str = "Synthetic pending approval survives delivered output removal";
        let (driver, wire, target) = home_pending_driver();
        let route = driver.route_binding();
        let binding = RadioBinding::new(
            id("home-delivery-binding"),
            ProviderIdentity::slack(id("installation-1"), id("team-1"), id("app-1")),
            id("owner-1"),
            id("channel-1"),
            id("root-1"),
            LocalBindingTarget {
                project_id: route.project_id.clone(),
                environment_id: route.environment_id.clone(),
                environment_generation: route.environment_generation,
                stable_app_server_id: route.app_server_instance_id.clone(),
                app_server_process_generation: route.app_server_process_generation,
                plan_fingerprint: route.plan_fingerprint.clone(),
                driver_compatibility_key: route.driver_compatibility_digest.clone(),
            },
            None,
            RadioFence::new(1).unwrap(),
        )
        .unwrap();
        let mut core = RadioCore::new(binding);
        core.register_observed_turn(
            OpaqueRef::new("home-display-thread").unwrap(),
            ActiveTurn {
                radio_job_id: None,
                turn_ref: target.turn_ref.clone(),
                turn_generation: target.turn_generation,
                app_server_process_generation: route.app_server_process_generation,
                radio_fence: RadioFence::new(1).unwrap(),
            },
        )
        .unwrap();
        let root = driver.test_result_root.as_ref().unwrap();
        let state_path = root.join("controller-state");
        let spool_path = root.join("controller-spool");
        let staging_path = root.join("controller-staging");
        let observed_at = RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap();
        wire.lock()
            .unwrap()
            .inbound
            .push_back(home_approval_request(1, TEXT));
        let mut controller = RadioController::create(
            core,
            RadioStateStore::open(&state_path).unwrap(),
            EncryptedSpool::open(&spool_path, &MemoryKeyStore, true).unwrap(),
            staging_path,
            driver,
        )
        .unwrap();
        let outbound = controller.pump(observed_at.clone()).unwrap();
        assert_eq!(outbound.len(), 1);
        let approval = &outbound[0];
        let OutboundPresentation::InnerApproval {
            interaction_correlation_ref,
            text,
        } = &approval.presentation
        else {
            panic!("the native request must reach the existing approval presentation");
        };
        assert_eq!(text.as_str(), TEXT);
        let correlation = interaction_correlation_ref.clone();
        controller
            .record_delivery(
                &ProviderDeliveryReceipt::new(
                    approval.presentation_id.clone(),
                    approval.job_id.clone(),
                    approval.command_id.clone(),
                    DeliveryState::Delivered,
                    Some(id("delivered-home-approval")),
                    observed_at.clone(),
                    None,
                )
                .unwrap(),
            )
            .unwrap();
        drop(outbound);
        assert_eq!(controller.core().pending_outbound().count(), 0);
        assert!(
            EncryptedSpool::open(&spool_path, &MemoryKeyStore, false)
                .unwrap()
                .identities(SpoolScope::Outbox)
                .unwrap()
                .is_empty()
        );
        assert!(
            controller
                .recover_pending_outbound(&observed_at)
                .unwrap()
                .is_empty()
        );
        let request = controller
            .core()
            .authorized_pending_owner_interaction(
                &correlation,
                crate::state::PendingOwnerRequestKind::Approval,
                &observed_at,
            )
            .unwrap();
        let display = controller
            .driver()
            .pending_request_display(&request.request_ref, &target)
            .unwrap();
        assert_eq!(display.text.as_str(), TEXT);
        let persisted = RadioStateStore::open(&state_path)
            .unwrap()
            .read()
            .unwrap()
            .unwrap();
        assert!(
            !String::from_utf8(persisted.snapshot_bytes().unwrap())
                .unwrap()
                .contains(TEXT)
        );
        assert!(wire.lock().unwrap().outbound.is_empty());
    }

    /// TC-ACC-RADIO-003: all retained bodies, including detached clones, count toward limits.
    #[test]
    fn home_pending_display_slots_and_last_clone_release_preserve_overflow_requests() {
        let (mut driver, state, target) = home_pending_driver();
        let mut displays = Vec::new();
        for request_id in 0..super::MAX_PENDING_DISPLAYS {
            let request_ref = home_approval_ref(&mut driver, request_id, "Approve?");
            displays.push(
                driver
                    .pending_request_display(&request_ref, &target)
                    .unwrap(),
            );
        }
        let overflow = home_approval_ref(&mut driver, 8, "Keep this request pending");
        assert!(driver.pending_request_display(&overflow, &target).is_none());
        assert_eq!(driver.pending.len(), 9);
        assert_eq!(
            driver
                .pending
                .values()
                .filter(|pending| pending.display.is_some())
                .count(),
            8
        );
        driver.pending.clear();
        let detached_overflow = home_approval_ref(&mut driver, 9, "Still full");
        assert!(
            driver
                .pending_request_display(&detached_overflow, &target)
                .is_none()
        );
        displays.pop();
        assert!(
            driver
                .process_server_request(home_approval_request(9, "Still full"))
                .unwrap()
                .is_none()
        );
        assert!(
            driver
                .pending_request_display(&detached_overflow, &target)
                .is_none()
        );
        let admitted = home_approval_ref(&mut driver, 10, "One slot released");
        assert!(driver.pending_request_display(&admitted, &target).is_some());
        let response = driver
            .resolve_approval(
                &id("answer-display-overflow"),
                &target,
                &detached_overflow,
                crate::ApprovalDecision::Deny,
            )
            .unwrap();
        assert!(matches!(
            response.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Denied,
                ..
            }
        ));
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![json!({"id":9,"result":{"decision":"decline"}})]
        );
        let budget = Arc::clone(driver.pending_display_budget.as_ref().unwrap());
        drop(driver);
        assert!(budget.bytes.load(super::Ordering::Relaxed) > 0);
        drop(displays);
        assert_eq!(budget.bytes.load(super::Ordering::Relaxed), 0);
    }

    /// TC-ACC-RADIO-003: retained approval text is charged by UTF-8 bytes.
    #[test]
    fn home_pending_approval_display_byte_limit_includes_utf8() {
        let (mut driver, _, target) = home_pending_driver();
        let text = "🪐".repeat(65_536);
        let maximum = home_approval_ref(&mut driver, 1, &text);
        let display = driver.pending_request_display(&maximum, &target).unwrap();
        assert_eq!(display._lease.bytes, super::MAX_PENDING_DISPLAY_BYTES);
        let overflow = home_approval_ref(&mut driver, 2, "a");
        assert!(driver.pending_request_display(&overflow, &target).is_none());
        assert!(driver.pending_request_display(&maximum, &target).is_some());
        assert_eq!(driver.pending.len(), 2);
    }

    /// TC-ACC-RADIO-003: the shared Hub ceiling spans independent drivers and final clones.
    #[test]
    fn home_pending_display_hub_budget_caps_all_drivers_at_sixteen_mib() {
        let budget = super::PendingDisplayBudget::new();
        let payload = BoundedText::new("🪐".repeat(65_536)).unwrap();
        let mut displays = Vec::new();
        for _ in 0..64 {
            let (mut driver, _, _) = driver(vec![]);
            driver
                .set_pending_display_budget(Arc::clone(&budget))
                .unwrap();
            displays.push(driver.retain_approval_display(&payload).unwrap());
        }
        assert_eq!(
            budget.bytes.load(super::Ordering::Relaxed),
            super::MAX_HUB_PENDING_DISPLAY_BYTES
        );
        let (mut extra, _, _) = driver(vec![]);
        extra
            .set_pending_display_budget(Arc::clone(&budget))
            .unwrap();
        let smallest = BoundedText::new("a").unwrap();
        assert!(extra.retain_approval_display(&smallest).is_none());
        displays.pop();
        let admitted = extra.retain_approval_display(&smallest).unwrap();
        drop(displays);
        assert_eq!(budget.bytes.load(super::Ordering::Relaxed), 1);
        drop(admitted);
        assert_eq!(budget.bytes.load(super::Ordering::Relaxed), 0);
    }

    /// TC-ACC-RADIO-003: display expiry does not renew or remove native request authority.
    #[test]
    fn home_pending_display_expiry_keeps_metadata_and_duplicates_do_not_refill() {
        let (mut driver, state, target) = home_pending_driver();
        let request_ref = home_approval_ref(&mut driver, 1, "Keep pending after display expiry");
        let first = driver
            .pending_request_display(&request_ref, &target)
            .unwrap();
        let deadline = first.expires_at;
        assert!(deadline <= std::time::Instant::now() + super::PENDING_DISPLAY_TTL);
        assert!(
            driver
                .process_server_request(home_approval_request(
                    1,
                    "Keep pending after display expiry"
                ))
                .unwrap()
                .is_none()
        );
        let again = driver
            .pending_request_display(&request_ref, &target)
            .unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(again.expires_at, deadline);
        drop(first);
        drop(again);
        let retained = driver
            .pending
            .get_mut(&request_ref)
            .unwrap()
            .display
            .as_mut()
            .unwrap();
        Arc::get_mut(retained).unwrap().expires_at = std::time::Instant::now();
        assert!(
            driver
                .pending_request_display(&request_ref, &target)
                .is_none()
        );
        assert!(driver.poll_event().unwrap().is_none());
        let metadata = driver.pending.get(&request_ref).unwrap();
        assert!(metadata.display.is_none());
        assert_eq!(metadata.target, target);
        assert!(
            driver
                .process_server_request(home_approval_request(
                    1,
                    "Keep pending after display expiry"
                ))
                .unwrap()
                .is_none()
        );
        assert!(driver.pending.get(&request_ref).unwrap().display.is_none());
        let response = driver
            .resolve_approval(
                &id("answer-expired-display"),
                &target,
                &request_ref,
                crate::ApprovalDecision::ApproveWithinFrozenPlan,
            )
            .unwrap();
        assert!(matches!(
            response.event,
            DriverEvent::ServerRequestResult {
                state: crate::DriverServerRequestState::Applied,
                ..
            }
        ));
        assert_eq!(
            state.lock().unwrap().outbound,
            vec![json!({"id":1,"result":{"decision":"accept"}})]
        );
    }

    /// TC-ACC-RADIO-003: authoritative resolution and turn settlement remove display eligibility.
    #[test]
    fn home_pending_display_resolution_and_turn_cleanup_release_content() {
        let (mut driver, _, target) = home_pending_driver();
        let budget = Arc::clone(driver.pending_display_budget.as_ref().unwrap());
        let request_ref = home_approval_ref(&mut driver, 1, "Approve once");
        let display = driver
            .pending_request_display(&request_ref, &target)
            .unwrap();
        let resolved = driver
            .process_unsolicited(json!({"method":"serverRequest/resolved",
            "params":{"threadId":"home-display-thread","requestId":1}}))
            .unwrap()
            .unwrap();
        assert!(matches!(
            resolved.event,
            DriverEvent::ServerRequestResolved { .. }
        ));
        assert!(
            driver
                .pending_request_display(&request_ref, &target)
                .is_none()
        );
        assert!(budget.bytes.load(super::Ordering::Relaxed) > 0);
        drop(display);
        assert_eq!(budget.bytes.load(super::Ordering::Relaxed), 0);
        let pending = home_approval_ref(&mut driver, 2, "Turn settles");
        driver
            .process_unsolicited(json!({"method":"turn/completed","params":{
            "threadId":"home-display-thread","turn":{"id":"home-display-turn",
                "status":"completed","items":[]}}}))
            .unwrap();
        assert!(driver.pending_request_display(&pending, &target).is_none());
        assert!(driver.pending.is_empty());
        assert_eq!(budget.bytes.load(super::Ordering::Relaxed), 0);
        assert!(
            driver
                .set_pending_display_budget(super::PendingDisplayBudget::new())
                .is_ok()
        );
    }

    #[test]
    fn replayed_pending_server_request_emits_one_event_and_still_resolves() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let request = json!({"id":77,"method":"item/commandExecution/requestApproval","params":{
            "threadId":thread,"turnId":turn,"reason":"approve once?"
        }});
        let inbound = vec![
            request.clone(),
            request,
            json!({"method":"serverRequest/resolved","params":{"threadId":thread,"requestId":77}}),
        ];
        let (mut driver, _, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        driver.attached_thread = Some((thread_ref.clone(), 1));
        driver.active = Some(ActiveDriverTurn {
            command_id: id("observation:replayed-request"),
            radio_owned: false,
            thread_ref,
            thread_generation: 1,
            target,
            next_event_sequence: 0,
        });

        let first = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            first.event,
            DriverEvent::InnerApprovalRequest { .. }
        ));
        assert!(driver.poll_event().unwrap().is_none());
        assert_eq!(driver.pending.len(), 1);
        let resolved = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            resolved.event,
            DriverEvent::ServerRequestResolved { .. }
        ));
        assert!(driver.pending.is_empty());
    }

    #[test]
    fn changed_replay_of_a_pending_server_request_fails_closed() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let first = json!({"id":77,"method":"item/commandExecution/requestApproval","params":{
            "threadId":thread,"turnId":turn,"reason":"approve once?"
        }});
        let changed = json!({"id":77,"method":"item/commandExecution/requestApproval","params":{
            "threadId":thread,"turnId":turn,"reason":"approve once?",
            "additionalPermissions":{"network":true}
        }});
        let (mut driver, state, _) = driver(vec![first, changed]);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        driver.attached_thread = Some((thread_ref.clone(), 1));
        driver.active = Some(ActiveDriverTurn {
            command_id: id("observation:changed-replayed-request"),
            radio_owned: false,
            thread_ref,
            thread_generation: 1,
            target,
            next_event_sequence: 0,
        });

        let first_event = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            first_event.event,
            DriverEvent::InnerApprovalRequest { .. }
        ));
        let retained_digest = driver
            .pending
            .values()
            .next()
            .unwrap()
            .content_digest
            .clone();

        let error = driver.poll_event().unwrap_err();
        assert_eq!(error.code, RadioErrorCode::DriverConflict);
        assert_eq!(driver.pending.len(), 1);
        assert_eq!(
            driver.pending.values().next().unwrap().content_digest,
            retained_digest
        );
        assert!(state.lock().unwrap().outbound.is_empty());
    }

    fn assert_different_async_turn_is_rejected(radio_owned: bool) {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let active_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let competing_turn = "019c1234-1234-7000-8000-fedcbafedcba";
        let inbound = vec![json!({"method":"turn/started","params":{
            "threadId":thread,
            "turn":{"id":competing_turn,"status":"inProgress","items":[]}
        }})];
        let (mut driver, _, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(active_turn).unwrap(), 1).unwrap();
        driver.attached_thread = Some((thread_ref.clone(), 1));
        driver.active = Some(ActiveDriverTurn {
            command_id: if radio_owned {
                id("command-owned-active")
            } else {
                id("observation:unowned-active")
            },
            radio_owned,
            thread_ref,
            thread_generation: 1,
            target: target.clone(),
            next_event_sequence: 0,
        });
        driver.pending.insert(
            OpaqueRef::new("pending-request-preserved").unwrap(),
            PendingRequest {
                question_preview: None,
                upstream_id: json!(77),
                kind: PendingRequestKind::CommandApproval,
                target: target.clone(),
                content_digest: Digest::of_text("pending request"),
                display: None,
            },
        );

        let error = driver.poll_event().unwrap_err();
        assert_eq!(error.code, RadioErrorCode::DriverConflict);
        assert!(matches!(
            driver.active.as_ref(),
            Some(active) if active.target == target && active.radio_owned == radio_owned
        ));
        assert_eq!(driver.pending.len(), 1);
    }

    #[test]
    fn different_async_turn_cannot_replace_a_radio_owned_active_turn() {
        assert_different_async_turn_is_rejected(true);
    }

    #[test]
    fn different_async_turn_cannot_replace_an_observed_active_turn() {
        assert_different_async_turn_is_rejected(false);
    }

    #[test]
    fn unacknowledged_turn_recovers_from_its_native_command_identity() {
        // TC-INT-RADIO-001: no saved turn reference, no second turn/start.
        let thread = "retained-native-thread";
        let turn = "unacknowledged-native-turn";
        let command = id("command-unacknowledged");
        for status in ["inProgress", "completed", "failed", "interrupted"] {
            let native_turn = json!({"id":turn,"status":status,"items":[
                {"type":"userMessage","id":"native-input","clientId":command.as_str(),
                 "content":[{"type":"text","text":"test input"}]},
                {"type":"agentMessage","id":"native-output","text":"proven result"}
            ],"error": if status == "failed" { json!({"message":"proven failure"}) } else { Value::Null }});
            let native_thread = json!({"id":thread,
                "status":{"type":if status == "inProgress" {"active"} else {"idle"},"activeFlags":[]},
                "turns":[native_turn]});
            let mut inbound = vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":native_thread}}),
                json!({"id":"spacesuit-radio-2","result":{"thread":native_thread,
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}}}),
            ];
            if status == "inProgress" {
                inbound.push(json!({"id":"spacesuit-radio-3","result":{"thread":native_thread}}));
            }
            let (mut driver, state, _) = driver(inbound);
            assert!(
                driver
                    .restore_after_app_server_restart(
                        Some(&OpaqueRef::new(thread).unwrap()),
                        3,
                        Some(&command),
                        None
                    )
                    .unwrap()
            );
            let accepted = driver.poll_event().unwrap().unwrap();
            assert_eq!(accepted.command_id, command);
            assert_eq!(accepted.thread_generation, Some(4));
            assert!(
                matches!(&accepted.event, DriverEvent::Accepted { turn: target }
                if target.turn_ref.as_str() == turn && target.turn_generation == 4)
            );
            if status == "inProgress" {
                assert!(driver.active.as_ref().unwrap().radio_owned);
                assert_eq!(driver.active.as_ref().unwrap().command_id, command);
            } else {
                let terminal = driver.poll_event().unwrap().unwrap();
                assert_eq!(terminal.command_id, command);
                assert!(matches!(&terminal.event, DriverEvent::Terminal { text, .. }
                    if text.as_str() == if status == "failed" { "proven failure" } else { "proven result" }));
                assert!(driver.active.is_none());
            }
            assert!(driver.poll_event().unwrap().is_none());
            let calls = state.lock().unwrap();
            assert!(calls.outbound.iter().all(|value| matches!(
                value["method"].as_str(),
                Some("thread/read" | "thread/resume")
            ) && value["params"]["threadId"] == thread));
        }
    }

    #[test]
    fn unacknowledged_recovery_requires_unique_exact_user_message_proof() {
        let command = id("command-unacknowledged");
        let matching = json!({"id":"native-turn-0001","status":"completed","items":[
            {"type":"userMessage","clientId":command.as_str()},
            {"type":"agentMessage","id":"message-fixture","text":"must not be adopted without proof"}
        ]});
        let mut wrong_command = matching.clone();
        wrong_command["items"][0]["clientId"] = json!("command-other");
        let mut wrong_type = matching.clone();
        wrong_type["items"][0]["type"] = json!("agentMessage");
        let mut malformed = matching.clone();
        malformed["items"][0]["clientId"] = json!({"value":command.as_str()});
        let mut ambiguous = matching.clone();
        ambiguous["id"] = json!("second-native-turn");
        let mut duplicate_turn = matching.clone();
        duplicate_turn["items"] = json!([]);
        let mut external = wrong_command.clone();
        external["status"] = json!("inProgress");
        for turns in [
            vec![],
            vec![wrong_command],
            vec![wrong_type],
            vec![malformed],
            vec![matching.clone(), ambiguous],
            vec![matching.clone(), duplicate_turn],
            vec![external],
        ] {
            let active = turns.iter().any(|turn| turn["status"] == "inProgress");
            let native_thread = json!({"id":"retained-thread-0001",
                "status":{"type":if active {"active"} else {"idle"},"activeFlags":[]},"turns":turns});
            let mut inbound = vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":native_thread}}),
                json!({"id":"spacesuit-radio-2","result":{"thread":native_thread,
                    "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}}}),
            ];
            if active {
                inbound.push(json!({"id":"spacesuit-radio-3","result":{"thread":native_thread}}));
            }
            let (mut driver, state, _) = driver(inbound);
            assert!(
                !driver
                    .restore_after_app_server_restart(
                        Some(&OpaqueRef::new("retained-thread-0001").unwrap()),
                        3,
                        Some(&command),
                        None
                    )
                    .unwrap()
            );
            while let Some(event) = driver.poll_event().unwrap() {
                assert!(!matches!(event.event, DriverEvent::Accepted { .. }));
                assert_ne!(event.command_id, command);
            }
            assert!(
                driver
                    .active
                    .as_ref()
                    .is_none_or(|active| !active.radio_owned)
            );
            assert!(
                state
                    .lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .all(|value| value["method"] != "turn/start")
            );
        }
        let (mut driver, state, _) =
            driver(vec![json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":"different-thread","status":{"type":"idle"},"turns":[matching]
            }}})]);
        assert_eq!(
            driver
                .restore_after_app_server_restart(
                    Some(&OpaqueRef::new("retained-thread-0001").unwrap()),
                    3,
                    Some(&command),
                    None
                )
                .unwrap_err()
                .code,
            RadioErrorCode::DriverConflict
        );
        assert!(driver.buffered_events.is_empty());
        assert_eq!(state.lock().unwrap().outbound.len(), 1);
    }

    #[test]
    fn recovered_result_mapping_collects_the_existing_owned_files() {
        struct ResultWire {
            inner: FakeWire,
            owned_id: String,
            collected: Arc<Mutex<bool>>,
        }
        impl AppServerWire for ResultWire {
            fn send(&mut self, value: &Value) -> Result<(), RadioError> {
                self.inner.send(value)
            }
            fn poll(&mut self) -> Result<WirePoll, RadioError> {
                self.inner.poll()
            }
            fn prepare_result_drop(&mut self, _: &str) -> Result<String, RadioError> {
                panic!("recovery must not create or replace the retained result directory")
            }
            fn collect_result_files(
                &mut self,
                owned_id: &str,
            ) -> Result<Vec<crate::CollectedResultFile>, RadioError> {
                assert_eq!(owned_id, self.owned_id);
                *self.collected.lock().unwrap() = true;
                Ok(vec![crate::CollectedResultFile {
                    display_name: "recovered.txt".into(),
                    bytes: b"recovered artifact".to_vec(),
                    content_digest: Digest::of_bytes(b"recovered artifact"),
                }])
            }
            fn remove_result_drop(&mut self, owned_id: &str) -> Result<(), RadioError> {
                assert_eq!(owned_id, self.owned_id);
                assert!(*self.collected.lock().unwrap());
                Ok(())
            }
        }
        let (mut driver, state, _) = driver(Vec::new());
        let (command, job, binding) =
            (id("command-result"), id("job-result"), id("binding-result"));
        let plan = Digest::of_text("original-plan");
        let owned_id = super::result_drop_owned_id(&job, &binding, &plan).unwrap();
        let collected = Arc::new(Mutex::new(false));
        driver.wire = Box::new(ResultWire {
            inner: FakeWire(state),
            owned_id,
            collected: Arc::clone(&collected),
        });
        driver
            .restore_result_drop(&command, &job, &binding, &plan)
            .unwrap();
        let descriptors = driver.collect_result_artifacts(&command, &job).unwrap();
        assert!(*collected.lock().unwrap());
        assert_eq!(descriptors.len(), 1);
        let sources = driver.result_artifact_sources(&descriptors).unwrap();
        assert_eq!(
            std::fs::read(&sources[0].host_path).unwrap(),
            b"recovered artifact"
        );
        driver.cleanup_result_artifacts(&descriptors).unwrap();
        assert!(driver.result_drops.is_empty());
    }

    #[test]
    fn unattached_restart_recovery_does_not_replay_an_uncertain_first_command() {
        let (mut driver, state, _) = driver(Vec::new());
        assert!(
            !driver
                .restore_after_app_server_restart(
                    None,
                    0,
                    Some(&id("command-first-message")),
                    None,
                )
                .unwrap()
        );
        assert!(driver.attached_thread.is_none());
        assert!(driver.active.is_none());
        assert!(state.lock().unwrap().outbound.is_empty());
    }

    #[test]
    fn restart_recovery_rejection_preserves_exact_thread_without_replay() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        for rejected_method in ["thread/read", "thread/resume"] {
            let mut inbound = vec![];
            let response_id = if rejected_method == "thread/resume" {
                inbound.push(json!({"id":"spacesuit-radio-1","result":{"thread":{
                    "id":thread,"status":{"type":"active","activeFlags":[]},
                    "turns":[{"id":turn,"status":"inProgress"}]
                }}}));
                "spacesuit-radio-2"
            } else {
                "spacesuit-radio-1"
            };
            inbound.push(json!({"id":response_id,
                "error":{"code":-32600,"message":"retained thread unavailable"}
            }));
            let (mut driver, state, _) = driver(inbound);
            let thread_ref = OpaqueRef::new(thread).unwrap();
            let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
            let error = driver
                .restore_after_app_server_restart(
                    Some(&thread_ref),
                    1,
                    Some(&id("command-recovery")),
                    Some(&target),
                )
                .unwrap_err();
            assert!(error.is_thread_request_rejected());
            assert_eq!(driver.attached_thread, Some((thread_ref, 1)));
            assert_eq!(driver.active.as_ref().unwrap().target, target);
            let state = state.lock().unwrap();
            assert_eq!(
                state
                    .outbound
                    .iter()
                    .map(|request| request["method"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                if rejected_method == "thread/read" {
                    vec!["thread/read"]
                } else {
                    vec!["thread/read", "thread/resume"]
                }
            );
            assert!(
                state
                    .outbound
                    .iter()
                    .all(|request| request["params"]["threadId"] == thread)
            );
        }
    }

    #[test]
    fn restart_recovery_reads_and_resumes_without_starting_a_turn() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let target = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        assert!(
            driver
                .restore_after_app_server_restart(
                    Some(&thread_ref),
                    1,
                    Some(&id("command-recovery")),
                    Some(&target),
                )
                .unwrap()
        );
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "thread/read"]
        );
    }

    #[test]
    fn restart_recovery_preserves_an_exact_terminal_before_the_first_read_response() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"method":"turn/completed","params":{
                "threadId":thread,
                "turn":{"id":turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"item-1","text":"done during recovery"}
                ]}
            }}),
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},
                    "turns":[{"id":turn,"status":"inProgress"}]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let owned = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        assert!(
            driver
                .restore_after_app_server_restart(
                    Some(&thread_ref),
                    1,
                    Some(&id("command-recovery")),
                    Some(&owned),
                )
                .unwrap()
        );
        let recovered = driver.poll_event().unwrap().unwrap();
        assert_eq!(recovered.command_id, id("command-recovery"));
        #[cfg(unix)]
        {
            let snapshot = driver.mission_control_snapshot().unwrap();
            assert_eq!(snapshot.state, super::DriverMissionControlState::ReplyReady);
            assert_eq!(snapshot.latest.as_deref(), Some("done during recovery"));
            assert_eq!(snapshot.updated_at, Some(recovered.observed_at.clone()));
        }
        assert!(matches!(
            recovered.event,
            DriverEvent::Terminal {
                target,
                outcome: crate::DriverTerminalOutcome::Succeeded,
                ..
            } if target == owned
        ));
        assert!(driver.poll_event().unwrap().is_none());
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume"]
        );
    }

    #[test]
    fn restart_recovery_attributes_pre_read_progress_only_to_the_exact_owned_turn() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let active_thread = || {
            json!({"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }})
        };
        let inbound = vec![
            json!({"method":"item/agentMessage/delta","params":{
                "threadId":thread,"turnId":turn,"itemId":"item-1","delta":"working"
            }}),
            json!({"id":"spacesuit-radio-1","result":active_thread()}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":active_thread()}),
        ];
        let (mut recovering_driver, _, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let owned = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        assert!(
            recovering_driver
                .restore_after_app_server_restart(
                    Some(&thread_ref),
                    1,
                    Some(&id("command-recovery")),
                    Some(&owned),
                )
                .unwrap()
        );
        assert!(matches!(
            recovering_driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Progress { target, .. } if target == owned
        ));

        let crossed = "019c1234-1234-7000-8000-fedcbafedcba";
        let crossed_inbound = vec![json!({"method":"item/agentMessage/delta","params":{
            "threadId":thread,"turnId":crossed,"itemId":"item-2","delta":"crossed"
        }})];
        let (mut crossed_driver, crossed_state, _) = driver(crossed_inbound);
        let error = crossed_driver
            .restore_after_app_server_restart(
                Some(&thread_ref),
                1,
                Some(&id("command-recovery")),
                Some(&owned),
            )
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::StaleTurn);
        assert_eq!(crossed_state.lock().unwrap().outbound.len(), 1);
    }

    #[test]
    fn restart_recovery_observes_an_upstream_active_turn_without_replay_or_interrupt() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let observed_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":observed_turn,"status":"inProgress"}]
            }}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":observed_turn,"status":"inProgress"}]
            }}}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        assert!(
            driver
                .restore_after_app_server_restart(Some(&thread_ref), 1, None, None)
                .unwrap()
        );
        let observed = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            observed.event,
            DriverEvent::ActiveTurnObserved { turn }
                if turn == TurnTarget::new(OpaqueRef::new(observed_turn).unwrap(), 2).unwrap()
        ));
        assert!(driver.poll_event().unwrap().is_none());
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(
            sent.iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "thread/read"]
        );
        assert!(sent.iter().all(|value| value["method"] != "turn/start"));
        assert!(sent.iter().all(|value| value["method"] != "turn/interrupt"));
    }

    #[test]
    fn restart_recovery_reconnects_to_the_exact_retained_upstream_turn() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let active_thread = || {
            json!({"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }})
        };
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":active_thread()}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":active_thread()}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let retained = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();

        assert!(
            driver
                .restore_after_app_server_restart(Some(&thread_ref), 1, None, Some(&retained))
                .unwrap()
        );
        assert!(driver.poll_event().unwrap().is_none());
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(
            sent.iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "thread/read"]
        );
        assert!(sent.iter().all(|value| value["method"] != "turn/start"));
        assert!(sent.iter().all(|value| value["method"] != "turn/interrupt"));
    }

    #[test]
    fn restart_recovery_follows_current_native_turn_despite_stale_history() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let older = "019c1234-1234-7000-8000-abcdefabcdef";
        let current = "019c1234-1234-7000-8000-fedcbafedcba";
        let history = json!({
            "id":thread,"status":{"type":"active","activeFlags":[]},
            "turns":[
                {"id":older,"status":"inProgress","items":[
                    {"type":"userMessage","id":"old-input","content":[{"type":"text","text":"Earlier input"}]},
                    {"type":"agentMessage","id":"old-reply","completedAtMs":null,"text":"Earlier reply"}
                ]},
                {"id":current,"status":"inProgress","items":[
                    {"type":"userMessage","id":"current-input","content":[{"type":"text","text":"Current input"}]},
                    {"type":"agentMessage","id":"streaming-reply","completedAtMs":null,"text":"Still streaming"}
                ]}
            ]
        });
        for retain_old_observation in [false, true] {
            let inbound = vec![
                json!({"id":"spacesuit-radio-1","result":{"thread":history}}),
                json!({"id":"spacesuit-radio-2","result":{
                    "thread":history,"model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                    "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
                }}),
                json!({"id":"spacesuit-radio-3","result":{"thread":history}}),
            ];
            let (mut driver, state, _) = driver(inbound);
            let thread_ref = OpaqueRef::new(thread).unwrap();
            let retained = TurnTarget::new(OpaqueRef::new(older).unwrap(), 1).unwrap();
            assert_eq!(
                driver
                    .restore_after_app_server_restart(
                        Some(&thread_ref),
                        1,
                        None,
                        retain_old_observation.then_some(&retained),
                    )
                    .unwrap(),
                !retain_old_observation,
            );
            assert!(matches!(
                driver.poll_event().unwrap().unwrap().event,
                DriverEvent::ActiveTurnObserved { turn }
                    if turn == TurnTarget::new(OpaqueRef::new(current).unwrap(), 2).unwrap()
            ));
            assert!(driver.poll_event().unwrap().is_none());
            assert!(driver.pending.is_empty());
            let messages = driver.take_conversation_messages();
            let text = messages
                .iter()
                .map(|message| message.text.as_str())
                .collect::<Vec<_>>();
            assert!(text.contains(&"Earlier input"));
            assert!(text.contains(&"Earlier reply"));
            assert!(text.contains(&"Current input"));
            assert!(!text.contains(&"Still streaming"));
            assert_eq!(
                state
                    .lock()
                    .unwrap()
                    .outbound
                    .iter()
                    .map(|value| value["method"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                vec!["thread/read", "thread/resume", "thread/read"]
            );
        }
    }

    #[test]
    fn inactive_runtime_does_not_revive_historical_in_progress_turns() {
        let (driver, _, _) = driver(Vec::new());
        assert!(
            driver
                .observed_active_turn(
                    &json!({"thread":{
                        "status":{"type":"idle"},
                        "turns":[{"id":"historical-turn","status":"inProgress"}]
                    }}),
                    1
                )
                .unwrap()
                .is_none()
        );
        let error = driver
            .observed_active_turn(
                &json!({"thread":{
                    "status":{"type":"active","activeFlags":[]},
                    "turns":[{"id":"historical-turn","status":"inProgress"},
                             {"id":"latest-turn","status":"completed"}]
                }}),
                1,
            )
            .unwrap_err();
        // An unproven turn is a task conflict, not an environment transport failure.
        assert_eq!(error.code, RadioErrorCode::DriverConflict);
    }

    #[test]
    fn restart_recovery_refuses_to_transfer_an_owned_command_to_a_later_turn() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let first_turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let second_turn = "019c1234-1234-7000-8000-fedcbafedcba";
        let inbound = vec![json!({"id":"spacesuit-radio-1","result":{"thread":{
            "id":thread,"status":{"type":"active","activeFlags":[]},
            "turns":[
                {"id":first_turn,"status":"inProgress"},
                {"id":second_turn,"status":"inProgress"}
            ]
        }}})];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let owned = TurnTarget::new(OpaqueRef::new(first_turn).unwrap(), 1).unwrap();
        let error = driver
            .restore_after_app_server_restart(
                Some(&thread_ref),
                1,
                Some(&id("command-recovery")),
                Some(&owned),
            )
            .unwrap_err();
        assert_eq!(error.code, RadioErrorCode::DriverConflict);
        assert_eq!(
            state
                .lock()
                .unwrap()
                .outbound
                .iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read"]
        );
    }

    #[test]
    fn restart_recovery_continues_the_exact_owned_turn_without_interrupting_it() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let active_thread = || {
            json!({"thread":{
                "id":thread,"status":{"type":"active","activeFlags":[]},
                "turns":[{"id":turn,"status":"inProgress"}]
            }})
        };
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":active_thread()}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"id":thread,"status":{"type":"active","activeFlags":[]},"turns":[]},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":active_thread()}),
            json!({"method":"item/agentMessage/delta","params":{
                "threadId":thread,"turnId":turn,"itemId":"item-1","delta":"late"
            }}),
            json!({"method":"turn/completed","params":{
                "threadId":thread,
                "turn":{"id":turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"item-final","text":"finished after reconnect"}
                ]}
            }}),
        ];
        let (mut driver, state, _) = driver(inbound);
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let owned = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        assert!(
            driver
                .restore_after_app_server_restart(
                    Some(&thread_ref),
                    1,
                    Some(&id("command-recovery")),
                    Some(&owned),
                )
                .unwrap()
        );
        assert_eq!(driver.active.as_ref().unwrap().target, owned);
        assert!(matches!(driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Progress { target, .. } if target == owned));
        assert!(matches!(driver.poll_event().unwrap().unwrap().event,
            DriverEvent::Terminal { target, outcome: crate::DriverTerminalOutcome::Succeeded, text, .. }
            if target == owned && text.as_str() == "finished after reconnect"));
        assert!(driver.poll_event().unwrap().is_none());
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(
            sent.iter()
                .map(|value| value["method"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["thread/read", "thread/resume", "thread/read"]
        );
    }

    #[test]
    fn reconnect_delivers_the_retained_terminal_from_each_authoritative_read() {
        // TC-INT-RADIO-001: a known result must not become uncertain on reconnect.
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let turn = "019c1234-1234-7000-8000-abcdefabcdef";
        let thread_ref = OpaqueRef::new(thread).unwrap();
        let owned = TurnTarget::new(OpaqueRef::new(turn).unwrap(), 1).unwrap();
        for status in ["completed", "failed", "interrupted"] {
            for stage in ["read", "resume", "confirm", "resume-after-empty-read"] {
                let text = if status == "failed" {
                    "bwrap: No permissions to create a new namespace"
                } else {
                    "authoritative retained result"
                };
                let terminal = json!({"id":turn,"status":status,"items":[
                    {"type":"agentMessage","id":"item-final","text":
                        if status == "failed" { "Preparing the command" } else { text }}
                ],"error":if status == "failed" { json!({"message":text}) } else { Value::Null }});
                let terminal_thread =
                    json!({"id":thread,"status":{"type":"idle"},"turns":[terminal]});
                let active_thread = json!({"id":thread,"status":{"type":"active","activeFlags":[]},
                    "turns":[{"id":turn,"status":"inProgress"}]});
                let read_thread = match stage {
                    "read" => terminal_thread.clone(),
                    "resume-after-empty-read" => {
                        json!({"id":thread,"status":{"type":"idle"},"turns":[]})
                    }
                    _ => active_thread.clone(),
                };
                let mut inbound = vec![
                    json!({"id":"spacesuit-radio-1","result":{"thread":read_thread}}),
                    json!({"id":"spacesuit-radio-2","result":{
                        "thread":if stage == "confirm" { active_thread } else { terminal_thread.clone() },
                        "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                        "approvalPolicy":"on-request","sandbox":{"type":"workspaceWrite"}
                    }}),
                ];
                if stage == "confirm" {
                    inbound.push(
                        json!({"id":"spacesuit-radio-3","result":{"thread":terminal_thread}}),
                    );
                }
                if stage == "read" {
                    inbound.insert(0, json!({"method":"item/agentMessage/delta","params":{
                        "threadId":thread,"turnId":turn,"itemId":"item-progress","delta":"working"
                    }}));
                }
                let (mut driver, state, _) = driver(inbound);
                assert!(
                    driver
                        .restore_after_app_server_restart(
                            Some(&thread_ref),
                            1,
                            Some(&id("command-recovery")),
                            Some(&owned)
                        )
                        .unwrap(),
                    "{status}/{stage}"
                );
                if stage == "read" {
                    let progress = driver.poll_event().unwrap().unwrap();
                    assert_eq!(progress.sequence, 0);
                    assert!(matches!(progress.event, DriverEvent::Progress { .. }));
                }
                let event = driver.poll_event().unwrap().unwrap();
                assert_eq!(event.sequence, u64::from(stage == "read"));
                assert_eq!(event.command_id, id("command-recovery"));
                let expected = match status {
                    "completed" => crate::DriverTerminalOutcome::Succeeded,
                    "failed" => crate::DriverTerminalOutcome::Failed,
                    _ => crate::DriverTerminalOutcome::Interrupted,
                };
                assert!(
                    matches!(event.event, DriverEvent::Terminal { target, outcome, text: result, .. }
                    if target == owned && outcome == expected && result.as_str() == text)
                );
                assert!(driver.poll_event().unwrap().is_none());
                assert!(driver.active.is_none());
                assert!(
                    state
                        .lock()
                        .unwrap()
                        .outbound
                        .iter()
                        .all(|request| matches!(
                            request["method"].as_str(),
                            Some("thread/read" | "thread/resume")
                        ))
                );
            }
        }
    }

    #[test]
    fn reconnect_does_not_substitute_another_turns_terminal_result() {
        let thread = "019c1234-1234-7000-8000-123456789abc";
        let response = json!({"id":thread,"status":{"type":"idle"},"turns":[
            {"id":"019c1234-1234-7000-8000-fedcbafedcba","status":"completed","items":[
                {"type":"agentMessage","id":"item-other","text":"another turn's result"}
            ]}
        ]});
        let (mut driver, state, _) = driver(vec![
            json!({"id":"spacesuit-radio-1","result":{"thread":response}}),
            json!({"id":"spacesuit-radio-2","result":{"thread":response,
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}}}),
        ]);
        let owned = TurnTarget::new(
            OpaqueRef::new("019c1234-1234-7000-8000-abcdefabcdef").unwrap(),
            1,
        )
        .unwrap();
        assert!(
            !driver
                .restore_after_app_server_restart(
                    Some(&OpaqueRef::new(thread).unwrap()),
                    1,
                    Some(&id("command-recovery")),
                    Some(&owned)
                )
                .unwrap()
        );
        assert!(driver.poll_event().unwrap().is_none());
        assert_eq!(state.lock().unwrap().outbound.len(), 2);
    }

    #[test]
    fn stale_control_never_reaches_app_server() {
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":"019c1234-1234-7000-8000-123456789abc","status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverBinding::New(binding.clone()),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        driver.dispatch(start).unwrap();
        let existing = crate::ExistingDriverThreadBinding::from_new(
            binding,
            OpaqueRef::new("019c1234-1234-7000-8000-123456789abc").unwrap(),
            1,
        )
        .unwrap();
        let stale = crate::TurnTarget::new(
            OpaqueRef::new("019c1234-1234-7000-8000-deadbeefdead").unwrap(),
            1,
        )
        .unwrap();
        let steer = DriverCommandEnvelope::new(
            id("command-2"),
            id("idempotency-2"),
            1,
            DriverBinding::Existing(existing),
            DriverCommand::SteerTurn {
                target: stale,
                text: BoundedText::new("steer").unwrap(),
            },
        )
        .unwrap();
        let event = driver.dispatch(steer).unwrap();
        assert!(matches!(
            event[0].event,
            DriverEvent::ControlResult {
                state: crate::DriverControlState::Stale,
                ..
            }
        ));
        assert_eq!(state.lock().unwrap().outbound.len(), 3);
    }

    #[test]
    fn unqualified_request_user_input_fails_visible_and_interrupts() {
        let inbound = vec![
            json!({"id":"spacesuit-radio-1","result":{"data":[{"id":"workspace-project","roots":[{"path":"/workspace"}]}],"nextCursor":null}}),
            json!({"id":"spacesuit-radio-2","result":{
                "thread":{"projectId":"workspace-project","id":"019c1234-1234-7000-8000-123456789abc","status":{"type":"idle"}},
                "model":"gpt-test","reasoningEffort":"high","cwd":"/workspace",
                "approvalPolicy":"never","sandbox":{"type":"dangerFullAccess"}
            }}),
            json!({"id":"spacesuit-radio-3","result":{"turn":{"id":"019c1234-1234-7000-8000-abcdefabcdef"}}}),
            json!({
                "id": 77,
                "method": "item/tool/requestUserInput",
                "params": {
                    "threadId": "019c1234-1234-7000-8000-123456789abc",
                    "turnId": "019c1234-1234-7000-8000-abcdefabcdef",
                    "itemId": "item-1",
                    "questions": [{
                        "id": "question-1",
                        "header": "Choice",
                        "question": "Continue?",
                        "options": null
                    }],
                    "isBlocking": true
                }
            }),
        ];
        let (mut driver, state, binding) = driver(inbound);
        let start = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverBinding::New(binding),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        driver.dispatch(start).unwrap();
        let event = driver.poll_event().unwrap().unwrap();
        assert!(matches!(
            event.event,
            DriverEvent::Terminal {
                outcome: crate::DriverTerminalOutcome::Failed,
                error_code: Some(crate::DriverTerminalErrorCode::Unsupported),
                ..
            }
        ));
        let sent = &state.lock().unwrap().outbound;
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[3]["method"], "turn/interrupt");
        assert!(sent.iter().all(|frame| frame.get("result").is_none()));
    }
    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003: client origin never changes message visibility.
    #[test]
    fn native_conversation_items_include_all_speakers_and_exclude_internal_activity() {
        let (mut driver, _, _) = driver(Vec::new());
        let thread = "native-conversation-thread";
        let turn = "native-conversation-turn";
        driver.attached_thread = Some((OpaqueRef::new(thread).unwrap(), 1));
        for (id, item) in [
            (
                "short",
                json!({"type":"userMessage","id":"short","clientId":"desktop-input","content":[{"type":"text","text":"Original **input** Ω"}]}),
            ),
            (
                "commentary",
                json!({"type":"agentMessage","id":"commentary","phase":"commentary","text":"First update"}),
            ),
            (
                "final",
                json!({"type":"agentMessage","id":"final","phase":"final_answer","text":"Complete result"}),
            ),
            (
                "compact",
                json!({"type":"contextCompaction","id":"compact"}),
            ),
            (
                "reasoning",
                json!({"type":"reasoning","id":"reasoning","text":"private"}),
            ),
        ] {
            driver.process_unsolicited(json!({"method":"item/started","params":{"threadId":thread,"turnId":turn,"item":item}})).unwrap();
            assert!(driver.take_conversation_messages().is_empty(), "{id}");
            driver.process_unsolicited(json!({"method":"item/completed","params":{"threadId":thread,"turnId":turn,"item":item}})).unwrap();
            let messages = driver.take_conversation_messages();
            if matches!(id, "compact" | "reasoning") {
                assert!(messages.is_empty());
            } else {
                assert_eq!(messages.len(), 1);
                assert_eq!(
                    messages[0].role,
                    if id == "short" {
                        crate::ConversationRole::User
                    } else {
                        crate::ConversationRole::Assistant
                    }
                );
                assert_eq!(messages[0].final_response, id == "final");
            }
        }
        let long = "Ω".repeat(70_000);
        driver
            .observe_conversation_snapshot(
                &json!({"thread":{"id":thread,"turns":[{"id":turn,"status":"completed","items":[
                    {"type":"agentMessage","id":"long","text":long,"phase":"final_answer"}
                ]}]}}),
            )
            .unwrap();
        let messages = driver.take_conversation_messages();
        assert_eq!(messages.len(), 2);
        assert_eq!(
            messages.iter().map(|m| m.text.as_str()).collect::<String>(),
            long
        );
        assert_eq!(messages[1].part_index, 1);
        driver.observe_conversation_snapshot(&json!({"thread":{"id":thread,"turns":[{"id":turn,"status":"inProgress","items":[
            {"type":"agentMessage","id":"partial","text":"still streaming","phase":"commentary"}
        ]}]}})).unwrap();
        assert!(driver.take_conversation_messages().is_empty());
    }

    #[test]
    fn compaction_turn_is_internal_and_has_no_conversation_reply() {
        let (mut driver, _, _) = driver(Vec::new());
        let thread = OpaqueRef::new("native-conversation-thread").unwrap();
        let turn = OpaqueRef::new("native-compaction-turn").unwrap();
        driver.attached_thread = Some((thread.clone(), 1));
        let started = driver.process_unsolicited(json!({"method":"turn/started","params":{"threadId":thread.as_str(),"turn":{"id":turn.as_str(),"items":[]}}})).unwrap().unwrap();
        let DriverEvent::ActiveTurnObserved { turn: target } = started.event else {
            panic!("expected active turn")
        };
        let terminal = driver.process_unsolicited(json!({"method":"turn/completed","params":{"threadId":thread.as_str(),"turn":{"id":turn.as_str(),"status":"completed","items":[{"type":"contextCompaction","id":"compact"}]}}})).unwrap().unwrap();
        assert!(matches!(
            terminal.event,
            DriverEvent::Terminal {
                outcome: crate::DriverTerminalOutcome::Succeeded,
                ..
            }
        ));
        assert!(driver.peer_only_turn(&thread, &target));
        assert!(driver.take_conversation_messages().is_empty());
    }
    // FR-RADIO-004-AGENT-DRIVER / TC-ACC-RADIO-003: interleaved steer keeps native order.
    #[test]
    fn conversation_completion_preserves_started_order_across_interleaved_user_input() {
        let (mut driver, _, _) = driver(Vec::new());
        let thread = "native-conversation-thread";
        let turn = "native-conversation-turn";
        driver.attached_thread = Some((OpaqueRef::new(thread).unwrap(), 1));
        let assistant = json!({"type":"agentMessage","id":"reply","phase":"commentary","text":"Complete commentary"});
        let user = json!({"type":"userMessage","id":"steer","content":[{"type":"text","text":"Additional user input"}]});
        for (method, item) in [
            ("item/started", assistant.clone()),
            ("item/started", user.clone()),
            ("item/completed", user),
        ] {
            driver
                .process_unsolicited(
                    json!({"method":method,"params":{"threadId":thread,"turnId":turn,"item":item}}),
                )
                .unwrap();
            assert!(driver.take_conversation_messages().is_empty());
        }
        driver.process_unsolicited(json!({"method":"item/completed","params":{"threadId":thread,"turnId":turn,"item":assistant}})).unwrap();
        let messages = driver.take_conversation_messages();
        assert_eq!(
            messages
                .iter()
                .map(|message| message.text.as_str())
                .collect::<Vec<_>>(),
            ["Complete commentary", "Additional user input"]
        );
    }
}
