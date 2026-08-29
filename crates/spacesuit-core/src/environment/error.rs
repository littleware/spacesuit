use std::fmt;

use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum EnvironmentErrorCode {
    #[serde(rename = "ENV_BUILD_FAILED")]
    BuildFailed,
    #[serde(rename = "ENV_RESOURCE_UNSUPPORTED")]
    ResourceUnsupported,
}

impl EnvironmentErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BuildFailed => "ENV_BUILD_FAILED",
            Self::ResourceUnsupported => "ENV_RESOURCE_UNSUPPORTED",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentError {
    pub code: EnvironmentErrorCode,
    pub field: &'static str,
    pub message: &'static str,
    pub retryable: bool,
}

impl EnvironmentError {
    pub(crate) const fn new(
        code: EnvironmentErrorCode,
        field: &'static str,
        message: &'static str,
    ) -> Self {
        Self {
            code,
            field,
            message,
            retryable: false,
        }
    }

    pub const fn build(field: &'static str, message: &'static str) -> Self {
        Self::new(EnvironmentErrorCode::BuildFailed, field, message)
    }

    pub(crate) const fn resource(field: &'static str, message: &'static str) -> Self {
        Self::new(EnvironmentErrorCode::ResourceUnsupported, field, message)
    }
}

impl fmt::Display for EnvironmentError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} at {}: {}",
            self.code.as_str(),
            self.field,
            self.message
        )
    }
}

impl std::error::Error for EnvironmentError {}
