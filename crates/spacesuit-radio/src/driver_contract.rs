use serde::{Deserialize, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{
    ApprovalDecision, BoundedText, MAX_AGGREGATE_ATTACHMENT_BYTES, MAX_ATTACHMENT_BYTES,
    MAX_ATTACHMENTS, MediaClass, OpaqueRef, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
};

pub const DRIVER_CONTRACT_VERSION: &str = "3.0.0";
const G1R_RUNTIME_VERSION: &str = "0.149.0";
const G1R_LINUX_AMD64_RUNTIME_DIGEST: &str =
    "sha256:bbc3341e44c9ead340ed9570c17be936e37870f570751a941699ffd04d672827";
// SHA-256 over the sorted relative-name/NUL/raw-bytes/NUL sequence emitted by
// `codex app-server generate-json-schema --experimental` for rust-v0.149.0.
const G1R_APP_SERVER_SCHEMA_DIGEST: &str =
    "sha256:d17565ce353243d1eecdc94dc1c7528f21d4177355bd695797f85943a1453941";

fn invalid(code: RadioErrorCode, message: &'static str) -> RadioError {
    RadioError::new(code, false, message)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RequestUserInputCapability {
    G1rAccepted,
    UnsupportedFailVisible,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum DriverArchitecture {
    #[serde(rename = "linux/amd64")]
    LinuxAmd64,
    #[serde(rename = "linux/arm64")]
    LinuxArm64,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptedAppServerTransports {
    radio_only: RadioOnlyTransport,
    remote_enabled: RemoteEnabledTransport,
}

impl Default for AcceptedAppServerTransports {
    fn default() -> Self {
        Self {
            radio_only: RadioOnlyTransport,
            remote_enabled: RemoteEnabledTransport,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RadioOnlyTransport;

impl Serialize for RadioOnlyTransport {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("stdio-no-listener")
    }
}

impl<'de> Deserialize<'de> for RadioOnlyTransport {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match String::deserialize(deserializer)?.as_str() {
            "stdio-no-listener" => Ok(Self),
            _ => Err(serde::de::Error::custom(
                "unsupported Radio-only app-server transport",
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RemoteEnabledTransport;

impl Serialize for RemoteEnabledTransport {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("authenticated-host-loopback-websocket")
    }
}

impl<'de> Deserialize<'de> for RemoteEnabledTransport {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match String::deserialize(deserializer)?.as_str() {
            "authenticated-host-loopback-websocket" => Ok(Self),
            _ => Err(serde::de::Error::custom(
                "unsupported Remote app-server transport",
            )),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptedDriverCapabilities {
    pub start: bool,
    pub resume: bool,
    pub steer: bool,
    pub interrupt: bool,
    pub attachments: bool,
    pub progress: bool,
    pub final_result: bool,
    pub inner_approvals: InnerApprovalCapability,
    pub request_user_input: RequestUserInputCapability,
    pub same_thread: bool,
    pub observer_projection: bool,
    pub quiescent_handoff: bool,
}

impl AcceptedDriverCapabilities {
    #[must_use]
    pub const fn accepted(request_user_input: RequestUserInputCapability) -> Self {
        Self {
            start: true,
            resume: true,
            steer: true,
            interrupt: true,
            attachments: true,
            progress: true,
            final_result: true,
            inner_approvals: InnerApprovalCapability::NativeWithinFrozenPlan,
            request_user_input,
            same_thread: true,
            observer_projection: true,
            quiescent_handoff: true,
        }
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.start
            && self.resume
            && self.steer
            && self.interrupt
            && self.attachments
            && self.progress
            && self.final_result
            && self.same_thread
            && self.observer_projection
            && self.quiescent_handoff
        {
            Ok(())
        } else {
            Err(invalid(
                RadioErrorCode::DriverIncompatible,
                "driver capability tuple is incomplete",
            ))
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InnerApprovalCapability {
    NativeWithinFrozenPlan,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AcceptedDriverCompatibility {
    contract_version: DriverContractVersion,
    driver_kind: OfficialCodexAppServer,
    client_implementation: NativeRust,
    client_location: TrustedHostController,
    pub runtime_version: String,
    pub runtime_digest: Digest,
    pub app_server_schema_digest: Digest,
    pub architecture: DriverArchitecture,
    pub scenario_corpus_digest: Digest,
    pub transports: AcceptedAppServerTransports,
    pub capabilities: AcceptedDriverCapabilities,
    pub accepted_at: RadioTimestamp,
}

impl AcceptedDriverCompatibility {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        runtime_version: impl Into<String>,
        runtime_digest: Digest,
        app_server_schema_digest: Digest,
        architecture: DriverArchitecture,
        scenario_corpus_digest: Digest,
        request_user_input: RequestUserInputCapability,
        accepted_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        let value = Self {
            contract_version: DriverContractVersion,
            driver_kind: OfficialCodexAppServer,
            client_implementation: NativeRust,
            client_location: TrustedHostController,
            runtime_version: runtime_version.into(),
            runtime_digest,
            app_server_schema_digest,
            architecture,
            scenario_corpus_digest,
            transports: AcceptedAppServerTransports::default(),
            capabilities: AcceptedDriverCapabilities::accepted(request_user_input),
            accepted_at,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let compatibility: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverIncompatible,
                "driver compatibility record is malformed",
            )
        })?;
        compatibility.validate()?;
        Ok(compatibility)
    }

    pub fn digest(&self) -> Result<Digest, RadioError> {
        let value = serde_json::to_value(self).map_err(|_| {
            invalid(
                RadioErrorCode::DriverIncompatible,
                "driver compatibility record cannot be canonicalized",
            )
        })?;
        Digest::of_json(&value).map_err(|_| {
            invalid(
                RadioErrorCode::DriverIncompatible,
                "driver compatibility record cannot be canonicalized",
            )
        })
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.runtime_version.is_empty() || self.runtime_version.len() > 128 {
            return Err(invalid(
                RadioErrorCode::DriverIncompatible,
                "driver runtime version is outside its bound",
            ));
        }
        self.capabilities.validate()
    }

    #[must_use]
    pub const fn request_user_input_capability(&self) -> RequestUserInputCapability {
        self.capabilities.request_user_input
    }
}

/// Materialize the exact accepted WP-019/G1R direct-control tuple.
///
/// The first accepted live cell is Linux amd64. Other architectures fail
/// closed until their exact official runtime tuple is qualified.
pub fn accepted_g1r_compatibility(
    runtime_version: &str,
    runtime_digest: &Digest,
    architecture: DriverArchitecture,
) -> Result<AcceptedDriverCompatibility, RadioError> {
    if runtime_version != G1R_RUNTIME_VERSION
        || architecture != DriverArchitecture::LinuxAmd64
        || runtime_digest.as_str() != G1R_LINUX_AMD64_RUNTIME_DIGEST
    {
        return Err(invalid(
            RadioErrorCode::DriverIncompatible,
            "runtime does not match the accepted WP-019/G1R tuple",
        ));
    }
    let schema_digest =
        Digest::try_from(G1R_APP_SERVER_SCHEMA_DIGEST.to_owned()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverIncompatible,
                "accepted app-server schema digest is invalid",
            )
        })?;
    let scenario_corpus_digest = Digest::of_json(&serde_json::json!({
        "version": "spacesuit.wp019-g1r-scenarios/v1",
        "scenarios": [
            "initialize",
            "new-thread",
            "resume-same-thread",
            "steer-active-turn",
            "interrupt-active-turn",
            "sequential-cli-radio-desktop-handoff",
            "radio-only-no-listener",
            "windows-linux-path-metadata"
        ]
    }))
    .map_err(|_| {
        invalid(
            RadioErrorCode::DriverIncompatible,
            "accepted scenario corpus could not be canonicalized",
        )
    })?;
    AcceptedDriverCompatibility::new(
        runtime_version,
        runtime_digest.clone(),
        schema_digest,
        architecture,
        scenario_corpus_digest,
        RequestUserInputCapability::UnsupportedFailVisible,
        RadioTimestamp::new("2026-08-23T00:00:00Z")?,
    )
}

macro_rules! fixed_string {
    ($name:ident, $value:literal) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        struct $name;

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: serde::Serializer,
            {
                serializer.serialize_str($value)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                match String::deserialize(deserializer)?.as_str() {
                    $value => Ok(Self),
                    _ => Err(serde::de::Error::custom(concat!(
                        "expected fixed value ",
                        $value
                    ))),
                }
            }
        }
    };
}

fixed_string!(DriverContractVersion, "3.0.0");
fixed_string!(OfficialCodexAppServer, "official-codex-app-server");
fixed_string!(NativeRust, "native-rust");
fixed_string!(TrustedHostController, "trusted-host-controller");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverControllerOwner {
    Radio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverControllerPhase {
    Controlling,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverControllerLease {
    pub lease_id: RadioId,
    pub fencing_token: u64,
    pub owner: DriverControllerOwner,
    pub phase: DriverControllerPhase,
    pub remote_tui_connected: bool,
    pub desktop_connected: bool,
}

impl DriverControllerLease {
    pub fn radio(lease_id: RadioId, fencing_token: u64) -> Result<Self, RadioError> {
        if fencing_token == 0 {
            return Err(invalid(
                RadioErrorCode::DriverHandoff,
                "driver fencing token must be positive",
            ));
        }
        Ok(Self {
            lease_id,
            fencing_token,
            owner: DriverControllerOwner::Radio,
            phase: DriverControllerPhase::Controlling,
            remote_tui_connected: false,
            desktop_connected: false,
        })
    }

    pub(crate) fn validate(&self) -> Result<(), RadioError> {
        if self.fencing_token == 0 || self.remote_tui_connected || self.desktop_connected {
            Err(invalid(
                RadioErrorCode::DriverHandoff,
                "Radio does not hold an exclusive controlling lease",
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewDriverThreadBinding {
    contract_version: DriverContractVersion,
    pub binding_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub primary_container_id: RadioId,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
    pub controller_lease: DriverControllerLease,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExistingDriverThreadBinding {
    contract_version: DriverContractVersion,
    pub binding_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub primary_container_id: RadioId,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
    pub thread_ref: OpaqueRef,
    pub thread_generation: u64,
    pub controller_lease: DriverControllerLease,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum DriverThreadBinding {
    New(NewDriverThreadBinding),
    Existing(ExistingDriverThreadBinding),
}

impl NewDriverThreadBinding {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        binding_id: RadioId,
        project_id: RadioId,
        environment_id: RadioId,
        primary_container_id: RadioId,
        app_server_instance_id: RadioId,
        app_server_process_generation: u64,
        plan_fingerprint: Digest,
        driver_compatibility_digest: Digest,
        controller_lease: DriverControllerLease,
    ) -> Result<Self, RadioError> {
        if app_server_process_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverSession,
                "app-server process generation must be positive",
            ));
        }
        controller_lease.validate()?;
        Ok(Self {
            contract_version: DriverContractVersion,
            binding_id,
            project_id,
            environment_id,
            primary_container_id,
            app_server_instance_id,
            app_server_process_generation,
            plan_fingerprint,
            driver_compatibility_digest,
            controller_lease,
        })
    }
}

impl ExistingDriverThreadBinding {
    pub fn from_new(
        binding: NewDriverThreadBinding,
        thread_ref: OpaqueRef,
        thread_generation: u64,
    ) -> Result<Self, RadioError> {
        if thread_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "existing thread generation must be positive",
            ));
        }
        Ok(Self {
            contract_version: DriverContractVersion,
            binding_id: binding.binding_id,
            project_id: binding.project_id,
            environment_id: binding.environment_id,
            primary_container_id: binding.primary_container_id,
            app_server_instance_id: binding.app_server_instance_id,
            app_server_process_generation: binding.app_server_process_generation,
            plan_fingerprint: binding.plan_fingerprint,
            driver_compatibility_digest: binding.driver_compatibility_digest,
            thread_ref,
            thread_generation,
            controller_lease: binding.controller_lease,
        })
    }
}

impl DriverThreadBinding {
    #[must_use]
    pub const fn app_server_process_generation(&self) -> u64 {
        match self {
            Self::New(value) => value.app_server_process_generation,
            Self::Existing(value) => value.app_server_process_generation,
        }
    }

    #[must_use]
    pub fn app_server_instance_id(&self) -> &RadioId {
        match self {
            Self::New(value) => &value.app_server_instance_id,
            Self::Existing(value) => &value.app_server_instance_id,
        }
    }

    #[must_use]
    pub fn environment_id(&self) -> &RadioId {
        match self {
            Self::New(value) => &value.environment_id,
            Self::Existing(value) => &value.environment_id,
        }
    }

    #[must_use]
    pub fn primary_container_id(&self) -> &RadioId {
        match self {
            Self::New(value) => &value.primary_container_id,
            Self::Existing(value) => &value.primary_container_id,
        }
    }

    #[must_use]
    pub fn compatibility_digest(&self) -> &Digest {
        match self {
            Self::New(value) => &value.driver_compatibility_digest,
            Self::Existing(value) => &value.driver_compatibility_digest,
        }
    }

    #[must_use]
    pub fn controller_lease(&self) -> &DriverControllerLease {
        match self {
            Self::New(value) => &value.controller_lease,
            Self::Existing(value) => &value.controller_lease,
        }
    }

    #[must_use]
    pub const fn thread_generation(&self) -> u64 {
        match self {
            Self::New(_) => 0,
            Self::Existing(value) => value.thread_generation,
        }
    }

    #[must_use]
    pub fn thread_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::New(_) => None,
            Self::Existing(value) => Some(&value.thread_ref),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TurnTarget {
    pub turn_ref: OpaqueRef,
    pub turn_generation: u64,
}

impl TurnTarget {
    pub fn new(turn_ref: OpaqueRef, turn_generation: u64) -> Result<Self, RadioError> {
        if turn_generation == 0 {
            return Err(invalid(
                RadioErrorCode::StaleTurn,
                "turn generation must be positive",
            ));
        }
        Ok(Self {
            turn_ref,
            turn_generation,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverAttachmentInput {
    pub attachment_id: RadioId,
    pub owned_ref: OpaqueRef,
    pub content_digest: Digest,
    pub byte_length: u64,
    pub media_class: MediaClass,
    pub display_name: String,
    pub display_name_untrusted: bool,
}

impl DriverAttachmentInput {
    fn validate_set(values: &[Self]) -> Result<(), RadioError> {
        if values.len() > MAX_ATTACHMENTS {
            return Err(invalid(
                RadioErrorCode::DriverAuthority,
                "driver attachment count exceeds its bound",
            ));
        }
        let mut aggregate = 0_u64;
        for value in values {
            if value.byte_length > MAX_ATTACHMENT_BYTES
                || !(1..=255).contains(&value.display_name.chars().count())
                || !value.display_name_untrusted
            {
                return Err(invalid(
                    RadioErrorCode::DriverAuthority,
                    "driver attachment descriptor is outside its bound",
                ));
            }
            aggregate = aggregate.checked_add(value.byte_length).ok_or_else(|| {
                invalid(
                    RadioErrorCode::DriverAuthority,
                    "driver attachment aggregate overflowed",
                )
            })?;
        }
        if aggregate > MAX_AGGREGATE_ATTACHMENT_BYTES {
            return Err(invalid(
                RadioErrorCode::DriverAuthority,
                "driver attachment aggregate exceeds its bound",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverQuestionAnswer {
    pub question_id: RadioId,
    pub values: Vec<BoundedText>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DriverCommand {
    StartTurn {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<BoundedText>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<DriverAttachmentInput>,
    },
    ResumeTurn {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<BoundedText>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<DriverAttachmentInput>,
    },
    SteerTurn {
        target: TurnTarget,
        text: BoundedText,
    },
    InterruptTurn {
        target: TurnTarget,
    },
    ResolveInnerApproval {
        target: TurnTarget,
        request_ref: OpaqueRef,
        decision: ApprovalDecision,
    },
    ResolveRequestUserInput {
        target: TurnTarget,
        request_ref: OpaqueRef,
        answers: Vec<DriverQuestionAnswer>,
    },
}

impl DriverCommand {
    pub fn start(
        text: Option<BoundedText>,
        attachments: Vec<DriverAttachmentInput>,
    ) -> Result<Self, RadioError> {
        let value = Self::StartTurn { text, attachments };
        value.validate()?;
        Ok(value)
    }

    pub fn resume(
        text: Option<BoundedText>,
        attachments: Vec<DriverAttachmentInput>,
    ) -> Result<Self, RadioError> {
        let value = Self::ResumeTurn { text, attachments };
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::StartTurn { text, attachments } | Self::ResumeTurn { text, attachments } => {
                if text.is_none() && attachments.is_empty() {
                    return Err(invalid(
                        RadioErrorCode::DriverSession,
                        "driver turn requires text or attachments",
                    ));
                }
                DriverAttachmentInput::validate_set(attachments)
            }
            Self::ResolveRequestUserInput { answers, .. } => {
                if !(1..=32).contains(&answers.len())
                    || answers
                        .iter()
                        .any(|answer| !(1..=10).contains(&answer.values.len()))
                {
                    return Err(invalid(
                        RadioErrorCode::DriverAuthority,
                        "driver question answers are outside their bound",
                    ));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    #[must_use]
    pub fn target(&self) -> Option<&TurnTarget> {
        match self {
            Self::SteerTurn { target, .. }
            | Self::InterruptTurn { target }
            | Self::ResolveInnerApproval { target, .. }
            | Self::ResolveRequestUserInput { target, .. } => Some(target),
            Self::StartTurn { .. } | Self::ResumeTurn { .. } => None,
        }
    }

    #[must_use]
    pub fn turn_input(&self) -> Option<(Option<&BoundedText>, &[DriverAttachmentInput])> {
        match self {
            Self::StartTurn { text, attachments } | Self::ResumeTurn { text, attachments } => {
                Some((text.as_ref(), attachments))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverCommandEnvelope {
    contract_version: DriverContractVersion,
    pub command_id: RadioId,
    pub idempotency_key: RadioId,
    pub expected_thread_generation: u64,
    pub sequence: u64,
    pub binding: DriverThreadBinding,
    pub command: DriverCommand,
    pub content_digest: Digest,
}

impl DriverCommandEnvelope {
    pub fn new(
        command_id: RadioId,
        idempotency_key: RadioId,
        sequence: u64,
        binding: DriverThreadBinding,
        command: DriverCommand,
    ) -> Result<Self, RadioError> {
        command.validate()?;
        let expected_thread_generation = binding.thread_generation();
        let start = matches!(command, DriverCommand::StartTurn { .. });
        if start != matches!(binding, DriverThreadBinding::New(_))
            || (!start && matches!(binding, DriverThreadBinding::New(_)))
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver command and thread binding disagree",
            ));
        }
        let content_digest = Digest::of_json(&serde_json::json!({
            "commandId": &command_id,
            "idempotencyKey": &idempotency_key,
            "expectedThreadGeneration": expected_thread_generation,
            "sequence": sequence,
            "binding": &binding,
            "command": &command,
        }))
        .map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "driver command could not be canonicalized",
            )
        })?;
        Ok(Self {
            contract_version: DriverContractVersion,
            command_id,
            idempotency_key,
            expected_thread_generation,
            sequence,
            binding,
            command,
            content_digest,
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let decoded: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "driver command envelope is malformed",
            )
        })?;
        let rebuilt = Self::new(
            decoded.command_id.clone(),
            decoded.idempotency_key.clone(),
            decoded.sequence,
            decoded.binding.clone(),
            decoded.command.clone(),
        )?;
        if rebuilt.content_digest != decoded.content_digest {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver command content digest does not match",
            ));
        }
        Ok(decoded)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverControlState {
    Applied,
    Refused,
    Stale,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverServerRequestState {
    Applied,
    Denied,
    Stale,
    Unsupported,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverTerminalOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum DriverTerminalErrorCode {
    #[serde(rename = "RAD_DRIVER_SESSION")]
    Session,
    #[serde(rename = "RAD_DRIVER_UNSUPPORTED")]
    Unsupported,
    #[serde(rename = "RAD_DRIVER_AUTHORITY")]
    Authority,
    #[serde(rename = "RAD_DRIVER_TERMINAL")]
    Terminal,
    #[serde(rename = "RAD_DRIVER_ENFORCEMENT")]
    Enforcement,
    #[serde(rename = "RAD_DRIVER_HANDOFF")]
    Handoff,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuestionResponseMode {
    SingleChoice,
    MultipleChoice,
    FreeText,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InteractiveQuestion {
    pub question_id: RadioId,
    pub text: BoundedText,
    pub response_mode: QuestionResponseMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<BoundedText>,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum DriverEvent {
    Accepted {
        turn: TurnTarget,
    },
    Progress {
        target: TurnTarget,
        text: BoundedText,
    },
    InnerApprovalRequest {
        target: TurnTarget,
        request_ref: OpaqueRef,
        text: BoundedText,
    },
    RequestUserInput {
        target: TurnTarget,
        request_ref: OpaqueRef,
        questions: Vec<InteractiveQuestion>,
    },
    ControlResult {
        target: TurnTarget,
        state: DriverControlState,
    },
    ServerRequestResult {
        target: TurnTarget,
        request_ref: OpaqueRef,
        state: DriverServerRequestState,
    },
    Terminal {
        target: TurnTarget,
        outcome: DriverTerminalOutcome,
        text: BoundedText,
        #[serde(skip_serializing_if = "Option::is_none")]
        error_code: Option<DriverTerminalErrorCode>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverEventEnvelope {
    contract_version: DriverContractVersion,
    pub command_id: RadioId,
    pub sequence: u64,
    pub thread_ref: OpaqueRef,
    pub thread_generation: u64,
    pub event: DriverEvent,
    pub content_digest: Digest,
    pub observed_at: RadioTimestamp,
}

impl DriverEventEnvelope {
    pub fn new(
        command_id: RadioId,
        sequence: u64,
        thread_ref: OpaqueRef,
        thread_generation: u64,
        event: DriverEvent,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        if thread_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event thread generation must be positive",
            ));
        }
        if let DriverEvent::Terminal {
            outcome,
            error_code,
            ..
        } = &event
            && ((*outcome == DriverTerminalOutcome::Failed) != error_code.is_some())
        {
            return Err(invalid(
                RadioErrorCode::DriverTerminal,
                "driver terminal error code does not match outcome",
            ));
        }
        let content_digest = Digest::of_json(&serde_json::json!({
            "commandId": &command_id,
            "sequence": sequence,
            "threadRef": &thread_ref,
            "threadGeneration": thread_generation,
            "event": &event,
            "observedAt": &observed_at,
        }))
        .map_err(|_| {
            invalid(
                RadioErrorCode::DriverTerminal,
                "driver event could not be canonicalized",
            )
        })?;
        Ok(Self {
            contract_version: DriverContractVersion,
            command_id,
            sequence,
            thread_ref,
            thread_generation,
            event,
            content_digest,
            observed_at,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum DriverPreflightErrorCode {
    #[serde(rename = "RAD_DRIVER_INCOMPATIBLE")]
    Incompatible,
    #[serde(rename = "RAD_DRIVER_SESSION")]
    Session,
    #[serde(rename = "RAD_DRIVER_UNSUPPORTED")]
    Unsupported,
    #[serde(rename = "RAD_DRIVER_AUTHORITY")]
    Authority,
    #[serde(rename = "RAD_DRIVER_CONFLICT")]
    Conflict,
    #[serde(rename = "RAD_DRIVER_ENFORCEMENT")]
    Enforcement,
    #[serde(rename = "RAD_DRIVER_HANDOFF")]
    Handoff,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverPreflightRejection {
    contract_version: DriverContractVersion,
    pub command_id: RadioId,
    pub error_code: DriverPreflightErrorCode,
    pub text: BoundedText,
    pub content_digest: Digest,
    pub observed_at: RadioTimestamp,
}

impl DriverPreflightRejection {
    pub fn new(
        command_id: RadioId,
        error_code: DriverPreflightErrorCode,
        text: BoundedText,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        let content_digest = Digest::of_json(&serde_json::json!({
            "commandId": &command_id,
            "errorCode": error_code,
            "text": &text,
            "observedAt": &observed_at,
        }))
        .map_err(|_| {
            invalid(
                RadioErrorCode::DriverTerminal,
                "driver rejection could not be canonicalized",
            )
        })?;
        Ok(Self {
            contract_version: DriverContractVersion,
            command_id,
            error_code,
            text,
            content_digest,
            observed_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::configuration::Digest;

    use super::{
        AcceptedDriverCompatibility, DriverArchitecture, DriverCommand, DriverCommandEnvelope,
        DriverControllerLease, DriverThreadBinding, NewDriverThreadBinding,
        RequestUserInputCapability, accepted_g1r_compatibility,
    };
    use crate::{BoundedText, RadioErrorCode, RadioId, RadioTimestamp};

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn digest(seed: &str) -> Digest {
        Digest::of_json(&json!(seed)).unwrap()
    }

    fn compatibility() -> AcceptedDriverCompatibility {
        AcceptedDriverCompatibility::new(
            "0.149.0",
            digest("runtime"),
            digest("schema"),
            DriverArchitecture::LinuxAmd64,
            digest("corpus"),
            RequestUserInputCapability::UnsupportedFailVisible,
            RadioTimestamp::new("2026-08-23T18:00:00Z").unwrap(),
        )
        .unwrap()
    }

    fn binding() -> NewDriverThreadBinding {
        let compatibility = compatibility();
        NewDriverThreadBinding::new(
            id("binding-1"),
            id("project-1"),
            id("environment-1"),
            id("container-1"),
            id("app-server-1"),
            1,
            digest("plan"),
            compatibility.digest().unwrap(),
            DriverControllerLease::radio(id("lease-1"), 1).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn compatibility_rejects_missing_required_capability() {
        let value = serde_json::to_value(compatibility()).unwrap();
        let mut changed = value;
        changed["capabilities"]["steer"] = json!(false);
        assert_eq!(
            AcceptedDriverCompatibility::from_json(&changed)
                .unwrap_err()
                .code,
            RadioErrorCode::DriverIncompatible
        );
    }

    #[test]
    fn accepted_g1r_tuple_is_exact_and_request_user_input_remains_deferred() {
        let runtime = Digest::try_from(
            "sha256:bbc3341e44c9ead340ed9570c17be936e37870f570751a941699ffd04d672827".to_owned(),
        )
        .unwrap();
        let accepted =
            accepted_g1r_compatibility("0.149.0", &runtime, DriverArchitecture::LinuxAmd64)
                .unwrap();
        assert_eq!(
            accepted.request_user_input_capability(),
            RequestUserInputCapability::UnsupportedFailVisible
        );
        assert!(
            accepted_g1r_compatibility("0.149.0", &runtime, DriverArchitecture::LinuxArm64)
                .is_err()
        );
    }

    #[test]
    fn start_requires_new_binding_and_digest_is_verified() {
        let command =
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap();
        let envelope = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            0,
            DriverThreadBinding::New(binding()),
            command,
        )
        .unwrap();
        let mut value = serde_json::to_value(envelope).unwrap();
        value["sequence"] = json!(1);
        assert_eq!(
            DriverCommandEnvelope::from_json(&value).unwrap_err().code,
            RadioErrorCode::DriverConflict
        );
    }
}
