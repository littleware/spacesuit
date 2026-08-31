use std::{error::Error, fmt};

use serde::{Deserialize, Serialize};

/// Stable error codes from IFC-ENVIRONMENT-RADIO-SESSION-001.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum SessionErrorCode {
    #[serde(rename = "SES_AUTH")]
    Auth,
    #[serde(rename = "SES_IDENTITY")]
    Identity,
    #[serde(rename = "SES_VERSION")]
    Version,
    #[serde(rename = "SES_FRAME")]
    Frame,
    #[serde(rename = "SES_CONFLICT")]
    Conflict,
    #[serde(rename = "SES_APP_SERVER")]
    AppServer,
    #[serde(rename = "SES_FILE")]
    File,
    #[serde(rename = "SES_LIMIT")]
    Limit,
}

impl SessionErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auth => "SES_AUTH",
            Self::Identity => "SES_IDENTITY",
            Self::Version => "SES_VERSION",
            Self::Frame => "SES_FRAME",
            Self::Conflict => "SES_CONFLICT",
            Self::AppServer => "SES_APP_SERVER",
            Self::File => "SES_FILE",
            Self::Limit => "SES_LIMIT",
        }
    }
}

impl fmt::Display for SessionErrorCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A bounded, typed failure. Messages are diagnostic and never protocol data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionError {
    code: SessionErrorCode,
    retryable: bool,
    message: &'static str,
}

impl SessionError {
    #[must_use]
    pub const fn new(code: SessionErrorCode, retryable: bool, message: &'static str) -> Self {
        Self {
            code,
            retryable,
            message,
        }
    }

    #[must_use]
    pub const fn code(&self) -> SessionErrorCode {
        self.code
    }

    #[must_use]
    pub const fn retryable(&self) -> bool {
        self.retryable
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message)
    }
}

impl Error for SessionError {}

pub(crate) fn frame(message: &'static str) -> SessionError {
    SessionError::new(SessionErrorCode::Frame, false, message)
}

pub(crate) fn limit(message: &'static str) -> SessionError {
    SessionError::new(SessionErrorCode::Limit, false, message)
}

pub(crate) fn file(message: &'static str) -> SessionError {
    SessionError::new(SessionErrorCode::File, false, message)
}
