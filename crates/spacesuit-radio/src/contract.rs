use std::{collections::BTreeSet, fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{RadioError, RadioErrorCode};

pub const CONTRACT_VERSION: &str = "3.0.0";
pub const MAX_TEXT_CHARACTERS: usize = 65_536;
pub const MAX_ATTACHMENTS: usize = 10;
pub const MAX_ATTACHMENT_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_AGGREGATE_ATTACHMENT_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_RESULT_FILES: usize = 10;
pub const MAX_RESULT_FILE_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_AGGREGATE_RESULT_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_QUEUED_JOBS: usize = 100;
pub const MAX_SPOOL_BYTES_PER_BINDING: u64 = 512 * 1024 * 1024;
pub const JOB_ADMISSION_TTL_SECONDS: u64 = 24 * 60 * 60;
pub const MAX_INGRESS_RETENTION_SECONDS: u64 = 24 * 60 * 60;
pub const MAX_STAGING_RETENTION_SECONDS: u64 = 24 * 60 * 60;
pub const MAX_PENDING_OUTBOUND_RETENTION_SECONDS: u64 = 7 * 24 * 60 * 60;
pub const PROGRESS_POST_MINIMUM_INTERVAL_SECONDS: u64 = 5;

fn malformed(message: &'static str) -> RadioError {
    RadioError::new(RadioErrorCode::Malformed, false, message)
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct RadioId(String);

impl RadioId {
    pub fn new(value: impl Into<String>) -> Result<Self, RadioError> {
        Self::try_from(value.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for RadioId {
    type Error = RadioError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let valid = (1..=256).contains(&value.len())
            && value.as_bytes()[0].is_ascii_alphanumeric()
            && value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b':' | b'-')
            });
        if valid {
            Ok(Self(value))
        } else {
            Err(malformed("Radio ID is not canonical"))
        }
    }
}

impl<'de> Deserialize<'de> for RadioId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::try_from(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for RadioId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct RadioFence(u64);

impl RadioFence {
    pub fn new(generation: u64) -> Result<Self, RadioError> {
        if generation == 0 {
            Err(RadioError::new(
                RadioErrorCode::Lease,
                false,
                "Radio fence must be positive",
            ))
        } else {
            Ok(Self(generation))
        }
    }

    #[must_use]
    pub const fn generation(self) -> u64 {
        self.0
    }

    pub fn successor(self) -> Result<Self, RadioError> {
        self.0
            .checked_add(1)
            .ok_or_else(|| {
                RadioError::new(RadioErrorCode::Conflict, false, "Radio fence overflowed")
            })
            .and_then(Self::new)
    }
}

impl<'de> Deserialize<'de> for RadioFence {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::new(u64::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for RadioFence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct OpaqueRef(String);

impl OpaqueRef {
    pub fn new(value: impl Into<String>) -> Result<Self, RadioError> {
        let value = value.into();
        if (16..=1024).contains(&value.chars().count()) {
            Ok(Self(value))
        } else {
            Err(malformed("opaque reference is outside its bound"))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for OpaqueRef {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct BoundedText(String);

impl BoundedText {
    pub fn new(value: impl Into<String>) -> Result<Self, RadioError> {
        let value = value.into();
        if (1..=MAX_TEXT_CHARACTERS).contains(&value.chars().count()) {
            Ok(Self(value))
        } else {
            Err(malformed("Radio text is outside its character bound"))
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for BoundedText {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct RadioTimestamp(String);

impl RadioTimestamp {
    pub fn new(value: impl Into<String>) -> Result<Self, RadioError> {
        let value = value.into();
        jiff::Timestamp::from_str(&value)
            .map_err(|_| malformed("Radio timestamp is not RFC 3339"))?;
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn instant(&self) -> jiff::Timestamp {
        jiff::Timestamp::from_str(&self.0).expect("validated Radio timestamp remains valid")
    }
}

impl<'de> Deserialize<'de> for RadioTimestamp {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

/// One durable, provider-opaque position in a conversation history.
///
/// The generic core compares the normalized timestamp and retains the
/// provider message identity, while the provider adapter owns all cursor and
/// pagination details.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderWatermark {
    pub message_id: RadioId,
    pub provider_timestamp: RadioTimestamp,
}

impl ProviderWatermark {
    #[must_use]
    pub const fn new(message_id: RadioId, provider_timestamp: RadioTimestamp) -> Self {
        Self {
            message_id,
            provider_timestamp,
        }
    }
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderIdentity {
    provider: SlackProvider,
    pub installation_id: RadioId,
    pub tenant_id: RadioId,
    pub application_id: RadioId,
}

impl ProviderIdentity {
    pub fn slack(installation_id: RadioId, tenant_id: RadioId, application_id: RadioId) -> Self {
        Self {
            provider: SlackProvider,
            installation_id,
            tenant_id,
            application_id,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct SlackProvider;

impl Serialize for SlackProvider {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("slack")
    }
}

impl<'de> Deserialize<'de> for SlackProvider {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        if value == "slack" {
            Ok(Self)
        } else {
            Err(serde::de::Error::custom("provider must be slack"))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemotePrincipal {
    pub provider: ProviderIdentity,
    pub user_id: RadioId,
    role: OwnerRole,
}

impl RemotePrincipal {
    pub fn owner(provider: ProviderIdentity, user_id: RadioId) -> Self {
        Self {
            provider,
            user_id,
            role: OwnerRole,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct OwnerRole;

impl Serialize for OwnerRole {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("owner")
    }
}

impl<'de> Deserialize<'de> for OwnerRole {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        if String::deserialize(deserializer)? == "owner" {
            Ok(Self)
        } else {
            Err(serde::de::Error::custom("role must be owner"))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderConversation {
    pub provider: ProviderIdentity,
    pub conversation_id: RadioId,
    pub thread_id: RadioId,
    external_shared: bool,
}

impl ProviderConversation {
    pub fn private(
        provider: ProviderIdentity,
        conversation_id: RadioId,
        thread_id: RadioId,
    ) -> Self {
        Self {
            provider,
            conversation_id,
            thread_id,
            external_shared: false,
        }
    }

    #[must_use]
    pub const fn is_external_shared(&self) -> bool {
        self.external_shared
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadioV1Limits {
    pub max_text_characters: usize,
    pub max_attachments_per_message: usize,
    pub max_bytes_per_attachment: u64,
    pub max_aggregate_attachment_bytes: u64,
    pub max_result_files: usize,
    pub max_bytes_per_result_file: u64,
    pub max_aggregate_result_bytes: u64,
    pub max_queued_jobs: usize,
    pub max_spool_bytes_per_binding: u64,
    pub job_admission_ttl_seconds: u64,
    pub max_ingress_retention_seconds: u64,
    pub max_staging_retention_seconds: u64,
    pub max_pending_outbound_retention_seconds: u64,
    pub progress_post_minimum_interval_seconds: u64,
}

impl RadioV1Limits {
    pub const ACCEPTED: Self = Self {
        max_text_characters: MAX_TEXT_CHARACTERS,
        max_attachments_per_message: MAX_ATTACHMENTS,
        max_bytes_per_attachment: MAX_ATTACHMENT_BYTES,
        max_aggregate_attachment_bytes: MAX_AGGREGATE_ATTACHMENT_BYTES,
        max_result_files: MAX_RESULT_FILES,
        max_bytes_per_result_file: MAX_RESULT_FILE_BYTES,
        max_aggregate_result_bytes: MAX_AGGREGATE_RESULT_BYTES,
        max_queued_jobs: MAX_QUEUED_JOBS,
        max_spool_bytes_per_binding: MAX_SPOOL_BYTES_PER_BINDING,
        job_admission_ttl_seconds: JOB_ADMISSION_TTL_SECONDS,
        max_ingress_retention_seconds: MAX_INGRESS_RETENTION_SECONDS,
        max_staging_retention_seconds: MAX_STAGING_RETENTION_SECONDS,
        max_pending_outbound_retention_seconds: MAX_PENDING_OUTBOUND_RETENTION_SECONDS,
        progress_post_minimum_interval_seconds: PROGRESS_POST_MINIMUM_INTERVAL_SECONDS,
    };
}

impl<'de> Deserialize<'de> for RadioV1Limits {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Values {
            max_text_characters: usize,
            max_attachments_per_message: usize,
            max_bytes_per_attachment: u64,
            max_aggregate_attachment_bytes: u64,
            max_result_files: usize,
            max_bytes_per_result_file: u64,
            max_aggregate_result_bytes: u64,
            max_queued_jobs: usize,
            max_spool_bytes_per_binding: u64,
            job_admission_ttl_seconds: u64,
            max_ingress_retention_seconds: u64,
            max_staging_retention_seconds: u64,
            max_pending_outbound_retention_seconds: u64,
            progress_post_minimum_interval_seconds: u64,
        }

        let values = Values::deserialize(deserializer)?;
        let actual = Self {
            max_text_characters: values.max_text_characters,
            max_attachments_per_message: values.max_attachments_per_message,
            max_bytes_per_attachment: values.max_bytes_per_attachment,
            max_aggregate_attachment_bytes: values.max_aggregate_attachment_bytes,
            max_result_files: values.max_result_files,
            max_bytes_per_result_file: values.max_bytes_per_result_file,
            max_aggregate_result_bytes: values.max_aggregate_result_bytes,
            max_queued_jobs: values.max_queued_jobs,
            max_spool_bytes_per_binding: values.max_spool_bytes_per_binding,
            job_admission_ttl_seconds: values.job_admission_ttl_seconds,
            max_ingress_retention_seconds: values.max_ingress_retention_seconds,
            max_staging_retention_seconds: values.max_staging_retention_seconds,
            max_pending_outbound_retention_seconds: values.max_pending_outbound_retention_seconds,
            progress_post_minimum_interval_seconds: values.progress_post_minimum_interval_seconds,
        };
        if actual == Self::ACCEPTED {
            Ok(actual)
        } else {
            Err(serde::de::Error::custom(
                "provider limits do not match the frozen Radio v1 limits",
            ))
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedProviderCapabilities {
    contract_version: &'static str,
    pub provider: ProviderIdentity,
    transport: &'static str,
    actions: [ActionKind; 14],
    interactive_components: &'static str,
    history_reconciliation: bool,
    attachments: bool,
    notifications: &'static str,
    pub limits: RadioV1Limits,
}

impl AcceptedProviderCapabilities {
    #[must_use]
    pub fn slack(provider: ProviderIdentity) -> Self {
        Self {
            contract_version: CONTRACT_VERSION,
            provider,
            transport: "provider-outbound-session",
            actions: [
                ActionKind::Message,
                ActionKind::NewThread,
                ActionKind::ForkThread,
                ActionKind::Status,
                ActionKind::ArchiveThread,
                ActionKind::DeleteThread,
                ActionKind::ListModels,
                ActionKind::SetModel,
                ActionKind::SetEffort,
                ActionKind::Steer,
                ActionKind::Interrupt,
                ActionKind::Cancel,
                ActionKind::InnerApprovalResponse,
                ActionKind::RequestUserInputResponse,
            ],
            interactive_components: "controller-authored-signed-correlation",
            history_reconciliation: true,
            attachments: true,
            notifications: "provider-best-effort",
            limits: RadioV1Limits::ACCEPTED,
        }
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Values {
            contract_version: String,
            provider: ProviderIdentity,
            transport: String,
            actions: Vec<ActionKind>,
            interactive_components: String,
            history_reconciliation: bool,
            attachments: bool,
            notifications: String,
            limits: RadioV1Limits,
        }

        let values: Values = serde_json::from_value(value.clone())
            .map_err(|_| malformed("provider capabilities are not typed correctly"))?;
        let accepted = Self::slack(values.provider);
        let mut actual_actions = values.actions;
        actual_actions.sort_unstable();
        actual_actions.dedup();
        let mut expected_actions = accepted.actions.to_vec();
        expected_actions.sort_unstable();
        if values.contract_version != accepted.contract_version
            || values.transport != accepted.transport
            || actual_actions != expected_actions
            || values.interactive_components != accepted.interactive_components
            || !values.history_reconciliation
            || !values.attachments
            || values.notifications != accepted.notifications
            || values.limits != accepted.limits
        {
            return Err(malformed(
                "provider capabilities are incomplete or unsupported",
            ));
        }
        Ok(accepted)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderHealthState {
    #[default]
    Disabled,
    Connecting,
    Online,
    RateLimited,
    Reconciling,
    DegradedGap,
    Unauthorized,
    Offline,
}

impl ProviderHealthState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Connecting => "connecting",
            Self::Online => "online",
            Self::RateLimited => "rate-limited",
            Self::Reconciling => "reconciling",
            Self::DegradedGap => "degraded-gap",
            Self::Unauthorized => "unauthorized",
            Self::Offline => "offline",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderHealth {
    contract_version: &'static str,
    pub provider: ProviderIdentity,
    pub state: ProviderHealthState,
    pub observed_at: RadioTimestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub watermark_digest: Option<Digest>,
}

impl ProviderHealth {
    #[must_use]
    pub fn new(
        provider: ProviderIdentity,
        state: ProviderHealthState,
        observed_at: RadioTimestamp,
        retry_after_seconds: Option<u64>,
        watermark_digest: Option<Digest>,
    ) -> Self {
        Self {
            contract_version: CONTRACT_VERSION,
            provider,
            state,
            observed_at,
            retry_after_seconds,
            watermark_digest,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MediaClass {
    Text,
    Image,
    Document,
    ArchiveOpaque,
    Other,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboundAttachment {
    pub attachment_id: RadioId,
    pub owned_ref: OpaqueRef,
    pub content_digest: Digest,
    pub byte_length: u64,
    pub media_class: MediaClass,
    pub display_name: String,
    pub display_name_untrusted: bool,
}

impl InboundAttachment {
    fn validate(&self) -> Result<(), RadioError> {
        if self.byte_length > MAX_ATTACHMENT_BYTES {
            return Err(malformed("inbound attachment exceeds its byte bound"));
        }
        if !(1..=255).contains(&self.display_name.chars().count()) {
            return Err(malformed("attachment display name is outside its bound"));
        }
        if !self.display_name_untrusted {
            return Err(malformed("attachment display name must remain untrusted"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OutboundAttachment {
    pub attachment_id: RadioId,
    pub result_ref: OpaqueRef,
    pub content_digest: Digest,
    pub byte_length: u64,
    pub display_name: String,
}

impl OutboundAttachment {
    pub fn new(
        attachment_id: RadioId,
        result_ref: OpaqueRef,
        content_digest: Digest,
        byte_length: u64,
        display_name: impl Into<String>,
    ) -> Result<Self, RadioError> {
        let value = Self {
            attachment_id,
            result_ref,
            content_digest,
            byte_length,
            display_name: display_name.into(),
        };
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.byte_length > MAX_RESULT_FILE_BYTES {
            return Err(malformed("outbound result exceeds its byte bound"));
        }
        if !(1..=255).contains(&self.display_name.chars().count()) {
            return Err(malformed("result display name is outside its bound"));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderQuestionResponseMode {
    SingleChoice,
    MultipleChoice,
    FreeText,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderInteractiveQuestion {
    pub question_id: RadioId,
    pub text: BoundedText,
    pub response_mode: ProviderQuestionResponseMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<BoundedText>>,
}

impl ProviderInteractiveQuestion {
    pub fn new(
        question_id: RadioId,
        text: BoundedText,
        response_mode: ProviderQuestionResponseMode,
        options: Option<Vec<BoundedText>>,
    ) -> Result<Self, RadioError> {
        let value = Self {
            question_id,
            text,
            response_mode,
            options,
        };
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self.response_mode {
            ProviderQuestionResponseMode::SingleChoice
            | ProviderQuestionResponseMode::MultipleChoice => {
                if self
                    .options
                    .as_ref()
                    .is_none_or(|options| !(1..=20).contains(&options.len()))
                {
                    return Err(malformed("choice question options are outside their bound"));
                }
            }
            ProviderQuestionResponseMode::FreeText if self.options.is_some() => {
                return Err(malformed("free-text question cannot contain options"));
            }
            ProviderQuestionResponseMode::FreeText => {}
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuestionAnswer {
    pub question_id: RadioId,
    pub values: Vec<BoundedText>,
}

/// Provider-neutral projection of one live model/list entry. The ordering of
/// both this record and its efforts is the app-server ordering.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderModelServiceTier {
    pub tier_id: RadioId,
    pub name: BoundedText,
    pub description: BoundedText,
}

/// Provider-neutral projection of one live model/list entry. The ordering of
/// the models, efforts, and service tiers is the app-server ordering.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderModelOption {
    pub model_id: RadioId,
    pub display_name: BoundedText,
    pub efforts: Vec<RadioId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<RadioId>,
    pub service_tiers: Vec<ProviderModelServiceTier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_service_tier: Option<RadioId>,
    pub is_default: bool,
}

impl ProviderModelOption {
    fn validate(&self) -> Result<(), RadioError> {
        let efforts = self.efforts.iter().collect::<BTreeSet<_>>();
        if !(1..=16).contains(&self.efforts.len()) || efforts.len() != self.efforts.len() {
            return Err(malformed("model effort options are outside their bound"));
        }
        if self
            .default_effort
            .as_ref()
            .is_some_and(|default| !efforts.contains(default))
        {
            return Err(malformed("default model effort is absent from its options"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum InboundAction {
    Message {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<BoundedText>,
        #[serde(skip_serializing_if = "Option::is_none")]
        attachments: Option<Vec<InboundAttachment>>,
    },
    NewThread {
        text: BoundedText,
    },
    ForkThread,
    Status,
    ArchiveThread,
    DeleteThread,
    ListModels,
    SetModel {
        model_id: RadioId,
    },
    SetEffort {
        effort: RadioId,
    },
    Steer {
        text: BoundedText,
        #[serde(skip_serializing_if = "Option::is_none")]
        interaction_correlation_ref: Option<OpaqueRef>,
    },
    Interrupt {
        #[serde(skip_serializing_if = "Option::is_none")]
        interaction_correlation_ref: Option<OpaqueRef>,
    },
    Cancel {
        job_id: RadioId,
    },
    InnerApprovalResponse {
        interaction_correlation_ref: OpaqueRef,
        decision: ApprovalDecision,
    },
    RequestUserInputResponse {
        interaction_correlation_ref: OpaqueRef,
        answers: Vec<QuestionAnswer>,
    },
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
    Message,
    NewThread,
    ForkThread,
    Status,
    ArchiveThread,
    DeleteThread,
    ListModels,
    SetModel,
    SetEffort,
    Steer,
    Interrupt,
    Cancel,
    InnerApprovalResponse,
    RequestUserInputResponse,
}

impl InboundAction {
    pub fn message(
        text: Option<BoundedText>,
        attachments: Vec<InboundAttachment>,
    ) -> Result<Self, RadioError> {
        let attachments = (!attachments.is_empty()).then_some(attachments);
        let action = Self::Message { text, attachments };
        action.validate()?;
        Ok(action)
    }

    pub fn steer(text: BoundedText) -> Self {
        Self::Steer {
            text,
            interaction_correlation_ref: None,
        }
    }

    pub fn interactive_steer(text: BoundedText, correlation: OpaqueRef) -> Self {
        Self::Steer {
            text,
            interaction_correlation_ref: Some(correlation),
        }
    }

    #[must_use]
    pub const fn interrupt() -> Self {
        Self::Interrupt {
            interaction_correlation_ref: None,
        }
    }

    #[must_use]
    pub fn interactive_interrupt(correlation: OpaqueRef) -> Self {
        Self::Interrupt {
            interaction_correlation_ref: Some(correlation),
        }
    }

    pub fn cancel(job_id: RadioId) -> Self {
        Self::Cancel { job_id }
    }

    #[must_use]
    pub const fn is_control(&self) -> bool {
        !matches!(self, Self::Message { .. })
    }

    #[must_use]
    pub const fn kind(&self) -> ActionKind {
        match self {
            Self::Message { .. } => ActionKind::Message,
            Self::NewThread { .. } => ActionKind::NewThread,
            Self::ForkThread => ActionKind::ForkThread,
            Self::Status => ActionKind::Status,
            Self::ArchiveThread => ActionKind::ArchiveThread,
            Self::DeleteThread => ActionKind::DeleteThread,
            Self::ListModels => ActionKind::ListModels,
            Self::SetModel { .. } => ActionKind::SetModel,
            Self::SetEffort { .. } => ActionKind::SetEffort,
            Self::Steer { .. } => ActionKind::Steer,
            Self::Interrupt { .. } => ActionKind::Interrupt,
            Self::Cancel { .. } => ActionKind::Cancel,
            Self::InnerApprovalResponse { .. } => ActionKind::InnerApprovalResponse,
            Self::RequestUserInputResponse { .. } => ActionKind::RequestUserInputResponse,
        }
    }

    pub fn text(&self) -> Option<&BoundedText> {
        match self {
            Self::Message { text, .. } => text.as_ref(),
            Self::NewThread { text } => Some(text),
            Self::Steer { text, .. } => Some(text),
            _ => None,
        }
    }

    pub fn attachments(&self) -> &[InboundAttachment] {
        match self {
            Self::Message {
                attachments: Some(attachments),
                ..
            } => attachments,
            _ => &[],
        }
    }

    #[must_use]
    pub const fn interaction_correlation_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::Steer {
                interaction_correlation_ref,
                ..
            }
            | Self::Interrupt {
                interaction_correlation_ref,
            } => interaction_correlation_ref.as_ref(),
            Self::InnerApprovalResponse {
                interaction_correlation_ref,
                ..
            }
            | Self::RequestUserInputResponse {
                interaction_correlation_ref,
                ..
            } => Some(interaction_correlation_ref),
            _ => None,
        }
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::Message { text, attachments } => {
                if text.is_none() && attachments.as_ref().is_none_or(Vec::is_empty) {
                    return Err(malformed("message requires text or attachments"));
                }
                validate_attachments(attachments.as_deref().unwrap_or_default())
            }
            Self::RequestUserInputResponse { answers, .. } => {
                if !(1..=32).contains(&answers.len())
                    || answers
                        .iter()
                        .any(|answer| !(1..=10).contains(&answer.values.len()))
                {
                    return Err(malformed("question response is outside its bound"));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

fn validate_attachments(attachments: &[InboundAttachment]) -> Result<(), RadioError> {
    if attachments.len() > MAX_ATTACHMENTS {
        return Err(malformed("message has too many attachments"));
    }
    let mut aggregate = 0_u64;
    for attachment in attachments {
        attachment.validate()?;
        aggregate = aggregate
            .checked_add(attachment.byte_length)
            .ok_or_else(|| malformed("attachment aggregate overflowed"))?;
    }
    if aggregate > MAX_AGGREGATE_ATTACHMENT_BYTES {
        return Err(malformed("attachment aggregate exceeds its byte bound"));
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalDecision {
    ApproveWithinFrozenPlan,
    Deny,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionSource {
    OrdinaryMessage,
    LeadingAppMention,
    ControllerAuthoredInteraction,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInboundEnvelope {
    contract_version: &'static str,
    pub job_id: RadioId,
    pub delivery_id: RadioId,
    pub message_id: RadioId,
    pub correlation_id: RadioId,
    pub received_at: RadioTimestamp,
    pub provider_timestamp: RadioTimestamp,
    pub principal: RemotePrincipal,
    pub conversation: ProviderConversation,
    pub action_source: ActionSource,
    pub action: InboundAction,
    pub content_digest: Digest,
}

impl ProviderInboundEnvelope {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        job_id: RadioId,
        delivery_id: RadioId,
        message_id: RadioId,
        correlation_id: RadioId,
        received_at: RadioTimestamp,
        provider_timestamp: RadioTimestamp,
        principal: RemotePrincipal,
        conversation: ProviderConversation,
        action_source: ActionSource,
        action: InboundAction,
        content_digest: Digest,
    ) -> Result<Self, RadioError> {
        let envelope = Self {
            contract_version: CONTRACT_VERSION,
            job_id,
            delivery_id,
            message_id,
            correlation_id,
            received_at,
            provider_timestamp,
            principal,
            conversation,
            action_source,
            action,
            content_digest,
        };
        envelope.validate()?;
        Ok(envelope)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let unchecked: UncheckedProviderInboundEnvelope = serde_json::from_value(value.clone())
            .map_err(|_| malformed("inbound envelope is not typed correctly"))?;
        if unchecked.contract_version != CONTRACT_VERSION {
            return Err(malformed(
                "inbound envelope contract version is unsupported",
            ));
        }
        Self::new(
            unchecked.job_id,
            unchecked.delivery_id,
            unchecked.message_id,
            unchecked.correlation_id,
            unchecked.received_at,
            unchecked.provider_timestamp,
            unchecked.principal,
            unchecked.conversation,
            unchecked.action_source,
            unchecked.action,
            unchecked.content_digest,
        )
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.conversation.external_shared {
            return Err(malformed("shared provider conversations are unsupported"));
        }
        if self.principal.provider != self.conversation.provider {
            return Err(malformed("provider identity tuple is contradictory"));
        }
        self.action.validate()?;
        let source_matches = match (&self.action, self.action_source) {
            (InboundAction::Message { .. }, ActionSource::OrdinaryMessage) => true,
            (
                InboundAction::Steer {
                    interaction_correlation_ref: Some(_),
                    ..
                }
                | InboundAction::Interrupt {
                    interaction_correlation_ref: Some(_),
                }
                | InboundAction::InnerApprovalResponse { .. }
                | InboundAction::RequestUserInputResponse { .. },
                ActionSource::ControllerAuthoredInteraction,
            ) => true,
            (
                InboundAction::Status
                | InboundAction::ForkThread
                | InboundAction::ArchiveThread
                | InboundAction::ListModels
                | InboundAction::SetModel { .. }
                | InboundAction::SetEffort { .. }
                | InboundAction::Steer {
                    interaction_correlation_ref: None,
                    ..
                }
                | InboundAction::Interrupt {
                    interaction_correlation_ref: None,
                },
                ActionSource::ControllerAuthoredInteraction,
            ) => true,
            (_, ActionSource::LeadingAppMention) => !matches!(
                &self.action,
                InboundAction::Message { .. }
                    | InboundAction::Steer {
                        interaction_correlation_ref: Some(_),
                        ..
                    }
                    | InboundAction::Interrupt {
                        interaction_correlation_ref: Some(_),
                    }
                    | InboundAction::InnerApprovalResponse { .. }
                    | InboundAction::RequestUserInputResponse { .. }
            ),
            _ => false,
        };
        if !source_matches {
            return Err(malformed("action source does not match the closed action"));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UncheckedProviderInboundEnvelope {
    contract_version: String,
    job_id: RadioId,
    delivery_id: RadioId,
    message_id: RadioId,
    correlation_id: RadioId,
    received_at: RadioTimestamp,
    provider_timestamp: RadioTimestamp,
    principal: RemotePrincipal,
    conversation: ProviderConversation,
    action_source: ActionSource,
    action: InboundAction,
    content_digest: Digest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AcknowledgementDisposition {
    Persisted,
    Duplicate,
    PermanentlyRejected,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAcknowledgement {
    contract_version: &'static str,
    pub job_id: RadioId,
    pub delivery_id: RadioId,
    pub message_id: RadioId,
    pub ingress_digest: Digest,
    pub durable_ingress_id: RadioId,
    pub acknowledged_at: RadioTimestamp,
    pub disposition: AcknowledgementDisposition,
}

impl ProviderAcknowledgement {
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        job_id: RadioId,
        delivery_id: RadioId,
        message_id: RadioId,
        ingress_digest: Digest,
        durable_ingress_id: RadioId,
        acknowledged_at: RadioTimestamp,
        disposition: AcknowledgementDisposition,
    ) -> Self {
        Self {
            contract_version: CONTRACT_VERSION,
            job_id,
            delivery_id,
            message_id,
            ingress_digest,
            durable_ingress_id,
            acknowledged_at,
            disposition,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum OutboundPresentation {
    Receipt {
        text: BoundedText,
    },
    Progress {
        text: BoundedText,
    },
    Final {
        text: BoundedText,
        #[serde(skip_serializing_if = "Option::is_none")]
        attachments: Option<Vec<OutboundAttachment>>,
    },
    Failure {
        text: BoundedText,
    },
    Rejection {
        text: BoundedText,
    },
    Status {
        text: BoundedText,
    },
    ModelCatalog {
        text: BoundedText,
        models: Vec<ProviderModelOption>,
        #[serde(skip_serializing_if = "Option::is_none")]
        selected_model_id: Option<RadioId>,
    },
    ActiveTurn {
        text: BoundedText,
        steer_interaction_correlation_ref: OpaqueRef,
        interrupt_interaction_correlation_ref: OpaqueRef,
    },
    InnerApproval {
        interaction_correlation_ref: OpaqueRef,
        text: BoundedText,
    },
    RequestUserInput {
        interaction_correlation_ref: OpaqueRef,
        questions: Vec<ProviderInteractiveQuestion>,
    },
}

impl OutboundPresentation {
    #[must_use]
    pub const fn requires_command_id(&self) -> bool {
        matches!(
            self,
            Self::Progress { .. }
                | Self::Final { .. }
                | Self::Failure { .. }
                | Self::Status { .. }
                | Self::ModelCatalog { .. }
                | Self::ActiveTurn { .. }
                | Self::InnerApproval { .. }
                | Self::RequestUserInput { .. }
        )
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::ModelCatalog {
                models,
                selected_model_id,
                ..
            } => {
                let model_ids = models
                    .iter()
                    .map(|model| &model.model_id)
                    .collect::<BTreeSet<_>>();
                if !(1..=1_000).contains(&models.len())
                    || model_ids.len() != models.len()
                    || models.iter().filter(|model| model.is_default).count() > 1
                    || selected_model_id
                        .as_ref()
                        .is_some_and(|selected| !model_ids.contains(selected))
                {
                    return Err(malformed("model catalog is outside its bound"));
                }
                models.iter().try_for_each(ProviderModelOption::validate)
            }
            Self::Final {
                attachments: Some(attachments),
                ..
            } => {
                if attachments.len() > MAX_RESULT_FILES {
                    return Err(malformed("final presentation has too many result files"));
                }
                let aggregate = attachments.iter().try_fold(0_u64, |total, attachment| {
                    attachment.validate()?;
                    total
                        .checked_add(attachment.byte_length)
                        .ok_or_else(|| malformed("result aggregate overflowed"))
                })?;
                if aggregate > MAX_AGGREGATE_RESULT_BYTES {
                    return Err(malformed("result aggregate exceeds its byte bound"));
                }
                Ok(())
            }
            Self::RequestUserInput { questions, .. } => {
                if !(1..=32).contains(&questions.len()) {
                    return Err(malformed("interactive question count is outside its bound"));
                }
                questions
                    .iter()
                    .try_for_each(ProviderInteractiveQuestion::validate)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationHint {
    None,
    Normal,
    Attention,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderOutboundEnvelope {
    contract_version: &'static str,
    pub presentation_id: RadioId,
    pub job_id: RadioId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_id: Option<RadioId>,
    pub correlation_id: RadioId,
    pub conversation: ProviderConversation,
    pub presentation: OutboundPresentation,
    pub notification_hint: NotificationHint,
    pub content_digest: Digest,
}

impl ProviderOutboundEnvelope {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        presentation_id: RadioId,
        job_id: RadioId,
        command_id: Option<RadioId>,
        correlation_id: RadioId,
        conversation: ProviderConversation,
        presentation: OutboundPresentation,
        notification_hint: NotificationHint,
    ) -> Result<Self, RadioError> {
        if conversation.external_shared {
            return Err(malformed("shared provider conversations are unsupported"));
        }
        if presentation.requires_command_id() != command_id.is_some() {
            return Err(malformed("presentation command identity is contradictory"));
        }
        presentation.validate()?;
        let content_digest = Digest::of_json(&serde_json::json!({
            "presentationId": &presentation_id,
            "jobId": &job_id,
            "commandId": &command_id,
            "correlationId": &correlation_id,
            "conversation": &conversation,
            "presentation": &presentation,
            "notificationHint": notification_hint,
        }))
        .map_err(|_| malformed("outbound presentation could not be canonicalized"))?;
        Ok(Self {
            contract_version: CONTRACT_VERSION,
            presentation_id,
            job_id,
            command_id,
            correlation_id,
            conversation,
            presentation,
            notification_hint,
            content_digest,
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Values {
            contract_version: String,
            presentation_id: RadioId,
            job_id: RadioId,
            command_id: Option<RadioId>,
            correlation_id: RadioId,
            conversation: ProviderConversation,
            presentation: OutboundPresentation,
            notification_hint: NotificationHint,
            content_digest: Digest,
        }

        let values: Values = serde_json::from_value(value.clone())
            .map_err(|_| malformed("outbound envelope is not typed correctly"))?;
        if values.contract_version != CONTRACT_VERSION {
            return Err(malformed(
                "outbound envelope contract version is unsupported",
            ));
        }
        let expected = Self::new(
            values.presentation_id,
            values.job_id,
            values.command_id,
            values.correlation_id,
            values.conversation,
            values.presentation,
            values.notification_hint,
        )?;
        if expected.content_digest != values.content_digest {
            return Err(malformed("outbound envelope content digest does not match"));
        }
        Ok(expected)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeliveryState {
    DeliveryPending,
    Delivered,
    DeliveryFailed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDeliveryReceipt {
    contract_version: &'static str,
    pub presentation_id: RadioId,
    pub job_id: RadioId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command_id: Option<RadioId>,
    pub state: DeliveryState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_message_id: Option<RadioId>,
    pub observed_at: RadioTimestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_seconds: Option<u64>,
}

impl ProviderDeliveryReceipt {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        presentation_id: RadioId,
        job_id: RadioId,
        command_id: Option<RadioId>,
        state: DeliveryState,
        provider_message_id: Option<RadioId>,
        observed_at: RadioTimestamp,
        retry_after_seconds: Option<u64>,
    ) -> Result<Self, RadioError> {
        if retry_after_seconds == Some(0) {
            return Err(malformed("delivery retry delay must be positive"));
        }
        Ok(Self {
            contract_version: CONTRACT_VERSION,
            presentation_id,
            job_id,
            command_id,
            state,
            provider_message_id,
            observed_at,
            retry_after_seconds,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::configuration::Digest;

    use super::{
        ActionSource, BoundedText, InboundAction, NotificationHint, OutboundPresentation,
        ProviderConversation, ProviderIdentity, ProviderInboundEnvelope, ProviderOutboundEnvelope,
        RadioId, RadioTimestamp, RemotePrincipal,
    };

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    #[test]
    fn ids_and_text_are_strictly_bounded() {
        assert!(RadioId::new("job-1").is_ok());
        assert!(RadioId::new("bad value").is_err());
        assert!(BoundedText::new("").is_err());
        assert!(BoundedText::new("x".repeat(65_536)).is_ok());
        assert!(BoundedText::new("x".repeat(65_537)).is_err());
    }

    #[test]
    fn inbound_json_rejects_unknown_fields_and_crossed_action_sources() {
        let provider = ProviderIdentity::slack(id("install-1"), id("team-1"), id("app-1"));
        let principal = RemotePrincipal::owner(provider.clone(), id("user-1"));
        let conversation = ProviderConversation::private(provider, id("channel-1"), id("root-1"));
        let envelope = ProviderInboundEnvelope::new(
            id("job-1"),
            id("delivery-1"),
            id("message-1"),
            id("correlation-1"),
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
            RadioTimestamp::new("2026-08-23T17:59:59Z").unwrap(),
            principal,
            conversation,
            ActionSource::OrdinaryMessage,
            InboundAction::message(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
            Digest::of_text("hello"),
        )
        .unwrap();
        let mut value = serde_json::to_value(envelope).unwrap();
        value["unexpected"] = json!(true);
        assert!(ProviderInboundEnvelope::from_json(&value).is_err());
        value.as_object_mut().unwrap().remove("unexpected");
        value["actionSource"] = json!("leading-app-mention");
        assert!(ProviderInboundEnvelope::from_json(&value).is_err());
    }

    #[test]
    fn direct_deserialization_cannot_construct_an_unvalidated_envelope() {
        let value = json!({
            "contractVersion": "3.0.0",
            "jobId": "job-1",
            "deliveryId": "delivery-1",
            "messageId": "message-1",
            "correlationId": "correlation-1",
            "receivedAt": "2026-08-23T18:00:00Z",
            "providerTimestamp": "2026-08-23T18:00:00Z",
            "principal": {
                "provider": {"provider":"slack","installationId":"i","tenantId":"t","applicationId":"a"},
                "userId": "u",
                "role": "owner"
            },
            "conversation": {
                "provider": {"provider":"slack","installationId":"i","tenantId":"t","applicationId":"a"},
                "conversationId":"c",
                "threadId":"r",
                "externalShared":false
            },
            "actionSource":"ordinary-message",
            "action":{"kind":"message"},
            "contentDigest": Digest::of_text("empty")
        });
        assert!(ProviderInboundEnvelope::from_json(&value).is_err());
    }

    #[test]
    fn command_failure_requires_and_accepts_its_command_identity() {
        let provider = ProviderIdentity::slack(id("install-1"), id("team-1"), id("app-1"));
        let conversation = ProviderConversation::private(provider, id("channel-1"), id("root-1"));
        let failure = OutboundPresentation::Failure {
            text: BoundedText::new("Codex turn failed").unwrap(),
        };
        assert!(
            ProviderOutboundEnvelope::new(
                id("presentation-1"),
                id("job-1"),
                None,
                id("correlation-1"),
                conversation.clone(),
                failure.clone(),
                NotificationHint::Attention,
            )
            .is_err()
        );
        assert!(
            ProviderOutboundEnvelope::new(
                id("presentation-1"),
                id("job-1"),
                Some(id("command-1")),
                id("correlation-1"),
                conversation,
                failure,
                NotificationHint::Attention,
            )
            .is_ok()
        );
    }
}
