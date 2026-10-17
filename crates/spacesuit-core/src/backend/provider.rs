use serde::Serialize;

use crate::{configuration::ResolvedPlan, host_control::HostControlError};

use super::{ProviderRequestEnvelope, ProviderResponseEnvelope};

/// One common envelope and a closed provider extension. Prepared component
/// inputs remain typed in-process arguments and are never part of the wire record.
#[derive(Serialize)]
pub struct ProviderRequest<E, A> {
    pub envelope: ProviderRequestEnvelope,
    pub extension: E,
    #[serde(skip)]
    pub plan: Option<ResolvedPlan>,
    #[serde(skip)]
    pub payload: A,
}

impl<E: Serialize, A> ProviderRequest<E, A> {
    pub fn new(
        mut envelope: ProviderRequestEnvelope,
        extension: E,
        plan: Option<ResolvedPlan>,
        payload: A,
    ) -> Result<Self, HostControlError> {
        envelope.seal(&extension)?;
        let request = Self {
            envelope,
            extension,
            plan,
            payload,
        };
        request.validate()?;
        Ok(request)
    }

    pub fn validate(&self) -> Result<(), HostControlError> {
        self.envelope.validate(&self.extension)?;
        if self.envelope.plan_fingerprint.as_ref()
            != self.plan.as_ref().map(ResolvedPlan::fingerprint)
            || self.plan.as_ref().is_some_and(|plan| {
                !plan.binds_environment(
                    self.envelope.project_id.as_str(),
                    self.envelope.environment_id.as_str(),
                )
            })
        {
            return Err(HostControlError::provider_contract_mismatch());
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub struct ProviderResponse<E, A> {
    pub envelope: ProviderResponseEnvelope,
    pub extension: E,
    #[serde(skip)]
    pub payload: A,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderFailure {
    pub retryable: bool,
    pub may_have_mutated: bool,
    pub diagnostic: Option<ProviderDiagnostic>,
}

/// Authored provider context only. Dynamic API/command output cannot enter
/// the shared receipt through this in-process failure boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProviderDiagnostic {
    pub code: &'static str,
    pub detail: &'static str,
}

pub trait Provider {
    type Request;
    type Response;
    type RequestExtension: Serialize;
    type ResponseExtension: Serialize;

    /// Validate the selected physical target and the extension's binding to the
    /// immutable typed arguments before any effect or intent journal entry.
    fn validate_request(
        &self,
        request: &ProviderRequest<Self::RequestExtension, Self::Request>,
    ) -> Result<(), HostControlError>;

    fn validate_response(
        &self,
        request: &ProviderRequestEnvelope,
        response: &ProviderResponse<Self::ResponseExtension, Self::Response>,
    ) -> Result<(), HostControlError>;

    fn invoke(
        &mut self,
        request: ProviderRequest<Self::RequestExtension, Self::Request>,
    ) -> Result<ProviderResponse<Self::ResponseExtension, Self::Response>, ProviderFailure>;
}
