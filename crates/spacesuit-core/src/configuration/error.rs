use std::fmt;

use serde::Serialize;

/// Stable configuration-policy error codes from IFC-CONFIGURATION-POLICY-PLAN-001.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum ErrorCode {
    #[serde(rename = "CFG_SCHEMA_INVALID")]
    SchemaInvalid,
    #[serde(rename = "CFG_CAPABILITY_CONFLICT")]
    CapabilityConflict,
    #[serde(rename = "CFG_TARGET_COLLISION")]
    TargetCollision,
    #[serde(rename = "CFG_BACKEND_UNSUPPORTED")]
    BackendUnsupported,
    #[serde(rename = "CFG_OBSERVATION_INVALID")]
    ObservationInvalid,
    #[serde(rename = "CFG_STALE_GRANT_UNRESOLVED")]
    StaleGrantUnresolved,
    #[serde(rename = "CFG_DISCOVERY_UNAVAILABLE")]
    DiscoveryUnavailable,
    #[serde(rename = "CFG_SECRET_IN_PLAN")]
    SecretInPlan,
    #[serde(rename = "CFG_SECRET_COMMAND_UNAUTHORIZED")]
    SecretCommandUnauthorized,
}

impl ErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SchemaInvalid => "CFG_SCHEMA_INVALID",
            Self::CapabilityConflict => "CFG_CAPABILITY_CONFLICT",
            Self::TargetCollision => "CFG_TARGET_COLLISION",
            Self::BackendUnsupported => "CFG_BACKEND_UNSUPPORTED",
            Self::ObservationInvalid => "CFG_OBSERVATION_INVALID",
            Self::StaleGrantUnresolved => "CFG_STALE_GRANT_UNRESOLVED",
            Self::DiscoveryUnavailable => "CFG_DISCOVERY_UNAVAILABLE",
            Self::SecretInPlan => "CFG_SECRET_IN_PLAN",
            Self::SecretCommandUnauthorized => "CFG_SECRET_COMMAND_UNAUTHORIZED",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A bounded, secret-safe configuration diagnostic.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ConfigurationError {
    pub code: ErrorCode,
    pub path: String,
    pub message: String,
    pub retryable: bool,
}

impl ConfigurationError {
    pub(crate) fn new(
        code: ErrorCode,
        path: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            code,
            path: path.into(),
            message: message.into(),
            retryable,
        }
    }

    pub(crate) fn schema(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCode::SchemaInvalid, path, message, false)
    }

    pub(crate) fn capability(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(ErrorCode::CapabilityConflict, path, message, false)
    }
}

impl fmt::Display for ConfigurationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} at {}: {}",
            self.code, self.path, self.message
        )
    }
}

impl std::error::Error for ConfigurationError {}

#[cfg(test)]
mod tests {
    use super::ErrorCode;

    #[test]
    fn serialized_error_code_is_the_public_code() {
        assert_eq!(
            serde_json::to_string(&ErrorCode::SecretCommandUnauthorized).unwrap(),
            "\"CFG_SECRET_COMMAND_UNAUTHORIZED\""
        );
    }
}
