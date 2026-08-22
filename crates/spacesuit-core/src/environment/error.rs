use std::fmt;

use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum EnvironmentErrorCode {
    #[serde(rename = "ENV_IMAGE_UNVERIFIED")]
    ImageUnverified,
    #[serde(rename = "ENV_BUILD_FAILED")]
    BuildFailed,
    #[serde(rename = "ENV_SECRET_CHANNEL_INVALID")]
    SecretChannelInvalid,
    #[serde(rename = "ENV_HOOK_FAILED")]
    HookFailed,
    #[serde(rename = "ENV_SERVICE_UNHEALTHY")]
    ServiceUnhealthy,
    #[serde(rename = "ENV_RESOURCE_UNSUPPORTED")]
    ResourceUnsupported,
}

impl EnvironmentErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ImageUnverified => "ENV_IMAGE_UNVERIFIED",
            Self::BuildFailed => "ENV_BUILD_FAILED",
            Self::SecretChannelInvalid => "ENV_SECRET_CHANNEL_INVALID",
            Self::HookFailed => "ENV_HOOK_FAILED",
            Self::ServiceUnhealthy => "ENV_SERVICE_UNHEALTHY",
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

    pub(crate) const fn image(field: &'static str, message: &'static str) -> Self {
        Self::new(EnvironmentErrorCode::ImageUnverified, field, message)
    }

    pub(crate) const fn build(field: &'static str, message: &'static str) -> Self {
        Self::new(EnvironmentErrorCode::BuildFailed, field, message)
    }

    pub(crate) const fn secret(field: &'static str, message: &'static str) -> Self {
        Self::new(EnvironmentErrorCode::SecretChannelInvalid, field, message)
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
