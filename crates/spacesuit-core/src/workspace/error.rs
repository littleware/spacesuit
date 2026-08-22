use std::{error::Error, fmt};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum WorkspaceErrorCode {
    #[serde(rename = "WSP_SOURCE_INVALID")]
    SourceInvalid,
    #[serde(rename = "WSP_REF_NOT_FOUND")]
    RefNotFound,
    #[serde(rename = "WSP_LOCAL_ONLY_PUSH")]
    LocalOnlyPush,
    #[serde(rename = "WSP_TARGET_OCCUPIED")]
    TargetOccupied,
    #[serde(rename = "WSP_DIRTY_DESTRUCTIVE")]
    DirtyDestructive,
    #[serde(rename = "WSP_STORAGE_UNAVAILABLE")]
    StorageUnavailable,
}

impl WorkspaceErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SourceInvalid => "WSP_SOURCE_INVALID",
            Self::RefNotFound => "WSP_REF_NOT_FOUND",
            Self::LocalOnlyPush => "WSP_LOCAL_ONLY_PUSH",
            Self::TargetOccupied => "WSP_TARGET_OCCUPIED",
            Self::DirtyDestructive => "WSP_DIRTY_DESTRUCTIVE",
            Self::StorageUnavailable => "WSP_STORAGE_UNAVAILABLE",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceError {
    pub code: WorkspaceErrorCode,
    pub field: String,
    pub message: String,
    pub retryable: bool,
}

impl WorkspaceError {
    pub(crate) fn source(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(WorkspaceErrorCode::SourceInvalid, field, message, false)
    }

    pub(crate) fn reference(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(WorkspaceErrorCode::RefNotFound, field, message, true)
    }

    pub(crate) fn storage(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(WorkspaceErrorCode::StorageUnavailable, field, message, true)
    }

    pub(crate) fn new(
        code: WorkspaceErrorCode,
        field: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            code,
            field: field.into(),
            message: message.into(),
            retryable,
        }
    }
}

impl fmt::Display for WorkspaceError {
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

impl Error for WorkspaceError {}
