use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use spacesuit_core::configuration::Digest;

use crate::{
    ApprovalDecision, BoundedText, MAX_AGGREGATE_ATTACHMENT_BYTES, MAX_ATTACHMENT_BYTES,
    MAX_ATTACHMENTS, MediaClass, OpaqueRef, RadioError, RadioErrorCode, RadioId, RadioTimestamp,
};

pub const DRIVER_CONTRACT_VERSION: &str = "4.0.0";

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
    radio_only: EnvironmentSessionTransport,
    remote_enabled: RemoteEnabledTransport,
}

impl Default for AcceptedAppServerTransports {
    fn default() -> Self {
        Self {
            radio_only: EnvironmentSessionTransport,
            remote_enabled: RemoteEnabledTransport,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct EnvironmentSessionTransport;

impl Serialize for EnvironmentSessionTransport {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str("authenticated-environment-session")
    }
}

impl<'de> Deserialize<'de> for EnvironmentSessionTransport {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        match String::deserialize(deserializer)?.as_str() {
            "authenticated-environment-session" => Ok(Self),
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
    pub fork: bool,
    pub list_threads: bool,
    pub read_thread: bool,
    pub reconcile_thread: bool,
    pub archive_thread: bool,
    pub delete_thread: bool,
    pub status: bool,
    pub model_catalog: bool,
    pub set_model: bool,
    pub set_effort: bool,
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
            fork: true,
            list_threads: true,
            read_thread: true,
            reconcile_thread: true,
            archive_thread: true,
            delete_thread: true,
            status: true,
            model_catalog: true,
            set_model: true,
            set_effort: true,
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
            && self.fork
            && self.list_threads
            && self.read_thread
            && self.reconcile_thread
            && self.archive_thread
            && self.delete_thread
            && self.status
            && self.model_catalog
            && self.set_model
            && self.set_effort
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
    client_location: InstallationRadioHub,
    pub runtime_version: String,
    pub runtime_digest: Digest,
    pub architecture: DriverArchitecture,
    pub transports: AcceptedAppServerTransports,
    pub capabilities: AcceptedDriverCapabilities,
}

impl AcceptedDriverCompatibility {
    pub fn new(
        runtime_version: impl Into<String>,
        runtime_digest: Digest,
        architecture: DriverArchitecture,
        request_user_input: RequestUserInputCapability,
    ) -> Result<Self, RadioError> {
        let value = Self {
            contract_version: DriverContractVersion,
            driver_kind: OfficialCodexAppServer,
            client_implementation: NativeRust,
            client_location: InstallationRadioHub,
            runtime_version: runtime_version.into(),
            runtime_digest,
            architecture,
            transports: AcceptedAppServerTransports::default(),
            capabilities: AcceptedDriverCapabilities::accepted(request_user_input),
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
        if self.runtime_version.is_empty() || self.runtime_version.chars().count() > 128 {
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

/// Materialize compatibility from the image's validated behavior contract.
/// Runtime release and immutable image identity are recorded for diagnostics
/// and session binding; neither is an exact-version allowlist.
pub fn accepted_driver_compatibility(
    runtime_version: &str,
    runtime_digest: &Digest,
    architecture: DriverArchitecture,
) -> Result<AcceptedDriverCompatibility, RadioError> {
    AcceptedDriverCompatibility::new(
        runtime_version,
        runtime_digest.clone(),
        architecture,
        RequestUserInputCapability::UnsupportedFailVisible,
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

fixed_string!(DriverContractVersion, "4.0.0");
fixed_string!(OfficialCodexAppServer, "official-codex-app-server");
fixed_string!(NativeRust, "native-rust");
fixed_string!(InstallationRadioHub, "installation-radio-hub");

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriterOwner {
    None,
    RemoteTui,
    Desktop,
    Radio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriterPhase {
    Controlling,
    Quiescing,
    Quiescent,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriterLease {
    pub lease_id: RadioId,
    pub fencing_token: u64,
    pub owner: WriterOwner,
    pub phase: WriterPhase,
    pub remote_tui_connected: bool,
    pub desktop_connected: bool,
}

impl WriterLease {
    pub fn radio(lease_id: RadioId, fencing_token: u64) -> Result<Self, RadioError> {
        let lease = Self {
            lease_id,
            fencing_token,
            owner: WriterOwner::Radio,
            phase: WriterPhase::Controlling,
            remote_tui_connected: false,
            desktop_connected: false,
        };
        lease.validate_radio()?;
        Ok(lease)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let lease: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverHandoff,
                "writer lease record is malformed",
            )
        })?;
        lease.validate()?;
        Ok(lease)
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.fencing_token == 0 {
            Err(invalid(
                RadioErrorCode::DriverHandoff,
                "writer fencing token must be positive",
            ))
        } else {
            Ok(())
        }
    }

    fn validate_radio(&self) -> Result<(), RadioError> {
        self.validate()?;
        if self.owner != WriterOwner::Radio
            || self.phase != WriterPhase::Controlling
            || self.remote_tui_connected
            || self.desktop_connected
        {
            Err(invalid(
                RadioErrorCode::DriverHandoff,
                "Radio does not hold the exclusive controlling writer lease",
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverRouteBinding {
    contract_version: DriverContractVersion,
    pub driver_route_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub agent_session_connection_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
}

/// Stable route facts available before an authenticated environment-session
/// connection assigns its fresh connection generation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PendingDriverRouteBinding {
    pub driver_route_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
}

impl PendingDriverRouteBinding {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        driver_route_id: RadioId,
        project_id: RadioId,
        environment_id: RadioId,
        environment_generation: u64,
        agent_session_id: RadioId,
        app_server_instance_id: RadioId,
        app_server_process_generation: u64,
        plan_fingerprint: Digest,
        driver_compatibility_digest: Digest,
    ) -> Result<Self, RadioError> {
        if environment_generation == 0 || app_server_process_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverSession,
                "pending driver route generations must be positive",
            ));
        }
        Ok(Self {
            driver_route_id,
            project_id,
            environment_id,
            environment_generation,
            agent_session_id,
            app_server_instance_id,
            app_server_process_generation,
            plan_fingerprint,
            driver_compatibility_digest,
        })
    }

    pub fn bind_connection(
        self,
        connection_generation: u64,
    ) -> Result<DriverRouteBinding, RadioError> {
        DriverRouteBinding::new(
            self.driver_route_id,
            self.project_id,
            self.environment_id,
            self.environment_generation,
            self.agent_session_id,
            connection_generation,
            self.app_server_instance_id,
            self.app_server_process_generation,
            self.plan_fingerprint,
            self.driver_compatibility_digest,
        )
    }
}

impl DriverRouteBinding {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        driver_route_id: RadioId,
        project_id: RadioId,
        environment_id: RadioId,
        environment_generation: u64,
        agent_session_id: RadioId,
        agent_session_connection_generation: u64,
        app_server_instance_id: RadioId,
        app_server_process_generation: u64,
        plan_fingerprint: Digest,
        driver_compatibility_digest: Digest,
    ) -> Result<Self, RadioError> {
        let binding = Self {
            contract_version: DriverContractVersion,
            driver_route_id,
            project_id,
            environment_id,
            environment_generation,
            agent_session_id,
            agent_session_connection_generation,
            app_server_instance_id,
            app_server_process_generation,
            plan_fingerprint,
            driver_compatibility_digest,
        };
        binding.validate()?;
        Ok(binding)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let binding: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "driver route binding is malformed",
            )
        })?;
        binding.validate()?;
        Ok(binding)
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.environment_generation == 0
            || self.agent_session_connection_generation == 0
            || self.app_server_process_generation == 0
        {
            Err(invalid(
                RadioErrorCode::DriverSession,
                "driver route generations must be positive",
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
    pub driver_route_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub agent_session_connection_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
    pub writer_lease: WriterLease,
}

impl NewDriverThreadBinding {
    pub fn new(route: DriverRouteBinding, writer_lease: WriterLease) -> Result<Self, RadioError> {
        route.validate()?;
        writer_lease.validate_radio()?;
        Ok(Self {
            contract_version: DriverContractVersion,
            driver_route_id: route.driver_route_id,
            project_id: route.project_id,
            environment_id: route.environment_id,
            environment_generation: route.environment_generation,
            agent_session_id: route.agent_session_id,
            agent_session_connection_generation: route.agent_session_connection_generation,
            app_server_instance_id: route.app_server_instance_id,
            app_server_process_generation: route.app_server_process_generation,
            plan_fingerprint: route.plan_fingerprint,
            driver_compatibility_digest: route.driver_compatibility_digest,
            writer_lease,
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let binding: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "new driver thread binding is malformed",
            )
        })?;
        binding.validate()?;
        Ok(binding)
    }

    #[must_use]
    pub fn route(&self) -> DriverRouteBinding {
        DriverRouteBinding {
            contract_version: DriverContractVersion,
            driver_route_id: self.driver_route_id.clone(),
            project_id: self.project_id.clone(),
            environment_id: self.environment_id.clone(),
            environment_generation: self.environment_generation,
            agent_session_id: self.agent_session_id.clone(),
            agent_session_connection_generation: self.agent_session_connection_generation,
            app_server_instance_id: self.app_server_instance_id.clone(),
            app_server_process_generation: self.app_server_process_generation,
            plan_fingerprint: self.plan_fingerprint.clone(),
            driver_compatibility_digest: self.driver_compatibility_digest.clone(),
        }
    }

    fn validate(&self) -> Result<(), RadioError> {
        self.route().validate()?;
        self.writer_lease.validate_radio()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExistingDriverThreadBinding {
    contract_version: DriverContractVersion,
    pub driver_route_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub agent_session_connection_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub plan_fingerprint: Digest,
    pub driver_compatibility_digest: Digest,
    pub thread_ref: OpaqueRef,
    pub thread_generation: u64,
    pub writer_lease: WriterLease,
}

impl ExistingDriverThreadBinding {
    pub fn from_new(
        binding: NewDriverThreadBinding,
        thread_ref: OpaqueRef,
        thread_generation: u64,
    ) -> Result<Self, RadioError> {
        binding.validate()?;
        if thread_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "existing thread generation must be positive",
            ));
        }
        Ok(Self {
            contract_version: DriverContractVersion,
            driver_route_id: binding.driver_route_id,
            project_id: binding.project_id,
            environment_id: binding.environment_id,
            environment_generation: binding.environment_generation,
            agent_session_id: binding.agent_session_id,
            agent_session_connection_generation: binding.agent_session_connection_generation,
            app_server_instance_id: binding.app_server_instance_id,
            app_server_process_generation: binding.app_server_process_generation,
            plan_fingerprint: binding.plan_fingerprint,
            driver_compatibility_digest: binding.driver_compatibility_digest,
            thread_ref,
            thread_generation,
            writer_lease: binding.writer_lease,
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let binding: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "existing driver thread binding is malformed",
            )
        })?;
        binding.validate()?;
        Ok(binding)
    }

    #[must_use]
    pub fn route(&self) -> DriverRouteBinding {
        DriverRouteBinding {
            contract_version: DriverContractVersion,
            driver_route_id: self.driver_route_id.clone(),
            project_id: self.project_id.clone(),
            environment_id: self.environment_id.clone(),
            environment_generation: self.environment_generation,
            agent_session_id: self.agent_session_id.clone(),
            agent_session_connection_generation: self.agent_session_connection_generation,
            app_server_instance_id: self.app_server_instance_id.clone(),
            app_server_process_generation: self.app_server_process_generation,
            plan_fingerprint: self.plan_fingerprint.clone(),
            driver_compatibility_digest: self.driver_compatibility_digest.clone(),
        }
    }

    fn validate(&self) -> Result<(), RadioError> {
        self.route().validate()?;
        if self.thread_generation == 0 {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "existing thread generation must be positive",
            ));
        }
        self.writer_lease.validate_radio()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum DriverBinding {
    Route(DriverRouteBinding),
    New(NewDriverThreadBinding),
    Existing(ExistingDriverThreadBinding),
}

impl DriverBinding {
    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::Route(value) => value.validate(),
            Self::New(value) => value.validate(),
            Self::Existing(value) => value.validate(),
        }
    }

    #[must_use]
    pub fn route(&self) -> DriverRouteBinding {
        match self {
            Self::Route(value) => value.clone(),
            Self::New(value) => value.route(),
            Self::Existing(value) => value.route(),
        }
    }

    #[must_use]
    pub const fn thread_generation(&self) -> u64 {
        match self {
            Self::Existing(value) => value.thread_generation,
            Self::Route(_) | Self::New(_) => 0,
        }
    }

    #[must_use]
    pub fn thread_ref(&self) -> Option<&OpaqueRef> {
        match self {
            Self::Existing(value) => Some(&value.thread_ref),
            Self::Route(_) | Self::New(_) => None,
        }
    }

    #[must_use]
    pub fn writer_lease(&self) -> Option<&WriterLease> {
        match self {
            Self::New(value) => Some(&value.writer_lease),
            Self::Existing(value) => Some(&value.writer_lease),
            Self::Route(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriterHandoffTarget {
    RemoteTui,
    Desktop,
    Radio,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WriterHandoffOutcome {
    Accepted,
    RejectedActiveTurn,
    RejectedPendingRequest,
    RejectedTuiConnected,
    RejectedDesktopConnected,
    RejectedStaleLease,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WriterHandoff {
    contract_version: DriverContractVersion,
    pub handoff_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub agent_session_connection_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    pub thread_ref: OpaqueRef,
    pub from: WriterOwner,
    pub to: WriterHandoffTarget,
    pub prior_fencing_token: u64,
    pub next_fencing_token: u64,
    pub active_turn: bool,
    pub pending_server_requests: u64,
    pub remote_tui_connected: bool,
    pub desktop_connected: bool,
    pub outcome: WriterHandoffOutcome,
    pub observed_at: RadioTimestamp,
}

impl WriterHandoff {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        handoff_id: RadioId,
        route: &DriverRouteBinding,
        thread_ref: OpaqueRef,
        from: WriterOwner,
        to: WriterHandoffTarget,
        prior_fencing_token: u64,
        next_fencing_token: u64,
        active_turn: bool,
        pending_server_requests: u64,
        remote_tui_connected: bool,
        desktop_connected: bool,
        outcome: WriterHandoffOutcome,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        route.validate()?;
        let handoff = Self {
            contract_version: DriverContractVersion,
            handoff_id,
            project_id: route.project_id.clone(),
            environment_id: route.environment_id.clone(),
            environment_generation: route.environment_generation,
            agent_session_id: route.agent_session_id.clone(),
            agent_session_connection_generation: route.agent_session_connection_generation,
            app_server_instance_id: route.app_server_instance_id.clone(),
            app_server_process_generation: route.app_server_process_generation,
            thread_ref,
            from,
            to,
            prior_fencing_token,
            next_fencing_token,
            active_turn,
            pending_server_requests,
            remote_tui_connected,
            desktop_connected,
            outcome,
            observed_at,
        };
        handoff.validate()?;
        Ok(handoff)
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let handoff: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverHandoff,
                "writer handoff record is malformed",
            )
        })?;
        handoff.validate()?;
        Ok(handoff)
    }

    fn validate(&self) -> Result<(), RadioError> {
        if self.environment_generation == 0
            || self.agent_session_connection_generation == 0
            || self.app_server_process_generation == 0
            || self.prior_fencing_token == 0
            || self.next_fencing_token != self.prior_fencing_token.checked_add(1).unwrap_or(0)
        {
            return Err(invalid(
                RadioErrorCode::DriverHandoff,
                "writer handoff generations or fence transition are invalid",
            ));
        }
        if self.outcome == WriterHandoffOutcome::Accepted
            && (self.active_turn || self.pending_server_requests != 0)
        {
            return Err(invalid(
                RadioErrorCode::DriverHandoff,
                "accepted writer handoff is not quiescent",
            ));
        }
        if self.outcome == WriterHandoffOutcome::Accepted
            && self.to == WriterHandoffTarget::Radio
            && (self.remote_tui_connected || self.desktop_connected)
        {
            return Err(invalid(
                RadioErrorCode::DriverHandoff,
                "accepted Radio handoff retains a writable official client",
            ));
        }
        Ok(())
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
    ForkThread,
    ListThreads,
    ReadThread,
    ReconcileThread,
    ArchiveThread,
    DeleteThread,
    Status,
    ListModels,
    SetModel {
        model_id: RadioId,
    },
    SetEffort {
        effort: RadioId,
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
            _ => None,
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
    pub binding: DriverBinding,
    pub command: DriverCommand,
    pub content_digest: Digest,
}

impl DriverCommandEnvelope {
    pub fn new(
        command_id: RadioId,
        idempotency_key: RadioId,
        sequence: u64,
        binding: DriverBinding,
        command: DriverCommand,
    ) -> Result<Self, RadioError> {
        binding.validate()?;
        command.validate()?;
        let expected_thread_generation = binding.thread_generation();
        let valid_binding = match &command {
            DriverCommand::StartTurn { .. } => matches!(binding, DriverBinding::New(_)),
            DriverCommand::ListThreads | DriverCommand::ListModels => {
                matches!(binding, DriverBinding::Route(_))
            }
            _ => matches!(binding, DriverBinding::Existing(_)),
        };
        if !valid_binding {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver command and binding scope disagree",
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
        if rebuilt.expected_thread_generation != decoded.expected_thread_generation
            || rebuilt.content_digest != decoded.content_digest
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver command generation or content digest does not match",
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
    #[serde(rename = "RAD_DRIVER_STALE_ENVIRONMENT")]
    StaleEnvironment,
    #[serde(rename = "RAD_DRIVER_STALE_TURN")]
    StaleTurn,
    #[serde(rename = "RAD_DRIVER_UNSUPPORTED")]
    Unsupported,
    #[serde(rename = "RAD_DRIVER_AUTHORITY")]
    Authority,
    #[serde(rename = "RAD_DRIVER_CONFLICT")]
    Conflict,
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

impl InteractiveQuestion {
    fn validate(&self) -> Result<(), RadioError> {
        let choice = matches!(
            self.response_mode,
            QuestionResponseMode::SingleChoice | QuestionResponseMode::MultipleChoice
        );
        if (choice && !(1..=20).contains(&self.options.len()))
            || (!choice && !self.options.is_empty())
        {
            return Err(invalid(
                RadioErrorCode::DriverAuthority,
                "driver interactive question options do not match its response mode",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverThreadState {
    Active,
    Archived,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverThreadRecord {
    pub thread_ref: OpaqueRef,
    pub thread_generation: u64,
    pub state: DriverThreadState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<BoundedText>,
    pub updated_at: RadioTimestamp,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverThreadOperation {
    Fork,
    Read,
    Reconcile,
    Archive,
    Delete,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverOperationState {
    Applied,
    Refused,
    Stale,
    Unsupported,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverModelOption {
    pub model_id: RadioId,
    pub display_name: BoundedText,
    pub efforts: Vec<RadioId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<RadioId>,
}

impl DriverModelOption {
    fn validate(&self) -> Result<(), RadioError> {
        let unique = self.efforts.iter().collect::<BTreeSet<_>>();
        if !(1..=16).contains(&self.efforts.len()) || unique.len() != self.efforts.len() {
            return Err(invalid(
                RadioErrorCode::DriverTerminal,
                "driver model effort catalog is outside its bound",
            ));
        }
        if let Some(default) = &self.default_effort
            && !self.efforts.contains(default)
        {
            return Err(invalid(
                RadioErrorCode::DriverTerminal,
                "driver default effort is absent from its model catalog",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverSelectionKind {
    Model,
    Effort,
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
    ThreadList {
        threads: Vec<DriverThreadRecord>,
        complete: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        next_cursor: Option<OpaqueRef>,
    },
    ThreadResult {
        operation: DriverThreadOperation,
        state: DriverOperationState,
        thread_ref: OpaqueRef,
        thread_generation: u64,
    },
    Status {
        text: BoundedText,
        active_turn: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        model_id: Option<RadioId>,
        #[serde(skip_serializing_if = "Option::is_none")]
        effort: Option<RadioId>,
    },
    ModelCatalog {
        models: Vec<DriverModelOption>,
    },
    SelectionResult {
        selection: DriverSelectionKind,
        selected_value: RadioId,
        state: DriverOperationState,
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

impl DriverEvent {
    fn is_route_scoped(&self) -> bool {
        matches!(self, Self::ThreadList { .. } | Self::ModelCatalog { .. })
    }

    fn matches_thread_identity(&self, thread_ref: &OpaqueRef, thread_generation: u64) -> bool {
        match self {
            Self::ThreadResult {
                thread_ref: result_ref,
                thread_generation: result_generation,
                ..
            } => result_ref == thread_ref && *result_generation == thread_generation,
            _ => true,
        }
    }

    fn validate(&self) -> Result<(), RadioError> {
        match self {
            Self::RequestUserInput { questions, .. } => {
                if !(1..=32).contains(&questions.len()) {
                    return Err(invalid(
                        RadioErrorCode::DriverAuthority,
                        "driver interactive question count is outside its bound",
                    ));
                }
                questions.iter().try_for_each(InteractiveQuestion::validate)
            }
            Self::ThreadList {
                threads,
                complete,
                next_cursor,
            } => {
                if threads.len() > 1000
                    || threads.iter().any(|thread| thread.thread_generation == 0)
                    || (*complete == next_cursor.is_some())
                {
                    return Err(invalid(
                        RadioErrorCode::DriverTerminal,
                        "driver thread list is outside its bound or pagination is inconsistent",
                    ));
                }
                Ok(())
            }
            Self::ThreadResult {
                thread_generation, ..
            } if *thread_generation == 0 => Err(invalid(
                RadioErrorCode::DriverTerminal,
                "driver thread result generation must be positive",
            )),
            Self::ModelCatalog { models } => {
                if !(1..=256).contains(&models.len()) {
                    return Err(invalid(
                        RadioErrorCode::DriverTerminal,
                        "driver model catalog is outside its bound",
                    ));
                }
                models.iter().try_for_each(DriverModelOption::validate)
            }
            Self::Terminal {
                outcome,
                error_code,
                ..
            } if ((*outcome == DriverTerminalOutcome::Failed) != error_code.is_some()) => {
                Err(invalid(
                    RadioErrorCode::DriverTerminal,
                    "driver terminal error code does not match outcome",
                ))
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DriverEventEnvelope {
    contract_version: DriverContractVersion,
    pub command_id: RadioId,
    pub sequence: u64,
    pub driver_route_id: RadioId,
    pub project_id: RadioId,
    pub environment_id: RadioId,
    pub environment_generation: u64,
    pub agent_session_id: RadioId,
    pub agent_session_connection_generation: u64,
    pub app_server_instance_id: RadioId,
    pub app_server_process_generation: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_ref: Option<OpaqueRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_generation: Option<u64>,
    pub event: DriverEvent,
    pub content_digest: Digest,
    pub observed_at: RadioTimestamp,
}

impl DriverEventEnvelope {
    pub fn new_route(
        command_id: RadioId,
        sequence: u64,
        route: &DriverRouteBinding,
        event: DriverEvent,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        if !event.is_route_scoped() {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "thread-bound driver event omitted its thread identity",
            ));
        }
        Self::build(command_id, sequence, route, None, None, event, observed_at)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_thread(
        command_id: RadioId,
        sequence: u64,
        route: &DriverRouteBinding,
        thread_ref: OpaqueRef,
        thread_generation: u64,
        event: DriverEvent,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        if event.is_route_scoped()
            || thread_generation == 0
            || !event.matches_thread_identity(&thread_ref, thread_generation)
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event thread scope is invalid",
            ));
        }
        Self::build(
            command_id,
            sequence,
            route,
            Some(thread_ref),
            Some(thread_generation),
            event,
            observed_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        command_id: RadioId,
        sequence: u64,
        route: &DriverRouteBinding,
        thread_ref: Option<OpaqueRef>,
        thread_generation: Option<u64>,
        event: DriverEvent,
        observed_at: RadioTimestamp,
    ) -> Result<Self, RadioError> {
        route.validate()?;
        event.validate()?;
        let content_digest = event_digest(
            &command_id,
            sequence,
            route,
            thread_ref.as_ref(),
            thread_generation,
            &event,
            &observed_at,
        )?;
        Ok(Self {
            contract_version: DriverContractVersion,
            command_id,
            sequence,
            driver_route_id: route.driver_route_id.clone(),
            project_id: route.project_id.clone(),
            environment_id: route.environment_id.clone(),
            environment_generation: route.environment_generation,
            agent_session_id: route.agent_session_id.clone(),
            agent_session_connection_generation: route.agent_session_connection_generation,
            app_server_instance_id: route.app_server_instance_id.clone(),
            app_server_process_generation: route.app_server_process_generation,
            thread_ref,
            thread_generation,
            event,
            content_digest,
            observed_at,
        })
    }

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let decoded: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "driver event envelope is malformed",
            )
        })?;
        if decoded.environment_generation == 0
            || decoded.agent_session_connection_generation == 0
            || decoded.app_server_process_generation == 0
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event route generations must be positive",
            ));
        }
        decoded.event.validate()?;
        let route_scoped = decoded.event.is_route_scoped();
        if decoded.thread_ref.is_some() != decoded.thread_generation.is_some()
            || route_scoped != (decoded.thread_ref.is_none() && decoded.thread_generation.is_none())
            || decoded.thread_generation == Some(0)
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event identity does not match its scope",
            ));
        }
        if let (Some(thread_ref), Some(thread_generation)) =
            (&decoded.thread_ref, decoded.thread_generation)
            && !decoded
                .event
                .matches_thread_identity(thread_ref, thread_generation)
        {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event payload disagrees with its thread identity",
            ));
        }
        let content_digest = event_digest_fields(
            &decoded.command_id,
            decoded.sequence,
            &decoded.driver_route_id,
            &decoded.project_id,
            &decoded.environment_id,
            decoded.environment_generation,
            &decoded.agent_session_id,
            decoded.agent_session_connection_generation,
            &decoded.app_server_instance_id,
            decoded.app_server_process_generation,
            decoded.thread_ref.as_ref(),
            decoded.thread_generation,
            &decoded.event,
            &decoded.observed_at,
        )?;
        if content_digest != decoded.content_digest {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver event content digest does not match",
            ));
        }
        Ok(decoded)
    }
}

fn event_digest(
    command_id: &RadioId,
    sequence: u64,
    route: &DriverRouteBinding,
    thread_ref: Option<&OpaqueRef>,
    thread_generation: Option<u64>,
    event: &DriverEvent,
    observed_at: &RadioTimestamp,
) -> Result<Digest, RadioError> {
    event_digest_fields(
        command_id,
        sequence,
        &route.driver_route_id,
        &route.project_id,
        &route.environment_id,
        route.environment_generation,
        &route.agent_session_id,
        route.agent_session_connection_generation,
        &route.app_server_instance_id,
        route.app_server_process_generation,
        thread_ref,
        thread_generation,
        event,
        observed_at,
    )
}

#[allow(clippy::too_many_arguments)]
fn event_digest_fields(
    command_id: &RadioId,
    sequence: u64,
    driver_route_id: &RadioId,
    project_id: &RadioId,
    environment_id: &RadioId,
    environment_generation: u64,
    agent_session_id: &RadioId,
    agent_session_connection_generation: u64,
    app_server_instance_id: &RadioId,
    app_server_process_generation: u64,
    thread_ref: Option<&OpaqueRef>,
    thread_generation: Option<u64>,
    event: &DriverEvent,
    observed_at: &RadioTimestamp,
) -> Result<Digest, RadioError> {
    let mut value = serde_json::json!({
        "commandId": command_id,
        "sequence": sequence,
        "driverRouteId": driver_route_id,
        "projectId": project_id,
        "environmentId": environment_id,
        "environmentGeneration": environment_generation,
        "agentSessionId": agent_session_id,
        "agentSessionConnectionGeneration": agent_session_connection_generation,
        "appServerInstanceId": app_server_instance_id,
        "appServerProcessGeneration": app_server_process_generation,
        "event": event,
        "observedAt": observed_at,
    });
    if let Some(reference) = thread_ref {
        value["threadRef"] = serde_json::json!(reference);
    }
    if let Some(generation) = thread_generation {
        value["threadGeneration"] = serde_json::json!(generation);
    }
    Digest::of_json(&value).map_err(|_| {
        invalid(
            RadioErrorCode::DriverTerminal,
            "driver event could not be canonicalized",
        )
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum DriverPreflightErrorCode {
    #[serde(rename = "RAD_DRIVER_INCOMPATIBLE")]
    Incompatible,
    #[serde(rename = "RAD_DRIVER_SESSION")]
    Session,
    #[serde(rename = "RAD_DRIVER_STALE_ENVIRONMENT")]
    StaleEnvironment,
    #[serde(rename = "RAD_DRIVER_STALE_TURN")]
    StaleTurn,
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

    pub fn from_json(value: &serde_json::Value) -> Result<Self, RadioError> {
        let decoded: Self = serde_json::from_value(value.clone()).map_err(|_| {
            invalid(
                RadioErrorCode::DriverConflict,
                "driver preflight rejection is malformed",
            )
        })?;
        let rebuilt = Self::new(
            decoded.command_id.clone(),
            decoded.error_code,
            decoded.text.clone(),
            decoded.observed_at.clone(),
        )?;
        if rebuilt.content_digest != decoded.content_digest {
            return Err(invalid(
                RadioErrorCode::DriverConflict,
                "driver preflight rejection content digest does not match",
            ));
        }
        Ok(decoded)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use spacesuit_core::configuration::Digest;

    use super::{
        AcceptedDriverCompatibility, DriverArchitecture, DriverBinding, DriverCommand,
        DriverCommandEnvelope, DriverEvent, DriverEventEnvelope, DriverModelOption,
        DriverRouteBinding, ExistingDriverThreadBinding, NewDriverThreadBinding,
        RequestUserInputCapability, WriterLease,
    };
    use crate::{BoundedText, OpaqueRef, RadioErrorCode, RadioId, RadioTimestamp};

    fn id(value: &str) -> RadioId {
        RadioId::new(value).unwrap()
    }

    fn digest(seed: &str) -> Digest {
        Digest::of_json(&json!(seed)).unwrap()
    }

    fn opaque(value: &str) -> OpaqueRef {
        OpaqueRef::new(value).unwrap()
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

    fn route() -> DriverRouteBinding {
        DriverRouteBinding::new(
            id("route-1"),
            id("project-1"),
            id("environment-1"),
            3,
            id("session-1"),
            7,
            id("app-server-1"),
            11,
            digest("plan"),
            compatibility().digest().unwrap(),
        )
        .unwrap()
    }

    fn new_binding() -> NewDriverThreadBinding {
        NewDriverThreadBinding::new(route(), WriterLease::radio(id("lease-1"), 13).unwrap())
            .unwrap()
    }

    fn existing_binding() -> ExistingDriverThreadBinding {
        ExistingDriverThreadBinding::from_new(new_binding(), opaque("thread-reference-1"), 17)
            .unwrap()
    }

    #[test]
    fn compatibility_is_v4_hub_session_contract() {
        let value = serde_json::to_value(compatibility()).unwrap();
        assert_eq!(value["contractVersion"], "4.0.0");
        assert_eq!(value["clientLocation"], "installation-radio-hub");
        assert_eq!(
            value["transports"]["radioOnly"],
            "authenticated-environment-session"
        );
        assert_eq!(value["capabilities"]["fork"], true);
        assert_eq!(value["capabilities"]["listThreads"], true);
        assert_eq!(value["capabilities"]["modelCatalog"], true);
    }

    #[test]
    fn compatibility_rejects_missing_required_capability() {
        let value = serde_json::to_value(compatibility()).unwrap();
        let mut changed = value;
        changed["capabilities"]["reconcileThread"] = json!(false);
        assert_eq!(
            AcceptedDriverCompatibility::from_json(&changed)
                .unwrap_err()
                .code,
            RadioErrorCode::DriverIncompatible
        );
    }

    #[test]
    fn route_binding_has_only_generation_fenced_driver_identity() {
        let value = serde_json::to_value(route()).unwrap();
        assert_eq!(value["driverRouteId"], "route-1");
        assert_eq!(value["environmentGeneration"], 3);
        assert_eq!(value["agentSessionId"], "session-1");
        assert_eq!(value["agentSessionConnectionGeneration"], 7);
        assert_eq!(value["appServerProcessGeneration"], 11);
        assert!(value.get("writerLease").is_none());
        assert!(value.get("threadRef").is_none());
    }

    #[test]
    fn command_binding_scope_and_expected_generation_are_exact() {
        let start = DriverCommandEnvelope::new(
            id("command-start"),
            id("idempotency-start"),
            0,
            DriverBinding::New(new_binding()),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        assert_eq!(start.expected_thread_generation, 0);

        let list = DriverCommandEnvelope::new(
            id("command-list"),
            id("idempotency-list"),
            1,
            DriverBinding::Route(route()),
            DriverCommand::ListThreads,
        )
        .unwrap();
        assert_eq!(list.expected_thread_generation, 0);

        let resume = DriverCommandEnvelope::new(
            id("command-resume"),
            id("idempotency-resume"),
            2,
            DriverBinding::Existing(existing_binding()),
            DriverCommand::resume(Some(BoundedText::new("continue").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        assert_eq!(resume.expected_thread_generation, 17);

        assert!(
            DriverCommandEnvelope::new(
                id("wrong-command"),
                id("wrong-idempotency"),
                3,
                DriverBinding::Route(route()),
                DriverCommand::Status,
            )
            .is_err()
        );
    }

    #[test]
    fn command_digest_detects_changed_idempotent_reuse() {
        let envelope = DriverCommandEnvelope::new(
            id("command-1"),
            id("idempotency-1"),
            9,
            DriverBinding::New(new_binding()),
            DriverCommand::start(Some(BoundedText::new("hello").unwrap()), vec![]).unwrap(),
        )
        .unwrap();
        let mut value = serde_json::to_value(envelope).unwrap();
        value["sequence"] = json!(10);
        assert_eq!(
            DriverCommandEnvelope::from_json(&value).unwrap_err().code,
            RadioErrorCode::DriverConflict
        );
    }

    #[test]
    fn route_and_thread_events_have_exact_identity_scope() {
        let route = route();
        let route_event = DriverEventEnvelope::new_route(
            id("command-models"),
            0,
            &route,
            DriverEvent::ModelCatalog {
                models: vec![DriverModelOption {
                    model_id: id("gpt-5"),
                    display_name: BoundedText::new("GPT-5").unwrap(),
                    efforts: vec![id("high")],
                    default_effort: Some(id("high")),
                }],
            },
            RadioTimestamp::new("2026-08-29T18:01:00Z").unwrap(),
        )
        .unwrap();
        let route_value = serde_json::to_value(&route_event).unwrap();
        assert!(route_value.get("threadRef").is_none());
        assert!(DriverEventEnvelope::from_json(&route_value).is_ok());

        let thread_event = DriverEventEnvelope::new_thread(
            id("command-status"),
            0,
            &route,
            opaque("thread-reference-1"),
            17,
            DriverEvent::Status {
                text: BoundedText::new("ready").unwrap(),
                active_turn: false,
                model_id: Some(id("gpt-5")),
                effort: Some(id("high")),
            },
            RadioTimestamp::new("2026-08-29T18:02:00Z").unwrap(),
        )
        .unwrap();
        let thread_value = serde_json::to_value(&thread_event).unwrap();
        assert_eq!(thread_value["threadGeneration"], 17);
        assert!(DriverEventEnvelope::from_json(&thread_value).is_ok());
    }
}
