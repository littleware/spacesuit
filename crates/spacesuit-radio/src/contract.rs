use std::{collections::BTreeSet, fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{RadioError, RadioErrorCode};

pub const CONTRACT_VERSION: &str = "5.0.0";
pub(crate) const INTERNAL_LIFECYCLE_VERSION: &str = "spacesuit.radio-internal-lifecycle/v1";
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

/// Exact successor shared by the Hub key store and native replacement journal.
pub fn environment_credential_replacement_ref(previous: &RadioId) -> Result<RadioId, RadioError> {
    let digest = Digest::of_bytes(
        format!(
            "spacesuit.environment-credential-repair/v1\0{}",
            previous.as_str()
        )
        .as_bytes(),
    );
    RadioId::new(format!("environment-repair-{}", &digest.as_str()[7..]))
}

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
    pub provider_kind: RadioId,
    pub installation_id: RadioId,
    pub tenant_id: RadioId,
    pub application_id: RadioId,
}

impl ProviderIdentity {
    #[must_use]
    pub const fn new(
        provider_kind: RadioId,
        installation_id: RadioId,
        tenant_id: RadioId,
        application_id: RadioId,
    ) -> Self {
        Self {
            provider_kind,
            installation_id,
            tenant_id,
            application_id,
        }
    }
}

/// Provider coordinates supplied to adapters; local execution authority is absent.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderRoute {
    pub binding_id: RadioId,
    pub provider: ProviderIdentity,
    pub owner_user_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
}

/// Authenticated routing facts, resolved to a local target only by the Hub.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProviderRouteCandidate {
    pub provider: ProviderIdentity,
    pub owner_user_id: RadioId,
    pub conversation_id: RadioId,
    pub provider_thread_id: RadioId,
    pub is_new_root: bool,
}

