use std::{fmt, io};

use serde::Serialize;

/// Stable host-control error codes from IFC-HOST-CONTROL-OPERATIONS-001.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum HostControlErrorCode {
    #[serde(rename = "OPS_INVALID_REQUEST")]
    InvalidRequest,
    #[serde(rename = "OPS_INIT_SOURCE_INVALID")]
    InitSourceInvalid,
    #[serde(rename = "OPS_INIT_IMAGE_UNVERIFIED")]
    InitImageUnverified,
    #[serde(rename = "OPS_INIT_TEMPLATE_MISMATCH")]
    InitTemplateMismatch,
    #[serde(rename = "OPS_BACKEND_FAILURE")]
    BackendFailure,
    #[serde(rename = "OPS_PARTIAL_STATE")]
    PartialState,
    #[serde(rename = "OPS_OWNERSHIP_UNPROVEN")]
    OwnershipUnproven,
    #[serde(rename = "OPS_CONFLICT")]
    Conflict,
    #[serde(rename = "OPS_LOCK_STALE")]
    LockStale,
    #[serde(rename = "OPS_PROVIDER_CONTRACT_MISMATCH")]
    ProviderContractMismatch,
    #[serde(rename = "OPS_IDEMPOTENCY_MISMATCH")]
    IdempotencyMismatch,
    #[serde(rename = "OPS_ENFORCEMENT_UNVERIFIED")]
    EnforcementUnverified,
    #[serde(rename = "OPS_DESTRUCTIVE_REFUSED")]
    DestructiveRefused,
}

impl HostControlErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "OPS_INVALID_REQUEST",
            Self::InitSourceInvalid => "OPS_INIT_SOURCE_INVALID",
            Self::InitImageUnverified => "OPS_INIT_IMAGE_UNVERIFIED",
            Self::InitTemplateMismatch => "OPS_INIT_TEMPLATE_MISMATCH",
            Self::BackendFailure => "OPS_BACKEND_FAILURE",
            Self::PartialState => "OPS_PARTIAL_STATE",
            Self::OwnershipUnproven => "OPS_OWNERSHIP_UNPROVEN",
            Self::Conflict => "OPS_CONFLICT",
            Self::LockStale => "OPS_LOCK_STALE",
            Self::ProviderContractMismatch => "OPS_PROVIDER_CONTRACT_MISMATCH",
            Self::IdempotencyMismatch => "OPS_IDEMPOTENCY_MISMATCH",
            Self::EnforcementUnverified => "OPS_ENFORCEMENT_UNVERIFIED",
            Self::DestructiveRefused => "OPS_DESTRUCTIVE_REFUSED",
        }
    }
}

impl fmt::Display for HostControlErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCategory {
    Configuration,
    Prerequisite,
    Policy,
    Backend,
    Codex,
    Timeout,
    Cancellation,
    DestructiveRefusal,
    Internal,
}

/// A bounded diagnostic that never includes command arguments, user content,
/// credentials, or host-private paths.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct HostControlError {
    pub code: HostControlErrorCode,
    pub category: ErrorCategory,
    pub message: String,
    pub retryable: bool,
}

impl HostControlError {
    pub(crate) fn new(
        code: HostControlErrorCode,
        category: ErrorCategory,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            code,
            category,
            message: message.into(),
            retryable,
        }
    }

    /// Construct a stable invalid-request diagnostic for typed provider and
    /// contract adapters that live in separate runtime crates.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(
            HostControlErrorCode::InvalidRequest,
            ErrorCategory::Prerequisite,
            message,
            false,
        )
    }

    pub(crate) fn io(action: &'static str, error: &io::Error) -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Internal,
            format!("{action} failed ({:?})", error.kind()),
            matches!(
                error.kind(),
                io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
            ),
        )
    }

    /// The environment/provider implementation is intentionally unavailable
    /// until its owning package supplies it.
    #[must_use]
    pub fn provider_unavailable() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Prerequisite,
            "no verified environment provider is installed",
            false,
        )
    }

    /// A selected provider failed before it reported any possible mutation.
    #[must_use]
    pub fn backend_failure(retryable: bool) -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Backend,
            "the selected environment provider operation failed",
            retryable,
        )
    }

    /// Preserve a provider-owned, bounded rejection diagnostic while keeping
    /// the stable host-control error code and category.
    pub fn backend_rejected(message: impl Into<String>) -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Backend,
            message,
            false,
        )
    }

    /// The selected provider cannot realize the exact configured authority.
    #[must_use]
    pub fn backend_unsupported() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Prerequisite,
            "the selected environment provider cannot realize the configured request exactly",
            false,
        )
    }

    #[must_use]
    pub fn process_exit() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Backend,
            "the environment process exited unsuccessfully",
            false,
        )
    }

    #[must_use]
    pub fn process_cancelled() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Cancellation,
            "the environment process was explicitly cancelled",
            false,
        )
    }

    #[must_use]
    pub fn process_timed_out() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Timeout,
            "the environment process exceeded its timeout",
            false,
        )
    }

    #[must_use]
    pub fn process_backpressure() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Backend,
            "the environment process exceeded its declared output capacity",
            false,
        )
    }

    #[must_use]
    pub fn process_launch_failed() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Backend,
            "the environment process could not be launched",
            false,
        )
    }

    /// Initialization cannot proceed without the installed build's verified
    /// image compatibility record.
    #[must_use]
    pub fn installed_image_unverified() -> Self {
        Self::new(
            HostControlErrorCode::InitImageUnverified,
            ErrorCategory::Prerequisite,
            "installed environment image identity is absent or unverified",
            false,
        )
    }

    /// Initialization could not derive the explicitly selected local-only or
    /// exact Git source facts.
    #[must_use]
    pub fn initialization_source_invalid() -> Self {
        Self::new(
            HostControlErrorCode::InitSourceInvalid,
            ErrorCategory::Prerequisite,
            "initialization source is missing, ambiguous, or invalid",
            false,
        )
    }

    /// No signed release compatibility record has been selected yet.
    #[must_use]
    pub fn verified_update_unavailable() -> Self {
        Self::new(
            HostControlErrorCode::BackendFailure,
            ErrorCategory::Prerequisite,
            "no verified compatible Spacesuit release metadata is available",
            false,
        )
    }

    /// A mutating operation was not bound to the exact current preview.
    #[must_use]
    pub fn destructive_refused() -> Self {
        Self::new(
            HostControlErrorCode::DestructiveRefused,
            ErrorCategory::DestructiveRefusal,
            "destructive authorization is absent, stale, or bound to different resources",
            false,
        )
    }

    /// A provider call may have changed external state and therefore requires
    /// inspection instead of an automatic retry.
    #[must_use]
    pub fn partial_state() -> Self {
        Self::new(
            HostControlErrorCode::PartialState,
            ErrorCategory::Backend,
            "a mutation may be partial and requires ownership-bound inspection",
            false,
        )
    }

    /// A typed provider response did not match the request contract.
    #[must_use]
    pub fn provider_contract_mismatch() -> Self {
        Self::new(
            HostControlErrorCode::ProviderContractMismatch,
            ErrorCategory::Backend,
            "the provider response does not match the requested operation",
            false,
        )
    }
}

impl fmt::Display for HostControlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for HostControlError {}
