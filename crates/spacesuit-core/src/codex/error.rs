use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodexErrorCode {
    ReleaseNotFound,
    IntegrityFailed,
    PairMismatch,
    Incompatible,
    UnsupportedArgument,
    TransportLost,
    EnforcementBlocked,
}

impl CodexErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReleaseNotFound => "CDX_RELEASE_NOT_FOUND",
            Self::IntegrityFailed => "CDX_INTEGRITY_FAILED",
            Self::PairMismatch => "CDX_PAIR_MISMATCH",
            Self::Incompatible => "CDX_INCOMPATIBLE",
            Self::UnsupportedArgument => "CDX_UNSUPPORTED_ARGUMENT",
            Self::TransportLost => "CDX_TRANSPORT_LOST",
            Self::EnforcementBlocked => "CDX_ENFORCEMENT_BLOCKED",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CodexError {
    pub code: CodexErrorCode,
    pub retryable: bool,
    message: &'static str,
}

impl CodexError {
    #[must_use]
    pub const fn new(code: CodexErrorCode, retryable: bool, message: &'static str) -> Self {
        Self {
            code,
            retryable,
            message,
        }
    }

    #[must_use]
    pub const fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for CodexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for CodexError {}
