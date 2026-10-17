use serde::{Deserialize, Serialize};
use spacesuit_core::{backend::ProviderFailure, host_control::HostControlError};
use std::fmt;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum KubernetesReason {
    #[serde(rename = "K8S_TARGET_MISMATCH")]
    TargetMismatch,
    #[serde(rename = "K8S_UNSUPPORTED_CAPABILITY")]
    UnsupportedCapability,
    #[serde(rename = "K8S_PERMISSION_DENIED")]
    PermissionDenied,
    #[serde(rename = "K8S_API_UNAVAILABLE")]
    ApiUnavailable,
    #[serde(rename = "K8S_RESOURCE_CONFLICT")]
    ResourceConflict,
    #[serde(rename = "K8S_IMAGE_UNAVAILABLE")]
    ImageUnavailable,
    #[serde(rename = "K8S_STORAGE_UNAVAILABLE")]
    StorageUnavailable,
    #[serde(rename = "K8S_SCHEDULING_BLOCKED")]
    SchedulingBlocked,
    #[serde(rename = "K8S_ADMISSION_FAILED")]
    AdmissionFailed,
    #[serde(rename = "K8S_FENCING_REQUIRED")]
    FencingRequired,
    #[serde(rename = "K8S_STATE_INCOMPATIBLE")]
    StateIncompatible,
}

impl fmt::Display for KubernetesReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl KubernetesReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TargetMismatch => "K8S_TARGET_MISMATCH",
            Self::UnsupportedCapability => "K8S_UNSUPPORTED_CAPABILITY",
            Self::PermissionDenied => "K8S_PERMISSION_DENIED",
            Self::ApiUnavailable => "K8S_API_UNAVAILABLE",
            Self::ResourceConflict => "K8S_RESOURCE_CONFLICT",
            Self::ImageUnavailable => "K8S_IMAGE_UNAVAILABLE",
            Self::StorageUnavailable => "K8S_STORAGE_UNAVAILABLE",
            Self::SchedulingBlocked => "K8S_SCHEDULING_BLOCKED",
            Self::AdmissionFailed => "K8S_ADMISSION_FAILED",
            Self::FencingRequired => "K8S_FENCING_REQUIRED",
            Self::StateIncompatible => "K8S_STATE_INCOMPATIBLE",
        }
    }
}

/// Only implementation-owned diagnostics cross the provider boundary. API
/// messages, credentials, resource bodies and private paths are never retained.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KubernetesError {
    pub reason: KubernetesReason,
    pub detail: &'static str,
    pub may_have_mutated: bool,
}

impl KubernetesError {
    pub const fn new(reason: KubernetesReason, detail: &'static str) -> Self {
        Self {
            reason,
            detail,
            may_have_mutated: false,
        }
    }

    pub(crate) fn api(error: &kube::Error, action: &'static str, mutation: bool) -> Self {
        let code = match error {
            kube::Error::Api(response) => Some(response.code),
            kube::Error::UpgradeConnection(
                kube::client::UpgradeConnectionError::ProtocolSwitch(status),
            ) => Some(status.as_u16()),
            _ => None,
        };
        let reason = match code {
            Some(401 | 403) => KubernetesReason::PermissionDenied,
            Some(409 | 422) => KubernetesReason::ResourceConflict,
            _ => KubernetesReason::ApiUnavailable,
        };
        Self {
            reason,
            detail: action,
            may_have_mutated: mutation && !code.is_some_and(|code| (400..500).contains(&code)),
        }
    }
}

impl fmt::Display for KubernetesError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.reason, self.detail)
    }
}

impl std::error::Error for KubernetesError {}

impl From<KubernetesError> for ProviderFailure {
    fn from(error: KubernetesError) -> Self {
        Self {
            retryable: error.reason == KubernetesReason::ApiUnavailable && !error.may_have_mutated,
            may_have_mutated: error.may_have_mutated,
            diagnostic: Some(spacesuit_core::backend::ProviderDiagnostic {
                code: error.reason.as_str(),
                detail: error.detail,
            }),
        }
    }
}

impl From<KubernetesError> for HostControlError {
    fn from(error: KubernetesError) -> Self {
        if error.may_have_mutated {
            let mut result = Self::partial_state();
            result.message = error.to_string();
            result
        } else {
            let mut result = Self::backend_rejected(error.to_string());
            result.retryable = error.reason == KubernetesReason::ApiUnavailable;
            result
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spacesuit_core::{backend::effect_failure, host_control::HostControlErrorCode};

    #[test]
    fn api_and_exec_upgrade_failures_preserve_http_status_and_uncertainty() {
        use kube::client::UpgradeConnectionError;

        for (code, reason, uncertain) in [
            (401, KubernetesReason::PermissionDenied, false),
            (403, KubernetesReason::PermissionDenied, false),
            (409, KubernetesReason::ResourceConflict, false),
            (422, KubernetesReason::ResourceConflict, false),
            (404, KubernetesReason::ApiUnavailable, false),
            (503, KubernetesReason::ApiUnavailable, true),
        ] {
            let errors = [
                kube::Error::Api(Box::new(
                    kube::core::Status::failure("private server detail", "Failure").with_code(code),
                )),
                kube::Error::UpgradeConnection(UpgradeConnectionError::ProtocolSwitch(
                    http::StatusCode::from_u16(code).unwrap(),
                )),
            ];
            for error in errors {
                for mutation in [false, true] {
                    let error = KubernetesError::api(&error, "open selected exec stream", mutation);
                    assert_eq!(error.reason, reason);
                    assert_eq!(error.may_have_mutated, mutation && uncertain);
                    assert_eq!(error.detail, "open selected exec stream");
                }
            }
        }
        let error =
            kube::Error::UpgradeConnection(UpgradeConnectionError::MissingUpgradeWebSocketHeader);
        let failure = KubernetesError::api(&error, "open selected exec stream", true);
        assert_eq!(failure.reason, KubernetesReason::ApiUnavailable);
        assert!(failure.may_have_mutated);
    }

    #[test]
    fn provider_failure_retains_authored_diagnostic_and_uncertainty() {
        // TC-CON-BACKEND-KUBERNETES-001: the shared launch receipt retains
        // provider context without changing mutation or retry semantics.
        for mutated in [false, true] {
            let error = KubernetesError {
                reason: KubernetesReason::ApiUnavailable,
                detail: "observe scheduled environment",
                may_have_mutated: mutated,
            };
            let failure: ProviderFailure = error.into();
            assert_eq!(failure.retryable, !mutated);
            assert_eq!(failure.may_have_mutated, mutated);
            let error = effect_failure(failure);
            assert_eq!(
                error.message,
                "K8S_API_UNAVAILABLE: observe scheduled environment"
            );
            assert_eq!(error.retryable, !mutated);
            assert_eq!(
                error.code,
                if mutated {
                    HostControlErrorCode::PartialState
                } else {
                    HostControlErrorCode::BackendFailure
                }
            );
        }
    }
}
