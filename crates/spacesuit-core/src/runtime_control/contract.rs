use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id, OwnershipProof},
};

pub const RUNTIME_CONTROLLER_CONTRACT_VERSION: &str = "1.0.0";

/// Provider-neutral wire request accepted by a Runtime Controller's private
/// control endpoint. Provider-specific registration remains on its separate
/// local admin endpoint.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RuntimeControllerControlRequest {
    Health,
    Runtime {
        request: Box<RuntimeControllerRequest>,
    },
}

/// Provider-neutral wire response returned by the private control endpoint.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum RuntimeControllerControlResponse {
    Healthy {
        contract_version: String,
    },
    Runtime {
        receipt: RuntimeControllerReceipt,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
}

/// Content-free control-endpoint failures. Detailed lifecycle failures are
/// returned as validated [`RuntimeControllerReceipt`] values.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeControllerControlFailure {
    Invalid,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeControllerOperation {
    ObserveEnvironment,
    LaunchRegisteredEnvironment,
    StopEnvironment,
    RestartEnvironment,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeResourceOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gpu_enabled: Option<bool>,
}

impl RuntimeResourceOverrides {
    pub fn validate(&self) -> Result<(), RuntimeControllerError> {
        if self
            .cpus
            .is_some_and(|value| !value.is_finite() || value <= 0.0)
            || self.memory_bytes == Some(0)
        {
            Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Forbidden,
                false,
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerRequest {
    pub contract_version: String,
    pub operation: RuntimeControllerOperation,
    pub runtime_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Id>,
    pub environment_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_environment_generation: Option<u64>,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resources: Option<RuntimeResourceOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retain_state: Option<bool>,
}

impl RuntimeControllerRequest {
    pub fn validate(&self) -> Result<(), RuntimeControllerError> {
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
            || self.profile_generation == Some(0)
            || self.expected_environment_generation == Some(0)
            || self.approved_ref.as_deref().is_some_and(|value| {
                value.is_empty()
                    || value.len() > 512
                    || value
                        .bytes()
                        .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
            })
            || self
                .resources
                .as_ref()
                .is_some_and(|value| value.validate().is_err())
        {
            return Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Forbidden,
                false,
            ));
        }

        let valid = match self.operation {
            RuntimeControllerOperation::ObserveEnvironment => {
                self.project_id.is_none()
                    && self.profile_generation.is_none()
                    && self.expected_environment_generation.is_none()
                    && self.approved_ref.is_none()
                    && self.resources.is_none()
                    && self.retain_state.is_none()
            }
            RuntimeControllerOperation::LaunchRegisteredEnvironment => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_none()
                    && self.approved_ref.is_none()
                    && self.resources.is_none()
                    && self.retain_state.is_none()
            }
            RuntimeControllerOperation::StopEnvironment => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_some()
                    && self.approved_ref.is_none()
                    && self.resources.is_none()
                    && self.retain_state == Some(true)
            }
            RuntimeControllerOperation::RestartEnvironment => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_some()
                    && self.approved_ref.is_none()
                    && self.resources.is_none()
                    && self.retain_state.is_none()
            }
        };
        if valid {
            Ok(())
        } else {
            Err(RuntimeControllerError::new(
                RuntimeControllerErrorCode::Forbidden,
                false,
            ))
        }
    }

    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate().map_err(|_| {
            HostControlError::invalid("runtime-controller request is outside its closed contract")
        })?;
        Digest::of_json(&serde_json::to_value(self).map_err(|_| {
            HostControlError::invalid("runtime-controller request could not be serialized")
        })?)
        .map_err(|_| HostControlError::invalid("runtime-controller request is not canonical"))
    }

    #[must_use]
    pub fn is_mutation(&self) -> bool {
        self.operation != RuntimeControllerOperation::ObserveEnvironment
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RuntimeControllerErrorCode {
    #[serde(rename = "RTC_AUTH")]
    Auth,
    #[serde(rename = "RTC_PROFILE")]
    Profile,
    #[serde(rename = "RTC_FORBIDDEN")]
    Forbidden,
    #[serde(rename = "RTC_QUOTA")]
    Quota,
    #[serde(rename = "RTC_OWNERSHIP")]
    Ownership,
    #[serde(rename = "RTC_CONFLICT")]
    Conflict,
    #[serde(rename = "RTC_RUNTIME")]
    Runtime,
    #[serde(rename = "RTC_UNCERTAIN")]
    Uncertain,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerError {
    pub code: RuntimeControllerErrorCode,
    pub retryable: bool,
}

impl RuntimeControllerError {
    #[must_use]
    pub const fn new(code: RuntimeControllerErrorCode, retryable: bool) -> Self {
        Self { code, retryable }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeControllerOutcome {
    Observed,
    Launched,
    StoppedRetained,
    Restarted,
    Failed,
    Uncertain,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerReceipt {
    pub contract_version: String,
    pub idempotency_key: Id,
    pub outcome: RuntimeControllerOutcome,
    pub runtime_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<Id>,
    pub environment_id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_server_process_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_workspace: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retained_codex_home: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership_fingerprint: Option<Digest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<RuntimeControllerErrorCode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retryable: Option<bool>,
}

impl RuntimeControllerReceipt {
    pub fn validate(&self) -> Result<(), HostControlError> {
        let no_error = self.error_code.is_none() && self.retryable.is_none();
        let present = self.project_id.is_some()
            && self.environment_generation.is_some()
            && self.app_server_process_generation.is_some()
            && self.retained_workspace.is_some()
            && self.retained_codex_home.is_some()
            && self.ownership_fingerprint.is_some();
        let state_shape = match self.outcome {
            RuntimeControllerOutcome::Observed => {
                no_error
                    && ((self.project_id.is_none()
                        && self.environment_generation.is_none()
                        && self.app_server_process_generation.is_none()
                        && self.running == Some(false)
                        && self.retained_workspace.is_none()
                        && self.retained_codex_home.is_none()
                        && self.ownership_fingerprint.is_none())
                        || (present && self.running.is_some()))
            }
            RuntimeControllerOutcome::Launched | RuntimeControllerOutcome::Restarted => {
                no_error
                    && present
                    && self.running == Some(true)
                    && self.retained_workspace == Some(true)
                    && self.retained_codex_home == Some(true)
            }
            RuntimeControllerOutcome::StoppedRetained => {
                no_error
                    && present
                    && self.running == Some(false)
                    && self.retained_workspace == Some(true)
                    && self.retained_codex_home == Some(true)
            }
            RuntimeControllerOutcome::Failed => {
                self.error_code
                    .is_some_and(|code| code != RuntimeControllerErrorCode::Uncertain)
                    && self.retryable.is_some()
                    && self.running.is_none()
                    && self.app_server_process_generation.is_none()
                    && self.retained_workspace.is_none()
                    && self.retained_codex_home.is_none()
                    && self.ownership_fingerprint.is_none()
            }
            RuntimeControllerOutcome::Uncertain => {
                self.error_code == Some(RuntimeControllerErrorCode::Uncertain)
                    && self.retryable.is_some()
                    && self.running.is_none()
                    && self.app_server_process_generation.is_none()
                    && self.retained_workspace.is_none()
                    && self.retained_codex_home.is_none()
                    && self.ownership_fingerprint.is_none()
            }
        };
        if self.contract_version == RUNTIME_CONTROLLER_CONTRACT_VERSION
            && self.environment_generation != Some(0)
            && self.app_server_process_generation != Some(0)
            && state_shape
        {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "runtime-controller receipt is invalid or inconsistent",
            ))
        }
    }

    pub fn digest(&self) -> Result<Digest, HostControlError> {
        self.validate()?;
        Digest::of_json(&serde_json::to_value(self).map_err(|_| {
            HostControlError::invalid("runtime-controller receipt could not be serialized")
        })?)
        .map_err(|_| HostControlError::invalid("runtime-controller receipt is not canonical"))
    }

    /// Verifies that this receipt belongs to the exact request sent over the
    /// control channel, including the operation-specific terminal outcome.
    pub fn validate_for_request(
        &self,
        request: &RuntimeControllerRequest,
    ) -> Result<(), HostControlError> {
        request.validate().map_err(|_| {
            HostControlError::invalid("runtime-controller request is outside its closed contract")
        })?;
        self.validate()?;

        let is_failure = matches!(
            self.outcome,
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
        );
        let project_matches =
            if request.operation == RuntimeControllerOperation::ObserveEnvironment && !is_failure {
                true
            } else {
                self.project_id == request.project_id
            };
        let generation_matches = match self.outcome {
            RuntimeControllerOutcome::Launched => self.environment_generation.is_some(),
            RuntimeControllerOutcome::StoppedRetained => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Restarted => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Observed => true,
        };
        let identity_matches = self.contract_version == request.contract_version
            && self.idempotency_key == request.idempotency_key
            && self.runtime_id == request.runtime_id
            && self.environment_id == request.environment_id
            && project_matches
            && generation_matches;
        let outcome_matches = matches!(
            (request.operation, self.outcome),
            (
                RuntimeControllerOperation::ObserveEnvironment,
                RuntimeControllerOutcome::Observed
            ) | (
                RuntimeControllerOperation::LaunchRegisteredEnvironment,
                RuntimeControllerOutcome::Launched
            ) | (
                RuntimeControllerOperation::StopEnvironment,
                RuntimeControllerOutcome::StoppedRetained
            ) | (
                RuntimeControllerOperation::RestartEnvironment,
                RuntimeControllerOutcome::Restarted
            ) | (
                _,
                RuntimeControllerOutcome::Failed | RuntimeControllerOutcome::Uncertain
            )
        );
        if identity_matches && outcome_matches {
            Ok(())
        } else {
            Err(HostControlError::invalid(
                "runtime-controller receipt does not match its request",
            ))
        }
    }

    pub(crate) fn failed(
        request: &RuntimeControllerRequest,
        error: RuntimeControllerError,
    ) -> Self {
        Self {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: request.idempotency_key.clone(),
            outcome: if error.code == RuntimeControllerErrorCode::Uncertain {
                RuntimeControllerOutcome::Uncertain
            } else {
                RuntimeControllerOutcome::Failed
            },
            runtime_id: request.runtime_id.clone(),
            project_id: request.project_id.clone(),
            environment_id: request.environment_id.clone(),
            environment_generation: request
                .expected_environment_generation
                .filter(|generation| *generation > 0),
            app_server_process_generation: None,
            running: None,
            retained_workspace: None,
            retained_codex_home: None,
            ownership_fingerprint: None,
            error_code: Some(error.code),
            retryable: Some(error.retryable),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeResourceCeiling {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpus: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_bytes: Option<u64>,
    pub gpu_enabled: bool,
}

impl RuntimeResourceCeiling {
    fn validate(&self) -> Result<(), HostControlError> {
        if self
            .cpus
            .is_some_and(|value| !value.is_finite() || value <= 0.0)
            || self.memory_bytes == Some(0)
        {
            Err(HostControlError::invalid(
                "runtime-controller resource ceiling is invalid",
            ))
        } else {
            Ok(())
        }
    }

    #[must_use]
    pub fn permits(&self, overrides: Option<&RuntimeResourceOverrides>) -> bool {
        overrides.is_none_or(|overrides| {
            overrides.validate().is_ok()
                && overrides
                    .cpus
                    .is_none_or(|requested| self.cpus.is_some_and(|maximum| requested <= maximum))
                && overrides.memory_bytes.is_none_or(|requested| {
                    self.memory_bytes
                        .is_some_and(|maximum| requested <= maximum)
                })
                && (overrides.gpu_enabled != Some(true) || self.gpu_enabled)
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerQuota {
    pub max_environments: u32,
    pub max_running_environments: u32,
}

impl RuntimeControllerQuota {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.max_environments == 0
            || self.max_running_environments == 0
            || self.max_running_environments > self.max_environments
        {
            Err(HostControlError::invalid(
                "runtime-controller quota is invalid",
            ))
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegisteredEnvironmentProfile {
    pub contract_version: String,
    pub profile_id: Id,
    pub runtime_id: Id,
    pub project_id: Id,
    pub generation: u64,
    pub backend_kind: Id,
    pub realization_digest: Digest,
    #[serde(default)]
    pub allowed_refs: BTreeSet<String>,
    pub resource_ceiling: RuntimeResourceCeiling,
    pub project_quota: RuntimeControllerQuota,
}

impl RegisteredEnvironmentProfile {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.resource_ceiling.validate()?;
        self.project_quota.validate()?;
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
            || self.generation == 0
            || self.allowed_refs.len() > 128
            || self.allowed_refs.iter().any(|value| {
                value.is_empty()
                    || value.len() > 512
                    || value
                        .bytes()
                        .any(|byte| byte.is_ascii_control() || byte.is_ascii_whitespace())
            })
        {
            Err(HostControlError::invalid(
                "registered runtime profile is invalid or unsupported",
            ))
        } else {
            Ok(())
        }
    }

    #[must_use]
    pub fn permits(&self, request: &RuntimeControllerRequest) -> bool {
        request
            .approved_ref
            .as_ref()
            .is_none_or(|value| self.allowed_refs.contains(value))
            && self.resource_ceiling.permits(request.resources.as_ref())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeEnvironmentRecord {
    pub runtime_id: Id,
    pub project_id: Id,
    pub environment_id: Id,
    pub profile_id: Id,
    pub profile_generation: u64,
    pub environment_generation: u64,
    pub app_server_process_generation: u64,
    pub running: bool,
    pub retained_workspace: bool,
    pub retained_codex_home: bool,
    pub ownership: OwnershipProof,
}

impl RuntimeEnvironmentRecord {
    pub fn validate(&self) -> Result<(), HostControlError> {
        if self.profile_generation == 0
            || self.environment_generation == 0
            || self.app_server_process_generation == 0
            || !self.retained_workspace
            || !self.retained_codex_home
            || self.ownership.owner_id != self.project_id
        {
            Err(HostControlError::invalid(
                "runtime environment record is invalid or unowned",
            ))
        } else {
            Ok(())
        }
    }

    pub fn ownership_fingerprint(&self) -> Result<Digest, HostControlError> {
        Digest::of_json(&serde_json::to_value(&self.ownership).map_err(|_| {
            HostControlError::invalid("runtime ownership proof could not be serialized")
        })?)
        .map_err(|_| HostControlError::invalid("runtime ownership proof is not canonical"))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RuntimeEnvironmentObservation {
    Absent,
    Present {
        environment_generation: u64,
        app_server_process_generation: u64,
        running: bool,
        retained_workspace: bool,
        retained_codex_home: bool,
        ownership: OwnershipProof,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeBackendFailure {
    pub retryable: bool,
    pub may_have_mutated: bool,
}

/// The complete backend seam. A concrete adapter owns its typed realization
/// addressed by `RegisteredEnvironmentProfile::realization_digest`; no
/// provider payload crosses the Runtime Controller request.
pub trait RuntimeBackend {
    fn observe(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        environment_id: &Id,
        recorded: Option<&RuntimeEnvironmentRecord>,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;

    fn launch_registered(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;

    fn stop_retained(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;

    fn restart(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        recorded: &RuntimeEnvironmentRecord,
        request: &RuntimeControllerRequest,
    ) -> Result<RuntimeEnvironmentObservation, RuntimeBackendFailure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> Id {
        Id::new(value).unwrap()
    }

    fn launch_request() -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::LaunchRegisteredEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: None,
            idempotency_key: id("launch-1"),
            approved_ref: None,
            resources: None,
            retain_state: None,
        }
    }

    fn launched_receipt() -> RuntimeControllerReceipt {
        RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: id("launch-1"),
            outcome: RuntimeControllerOutcome::Launched,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            environment_generation: Some(1),
            app_server_process_generation: Some(1),
            running: Some(true),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(Digest::of_text("owned")),
            error_code: None,
            retryable: None,
        }
    }

    #[test]
    fn receipt_is_bound_to_request_identity_and_operation() {
        let request = launch_request();
        let receipt = launched_receipt();
        assert!(receipt.validate_for_request(&request).is_ok());

        let mut crossed = receipt.clone();
        crossed.idempotency_key = id("launch-2");
        assert!(crossed.validate_for_request(&request).is_err());

        let mut wrong_outcome = receipt;
        wrong_outcome.outcome = RuntimeControllerOutcome::Restarted;
        assert!(wrong_outcome.validate_for_request(&request).is_err());

        let mut absent_generation = launched_receipt();
        absent_generation.environment_generation = None;
        assert!(absent_generation.validate_for_request(&request).is_err());
    }

    #[test]
    fn stopped_receipt_requires_the_last_app_server_process_generation() {
        let mut receipt = launched_receipt();
        receipt.outcome = RuntimeControllerOutcome::StoppedRetained;
        receipt.running = Some(false);
        assert!(receipt.validate().is_ok());

        receipt.app_server_process_generation = None;
        assert!(receipt.validate().is_err());
        receipt.app_server_process_generation = Some(0);
        assert!(receipt.validate().is_err());
    }
}
