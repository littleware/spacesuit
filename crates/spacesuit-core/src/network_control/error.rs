use std::fmt;

use serde::Serialize;

/// Stable failures from IFC-NETWORK-CONTROL-ENFORCEMENT-001.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum NetworkErrorCode {
    #[serde(rename = "NET_RULE_UNSUPPORTED")]
    RuleUnsupported,
    #[serde(rename = "NET_TLS_INTERCEPTION_UNSUPPORTED")]
    TlsInterceptionUnsupported,
    #[serde(rename = "NET_MANAGED_ROUTE_SET_INVALID")]
    ManagedRouteSetInvalid,
    #[serde(rename = "NET_MANAGED_ROUTE_SET_CANARY_FAILED")]
    ManagedRouteSetCanaryFailed,
    #[serde(rename = "NET_REALIZATION_MISMATCH")]
    RealizationMismatch,
    #[serde(rename = "NET_SETUP_HELPER_UNVERIFIABLE")]
    SetupHelperUnverifiable,
    #[serde(rename = "NET_ADMISSION_BINDING_STALE")]
    AdmissionBindingStale,
    #[serde(rename = "NET_HOST_POLICY_SERVICE_UNHEALTHY")]
    HostPolicyServiceUnhealthy,
    #[serde(rename = "NET_PRODUCT_CONTROL_PUBLISHED")]
    ProductControlPublished,
    #[serde(rename = "NET_PROBE_FAILED")]
    ProbeFailed,
    #[serde(rename = "NET_ENFORCEMENT_UNHEALTHY")]
    EnforcementUnhealthy,
    #[serde(rename = "NET_QUIESCE_UNPROVEN")]
    QuiesceUnproven,
    #[serde(rename = "NET_PUBLICATION_CONFLICT")]
    PublicationConflict,
    #[serde(rename = "NET_CONTAINMENT_DISQUALIFIED")]
    ContainmentDisqualified,
    #[serde(rename = "NET_CONTAINMENT_UNVERIFIABLE")]
    ContainmentUnverifiable,
}

impl NetworkErrorCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RuleUnsupported => "NET_RULE_UNSUPPORTED",
            Self::TlsInterceptionUnsupported => "NET_TLS_INTERCEPTION_UNSUPPORTED",
            Self::ManagedRouteSetInvalid => "NET_MANAGED_ROUTE_SET_INVALID",
            Self::ManagedRouteSetCanaryFailed => "NET_MANAGED_ROUTE_SET_CANARY_FAILED",
            Self::RealizationMismatch => "NET_REALIZATION_MISMATCH",
            Self::SetupHelperUnverifiable => "NET_SETUP_HELPER_UNVERIFIABLE",
            Self::AdmissionBindingStale => "NET_ADMISSION_BINDING_STALE",
            Self::HostPolicyServiceUnhealthy => "NET_HOST_POLICY_SERVICE_UNHEALTHY",
            Self::ProductControlPublished => "NET_PRODUCT_CONTROL_PUBLISHED",
            Self::ProbeFailed => "NET_PROBE_FAILED",
            Self::EnforcementUnhealthy => "NET_ENFORCEMENT_UNHEALTHY",
            Self::QuiesceUnproven => "NET_QUIESCE_UNPROVEN",
            Self::PublicationConflict => "NET_PUBLICATION_CONFLICT",
            Self::ContainmentDisqualified => "NET_CONTAINMENT_DISQUALIFIED",
            Self::ContainmentUnverifiable => "NET_CONTAINMENT_UNVERIFIABLE",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkError {
    pub code: NetworkErrorCode,
    pub field: &'static str,
    pub message: &'static str,
    pub retryable: bool,
}

impl NetworkError {
    pub(crate) const fn new(
        code: NetworkErrorCode,
        field: &'static str,
        message: &'static str,
        retryable: bool,
    ) -> Self {
        Self {
            code,
            field,
            message,
            retryable,
        }
    }

    pub(crate) const fn invalid(field: &'static str, message: &'static str) -> Self {
        Self::new(NetworkErrorCode::RuleUnsupported, field, message, false)
    }

    pub(crate) const fn route_set(field: &'static str, message: &'static str) -> Self {
        Self::new(
            NetworkErrorCode::ManagedRouteSetInvalid,
            field,
            message,
            false,
        )
    }

    pub(crate) const fn unverifiable(field: &'static str, message: &'static str) -> Self {
        Self::new(
            NetworkErrorCode::ContainmentUnverifiable,
            field,
            message,
            true,
        )
    }
}

impl fmt::Display for NetworkError {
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

impl std::error::Error for NetworkError {}
