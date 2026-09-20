use std::fmt;

/// Stable, content-free Radio failure families.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RadioErrorCode {
    Disabled,
    Identity,
    Binding,
    Authority,
    PlanDrift,
    Lease,
    DriverIncompatible,
    DriverSession,
    StaleTurn,
    DriverConflict,
    DriverAuthority,
    DriverEnforcement,
    DriverTerminal,
    UnknownJob,
    QueueFull,
    Conflict,
    InvalidState,
    Storage,
    KeyMissing,
    Integrity,
    Expired,
    Malformed,
    ProviderUnavailable,
    ProviderUnauthorized,
    ProviderRateLimit,
    ProviderGap,
    ProviderDelivery,
    ProviderAttachment,
    ProviderInteraction,
    Unsupported,
}

impl RadioErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "RAD_DISABLED",
            Self::Identity => "RAD_PROVIDER_IDENTITY",
            Self::Binding => "RAD_BINDING",
            Self::Authority => "RAD_AUTHORITY",
            Self::PlanDrift => "RAD_PLAN_DRIFT",
            Self::Lease => "RAD_LEASE",
            Self::DriverIncompatible => "RAD_DRIVER_INCOMPATIBLE",
            Self::DriverSession => "RAD_DRIVER_SESSION",
            Self::StaleTurn => "RAD_DRIVER_STALE_TURN",
            Self::DriverConflict => "RAD_DRIVER_CONFLICT",
            Self::DriverAuthority => "RAD_DRIVER_AUTHORITY",
            Self::DriverEnforcement => "RAD_DRIVER_ENFORCEMENT",
            Self::DriverTerminal => "RAD_DRIVER_TERMINAL",
            Self::UnknownJob => "RAD_JOB_UNKNOWN",
            Self::QueueFull => "RAD_QUEUE_FULL",
            Self::Conflict => "RAD_CONFLICT",
            Self::InvalidState => "RAD_STATE",
            Self::Storage => "RAD_STORAGE",
            Self::KeyMissing => "RAD_KEY_MISSING",
            Self::Integrity => "RAD_INTEGRITY",
            Self::Expired => "RAD_EXPIRED",
            Self::Malformed => "RAD_PROVIDER_MALFORMED",
            Self::ProviderUnavailable => "RAD_PROVIDER_UNAVAILABLE",
            Self::ProviderUnauthorized => "RAD_PROVIDER_UNAUTHORIZED",
            Self::ProviderRateLimit => "RAD_PROVIDER_RATE_LIMIT",
            Self::ProviderGap => "RAD_PROVIDER_GAP",
            Self::ProviderDelivery => "RAD_PROVIDER_DELIVERY",
            Self::ProviderAttachment => "RAD_PROVIDER_ATTACHMENT",
            Self::ProviderInteraction => "RAD_PROVIDER_INTERACTION",
            Self::Unsupported => "RAD_DRIVER_UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RadioError {
    pub code: RadioErrorCode,
    pub retryable: bool,
    retry_after_seconds: Option<u64>,
    thread_request_rejected: bool,
    message: &'static str,
}

impl RadioError {
    #[must_use]
    pub const fn new(code: RadioErrorCode, retryable: bool, message: &'static str) -> Self {
        Self {
            code,
            retryable,
            retry_after_seconds: None,
            thread_request_rejected: false,
            message,
        }
    }

    #[must_use]
    pub(crate) const fn rejected_thread_request() -> Self {
        let mut error = Self::new(
            RadioErrorCode::DriverSession,
            false,
            "app-server rejected the exact thread request",
        );
        error.thread_request_rejected = true;
        error
    }

    #[cfg(any(unix, test))]
    #[must_use]
    pub(crate) const fn is_thread_request_rejected(&self) -> bool {
        self.thread_request_rejected
    }

    #[must_use]
    pub const fn with_retry_after_seconds(mut self, retry_after_seconds: u64) -> Self {
        self.retry_after_seconds = Some(retry_after_seconds);
        self
    }

    #[must_use]
    pub const fn retry_after_seconds(&self) -> Option<u64> {
        self.retry_after_seconds
    }

    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for RadioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for RadioError {}