impl ProviderRouteCandidate {
    #[must_use]
    pub fn matches(&self, route: &ProviderRoute) -> bool {
        self.provider == route.provider
            && self.owner_user_id == route.owner_user_id
            && self.conversation_id == route.conversation_id
            && self.provider_thread_id == route.provider_thread_id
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
    pub max_spool_bytes_per_attachment: u64,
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
        max_spool_bytes_per_attachment: MAX_SPOOL_BYTES_PER_BINDING,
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
            max_spool_bytes_per_attachment: u64,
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
            max_spool_bytes_per_attachment: values.max_spool_bytes_per_attachment,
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

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IngressTransport {
    OutboundSession,
    InboundHttps,
}

const PROVIDER_ACTIONS: [&str; 25] = [
    "message",
    "new-thread",
    "fork-thread",
    "status",
    "archive-thread",
    "delete-thread",
    "list-models",
    "set-model",
    "set-effort",
    "steer",
    "interrupt",
    "cancel",
    "inner-approval-response",
    "request-user-input-response",
    "home",
    "navigation",
    "settings",
    "new-task",
    "creation-progress",
    "notification-policy",
    "resume-thread",
    "stop-environment",
    "restart-environment",
    "delete-environment",
    "remote-pair",
];

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptedProviderCapabilities {
    contract_version: &'static str,
    pub provider: ProviderIdentity,
    pub ingress_transport: IngressTransport,
    actions: [&'static str; 25],
    interactive_components: &'static str,
    history_reconciliation: bool,
    attachments: bool,
    notifications: &'static str,
    pub limits: RadioV1Limits,
}

impl AcceptedProviderCapabilities {
    /// The complete current profile, used only after the adapter's probe succeeds.
    #[must_use]
    pub fn new(provider: ProviderIdentity, ingress_transport: IngressTransport) -> Self {
        Self {
            contract_version: CONTRACT_VERSION,
            provider,
            ingress_transport,
            actions: PROVIDER_ACTIONS,
            interactive_components: "hub-authored-signed-correlation",
            history_reconciliation: true,
            attachments: true,
            notifications: "provider-best-effort",
            limits: RadioV1Limits::ACCEPTED,
        }
    }

    pub fn revision(&self) -> Result<Digest, RadioError> {
        Digest::of_json(
            &serde_json::to_value(self)
                .map_err(|_| malformed("provider capabilities could not be serialized"))?,
        )
        .map_err(|_| malformed("provider capabilities could not be canonicalized"))
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase", deny_unknown_fields)]
        struct Values {
            contract_version: String,
            provider: ProviderIdentity,
            ingress_transport: IngressTransport,
            actions: Vec<String>,
            interactive_components: String,
            history_reconciliation: bool,
            attachments: bool,
            notifications: String,
            limits: RadioV1Limits,
        }
        let values: Values = serde_json::from_value(value.clone())
            .map_err(|_| malformed("provider capabilities are not typed correctly"))?;
        let accepted = Self::new(values.provider, values.ingress_transport);
        let actual_actions = values
            .actions
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>();
        if values.contract_version != CONTRACT_VERSION
            || actual_actions.len() != values.actions.len()
            || actual_actions != PROVIDER_ACTIONS.into_iter().collect()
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
    pub fn new(
        provider: ProviderIdentity,
        state: ProviderHealthState,
        observed_at: RadioTimestamp,
        retry_after_seconds: Option<u64>,
        watermark_digest: Option<Digest>,
    ) -> Result<Self, RadioError> {
        if retry_after_seconds == Some(0) {
            return Err(malformed("health retry delay must be positive"));
        }
        Ok(Self {
            contract_version: CONTRACT_VERSION,
            provider,
            state,
            observed_at,
            retry_after_seconds,
            watermark_digest,
        })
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
    #[cfg(test)]
    pub(crate) fn text_fixture() -> Self {
        Self {
            attachment_id: RadioId::new("fixture-file").unwrap(),
            owned_ref: OpaqueRef::new(format!(
                "radio-attachment-v1.{}.{}",
                "a".repeat(32),
                "b".repeat(32)
            ))
            .unwrap(),
            content_digest: Digest::of_text("test"),
            byte_length: 4,
            media_class: MediaClass::Text,
            display_name: "fixture.txt".into(),
            display_name_untrusted: true,
        }
    }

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

/// Versioned native choice semantics. Absence preserves existing saved records.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct QuestionChoiceDetails {
    #[serde(deserialize_with = "question_choice_version")]
    version: u8,
    pub allow_other: bool,
    pub option_descriptions: Vec<Option<BoundedText>>,
}

fn question_choice_version<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match u8::deserialize(deserializer)? {
        1 => Ok(1),
        _ => Err(serde::de::Error::custom(
            "unsupported question choice details version",
        )),
    }
}

impl QuestionChoiceDetails {
    pub fn new(allow_other: bool, option_descriptions: Vec<Option<BoundedText>>) -> Self {
        Self {
            version: 1,
            allow_other,
            option_descriptions,
        }
    }

    pub(crate) fn validate(
        &self,
        option_count: usize,
        single_choice: bool,
    ) -> Result<(), RadioError> {
        if self.version != 1
            || !(1..=20).contains(&option_count)
            || self.option_descriptions.len() != option_count
            || (self.allow_other && !single_choice)
        {
            return Err(malformed(
                "question choice details do not match its options and response mode",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProviderInteractiveQuestion {
    pub question_id: RadioId,
    pub text: BoundedText,
    pub response_mode: ProviderQuestionResponseMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<BoundedText>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice_details: Option<QuestionChoiceDetails>,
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
            choice_details: None,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn with_choice_details(
        mut self,
        details: Option<QuestionChoiceDetails>,
    ) -> Result<Self, RadioError> {
        self.choice_details = details;
        self.validate()?;
        Ok(self)
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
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
        if let Some(details) = &self.choice_details {
            details.validate(
                self.options.as_ref().map_or(0, Vec::len),
                self.response_mode == ProviderQuestionResponseMode::SingleChoice,
            )?;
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
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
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
    FollowUp,
    QueueMessage,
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
                if attachments.as_ref().is_some_and(Vec::is_empty) {
                    return Err(malformed(
                        "message attachment list must be nonempty when present",
                    ));
                }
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
    TextCommand,
    HubAuthoredInteraction,
    #[serde(rename = "authorized-lifecycle")]
    AuthorizedLifecycle,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interaction_correlation_ref: Option<OpaqueRef>,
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
        Self::new_correlated(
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
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_correlated(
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
        interaction_correlation_ref: Option<OpaqueRef>,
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
            interaction_correlation_ref,
        };
        envelope.validate()?;
        Ok(envelope)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        if value
            .get("contractVersion")
            .and_then(serde_json::Value::as_str)
            != Some(CONTRACT_VERSION)
        {
            return Err(malformed(
                "inbound envelope contract version is unsupported",
            ));
        }
        Self::from_stored_json(value)
    }

    pub(crate) fn from_stored_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let unchecked: UncheckedProviderInboundEnvelope = serde_json::from_value(value.clone())
            .map_err(|_| malformed("inbound envelope is not typed correctly"))?;
        if serde_json::to_value(&unchecked.action)
            .map_err(|_| malformed("action cannot be serialized"))?
            != value["action"]
        {
            return Err(malformed("action contains unknown or noncanonical fields"));
        }
        let version = match unchecked.contract_version.as_str() {
            CONTRACT_VERSION => CONTRACT_VERSION,
            INTERNAL_LIFECYCLE_VERSION => INTERNAL_LIFECYCLE_VERSION,
            _ => return Err(malformed("stored ingress version is unsupported")),
        };
        let envelope = Self {
            contract_version: version,
            job_id: unchecked.job_id,
            delivery_id: unchecked.delivery_id,
            message_id: unchecked.message_id,
            correlation_id: unchecked.correlation_id,
            received_at: unchecked.received_at,
            provider_timestamp: unchecked.provider_timestamp,
            principal: unchecked.principal,
            conversation: unchecked.conversation,
            action_source: unchecked.action_source,
            action: unchecked.action,
            interaction_correlation_ref: unchecked.interaction_correlation_ref,
            content_digest: unchecked.content_digest,
        };
        envelope.validate()?;
        if serde_json::to_value(&envelope)
            .map_err(|_| malformed("inbound record cannot be encoded"))?
            != *value
        {
            return Err(malformed("inbound record contains noncanonical fields"));
        }
        Ok(envelope)
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.contract_version == INTERNAL_LIFECYCLE_VERSION
            && self.action_source != ActionSource::AuthorizedLifecycle
        {
            return Err(malformed(
                "stored action source does not match its admission record",
            ));
        }
        if self.conversation.external_shared {
            return Err(malformed("shared provider conversations are unsupported"));
        }
        if self.principal.provider != self.conversation.provider {
            return Err(malformed("provider identity tuple is contradictory"));
        }
        self.action.validate()?;
        let action_ref = self.action.interaction_correlation_ref();
        if action_ref.is_some() && self.interaction_correlation_ref.is_some() {
            return Err(malformed("interaction correlation is specified twice"));
        }
        let correlated = action_ref.is_some() || self.interaction_correlation_ref.is_some();
        let source_matches = match self.action_source {
            ActionSource::OrdinaryMessage => {
                matches!(self.action, InboundAction::Message { .. }) && !correlated
            }
            ActionSource::TextCommand => self.action.attachments().is_empty() && !correlated,
            ActionSource::HubAuthoredInteraction => {
                !matches!(self.action, InboundAction::Message { .. }) && correlated
            }
            ActionSource::AuthorizedLifecycle => {
                self.contract_version == INTERNAL_LIFECYCLE_VERSION
                    && matches!(
                        self.action,
                        InboundAction::Interrupt {
                            interaction_correlation_ref: None
                        }
                    )
                    && !correlated
            }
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
    interaction_correlation_ref: Option<OpaqueRef>,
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
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum OutboundPresentation {
    ConversationMessage {
        message_id: RadioId,
        sequence: u64,
        role: ConversationRole,
        final_response: bool,
        text: BoundedText,
    },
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
    QuestionClosed {
        #[serde(rename = "providerMessageId")]
        provider_message_id: RadioId,
    },
    RequestUserInput {
        interaction_correlation_ref: OpaqueRef,
        questions: Vec<ProviderInteractiveQuestion>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConversationRole {
    User,
    Assistant,
}

impl OutboundPresentation {
    #[must_use]
    pub const fn requires_command_id(&self) -> bool {
        matches!(
            self,
            Self::ConversationMessage { .. }
                | Self::Progress { .. }
                | Self::Final { .. }
                | Self::Failure { .. }
                | Self::Status { .. }
                | Self::ModelCatalog { .. }
                | Self::ActiveTurn { .. }
                | Self::InnerApproval { .. }
                | Self::RequestUserInput { .. }
                | Self::QuestionClosed { .. }
        )
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::ConversationMessage {
                sequence,
                role,
                final_response,
                ..
            } if *sequence == 0 || (*role == ConversationRole::User && *final_response) => Err(
                malformed("conversation message has invalid sequence or speaker"),
            ),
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
                if attachments.is_empty() || attachments.len() > MAX_RESULT_FILES {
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
        if expected.content_digest != values.content_digest
            || serde_json::to_value(&expected)
                .map_err(|_| malformed("outbound record cannot be encoded"))?
                != *value
        {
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
pub(crate) fn schema_accepts(definition: &str, value: &serde_json::Value) -> bool {
    let mut schema: serde_json::Value = serde_json::from_str(include_str!(
        "../../../spec/system/interfaces/radio/schema.json"
    ))
    .unwrap();
    schema.as_object_mut().unwrap().remove("oneOf");
    schema["$ref"] = serde_json::json!(format!("#/$defs/{definition}"));
    jsonschema::validator_for(&schema).unwrap().is_valid(value)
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

    fn wire_action(action: InboundAction) -> ProviderInboundEnvelope {
        let source = if matches!(action, InboundAction::Message { .. }) {
            ActionSource::OrdinaryMessage
        } else if action.interaction_correlation_ref().is_some() {
            ActionSource::HubAuthoredInteraction
        } else {
            ActionSource::TextCommand
        };
        let provider =
            ProviderIdentity::new(id("test-provider"), id("install"), id("tenant"), id("app"));
        ProviderInboundEnvelope::new(
            id("job"),
            id("delivery"),
            id("message"),
            id("correlation"),
            RadioTimestamp::new("2026-09-10T00:00:00Z").unwrap(),
            RadioTimestamp::new("2026-09-10T00:00:00Z").unwrap(),
            RemotePrincipal::owner(provider.clone(), id("owner")),
            ProviderConversation::private(provider, id("channel"), id("thread")),
            source,
            action,
            Digest::of_text("synthetic message"),
        )
        .unwrap()
    }

    // TC-CON-RADIO-001: every production work shape agrees with the canonical v4 schema.
    #[test]
    fn provider_v4_work_serialization_and_decoding_conform_to_schema() {
        use super::{ApprovalDecision, OpaqueRef, QuestionAnswer};
        let token = OpaqueRef::new("synthetic-correlation").unwrap();
        let text = || BoundedText::new("synthetic content").unwrap();
        let actions = [
            InboundAction::message(Some(text()), vec![]).unwrap(),
            InboundAction::NewThread { text: text() },
            InboundAction::ForkThread,
            InboundAction::Status,
            InboundAction::ArchiveThread,
            InboundAction::DeleteThread,
            InboundAction::ListModels,
            InboundAction::SetModel {
                model_id: id("model"),
            },
            InboundAction::SetEffort { effort: id("high") },
            InboundAction::steer(text()),
            InboundAction::interactive_steer(text(), token.clone()),
            InboundAction::interrupt(),
            InboundAction::interactive_interrupt(token.clone()),
            InboundAction::cancel(id("queued")),
            InboundAction::InnerApprovalResponse {
                interaction_correlation_ref: token.clone(),
                decision: ApprovalDecision::Deny,
            },
            InboundAction::RequestUserInputResponse {
                interaction_correlation_ref: token.clone(),
                answers: vec![QuestionAnswer {
                    question_id: id("question"),
                    values: vec![text()],
                }],
            },
        ];
        for action in actions {
            let envelope = wire_action(action);
            let value = serde_json::to_value(&envelope).unwrap();
            assert!(
                super::schema_accepts("ProviderInboundEnvelope", &value),
                "{value}"
            );
            assert_eq!(
                ProviderInboundEnvelope::from_json(&value).unwrap(),
                envelope
            );
            let mut unknown = value.clone();
            unknown["action"]["unexpected"] = json!(true);
            assert!(!super::schema_accepts("ProviderInboundEnvelope", &unknown));
            assert!(ProviderInboundEnvelope::from_json(&unknown).is_err());
        }
        let mut static_control = serde_json::to_value(wire_action(InboundAction::Status)).unwrap();
        static_control["actionSource"] = json!("hub-authored-interaction");
        assert!(ProviderInboundEnvelope::from_json(&static_control).is_err());
        assert!(!super::schema_accepts(
            "ProviderInboundEnvelope",
            &static_control
        ));
        static_control["interactionCorrelationRef"] = json!(token);
        assert!(ProviderInboundEnvelope::from_json(&static_control).is_ok());
        assert!(super::schema_accepts(
            "ProviderInboundEnvelope",
            &static_control
        ));
    }

    // TC-CON-RADIO-001 / TC-SEC-RADIO-004: complete profiles never accept malformed duplicates.
    #[test]
    fn provider_v4_capabilities_bind_generic_identity_and_transport() {
        use super::{AcceptedProviderCapabilities, IngressTransport};
        let provider = wire_action(InboundAction::Status).principal.provider;
        for transport in [
            IngressTransport::OutboundSession,
            IngressTransport::InboundHttps,
        ] {
            let accepted = AcceptedProviderCapabilities::new(provider.clone(), transport);
            let value = serde_json::to_value(&accepted).unwrap();
            assert!(super::schema_accepts(
                "AcceptedProviderCapabilities",
                &value
            ));
            assert_eq!(
                AcceptedProviderCapabilities::from_json(&value).unwrap(),
                accepted
            );
            for invalid in [
                {
                    let mut v = value.clone();
                    v["actions"].as_array_mut().unwrap().push(json!("message"));
                    v
                },
                {
                    let mut v = value.clone();
                    v["actions"][0] = v["actions"][1].clone();
                    v
                },
                {
                    let mut v = value.clone();
                    v["limits"]["maxTextCharacters"] = json!(65537);
                    v
                },
                {
                    let mut v = value.clone();
                    v["contractVersion"] = json!("3.0.0");
                    v
                },
            ] {
                assert!(!super::schema_accepts(
                    "AcceptedProviderCapabilities",
                    &invalid
                ));
                assert!(AcceptedProviderCapabilities::from_json(&invalid).is_err());
            }
        }
    }

    // TC-CON-RADIO-001: private admitted work is never accepted on the provider wire.
    #[test]
    fn provider_v4_rejects_internal_lifecycle_admission_and_crossed_provenance() {
        let mut internal = wire_action(InboundAction::interrupt());
        internal.contract_version = super::INTERNAL_LIFECYCLE_VERSION;
        internal.action_source = super::ActionSource::AuthorizedLifecycle;
        let value = serde_json::to_value(internal).unwrap();
        assert!(ProviderInboundEnvelope::from_json(&value).is_err());
        assert!(!super::schema_accepts("ProviderInboundEnvelope", &value));
        let mut value = serde_json::to_value(wire_action(InboundAction::interactive_interrupt(
            super::OpaqueRef::new("synthetic-correlation").unwrap(),
        )))
        .unwrap();
        value["interactionCorrelationRef"] = json!("another-correlation");
        assert!(ProviderInboundEnvelope::from_json(&value).is_err());
        assert!(!super::schema_accepts("ProviderInboundEnvelope", &value));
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

    #[test]
    fn question_details_preserve_current_saved_envelopes_and_reject_unknown_versions() {
        use super::*;
        let question: ProviderInteractiveQuestion = serde_json::from_value(json!({
            "questionId":"color","text":"Choose a color","responseMode":"single-choice","options":["Cobalt","Amber"]
        })).unwrap();
        let envelope = ProviderOutboundEnvelope::new(
            id("presentation-1"),
            id("job-1"),
            Some(id("command-1")),
            id("correlation-1"),
            ProviderConversation::private(
                ProviderIdentity::slack(id("install-1"), id("team-1"), id("app-1")),
                id("channel-1"),
                id("thread-1"),
            ),
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: OpaqueRef::new("saved-question-correlation").unwrap(),
                questions: vec![question],
            },
            NotificationHint::Attention,
        )
        .unwrap();
        let saved = serde_json::to_vec(&envelope).unwrap();
        assert!(!String::from_utf8_lossy(&saved).contains("choiceDetails"));
        let restored =
            ProviderOutboundEnvelope::from_json(&serde_json::from_slice(&saved).unwrap()).unwrap();
        assert_eq!(serde_json::to_vec(&restored).unwrap(), saved);
        let mut value = serde_json::to_value(restored).unwrap();
        assert_eq!(
            Digest::of_json(&value).unwrap(),
            Digest::of_json(&serde_json::to_value(&envelope).unwrap()).unwrap()
        );
        value["presentation"]["questions"][0]["choiceDetails"] = json!({
            "version":1,"allowOther":true,"optionDescriptions":["Cool blue",null]
        });
        let rich = ProviderOutboundEnvelope::new(
            envelope.presentation_id,
            envelope.job_id,
            envelope.command_id,
            envelope.correlation_id,
            envelope.conversation,
            serde_json::from_value(value["presentation"].clone()).unwrap(),
            envelope.notification_hint,
        )
        .unwrap();
        value = serde_json::to_value(&rich).unwrap();
        let rich = ProviderOutboundEnvelope::from_json(&value).unwrap();
        assert_eq!(serde_json::to_value(&rich).unwrap(), value);
        let rich_value = value.clone();
        value["presentation"]["questions"][0]["choiceDetails"]["version"] = json!(2);
        assert!(ProviderOutboundEnvelope::from_json(&value).is_err());
        value = rich_value.clone();
        value["presentation"]["questions"][0]["choiceDetails"]["optionDescriptions"] =
            json!([null]);
        assert!(ProviderOutboundEnvelope::from_json(&value).is_err());
        value = rich_value;
        value["presentation"]["questions"][0]["responseMode"] = json!("multiple-choice");
        assert!(ProviderOutboundEnvelope::from_json(&value).is_err());
    }
    #[test]
    fn provider_v4_serializes_every_presentation_acknowledgement_receipt_and_health_state() {
        use super::*;
        let text = || BoundedText::new("Bounded owner-visible content").unwrap();
        let token = || OpaqueRef::new("synthetic-signed-correlation").unwrap();
        let provider = ProviderIdentity::new(
            id("synthetic-provider"),
            id("installation"),
            id("tenant"),
            id("application"),
        );
        let conversation =
            ProviderConversation::private(provider.clone(), id("conversation"), id("thread"));
        let timestamp = RadioTimestamp::new("2026-09-10T00:00:00Z").unwrap();
        let model = ProviderModelOption {
            model_id: id("model"),
            display_name: text(),
            efforts: vec![id("low"), id("high")],
            default_effort: Some(id("high")),
            service_tiers: vec![ProviderModelServiceTier {
                tier_id: id("fast"),
                name: text(),
                description: text(),
            }],
            default_service_tier: Some(id("fast")),
            is_default: true,
        };
        let questions = [
            ProviderQuestionResponseMode::SingleChoice,
            ProviderQuestionResponseMode::MultipleChoice,
            ProviderQuestionResponseMode::FreeText,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, mode)| {
            ProviderInteractiveQuestion::new(
                id(&format!("question-{i}")),
                text(),
                mode,
                (mode != ProviderQuestionResponseMode::FreeText).then(|| vec![text()]),
            )
            .unwrap()
        })
        .collect();
        let presentations = vec![
            OutboundPresentation::Receipt { text: text() },
            OutboundPresentation::Rejection { text: text() },
            OutboundPresentation::Progress { text: text() },
            OutboundPresentation::Final {
                text: text(),
                attachments: None,
            },
            OutboundPresentation::Failure { text: text() },
            OutboundPresentation::Status { text: text() },
            OutboundPresentation::ModelCatalog {
                text: text(),
                models: vec![model],
                selected_model_id: Some(id("model")),
            },
            OutboundPresentation::ActiveTurn {
                text: text(),
                steer_interaction_correlation_ref: token(),
                interrupt_interaction_correlation_ref: token(),
            },
            OutboundPresentation::InnerApproval {
                text: text(),
                interaction_correlation_ref: token(),
            },
            OutboundPresentation::RequestUserInput {
                interaction_correlation_ref: token(),
                questions,
            },
        ];
        for presentation in presentations {
            let command = presentation.requires_command_id().then(|| id("command"));
            let envelope = ProviderOutboundEnvelope::new(
                id("presentation"),
                id("job"),
                command.clone(),
                id("correlation"),
                conversation.clone(),
                presentation.clone(),
                NotificationHint::Normal,
            )
            .unwrap();
            let value = serde_json::to_value(&envelope).unwrap();
            assert!(
                schema_accepts("ProviderOutboundEnvelope", &value),
                "{value}"
            );
            assert_eq!(
                ProviderOutboundEnvelope::from_json(&value).unwrap(),
                envelope
            );
            assert!(
                ProviderOutboundEnvelope::new(
                    id("presentation"),
                    id("job"),
                    if command.is_some() {
                        None
                    } else {
                        Some(id("command"))
                    },
                    id("correlation"),
                    conversation.clone(),
                    presentation,
                    NotificationHint::Normal
                )
                .is_err()
            );
            for field in ["environmentId", "providerPayload"] {
                let mut crossed = value.clone();
                crossed["presentation"][field] = json!("untrusted");
                assert!(ProviderOutboundEnvelope::from_json(&crossed).is_err());
                assert!(!schema_accepts("ProviderOutboundEnvelope", &crossed));
            }
        }
        for disposition in [
            AcknowledgementDisposition::Persisted,
            AcknowledgementDisposition::Duplicate,
            AcknowledgementDisposition::PermanentlyRejected,
        ] {
            let ack = ProviderAcknowledgement::new(
                id("job"),
                id("delivery"),
                id("message"),
                Digest::of_text("immutable-ingress"),
                id("ingress"),
                timestamp.clone(),
                disposition,
            );
            let value = serde_json::to_value(ack).unwrap();
            assert!(schema_accepts("ProviderAcknowledgement", &value));
            assert!(value.get("commandId").is_none());
        }
        for state in [
            DeliveryState::DeliveryPending,
            DeliveryState::Delivered,
            DeliveryState::DeliveryFailed,
        ] {
            let receipt = ProviderDeliveryReceipt::new(
                id("presentation"),
                id("job"),
                None,
                state,
                Some(id("provider-message")),
                timestamp.clone(),
                Some(5),
            )
            .unwrap();
            assert!(schema_accepts(
                "ProviderDeliveryReceipt",
                &serde_json::to_value(receipt).unwrap()
            ));
        }
        for state in [
            ProviderHealthState::Disabled,
            ProviderHealthState::Connecting,
            ProviderHealthState::Online,
            ProviderHealthState::RateLimited,
            ProviderHealthState::Reconciling,
            ProviderHealthState::DegradedGap,
            ProviderHealthState::Unauthorized,
            ProviderHealthState::Offline,
        ] {
            let health = ProviderHealth::new(
                provider.clone(),
                state,
                timestamp.clone(),
                Some(5),
                Some(Digest::of_text("watermark")),
            )
            .unwrap();
            assert!(schema_accepts(
                "ProviderHealth",
                &serde_json::to_value(health).unwrap()
            ));
            assert!(
                ProviderHealth::new(provider.clone(), state, timestamp.clone(), Some(0), None)
                    .is_err()
            );
        }
    }
}
