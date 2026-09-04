use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    configuration::Digest,
    host_control::{HostControlError, Id, OwnershipProof},
};

pub const RUNTIME_CONTROLLER_CONTRACT_VERSION: &str = "1.0.0";
pub(crate) const MAX_RUNTIME_CONTROLLER_ENVIRONMENTS: usize = 4_096;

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
        capability: Box<RuntimeControllerCapabilitySnapshot>,
    },
    Runtime {
        receipt: Box<RuntimeControllerReceipt>,
    },
    Failed {
        failure: RuntimeControllerControlFailure,
    },
}

/// The exact locally registered lifecycle authority advertised by a healthy
/// Runtime Controller. The snapshot contains no provider realization or
/// creation fields and therefore cannot broaden the closed lifecycle API.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerCapabilitySnapshot {
    pub contract_version: String,
    pub runtime_id: Id,
    pub installation_quota: RuntimeControllerQuota,
    pub environments: Vec<RuntimeControllerEnvironmentCapability>,
}

impl RuntimeControllerCapabilitySnapshot {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.installation_quota.validate()?;
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
            || self.installation_quota.max_environments as usize
                > MAX_RUNTIME_CONTROLLER_ENVIRONMENTS
            || self.environments.len() > self.installation_quota.max_environments as usize
            || self
                .environments
                .iter()
                .filter(|environment| environment.running)
                .count()
                > self.installation_quota.max_running_environments as usize
        {
            return Err(HostControlError::invalid(
                "runtime-controller capability snapshot is invalid or exceeds its bound",
            ));
        }

        let mut previous_environment_id = None;
        let mut profile_ids = BTreeSet::new();
        for environment in &self.environments {
            environment.validate()?;
            if environment.runtime_id != self.runtime_id
                || previous_environment_id
                    .is_some_and(|previous| previous >= &environment.environment_id)
                || !profile_ids.insert(&environment.profile_id)
            {
                return Err(HostControlError::invalid(
                    "runtime-controller capability snapshot is crossed or duplicated",
                ));
            }
            previous_environment_id = Some(&environment.environment_id);
        }
        Ok(())
    }
}

/// One exact environment for which the Controller currently holds closed
/// observe and retained-stop authority. `restart_supported` reports whether
/// the imported realization can also use the closed restart operation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RuntimeControllerEnvironmentCapability {
    pub runtime_id: Id,
    pub project_id: Id,
    pub environment_id: Id,
    pub profile_id: Id,
    pub profile_generation: u64,
    pub environment_generation: u64,
    pub app_server_process_generation: u64,
    pub running: bool,
    pub restart_supported: bool,
}

impl RuntimeControllerEnvironmentCapability {
    fn validate(&self) -> Result<(), HostControlError> {
        if self.profile_generation == 0
            || self.environment_generation == 0
            || self.app_server_process_generation == 0
        {
            Err(HostControlError::invalid(
                "runtime-controller environment capability is invalid",
            ))
        } else {
            Ok(())
        }
    }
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
    StopEnvironment,
    RestartEnvironment,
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
    #[serde(
        rename = "registrationGeneration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub profile_generation: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_environment_generation: Option<u64>,
    pub idempotency_key: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retain_state: Option<bool>,
}

impl RuntimeControllerRequest {
    pub fn validate(&self) -> Result<(), RuntimeControllerError> {
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION
            || self.profile_generation == Some(0)
            || self.expected_environment_generation == Some(0)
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
                    && self.retain_state.is_none()
            }
            RuntimeControllerOperation::StopEnvironment => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_some()
                    && self.retain_state == Some(true)
            }
            RuntimeControllerOperation::RestartEnvironment => {
                self.project_id.is_some()
                    && self.profile_generation.is_some()
                    && self.expected_environment_generation.is_some()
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
    #[serde(rename = "RTC_REGISTRATION")]
    Registration,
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
            RuntimeControllerOutcome::Restarted => {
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
            RuntimeControllerOutcome::StoppedRetained => {
                self.environment_generation == request.expected_environment_generation
            }
            RuntimeControllerOutcome::Restarted => {
                self.environment_generation
                    == request
                        .expected_environment_generation
                        .and_then(|generation| generation.checked_add(1))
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
    pub project_quota: RuntimeControllerQuota,
}

impl RegisteredEnvironmentProfile {
    pub fn validate(&self) -> Result<(), HostControlError> {
        self.project_quota.validate()?;
        if self.contract_version != RUNTIME_CONTROLLER_CONTRACT_VERSION || self.generation == 0 {
            Err(HostControlError::invalid(
                "registered runtime profile is invalid or unsupported",
            ))
        } else {
            Ok(())
        }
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
    pub restart_supported: bool,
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
        ownership: Box<OwnershipProof>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RuntimeBackendFailure {
    pub retryable: bool,
    pub may_have_mutated: bool,
}

/// The complete backend seam. A concrete adapter owns its typed realization
/// addressed by `RegisteredEnvironmentProfile::realization_digest`; no
/// provider payload crosses the Runtime Controller request. A mutation backend
/// must durably record its own intent before its first provider effect or any
/// possibly-mutated failure, and `observe` must reconcile that intent. If no
/// backend intent or effect survived, an exact observation of the recorded
/// pre-mutation state permits the controller to replay the same durable request
/// and idempotency identity.
pub trait RuntimeBackend {
    fn observe(
        &mut self,
        profile: &RegisteredEnvironmentProfile,
        environment_id: &Id,
        recorded: Option<&RuntimeEnvironmentRecord>,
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

    fn restart_request() -> RuntimeControllerRequest {
        RuntimeControllerRequest {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            operation: RuntimeControllerOperation::RestartEnvironment,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            profile_generation: Some(1),
            expected_environment_generation: Some(1),
            idempotency_key: id("restart-1"),
            retain_state: None,
        }
    }

    #[test]
    fn mutation_request_uses_the_canonical_registration_generation_wire_field() {
        let request = restart_request();
        let value = serde_json::to_value(&request).unwrap();

        assert_eq!(value["registrationGeneration"], 1);
        assert_eq!(
            serde_json::from_value::<RuntimeControllerRequest>(value).unwrap(),
            request
        );
    }

    fn restarted_receipt() -> RuntimeControllerReceipt {
        RuntimeControllerReceipt {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            idempotency_key: id("restart-1"),
            outcome: RuntimeControllerOutcome::Restarted,
            runtime_id: id("runtime-1"),
            project_id: Some(id("project-1")),
            environment_id: id("env-project-1"),
            environment_generation: Some(2),
            app_server_process_generation: Some(2),
            running: Some(true),
            retained_workspace: Some(true),
            retained_codex_home: Some(true),
            ownership_fingerprint: Some(Digest::of_text("owned")),
            error_code: None,
            retryable: None,
        }
    }

    fn capability(
        environment_id: &str,
        profile_id: &str,
    ) -> RuntimeControllerEnvironmentCapability {
        RuntimeControllerEnvironmentCapability {
            runtime_id: id("runtime-1"),
            project_id: id("project-1"),
            environment_id: id(environment_id),
            profile_id: id(profile_id),
            profile_generation: 1,
            environment_generation: 1,
            app_server_process_generation: 1,
            running: true,
            restart_supported: true,
        }
    }

    fn capability_snapshot() -> RuntimeControllerCapabilitySnapshot {
        RuntimeControllerCapabilitySnapshot {
            contract_version: RUNTIME_CONTROLLER_CONTRACT_VERSION.to_owned(),
            runtime_id: id("runtime-1"),
            installation_quota: RuntimeControllerQuota {
                max_environments: 2,
                max_running_environments: 2,
            },
            environments: vec![capability("environment-1", "profile-1")],
        }
    }

    #[test]
    fn capability_snapshot_is_bounded_sorted_unique_and_generation_fenced() {
        let mut valid = capability_snapshot();
        valid
            .environments
            .push(capability("environment-2", "profile-2"));
        assert!(valid.validate().is_ok());

        let mut unsorted = valid.clone();
        unsorted.environments.swap(0, 1);
        assert!(unsorted.validate().is_err());

        let mut duplicate_environment = valid.clone();
        duplicate_environment.environments[1].environment_id = id("environment-1");
        assert!(duplicate_environment.validate().is_err());

        let mut duplicate_profile = valid.clone();
        duplicate_profile.environments[1].profile_id = id("profile-1");
        assert!(duplicate_profile.validate().is_err());

        let mut crossed_runtime = valid.clone();
        crossed_runtime.environments[0].runtime_id = id("runtime-2");
        assert!(crossed_runtime.validate().is_err());

        let mut zero_generation = valid.clone();
        zero_generation.environments[0].app_server_process_generation = 0;
        assert!(zero_generation.validate().is_err());

        let mut over_quota = valid;
        over_quota.installation_quota.max_environments = 1;
        assert!(over_quota.validate().is_err());
    }

    #[test]
    fn capability_wire_requires_explicit_restart_support() {
        let response = RuntimeControllerControlResponse::Healthy {
            capability: Box::new(capability_snapshot()),
        };
        let mut value = serde_json::to_value(&response).unwrap();
        assert_eq!(
            value["capability"]["environments"][0]["restartSupported"],
            true
        );

        value["capability"]["environments"][0]
            .as_object_mut()
            .unwrap()
            .remove("restartSupported");
        assert!(serde_json::from_value::<RuntimeControllerControlResponse>(value).is_err());
    }

    #[test]
    fn capability_snapshot_rejects_invalid_contract_and_controller_quota() {
        let mut incompatible = capability_snapshot();
        incompatible.contract_version = "2.0.0".to_owned();
        assert!(incompatible.validate().is_err());

        let mut unbounded = capability_snapshot();
        unbounded.installation_quota = RuntimeControllerQuota {
            max_environments: MAX_RUNTIME_CONTROLLER_ENVIRONMENTS as u32 + 1,
            max_running_environments: 1,
        };
        assert!(unbounded.validate().is_err());

        let mut too_many_running = capability_snapshot();
        too_many_running.installation_quota.max_running_environments = 1;
        too_many_running
            .environments
            .push(capability("environment-2", "profile-2"));
        assert!(too_many_running.validate().is_err());
    }

    #[test]
    fn receipt_is_bound_to_request_identity_and_operation() {
        let request = restart_request();
        let receipt = restarted_receipt();
        assert!(receipt.validate_for_request(&request).is_ok());

        let mut crossed = receipt.clone();
        crossed.idempotency_key = id("restart-2");
        assert!(crossed.validate_for_request(&request).is_err());

        let mut wrong_outcome = receipt;
        wrong_outcome.outcome = RuntimeControllerOutcome::StoppedRetained;
        assert!(wrong_outcome.validate_for_request(&request).is_err());

        let mut absent_generation = restarted_receipt();
        absent_generation.environment_generation = None;
        assert!(absent_generation.validate_for_request(&request).is_err());
    }

    #[test]
    fn restart_receipt_requires_the_successor_environment_generation() {
        let request = restart_request();

        let mut receipt = restarted_receipt();
        receipt.environment_generation = Some(1);
        assert!(receipt.validate_for_request(&request).is_err());

        receipt.environment_generation = Some(2);
        assert!(receipt.validate_for_request(&request).is_ok());
    }

    #[test]
    fn stopped_receipt_requires_the_last_app_server_process_generation() {
        let mut receipt = restarted_receipt();
        receipt.outcome = RuntimeControllerOutcome::StoppedRetained;
        receipt.running = Some(false);
        assert!(receipt.validate().is_ok());

        receipt.app_server_process_generation = None;
        assert!(receipt.validate().is_err());
        receipt.app_server_process_generation = Some(0);
        assert!(receipt.validate().is_err());
    }
}
